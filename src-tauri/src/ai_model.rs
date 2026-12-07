//! The small AI model behind "Find similar": downloading it (only when asked), checking it, and
//! running it on an image.
//!
//! The model is DINOv2-small (Meta, Apache 2.0 licence), in a compressed ("quantized") form of
//! 23 MB. It turns an image into a list of 384 numbers that describe what's in it and how it's
//! laid out; images that look alike get similar lists (see similar.rs). It runs on this computer
//! with ONNX Runtime, which is built into the app; nothing is ever uploaded.
//!
//! The file is downloaded from Hugging Face at a fixed version and checked against its SHA-256
//! checksum, so the app only ever runs this exact file. It's kept in the app's data folder (not
//! the cache folder: it shouldn't vanish and need downloading again when caches are cleared).

use image::RgbImage;
use image::imageops::FilterType;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;
use ort::value::Tensor;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::sync::OnceLock;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Which model made a stored list of numbers. Lists from a different model can't be compared,
/// so changing the model means changing this (similar.rs then makes new ones).
pub const MODEL_ID: &str = "dinov2-small-q8";

/// The model file, at a fixed revision of the repository, so it can never change under the app.
const MODEL_URL: &str =
    "https://huggingface.co/Xenova/dinov2-small/resolve/c2bb04a51fab207c420665f1946016107bffc701/onnx/model_quantized.onnx";
const MODEL_SHA256: &str = "3afdc8bc63b50558d6e5770f5b799bb82455c2311183a2de43803f343a29d917";
pub const MODEL_BYTES: u64 = 24_451_943;
const FILE_NAME: &str = "dinov2-small-q8.onnx";
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// How many numbers describe an image.
pub const DIMENSIONS: usize = 384;

/// Where the model file goes, inside the app's data folder.
pub fn file_in(data_dir: &Path) -> PathBuf {
    data_dir.join("models").join(FILE_NAME)
}

/// Downloads the model to `dest`, calling `progress(bytes so far)` as it goes. It's saved under a
/// temporary name and only renamed into place once its checksum matches, so a half-finished or
/// damaged download is never used. `keep_going()` returning false stops it.
pub fn download(dest: &Path, progress: impl Fn(u64), keep_going: impl Fn() -> bool) -> Result<(), String> {
    let folder = dest.parent().ok_or("No folder for the model.")?;
    fs::create_dir_all(folder).map_err(|e| format!("Couldn't make a folder for the model: {e}"))?;
    let partial = dest.with_extension("part");
    let result = download_to(&partial, &progress, &keep_going).and_then(|()| {
        if checksum(&partial)? != MODEL_SHA256 {
            return Err("The downloaded model didn't match the expected file, so it wasn't used. Please try again.".into());
        }
        fs::rename(&partial, dest).map_err(|e| format!("Couldn't save the model: {e}"))
    });
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result
}

fn download_to(partial: &Path, progress: &impl Fn(u64), keep_going: &impl Fn() -> bool) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(DOWNLOAD_TIMEOUT))
        .user_agent(concat!("ReferenceDrawer/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut response = agent.get(MODEL_URL).call().map_err(|e| match e {
        ureq::Error::StatusCode(code) => format!("Couldn't download the model (the server said {code})."),
        e => format!("Couldn't download the model: {e}"),
    })?;
    // A little room above the expected size; anything much bigger isn't the right file.
    let mut body = response.body_mut().with_config().limit(MODEL_BYTES + 1024 * 1024).reader();
    let mut file = File::create(partial).map_err(|e| format!("Couldn't save the model: {e}"))?;
    let mut buffer = vec![0; 256 * 1024];
    let mut done = 0;
    loop {
        if !keep_going() {
            return Err("The download was stopped.".into());
        }
        let n = body.read(&mut buffer).map_err(|e| format!("Couldn't download the model: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buffer[..n]).map_err(|e| format!("Couldn't save the model: {e}"))?;
        done += n as u64;
        progress(done);
    }
    file.sync_all().map_err(|e| format!("Couldn't save the model: {e}"))
}

/// The SHA-256 checksum of a file, as lowercase hex.
fn checksum(file: &Path) -> Result<String, String> {
    let mut hasher = Sha256::new();
    let mut f = File::open(file).map_err(|e| e.to_string())?;
    std::io::copy(&mut f, &mut hasher).map_err(|e| e.to_string())?;
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The model, loaded and ready. Loading takes a fraction of a second and about 55 MB of memory,
/// so it's only loaded while images are being prepared, and dropped again straight after.
pub struct Model {
    session: Session,
}

/// ONNX Runtime's "environment" (its shared settings), made the first time the model is loaded.
/// It can only be made once per run of the app, even after the first one is dropped, so it's
/// kept for good; it's small, the model itself is what's big.
static ENVIRONMENT: OnceLock<Result<ort::environment::Environment, String>> = OnceLock::new();

/// Width and height of the square the model looks at, and the size the image is first scaled to
/// (its shorter side). From the model's preprocessing settings.
const CROP: u32 = 224;
const RESIZE: u32 = 256;
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const STD: [f32; 3] = [0.229, 0.224, 0.225];

impl Model {
    pub fn load(file: &Path) -> Result<Self, String> {
        fn problem(e: impl std::fmt::Display) -> String {
            format!("Couldn't start the AI model: {e}")
        }
        let environment = ENVIRONMENT
            .get_or_init(|| ort::init().with_name("reference-drawer").build().map_err(|e| e.to_string()))
            .as_ref()
            .map_err(problem)?;
        // A few cores, not all of them, so the rest of the app (and computer) stays responsive.
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        let session = Session::builder(environment)
            .map_err(problem)?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(problem)?
            .with_intra_threads((cores / 2).clamp(1, 4))
            .map_err(problem)?
            .with_inter_threads(1)
            .map_err(problem)?
            .commit_from_file(file)
            .map_err(problem)?;
        Ok(Self { session })
    }

    /// The model's description of an image (what `input` made from it), as a list of numbers of
    /// length 1 (see `normalize`).
    pub fn describe(&mut self, input: Vec<f32>) -> Result<Vec<f32>, String> {
        let size = CROP as usize;
        let tensor = Tensor::from_array(([1usize, 3, size, size], input)).map_err(|e| e.to_string())?;
        let outputs = self.session.run(ort::inputs!["pixel_values" => tensor]).map_err(|e| e.to_string())?;
        let (_, values) = outputs["last_hidden_state"].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        // The model describes each 14 × 14 patch of the image, plus the image as a whole first
        // (the "CLS token"): that first one is the description used.
        let mut description = values.get(..DIMENSIONS).ok_or("The model gave an unexpected answer.")?.to_vec();
        normalize(&mut description);
        Ok(description)
    }
}

/// Turns an image (a thumbnail is plenty: the model only looks at 224 × 224 pixels) into what the
/// model takes in: shorter side scaled to 256, the middle 224 × 224 cut out, and each colour
/// channel shifted and scaled the way the model was trained, in channel-by-channel order.
/// Done on the preparing threads, so the model itself never waits for it.
pub fn input_for(image: &RgbImage) -> Vec<f32> {
    let (w, h) = image.dimensions();
    let scale = RESIZE as f32 / w.min(h).max(1) as f32;
    let (sw, sh) = (((w as f32 * scale).round() as u32).max(CROP), ((h as f32 * scale).round() as u32).max(CROP));
    let scaled = image::imageops::resize(image, sw, sh, FilterType::CatmullRom);
    let (x0, y0) = ((sw - CROP) / 2, (sh - CROP) / 2);
    let size = CROP as usize;
    let mut input = vec![0.0; 3 * size * size];
    for y in 0..size {
        for x in 0..size {
            let pixel = scaled.get_pixel(x0 + x as u32, y0 + y as u32);
            for channel in 0..3 {
                input[channel * size * size + y * size + x] =
                    (pixel[channel] as f32 / 255.0 - MEAN[channel]) / STD[channel];
            }
        }
    }
    input
}

/// Scales a list of numbers to length 1, so comparing two is just multiplying them together.
pub fn normalize(values: &mut [f32]) {
    let length = values.iter().map(|v| v * v).sum::<f32>().sqrt();
    if length > 0.0 {
        values.iter_mut().for_each(|v| *v /= length);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_input_is_the_middle_square_in_channel_order() {
        // A wide image: left half black, right half white. The middle square is cut from the
        // centre, so it holds both halves.
        let mut image = RgbImage::new(600, 300);
        for (x, _, pixel) in image.enumerate_pixels_mut() {
            *pixel = if x < 300 { image::Rgb([0, 0, 0]) } else { image::Rgb([255, 255, 255]) };
        }
        let input = input_for(&image);
        let size = CROP as usize;
        assert_eq!(input.len(), 3 * size * size);
        let red_left = input[10 * size + 2];
        let red_right = input[10 * size + size - 3];
        assert!((red_left - (0.0 - MEAN[0]) / STD[0]).abs() < 0.01);
        assert!((red_right - (1.0 - MEAN[0]) / STD[0]).abs() < 0.01);
        let blue_right = input[2 * size * size + 10 * size + size - 3];
        assert!((blue_right - (1.0 - MEAN[2]) / STD[2]).abs() < 0.01);
    }

    #[test]
    fn a_damaged_download_is_never_used() {
        let folder = std::env::temp_dir().join(format!("reflib-model-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("model.part");
        fs::write(&file, b"not the model").unwrap();
        assert_ne!(checksum(&file).unwrap(), MODEL_SHA256);
        // The checksum of a known text, to show the hex is written the usual way.
        fs::write(&file, b"abc").unwrap();
        assert_eq!(checksum(&file).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        fs::remove_dir_all(&folder).unwrap();
    }

    /// Runs the real model, if its file is at the path in `REFERENCE_DRAWER_TEST_MODEL` (it isn't
    /// downloaded by the tests). Run with `cargo test --lib -- --ignored`.
    #[test]
    #[ignore]
    fn the_real_model_finds_a_resized_copy_more_alike_than_a_different_picture() {
        let Some(file) = std::env::var_os("REFERENCE_DRAWER_TEST_MODEL") else { return };
        let mut model = Model::load(Path::new(&file)).unwrap();
        // A diagonal stripe pattern, the same pattern smaller, and big blocks of colour.
        let stripes = RgbImage::from_fn(400, 300, |x, y| {
            if (x + y) / 20 % 2 == 0 { image::Rgb([220, 40, 40]) } else { image::Rgb([20, 20, 120]) }
        });
        let smaller = image::imageops::resize(&stripes, 200, 150, FilterType::Triangle);
        let blocks = RgbImage::from_fn(400, 300, |x, y| image::Rgb([(x / 100 * 60) as u8, (y / 100 * 80) as u8, 90]));
        let a = model.describe(input_for(&stripes)).unwrap();
        let b = model.describe(input_for(&smaller)).unwrap();
        let c = model.describe(input_for(&blocks)).unwrap();
        let alike = |p: &[f32], q: &[f32]| p.iter().zip(q).map(|(x, y)| x * y).sum::<f32>();
        assert_eq!(a.len(), DIMENSIONS);
        assert!(alike(&a, &b) > alike(&a, &c), "{} vs {}", alike(&a, &b), alike(&a, &c));
        // The model is dropped after each preparing run and loaded again for the next one.
        drop(model);
        let mut again = Model::load(Path::new(&file)).unwrap();
        assert_eq!(again.describe(input_for(&stripes)).unwrap(), a);
    }
}
