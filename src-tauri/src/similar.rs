//! "Find similar", "Find similar colours" and "Find duplicates".
//!
//! Each image gets a few small descriptions, made once from its grid thumbnail (so the original
//! is only read if it has no thumbnail yet) and kept in a cache, `similar.db` in the cache folder.
//! Like the other caches it's safe to delete; descriptions are simply made again when needed.
//! - A "difference hash": 256 bits saying, for a tiny 17 × 16 grey version of the image, whether
//!   each cell is brighter than the one to its right. Copies of an image (resized, re-saved,
//!   slightly edited) get the same or almost the same bits, so it finds duplicates.
//! - Its colours: how much of the image falls in each of 64 colour ranges.
//! - Once the AI model is downloaded (ai_model.rs), the model's description of what's in the image
//!   and how it's laid out. This is what "Find similar" compares.
//!
//! Descriptions are keyed by the file's path, size and modified time, like the size cache, so an
//! edited image is described again. Comparing them is quick arithmetic; nothing is kept in memory
//! between searches.

use crate::ai_model::{self, Model};
use crate::platform::path_key;
use crate::thumbs::{self, Rendered};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// How many of the most similar images a search shows.
const MAX_MATCHES: usize = 100;
/// Images are prepared in small batches, so progress can be shown and a newer request can take
/// over quickly.
const BATCH: usize = 16;
/// Threads that make thumbnails and descriptions while preparing. Kept low: preparing runs in the
/// background while the app is being used.
const PREPARE_THREADS: usize = 2;
/// The difference hash's grid: HASH_SIDE + 1 cells across, HASH_SIDE down, so 16 × 16 = 256 bits.
const HASH_SIDE: usize = 16;
const HASH_BYTES: usize = HASH_SIDE * HASH_SIDE / 8;
/// Two images are duplicates when at most this many of their 256 hash bits differ… Measured on a
/// real reference collection: copies differed by up to 11 bits, different pictures by 24 or more
/// (32 or more when their colours were alike too).
const MAX_HASH_DIFFERENCE: u32 = 20;
/// …and their colours are this alike (1 = the same). Without this, plain images (all white, say)
/// would count as duplicates of each other, as their hashes are all the same.
const MIN_DUPLICATE_COLORS: f32 = 0.9;
/// Bump this when what's stored changes (how hashes are made, say): the cache is then emptied and
/// everything is described again.
const CACHE_VERSION: i32 = 1;
/// Ranges per colour channel: 4 × 4 × 4 = 64 colour ranges.
const COLOR_STEPS: usize = 4;
const COLOR_BINS: usize = COLOR_STEPS * COLOR_STEPS * COLOR_STEPS;

/// An image to prepare or compare, as the interface knows it.
#[derive(Deserialize, Clone)]
pub struct ImageRef {
    pub path: String,
    pub size: u64,
    pub modified: u64,
}

/// What to compare images by.
#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum By {
    /// The AI model's description: subject, shape and composition.
    Look,
    Colors,
}

/// A search result: an image and how alike it is (1 = the same).
#[derive(Serialize, Debug)]
pub struct Match {
    pub path: String,
    pub score: f32,
}

pub struct SimilarCache {
    conn: Mutex<Connection>,
    /// Bumped whenever preparing starts, so an older run sees it has been replaced and stops.
    generation: AtomicU64,
    /// Held while preparing, so only one run happens at a time.
    preparing: Mutex<()>,
}

/// What preparing worked out for one image.
struct Made {
    readable: bool,
    hash: Option<Vec<u8>>,
    colors: Option<Vec<u8>>,
    /// What to show the AI model, when it's wanted.
    input: Option<Vec<f32>>,
}

/// One image's stored descriptions.
struct Features {
    hash: Option<Vec<u8>>,
    colors: Option<Vec<f32>>,
    look: Option<Vec<f32>>,
}

impl SimilarCache {
    pub fn open(file: &Path) -> Result<Self, String> {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let conn = match Self::connect(file) {
            Ok(conn) => conn,
            // A damaged cache isn't worth an error: start a fresh one.
            Err(_) => {
                let _ = fs::remove_file(file);
                Self::connect(file).map_err(|e| e.to_string())?
            }
        };
        Ok(Self { conn: Mutex::new(conn), generation: AtomicU64::new(0), preparing: Mutex::new(()) })
    }

    fn connect(file: &Path) -> rusqlite::Result<Connection> {
        let conn = Connection::open(file)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        // Descriptions made the old way can't be compared with new ones: start again.
        let version: i32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version != CACHE_VERSION {
            conn.execute_batch("DROP TABLE IF EXISTS looks;")?;
            conn.pragma_update(None, "user_version", CACHE_VERSION)?;
        }
        // `readable` is 0 for files that couldn't be read, so they aren't tried again and again.
        // `model` says which AI model made `look` (NULL: not described by one yet).
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS looks (
                path     TEXT    PRIMARY KEY,
                size     INTEGER NOT NULL,
                modified INTEGER NOT NULL,
                readable INTEGER NOT NULL,
                hash     BLOB,
                colors   BLOB,
                model    TEXT,
                look     BLOB
            ) WITHOUT ROWID;",
        )?;
        Ok(conn)
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Marks the start of a new preparing run (which makes any older one stop soon), then waits
    /// for the older one to finish. Returns the run's number and its turn.
    pub fn start_preparing(&self) -> (u64, MutexGuard<'_, ()>) {
        let run = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        (run, self.preparing.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// False once a newer preparing run has started.
    pub fn is_current(&self, run: u64) -> bool {
        self.generation.load(Ordering::SeqCst) == run
    }

    /// Which of `images` (as indexes) still need preparing: never seen, changed since, or (with
    /// `ai`) not described by the AI model yet.
    fn to_do(&self, images: &[ImageRef], ai: bool) -> Vec<usize> {
        let conn = self.lock();
        let Ok(mut find) = conn.prepare("SELECT size, modified, readable, model FROM looks WHERE path = ?1") else {
            return (0..images.len()).collect();
        };
        (0..images.len())
            .filter(|&i| {
                let image = &images[i];
                let row: Option<(i64, i64, bool, Option<String>)> = find
                    .query_row([path_key(&image.path)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                    .optional()
                    .unwrap_or(None);
                match row {
                    None => true,
                    Some((size, modified, readable, model)) => {
                        size != image.size as i64
                            || modified != image.modified as i64
                            || (ai && readable && model.as_deref() != Some(ai_model::MODEL_ID))
                    }
                }
            })
            .collect()
    }

    /// Makes the missing descriptions for `images`. With `model_file`, the AI model describes them
    /// too (it's only loaded if there's something for it to do). `progress(done, total)` is called
    /// after each batch. Returns false if it stopped because `keep_going()` said so.
    pub fn prepare(
        &self,
        thumbs_dir: &Path,
        images: &[ImageRef],
        model_file: Option<&Path>,
        progress: impl Fn(usize, usize),
        keep_going: impl Fn() -> bool,
    ) -> Result<bool, String> {
        let to_do = self.to_do(images, model_file.is_some());
        if to_do.is_empty() {
            return Ok(true);
        }
        let mut model = match model_file {
            Some(file) => Some(Model::load(file)?),
            None => None,
        };
        let want_input = model.is_some();
        progress(0, to_do.len());
        for (n, batch) in to_do.chunks(BATCH).enumerate() {
            if !keep_going() {
                return Ok(false);
            }
            let made = in_parallel(batch, |&i| make(thumbs_dir, &images[i], want_input));
            let mut rows = Vec::with_capacity(batch.len());
            for (&i, mut made) in batch.iter().zip(made) {
                let look = match (&mut model, made.input.take()) {
                    // One image the model can't take shouldn't stop the rest.
                    (Some(model), Some(input)) => model.describe(input).ok().map(|look| quantize(&look)),
                    _ => None,
                };
                rows.push((i, made, look));
            }
            self.save(images, rows, want_input);
            progress((n * BATCH + batch.len()).min(to_do.len()), to_do.len());
        }
        Ok(true)
    }

    fn save(&self, images: &[ImageRef], rows: Vec<(usize, Made, Option<Vec<u8>>)>, with_model: bool) {
        // Saving is best effort: it's only a cache, and the next search makes what's missing.
        let mut conn = self.lock();
        let Ok(tx) = conn.transaction() else { return };
        if let Ok(mut save) = tx.prepare(
            "INSERT OR REPLACE INTO looks (path, size, modified, readable, hash, colors, model, look)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        ) {
            for (i, made, look) in rows {
                let image = &images[i];
                // Readable images the model has seen are marked with its name, even if it failed
                // on one, so it isn't tried again on every search.
                let model = (with_model && made.readable).then_some(ai_model::MODEL_ID);
                let _ = save.execute(params![
                    path_key(&image.path),
                    image.size as i64,
                    image.modified as i64,
                    made.readable,
                    made.hash,
                    made.colors,
                    model,
                    look,
                ]);
            }
        }
        let _ = tx.commit();
    }

    /// The stored descriptions of `images`, for the ones that are up to date.
    fn features(&self, images: &[ImageRef]) -> Vec<Option<Features>> {
        let conn = self.lock();
        let Ok(mut find) =
            conn.prepare("SELECT hash, colors, model, look FROM looks WHERE path = ?1 AND size = ?2 AND modified = ?3")
        else {
            return images.iter().map(|_| None).collect();
        };
        images
            .iter()
            .map(|image| {
                find.query_row(params![path_key(&image.path), image.size as i64, image.modified as i64], |r| {
                    let colors: Option<Vec<u8>> = r.get(1)?;
                    let model: Option<String> = r.get(2)?;
                    let look: Option<Vec<u8>> = r.get(3)?;
                    Ok(Features {
                        hash: r.get::<_, Option<Vec<u8>>>(0)?.filter(|h| h.len() == HASH_BYTES),
                        colors: colors.map(|c| unit(c.iter().map(|&v| v as f32))),
                        look: look
                            .filter(|_| model.as_deref() == Some(ai_model::MODEL_ID))
                            .map(|l| unit(l.iter().map(|&v| v as i8 as f32))),
                    })
                })
                .optional()
                .unwrap_or(None)
            })
            .collect()
    }

    /// The images in `images` most like the ones in `of` (several are averaged), best first.
    /// The images in `of` themselves are left out.
    pub fn similar(&self, images: &[ImageRef], of: &[String], by: By) -> Result<Vec<Match>, String> {
        let features = self.features(images);
        let wanted: std::collections::HashSet<String> = of.iter().map(|p| path_key(p)).collect();
        let pick = |f: &Features| match by {
            By::Look => f.look.clone(),
            By::Colors => f.colors.clone(),
        };

        let mut sum: Vec<f32> = Vec::new();
        for (image, f) in images.iter().zip(&features) {
            if !wanted.contains(&path_key(&image.path)) {
                continue;
            }
            if let Some(v) = f.as_ref().and_then(pick) {
                if sum.is_empty() {
                    sum = vec![0.0; v.len()];
                }
                sum.iter_mut().zip(&v).for_each(|(s, x)| *s += x);
            }
        }
        if sum.is_empty() {
            return Err(if of.len() == 1 {
                "That image couldn't be read, so there's nothing to compare it with.".into()
            } else {
                "Those images couldn't be read, so there's nothing to compare them with.".into()
            });
        }
        let query = unit(sum.into_iter());

        let mut matches: Vec<Match> = images
            .iter()
            .zip(&features)
            .filter(|(image, _)| !wanted.contains(&path_key(&image.path)))
            .filter_map(|(image, f)| {
                let v = f.as_ref().and_then(pick)?;
                Some(Match { path: image.path.clone(), score: dot(&query, &v) })
            })
            .collect();
        matches.sort_by(|a, b| b.score.total_cmp(&a.score));
        matches.truncate(MAX_MATCHES);
        Ok(matches)
    }

    /// Groups of images that are copies of each other (resized, re-saved or slightly edited
    /// versions count too). Biggest groups first; each group in path order.
    pub fn duplicates(&self, images: &[ImageRef]) -> Vec<Vec<String>> {
        let features = self.features(images);
        let usable: Vec<(usize, &[u8], &[f32])> = features
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                let f = f.as_ref()?;
                Some((i, f.hash.as_deref()?, f.colors.as_deref()?))
            })
            .collect();

        // Join every pair of near-identical images into one group ("union-find": each image points
        // towards another in its group, and following the pointers leads to the group's root).
        let mut parent: Vec<usize> = (0..usable.len()).collect();
        fn root(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        for a in 0..usable.len() {
            for b in a + 1..usable.len() {
                if bits_differing(usable[a].1, usable[b].1) <= MAX_HASH_DIFFERENCE
                    && dot(usable[a].2, usable[b].2) >= MIN_DUPLICATE_COLORS
                {
                    let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
                    parent[ra] = rb;
                }
            }
        }

        let mut groups: HashMap<usize, Vec<String>> = HashMap::new();
        for k in 0..usable.len() {
            let r = root(&mut parent, k);
            groups.entry(r).or_default().push(images[usable[k].0].path.clone());
        }
        let mut groups: Vec<Vec<String>> = groups.into_values().filter(|g| g.len() > 1).collect();
        for group in &mut groups {
            group.sort();
        }
        groups.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a[0].cmp(&b[0])));
        groups
    }

    /// Forgets every AI description (after the model is removed), keeping the rest.
    pub fn forget_looks(&self) {
        let _ = self.lock().execute("UPDATE looks SET model = NULL, look = NULL", []);
    }
}

/// Makes the descriptions of one image from its grid thumbnail (made first if needed).
fn make(thumbs_dir: &Path, image: &ImageRef, want_input: bool) -> Made {
    let unreadable = Made { readable: false, hash: None, colors: None, input: None };
    // A broken image file must never take the app down, so catch panics too.
    let pixels = catch_unwind(AssertUnwindSafe(|| {
        match thumbs::render(thumbs_dir, Path::new(&image.path), thumbs::THUMB_SIZE).ok()? {
            Rendered::Image(thumb) => image::load_from_memory(&thumb.bytes).ok().map(|img| img.to_rgb8()),
            Rendered::UseOriginal => None,
        }
    }));
    let Ok(Some(pixels)) = pixels else { return unreadable };
    let input = want_input.then(|| catch_unwind(AssertUnwindSafe(|| ai_model::input_for(&pixels))).ok()).flatten();
    Made { readable: true, hash: Some(difference_hash(&pixels)), colors: Some(color_counts(&pixels)), input }
}

/// See the top of this file. Each cell is the average brightness of its part of the image, kept
/// as a decimal number: rounding to whole numbers made most cells of a dark, smooth image equal,
/// which gave many different dark images the same hash.
fn difference_hash(image: &image::RgbImage) -> Vec<u8> {
    let (across, down) = (HASH_SIDE + 1, HASH_SIDE);
    let (w, h) = (image.width() as usize, image.height() as usize);
    let mut sums = vec![0f32; across * down];
    let mut counts = vec![0f32; across * down];
    for (x, y, p) in image.enumerate_pixels() {
        let cell = (y as usize * down / h.max(1)) * across + x as usize * across / w.max(1);
        sums[cell] += 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
        counts[cell] += 1.0;
    }
    let cells: Vec<f32> = sums.iter().zip(&counts).map(|(s, n)| if *n > 0.0 { s / n } else { 0.0 }).collect();
    let mut hash = vec![0u8; HASH_BYTES];
    for y in 0..down {
        for x in 0..HASH_SIDE {
            if cells[y * across + x] > cells[y * across + x + 1] {
                let bit = y * HASH_SIDE + x;
                hash[bit / 8] |= 1 << (bit % 8);
            }
        }
    }
    hash
}

fn bits_differing(a: &[u8], b: &[u8]) -> u32 {
    a.iter().zip(b).map(|(x, y)| (x ^ y).count_ones()).sum()
}

/// How much of the image falls in each of the 64 colour ranges, stored as one byte each. Square
/// roots of the shares, scaled to length 1: then multiplying two of them together (`dot`) gives
/// a fair "how alike are these colours" between 0 and 1.
fn color_counts(image: &image::RgbImage) -> Vec<u8> {
    let mut counts = [0f32; COLOR_BINS];
    let step = 256 / COLOR_STEPS;
    for p in image.pixels() {
        let (r, g, b) = (p[0] as usize / step, p[1] as usize / step, p[2] as usize / step);
        counts[(r * COLOR_STEPS + g) * COLOR_STEPS + b] += 1.0;
    }
    unit(counts.iter().map(|c| c.sqrt())).iter().map(|v| (v * 255.0).round() as u8).collect()
}

/// Stores the model's description in a quarter of the space: each number as one byte (-127…127),
/// scaled so the largest uses the whole range. Comparing scales them back to length 1 anyway.
fn quantize(look: &[f32]) -> Vec<u8> {
    let largest = look.iter().fold(0f32, |m, v| m.max(v.abs())).max(f32::MIN_POSITIVE);
    look.iter().map(|v| (v / largest * 127.0).round() as i8 as u8).collect()
}

/// The numbers scaled to length 1.
fn unit(values: impl Iterator<Item = f32>) -> Vec<f32> {
    let mut v: Vec<f32> = values.collect();
    ai_model::normalize(&mut v);
    v
}

/// How alike two lists of length 1 are: 1 = the same, 0 = nothing in common.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Like `items.iter().map(work)`, on `PREPARE_THREADS` threads, results in the same order.
fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let chunk = items.len().div_ceil(PREPARE_THREADS).max(1);
    let work = &work;
    std::thread::scope(|scope| {
        let workers: Vec<_> =
            items.chunks(chunk).map(|part| scope.spawn(move || part.iter().map(work).collect::<Vec<R>>())).collect();
        // `make` catches panics itself, so a worker never fails.
        workers.into_iter().flat_map(|w| w.join().expect("a preparing thread panicked")).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb, RgbImage};
    use std::path::PathBuf;

    fn temp_folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("reflib-similar-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn image_ref(path: &Path) -> ImageRef {
        let meta = fs::metadata(path).unwrap();
        let (size, modified) = crate::scan::file_stamp(&meta);
        ImageRef { path: path.to_string_lossy().into_owned(), size, modified }
    }

    /// A picture with some structure: a gradient with a block in a colour of its own.
    fn picture(w: u32, h: u32, block: Rgb<u8>, at: u32) -> RgbImage {
        ImageBuffer::from_fn(w, h, |x, y| {
            let inside = x * 10 / w >= at && x * 10 / w < at + 3 && y * 10 / h >= 3 && y * 10 / h < 7;
            if inside { block } else { Rgb([(x * 255 / w) as u8, (y * 255 / h) as u8, 128]) }
        })
    }

    fn prepare_all(cache: &SimilarCache, folder: &Path, images: &[ImageRef]) {
        assert!(cache.prepare(&folder.join("thumbs"), images, None, |_, _| {}, || true).unwrap());
    }

    #[test]
    fn copies_are_found_as_duplicates_and_plain_images_are_not() {
        let folder = temp_folder("dupes");
        let original = folder.join("a.png");
        picture(900, 600, Rgb([250, 20, 20]), 2).save(&original).unwrap();
        // The same picture smaller and as a JPEG: a copy.
        let copy = folder.join("a copy.jpg");
        image::imageops::resize(&picture(900, 600, Rgb([250, 20, 20]), 2), 450, 300, image::imageops::FilterType::Triangle)
            .save(&copy)
            .unwrap();
        // The block somewhere else: a different picture.
        let other = folder.join("b.png");
        picture(900, 600, Rgb([250, 20, 20]), 6).save(&other).unwrap();
        // Two different dark, smooth pictures: once counted as copies (see difference_hash).
        let dark = |name: &str, flip: bool| {
            let path = folder.join(name);
            ImageBuffer::from_fn(600, 400, |x, y| {
                let v = if flip { (x / 10) % 6 } else { (y / 12) % 5 } as u8;
                Rgb([8 + v, 9 + v, 12 + v])
            })
            .save(&path)
            .unwrap();
            path
        };
        let (dark_a, dark_b) = (dark("dark a.png", false), dark("dark b.png", true));
        // Two plain images in different colours have the same hash, but aren't copies.
        let white = folder.join("white.png");
        ImageBuffer::<Rgb<u8>, _>::from_pixel(300, 300, Rgb([255, 255, 255])).save(&white).unwrap();
        let black = folder.join("black.png");
        ImageBuffer::<Rgb<u8>, _>::from_pixel(300, 300, Rgb([0, 0, 0])).save(&black).unwrap();

        let images: Vec<ImageRef> =
            [&original, &copy, &other, &white, &black, &dark_a, &dark_b].iter().map(|p| image_ref(p)).collect();
        let cache = SimilarCache::open(&folder.join("similar.db")).unwrap();
        prepare_all(&cache, &folder, &images);
        let groups = cache.duplicates(&images);
        // "a copy.jpg" sorts before "a.png".
        assert_eq!(groups, vec![vec![images[1].path.clone(), images[0].path.clone()]]);
        drop(cache); // Windows can't delete a folder while a file in it is open
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn similar_colours_rank_the_closest_palette_first() {
        let folder = temp_folder("colors");
        let paint = |name: &str, color: Rgb<u8>| {
            let path = folder.join(name);
            ImageBuffer::from_fn(200, 200, |x, _| if x < 150 { color } else { Rgb([128, 128, 128]) }).save(&path).unwrap();
            path
        };
        let red = paint("red.png", Rgb([220, 30, 30]));
        let blue = paint("blue.png", Rgb([30, 30, 220]));
        let also_red = paint("also red.png", Rgb([230, 40, 20]));
        let images: Vec<ImageRef> = [&red, &blue, &also_red].iter().map(|p| image_ref(p)).collect();
        let cache = SimilarCache::open(&folder.join("similar.db")).unwrap();
        prepare_all(&cache, &folder, &images);

        let found = cache.similar(&images, &[images[0].path.clone()], By::Colors).unwrap();
        let order: Vec<&str> = found.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(order, vec![images[2].path.as_str(), images[1].path.as_str()], "the image asked about is left out");
        assert!(found[0].score > 0.99 && found[1].score < 0.8, "{found:?}");
        // Without the AI model there are no AI descriptions to compare.
        assert!(cache.similar(&images, &[images[0].path.clone()], By::Look).is_err());
        drop(cache); // Windows can't delete a folder while a file in it is open
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn only_new_changed_or_undescribed_images_are_prepared_again() {
        let folder = temp_folder("todo");
        let (a, broken) = (folder.join("a.png"), folder.join("broken.jpg"));
        picture(300, 200, Rgb([0, 200, 0]), 1).save(&a).unwrap();
        fs::write(&broken, b"not really a jpeg").unwrap();
        let images = vec![image_ref(&a), image_ref(&broken)];
        let cache = SimilarCache::open(&folder.join("similar.db")).unwrap();
        assert_eq!(cache.to_do(&images, false), vec![0, 1]);
        prepare_all(&cache, &folder, &images);
        assert!(cache.to_do(&images, false).is_empty(), "unreadable files aren't tried again either");
        // The AI model hasn't described anything yet; the unreadable file needn't wait for it.
        assert_eq!(cache.to_do(&images, true), vec![0]);
        // Pretend the model has, then remove the model: its descriptions are forgotten.
        cache.lock().execute("UPDATE looks SET model = ?1", [ai_model::MODEL_ID]).unwrap();
        assert!(cache.to_do(&images, true).is_empty());
        cache.forget_looks();
        assert_eq!(cache.to_do(&images, true), vec![0]);

        // Editing the file makes it new again.
        std::thread::sleep(std::time::Duration::from_millis(20));
        picture(310, 200, Rgb([0, 0, 200]), 4).save(&a).unwrap();
        let edited = vec![image_ref(&a), image_ref(&broken)];
        assert_eq!(cache.to_do(&edited, false), vec![0]);
        drop(cache); // Windows can't delete a folder while a file in it is open
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_newer_run_stops_an_older_one() {
        let folder = temp_folder("runs");
        let cache = SimilarCache::open(&folder.join("similar.db")).unwrap();
        let first = {
            let (run, _turn) = cache.start_preparing();
            run
        };
        assert!(cache.is_current(first));
        let (second, turn) = cache.start_preparing();
        assert!(!cache.is_current(first) && cache.is_current(second));
        drop(turn);
        drop(cache); // Windows can't delete a folder while a file in it is open
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn stored_ai_descriptions_compare_like_the_originals() {
        let a = unit([0.9f32, -0.2, 0.05, 0.3].into_iter());
        let b = unit([0.8f32, -0.1, 0.0, 0.5].into_iter());
        let back = |q: Vec<u8>| unit(q.iter().map(|&v| v as i8 as f32));
        let (qa, qb) = (back(quantize(&a)), back(quantize(&b)));
        assert!((dot(&a, &b) - dot(&qa, &qb)).abs() < 0.01);
    }
}
