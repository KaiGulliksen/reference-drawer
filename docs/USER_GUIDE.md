# Using Reference Drawer

Shortcuts are written for Windows and Linux; on a Mac use **⌘ (Cmd)** wherever it says Ctrl,
and the app says *Finder* where it says *Explorer* here.

- **Workspaces** keep separate collections apart, e.g. *Art inspiration* and *Home interiors*.
  Each one shows the images from its own folder. Add one with **+** in the sidebar (on Windows you
  can also drag a folder onto the window), switch with a click or **Ctrl+1…9**, and hide the sidebar
  with **Ctrl+B**.
  - Double-click a workspace to rename it; right-click (or **⋯**) to rename, change its folder,
    show it in Explorer or remove it. Removing a workspace never touches the folder or its images.
  - Each workspace remembers its own *Subfolders* setting, and where you were scrolled to.
- **Click** a thumbnail to select it, **double-click** or press **Enter** to view it full size.
  Right-click an image for more options.
- **Select several images** like in Explorer: Ctrl+click to add or remove one, Shift+click (or
  Shift+arrow keys) for a range, **Ctrl+A** for all, **Esc** to clear.
- In the grid: arrow keys move the selection, Page Up/Down and Home/End jump.
- **Tags:** press **T** (or right-click → *Tags…*) to tag the selected images, or the image open in
  the viewer. Type a tag and press Enter; existing tags are suggested as you type (Tab completes).
  With several images selected, tags only some of them have are shown with a count; click one to
  add it to all. Enter on an empty box or Esc closes the editor. The shortcut can be changed in
  **Settings** (the gear button).
  - The sidebar lists the tags used in the workspace. Click one to show only those images,
    Ctrl+click to combine tags (images must have all of them), or pick *Untagged*.
    The search box narrows the list; Enter shows the best match.
  - Double-click a tag to rename it (renaming onto an existing name merges the two), or
    right-click it to delete it. Tags belong to their workspace.
- **Colors:** right-click a workspace, board or tag (or use **⋯** on a workspace) and click one of
  the color dots to give it that color; the crossed-out dot removes it. Workspaces and boards get a
  colored icon in the sidebar; a tag's color shows on its **#** in the sidebar, its chips on
  thumbnails, in the tag editor and filter bar, and as a dot in the viewer. With tags hidden on
  thumbnails, the small "has tags" dot takes the color of the image's first colored tag.
  In the menu, ↑/↓ reach the row of colors and ←/→ move along it.
- In the viewer:
  - scroll to zoom (towards the cursor) · drag to pan · double-click to toggle fit / actual size
  - ← / → (or A / D) previous / next · F or 0 fit · 1 actual size · + / − zoom
  - **Esc** or the **mouse back button** closes it (the back button also closes menus, the tag
    editor, Settings and search results, one at a time)
- **Drag images in** from a web browser, another app or Explorer, and they're saved as new files
  in the open workspace's folder (at the top level, not in a subfolder).
  - Drop onto another workspace in the sidebar to save there instead, or onto a board (in the
    sidebar, or the open board itself, where it lands where you let go) to put it on the board too.
  - The file keeps the image's own name; if that name is taken, " (2)" is added. Nothing is ever
    replaced, and an image that's already in the workspace isn't saved twice.
  - When the browser only hands over the image's web address, the app downloads it. Some
    websites don't allow that; then save the image from the browser and drag the file in.
  - While a tag filter is on, new images get those tags, so they stay in view.
- **Move images to another workspace:** right-click → *Move to workspace…*, or drag selected tiles
  onto another workspace in the sidebar. The files really move, into the top level of that
  workspace's folder.
  - Their tags go with them (a tag the other workspace doesn't have yet is created there).
  - A name that's taken in the other folder gets " (2)" added; nothing is ever replaced.
  - Boards belong to their workspace, so a moved image leaves the old workspace's boards. The app
    asks first when that would happen.
- **The open workspace updates by itself:** images added, removed or renamed in its folder (in
  Explorer, by a browser's downloads, …) show up within a second. *Refresh* (or **F5** / **Ctrl+R**)
  is still there for network drives, where the system may not report changes.
- **Subfolders** includes images in folders inside the workspace's folder.
- **Find similar images:** right-click an image → *Find similar* (or *Find similar* in the viewer)
  shows the 100 images in the workspace that look most like it: the same kind of subject, style
  or layout, most alike first. Select several images first to find images like all of them.
  - It uses a small AI model (23 MB) that's downloaded once, the first time you ask; the app asks
    before downloading. It runs on your computer: your images are never uploaded anywhere.
  - Each image is looked at once and remembered, so later searches are instant. The first search
    in a big workspace takes a little while (about 10 seconds per 1,000 images on a fast computer);
    the status bar shows how far it has got.
  - With the model downloaded, new images are prepared quietly in the background (the status bar
    says so on the right). **Settings → Similar images** turns that off, or removes the model again.
  - *Find similar colours* (same menu) needs no download: it finds images with the most similar
    mix of colours.
  - The image you searched for comes first, marked *Searched*. *Back to all images*, **Esc** or the
    mouse back button returns to where you were.
- **Find duplicates:** right-click a workspace → *Find duplicates* shows images that are the same
  picture, even at another size or in another format (a 400 px copy of a 4000 px photo, a PNG of a
  JPG). Each set of copies is marked *Set 1*, *Set 2*, … Nothing is deleted: decide yourself which
  copies to remove, in Explorer. It looks at the images the workspace shows, so tick *Subfolders*
  to include those.
- **Mood boards** gather the references for one piece in a single place (in the sidebar, under the
  workspaces; each board belongs to its workspace).
  - Add images: right-click → *Add to board…*, drag selected tiles onto a board in the sidebar, or
    *Add to board* in the full-size viewer. Boards point at your images; nothing is copied.
  - On the board: drag empty space (or with the middle button) to move around, scroll to zoom,
    drag images to move them, drag the corner handles to resize, Shift+drag to select with a box.
    **Arrange** tidies the selection (or everything) into rows; **Fit** (or F) shows everything.
  - **Undo** and **Redo** (toolbar, or **Ctrl+Z** and **Ctrl+Y** / **Ctrl+Shift+Z**) cover everything done
    to the board's items since you opened it: moving, resizing, cropping, stacking, Arrange, notes,
    adding and removing.
  - Double-click an image to view it full size, empty space to add a note, a note to edit it.
    Notes are saved as you type.
  - Right-click an image to **crop** it (only what's shown on the board changes, never the file),
    bring it to the front, send it to the back, or remove it from the board (Delete). Removing never
    touches the file. Stacking only changes when you ask: clicking or moving an image leaves it
    where it is in the stack.
  - A board shows its images whether or not *Subfolders* is ticked. "Image not found" means the file
    really is gone.
  - *← Images*, clicking the workspace, or the mouse back button returns to the grid.
- **Layout** (toolbar): *Masonry* shows tiles shaped like their images, in columns; *Grid* shows
  square tiles in rows, where **Fill / Whole** switches between cropped and whole images.
- **Settings** (the gear button at the top left, next to the sidebar button) has switches for showing tags and file names on thumbnails.
  Tags are shown and names hidden by default; the focused image's name is always in the status bar.
  Its **About** tab says who made the app and under which license.
- **Minimised**, the app hands most of its memory back to the system after about a minute
  (on Windows), and picks it up again when you bring the window back.

## Where your library is kept

Workspaces and tags are stored in an SQLite database, `library.db`, in the app's data folder:
`%APPDATA%\com.kaigulliksen.reflibrary` on Windows, `~/Library/Application Support/com.kaigulliksen.reflibrary`
on macOS, `~/.local/share/com.kaigulliksen.reflibrary` on Linux. **Tags stay with their images:**
- Rename an image, or move it to another place inside the workspace's folder (in Explorer, Finder
  or any other app), and its tags follow it when the folder is next scanned (straight away for
  the open workspace, otherwise when you open it). The status bar says how many were kept.
- Editing an image in place keeps its tags too.
- A *copy* of a tagged image starts untagged, and a deleted image's tags are kept in case the file comes back.
- Moving the whole folder works too (use *Change folder…*).

**Backups:** `library.db` is copied into a `backups` folder next to it once a day (when the app starts; the
last 7 days are kept) and right before a new version upgrades it (those are kept for good).
**Settings → Show folder** opens it. To go back to a copy: close the app, delete `library.db`,
`library.db-wal` and `library.db-shm`, then copy the backup you want next to where they were and name it `library.db`.

How it works: each tagged image gets a "fingerprint" of its contents (its size plus its first and last
16 KB). When a tagged file disappears and an untagged file with the same fingerprint turns up,
it's the same image under a new name. Only files of exactly the same size are ever compared, so this
stays fast. A file that's both renamed *and* edited before the next scan can't be recognised.

The AI model for *Find similar* is kept in a `models` folder in the same data folder, so it isn't
downloaded again when caches are cleared. What the app has learned about each image for comparing
(`similar.db`) is in the cache folder, next to the thumbnails; it's safe to delete.

Supported formats: JPG, PNG, WebP, GIF, BMP, AVIF.
