# X Recipe Bench

**Fujifilm film recipes on Linux, developed by your own camera.** Plug the
camera in over USB, open your RAF files, and try, compare, build and organise
recipes. The camera does the conversion, so the result matches its in-camera
JPEGs.

<p align="center">

[![Download for Linux](https://img.shields.io/badge/Download-for%20Linux%20%28AppImage%29-2ea44f?style=for-the-badge&logo=linux&logoColor=white)](../../releases/latest)

</p>

![The X Recipe Bench window](docs/screenshot.png)

An independent, unofficial project. It is not affiliated with or endorsed by
FUJIFILM Corporation.

**[Download](../../releases/latest)** ·
**[Report your camera](../../issues/new?template=camera-report.yml)** ·
**[Report a problem](../../issues/new?template=problem.yml)** ·
**[Community: r/X_Recipe_Bench](https://www.reddit.com/r/X_Recipe_Bench/)** ·
**[Warranty note](#your-cameras-warranty)**

Latest version: **0.25.0** (December 2026). Linux AppImage; Flatpak and Arch
(AUR) packages are being prepared; Windows is experimental.

## Status

Early, and tested narrowly. Read this before relying on it.

### Cameras

| Camera | Firmware | Computer | Develop & export | Custom slots | Reported by |
|---|---|---|---|---|---|
| X-T4 | 2.12 | Linux (X11) | Works | Read and upload work (C1–C7) | project owner |
| X-M5 | 1.30 | Linux (Wayland, COSMIC) | Works | Read works; upload not yet tested | [friimaind](../../issues/1) |

Other Fujifilm bodies that X RAW Studio supports may work too: every body
from the X-Pro2 and X100F on can develop RAFs over USB. The app knows which
features each body has (film simulations, Clarity, grain size, half-step
tones, TIFF and HEIF output) and marks recipes that use something the
connected camera lacks.
**If you try it with any camera, please
[send a camera report](../../issues/new?template=camera-report.yml)**, whether
it worked or not. That is the most useful help this project can get.

### Everything else

- **Windows:** experimental. It compiles and its automated tests pass, but
  it has not been tried on a real Windows computer with a camera. See
  "Windows (experimental)" below.
- **Recent versions:** 0.19 moved the app onto the craft-libs shared
  libraries; 0.20–0.22 brought the TMB flyouts, interface sizing and the
  narrower Editor. 0.23 added the Tools menu (recipe cards, contact sheets,
  before/after, setting sweeps, blind A/B tests, recipe from an edit, LUT
  export, statistics, memory-card import, recipes from links, slot sets),
  XMP sidecars, colour labels, reject and export marks, per-photo exposure,
  clipping marks, perspective correction, TIFF/HEIF/JPEG XL export and
  editable keyboard shortcuts. 0.24 made paste work everywhere and added the
  update check and problem report in the Help menu. 0.25 added 3×3 and 4×4
  comparisons and keeps the previous render on screen while a change
  develops. These newer features have mostly been tried with a simulated
  camera.
- **macOS:** never built. **Wayland:** reported working on COSMIC (Pop!_OS)
  with 0.22.1; window snapping needs X11.

Software that talks to a camera over USB is used at your own risk.

### Your camera's warranty

Fujifilm says that connecting to or controlling its cameras with a program it
has not licensed voids the camera's limited warranty. This was
[reported by Fuji X Weekly](https://fujixweekly.com/2026/06/08/your-cameras-warranty-might-be-voided/)
in June 2026 after speaking with Fujifilm. The same report passes on an
unconfirmed claim that the camera keeps a record of such connections.
X Recipe Bench talks to the camera the way Fujifilm's own X RAW Studio does,
but it is not made or approved by Fujifilm, so this applies to it too.
Consumer law where you live may limit such terms. The app shows this note
once, the first time a camera is connected.

## Why use it

- **Free and open source**, and it runs on **Linux**, where Fujifilm's
  X RAW Studio does not.
- **The camera's own processing**: photos are developed by the camera, so
  they match its in-camera JPEGs exactly, film simulations included.
- **Compare looks side by side**: 2, 4, 9 (3×3) or 16 (4×4) copies of a
  photo, each with a different recipe.
- **Recipe library**: one `.FP1` file per recipe, categories, descriptions,
  import from X RAW Studio files, pasted text, or the look a photo was shot
  with.
- **Custom slots**: upload a recipe, with its name, to C1–C7 on the camera,
  with an automatic backup of what was there; save and restore whole sets of
  slots.
- **Made for sharing**: recipe cards, contact sheets of many recipes, and
  before/after pictures and animations, all developed by the camera.
- **Learn what settings do**: sweep one setting across its range, compare
  recipes blind, or let the camera search for the recipe closest to a photo
  you edited elsewhere.
- **Take recipes elsewhere**: export a recipe as a 3D LUT (.cube) for
  Lightroom, DaVinci Resolve and video editors.

## Download

<p align="center">

[![Download for Linux](https://img.shields.io/badge/Download-for%20Linux%20%28AppImage%29-2ea44f?style=for-the-badge&logo=linux&logoColor=white)](../../releases/latest)

</p>

1. Go to the [latest release](../../releases/latest) and download
   `X-Recipe-Bench-…-x86_64.AppImage`.
2. Allow it to run: right-click the file → **Properties** → **Permissions** →
   tick **Allow executing file as program**. (Or in a terminal:
   `chmod +x X-Recipe-Bench-*.AppImage`.)
3. Double-click it. Nothing is installed; your recipes are kept in a
   `Recipes` folder next to the AppImage.

It needs glibc 2.35 or newer (Ubuntu 22.04, Linux Mint 21 and later, and
similar). Flatpak and AUR packaging is in `packaging/` and not yet published.

## Windows (experimental)

The [Releases](../../releases) page also has a Windows program
(`...-windows-x86_64-experimental.exe`). It is built automatically and has
**not been tried on a real Windows computer**. If you try it, please open an
issue and say what happened, whether it worked or not.

What to expect:

- **Windows will warn you** ("Windows protected your PC") because the program
  is not signed. Choose "More info", then "Run anyway", if you trust it.
- **The camera needs a generic USB driver.** Windows does not let a program
  like this talk to the camera with the camera's normal driver. The usual way
  is the free tool [Zadig](https://zadig.akeo.ie): with the camera connected
  in USB RAW CONV./BACKUP RESTORE mode, select it in Zadig and install the
  **WinUSB** driver. While that driver is installed, Fujifilm's own software
  will not see the camera; uninstall the driver in Device Manager to go back.
- **Not yet done on Windows:** windows snapping together, opening on the
  monitor under the mouse, and the "Free the camera" button.

## Connecting the camera

Don't have it yet? **[⬇ Download the latest version](../../releases/latest)**, then:

1. On the camera, set the USB mode to **USB RAW CONV./BACKUP RESTORE**.
2. Connect it by USB and switch it on.
3. Start the app. It connects by itself, or press **Connect** in the Camera
   panel.

If the app says the camera is busy, another program has taken it. On many
Linux desktops that is the file manager's camera service; the **Free the
camera** button stops it for this session.

If it says "permission denied", install the rule in `packaging/linux/`:

```
sudo cp packaging/linux/70-x-recipe-bench.rules /etc/udev/rules.d/
sudo udevadm control --reload
```

A RAF can only be developed by the camera model that shot it.

## The screen

One fixed screen, left to right:

| Panel | What it is for |
|---|---|
| **TMB (thin menu bar)** | Tabs down the left edge, bunched at the top like browser tabs on their side. Rest the mouse on a tab and its flyout opens over the screen; move away and it closes after a moment. Click a tab, or press F1–F4, to open or close one at once; Esc closes it. **Pin** keeps a flyout open beside the bar and moves the preview aside. The tabs carry marks: the camera connection's colour and a red dot for new problems (Info · Camera · Log), and a green dot when a camera slot already holds the highlighted copy's recipe (Camera Slots). Timings can be changed in Settings. |
| **Photos** (F1) | Thumbnails of the open folder, with stars, colour labels, reject and export marks, filters and sorting. It opens over 75% of the window; **Full width** gives it all of it until it closes. Right-click a photo for labels, marks and copy, move or bin. Double-click a photo to choose it and close. **Undock** puts Photos in a window of its own instead, which stays open when you double-click. |
| **Info · Camera · Log** (F2) | The selected photo's details, the camera connection, and a record of what happened. |
| **Camera Slots** (F3) | The camera's custom slots C1–C7: read, upload a recipe, restore backups. |
| **Histogram** (F4) | Red, green, blue and brightness for the highlighted copy, with a mark at either end when highlights or shadows are clipped. |
| **Preview** | The selected photo as the camera develops it: 1, 2, 4, 9 or 16 copies side by side, each with its own recipe. |
| **Recipes** | The recipe list. The card for the recipe under the mouse opens to its left. |
| **Editor** | Every setting of the current recipe, plus the border. Switches to two columns when one does not fit the window's height. |

The interface sizes itself to the monitor's resolution, so the layout looks
the same on every monitor; Settings → Size on screen, or Ctrl + / Ctrl − /
Ctrl 0, makes it bigger or smaller. It is designed to show every control
without scrolling down to a 1366 × 768 screen; only lists scroll. Toolbar
buttons that do not fit go into a "»" menu.

The app always opens maximised in this arrangement.

## What it does

All of this is in the free download: **[⬇ get the latest version](../../releases/latest)**.

**Developing**
- Sends a RAF to the camera and shows the picture the camera makes from it.
- 1, 2, 4, 9 or 16 copies of the same photo with different recipes, each
  labelled. Only the copy you change is developed again.
- While the camera develops a change, the previous render stays on screen,
  labelled "previous render", until the new one arrives.
- Zoom up to 800% with a navigator, and pan; rotate and flip; crop (free,
  fixed or custom shapes), straighten (by hand or Auto) and correct
  converging lines (by hand or Auto).
- Hold `\` to peek at the original; `Z` shows clipped highlights (red) and
  crushed shadows (blue); `J` shows the camera's own JPEG of a RAW+JPEG shot
  as the original.
- Each photo can have its own exposure, on top of any recipe's (`[` and `]`).
- Export at full size as JPEG, 8- or 16-bit TIFF, 10-bit HEIF (on bodies
  whose camera makes them) or JPEG XL, with optional border, resize, artist,
  copyright, and the recipe's name, stars and label written into the file.
  A photo that is not changed is saved exactly as the camera made it.
- Batch export: one photo, every photo shown, or just those marked for
  export, with one look or every look in the Preview. A batch cut short is
  offered again the next time the app opens.

**Recipes**
- Each recipe is its own `.FP1` file (the X RAW Studio format) in a `Recipes`
  folder beside the app. Files are never merged into a database.
- Categories live in `categories.txt` in that folder. A recipe can be in
  several; deleting a category never deletes a file.
- Descriptions are stored inside the FP1 file.
- Import `.FP1`, `.FP2` and `.FP3` files or whole folders; make a recipe from
  pasted text (English or German), from a web page's address, or from the
  look stored in a Fujifilm JPEG or RAF.
- Recipes on keys: put a recipe on Ctrl+1…9.
- Each recipe is checked against the connected camera (or the photo's): a ⚠
  marks one that uses something the body lacks, such as Clarity on an X-T3.
- Find duplicates: recipes that give the same look, whatever their names.
- 25 starter recipes are installed the first time.
- Optional sample pictures: the camera develops a photo of yours with each
  recipe, once, and the small result is kept in `Recipes/Samples/`.

**Tools menu** (the camera develops every picture)
- Recipe card, contact sheet, before and after (picture or GIF).
- Setting sweep, blind A/B test, recipe from an edit.
- Export a recipe as a LUT, usage statistics, recipe from a link, slot sets,
  import from a memory card.

**Camera**
- Reads the camera's slots (C1, C2, …) and their names.
- Uploads a recipe and a name into a slot. What the slot held is first saved
  as a recipe file in a "Camera backups" category, and every setting is read
  back afterwards.
- Saves a slot's contents into the library, and restores a backup.
- Save all the camera's settings to a file and restore them (File menu).
  The file holds the camera's serial number, so keep it private.
- **Untested**: writing slots on bodies without slot properties (X100F,
  X-Pro2, X-T2, X-T20, X-E3, X-T3, X-T30) through the settings backup, and
  the X-E5's film-simulation dial positions. A copy of all the camera's
  settings is saved first. Reports from owners are very welcome.

**Photos**
- Stars, colour labels, reject and export marks, crop, perspective,
  rotation and each photo's exposure are written to an XMP sidecar next to
  each photo (`DSCF1234.xmp`). Stars and labels use the standard fields, so
  Lightroom, darktable and digiKam see them; a sidecar another program wrote
  keeps its own content. The RAF files are never changed.
- Filter by stars, label, rejects, export mark, camera, lens, focal length,
  aperture, shutter speed and ISO; sort by several of those, name or date.
- Right-click a photo to copy, move or bin it (with its sidecar and camera
  JPEG; File → Undo takes a binned photo back), or open it elsewhere.
- Shows each photo's shutter count and the range across the folder.

**Keyboard** (Help → Keyboard shortcuts shows every key and lets you change them)

| Keys | What they do |
|---|---|
| ← → ↑ ↓ | Previous / next photo |
| 0–5 | Stars |
| F6–F10 | Colour labels: red, yellow, green, blue, purple |
| X / E | Reject / mark for export |
| [ / ] | The photo's own exposure, ⅓ stop down / up |
| \\ (hold) | Peek at the original |
| Z / J / H | Clipping marks / camera JPEG as the original / histogram |
| C / D | Crop and straighten / develop |
| Ctrl+1…9 | The recipe put on that key (right-click a recipe) |
| Ctrl+Z / Ctrl+Y | Undo / redo in the Editor |
| Ctrl + / Ctrl − / Ctrl 0 | Interface bigger / smaller / default |
| F1–F4, Esc | Open or close the thin menu bar's flyouts |

**Appearance**
- Dark and light modes and five appearances, in Settings.

<p align="center">

[![Download for Linux](https://img.shields.io/badge/Download-for%20Linux%20%28AppImage%29-2ea44f?style=for-the-badge&logo=linux&logoColor=white)](../../releases/latest)

</p>

## Help and community

- **Questions, recipes and photos:** [r/X_Recipe_Bench](https://www.reddit.com/r/X_Recipe_Bench/).
- **Something went wrong:** use **Help → Report a problem…** in the app. It
  opens a GitHub issue form with the version, system, camera and the Log's
  last lines already filled in; nothing is sent until you submit it. Or
  [report a problem](../../issues/new?template=problem.yml) here.
- **Updating:** **Help → Check for updates…** asks GitHub for the latest
  version (only when you click it). The AppImage can update itself with
  **Update now**; the old file is kept next to it as `….AppImage.old`.
- **Tried it with your camera?** [Send a camera report](../../issues/new?template=camera-report.yml),
  whether it worked or not. It is the most useful help this project can get,
  especially for the untested slot writing on older bodies and the X-E5.

## Building from source

Needs Rust (stable). On Debian or Ubuntu, also:

```
sudo apt install libudev-dev libxkbcommon-dev libwayland-dev libx11-dev libxcb1-dev libgl1-mesa-dev
```

```
cargo test --workspace             # includes tests against a simulated camera
cargo run -p x-recipe-bench        # runs the app
packaging/appimage/build.sh        # makes dist/X-Recipe-Bench-<version>-x86_64.AppImage
                                   # (needs appimagetool on PATH or in $APPIMAGETOOL)
```

To try the camera screens without a camera, start the app with the
environment variable `XRP_SIMULATED_CAMERA=1`. The simulated camera cannot
develop real pictures. A stand-in RAF for testing can be made from any JPEG:

```
cargo run -p xrp-camera --example make_sample_raf -- in.jpg out.RAF
```

## Shared libraries: craft-libs

From version 0.19 the app is built on
[craft-libs](https://github.com/storytold/craft-libs), the ArtCraft team's
collection of Rust libraries, wherever one does the job. They replace code
that used to be written here:

| craft-libs crate | What it does in X Recipe Bench |
|---|---|
| craft-raw | recognises RAF files and finds their preview picture |
| craft-metadata, craft-tiff | read a photo's details (EXIF) and Fujifilm's settings block |
| craft-jpeg | reads and writes every JPEG |
| craft-develop | resizes pictures (exports, thumbnails, samples) |
| craft-xml | reads `.FP1` recipe files |
| craft-atomic | saves recipes, notes, exports and samples without ever leaving half a file |
| craft-settings | the settings file (`config.toml`), with backups and recovery |
| craft-dialogs | the open, folder and save dialogs |
| craft-ui | the font stack (falls back to installed fonts for any missing symbol) and widget colours |
| craft-window | who draws the title bar, how dragging it behaves, where its buttons go |

They are not on crates.io, so `Cargo.toml` takes them from Git at one exact
commit. craft-ui needs craft-libs' own copy of egui 0.37 and winit, which the
`[patch.crates-io]` section at the end of `Cargo.toml` selects. To move to a
newer craft-libs, change the commit in both places (keep egui's in step with
craft-libs' own `Cargo.toml`), run `cargo update`, the tests, and try the app.

What craft-libs has no equivalent for stays here: everything that talks to
the camera, the recipe model, window snapping, and the screen itself.

## Layout of the code

```
crates/camera/         talks to the camera; no user interface
  src/transport.rs     USB in and out (and the trait the tests fake)
  src/ptp.rs           Picture Transfer Protocol: framing, codes, datasets
  src/camera.rs        connect, upload a RAF, develop it
  src/profile.rs       the settings block the camera develops with
  src/slots.rs         the camera's custom slots: read and write
  src/backup.rs        the camera's whole-settings backup: download and restore
  src/exif.rs          the details a camera writes into a photo (via craft-metadata)
  src/raf.rs           recognises a RAF and reads its preview (via craft-raw)
  src/busy.rs          finds which other program is holding the camera
  src/sim.rs           a simulated camera, for tests and for trying the app
  tests/               the real protocol code run against the simulated camera
crates/recipes/        recipes; no camera access, no user interface
  src/fp1.rs           reads and writes .FP1 recipe files
  src/settings.rs      what a recipe says, and the words FP1 uses for it
  src/apply.rs         recipe -> camera settings block, and back
  src/slot.rs          recipe -> custom-slot values and write order, and back
  src/library.rs       the recipes folder and categories.txt
  src/from_photo.rs    the look a photo was shot with, read from the photo
  src/starters.rs      the recipes a new library starts with
  src/text_import.rs   reads a recipe written out as plain text (English or German)
  src/link.rs          reads a recipe from a web page's HTML
  src/bodies.rs        what each camera body can do, and what a recipe loses on it
  src/blob.rs          slots kept in the settings backup (older bodies, X-E5 dial)
crates/app/            the window
  src/app.rs           title bar, the fixed screen, the Photos window, settings
  src/dock.rs          the list of panels
  src/panels/          one file per panel (plus the crop editor and colour pad)
  src/state.rs         the data all panels share
  src/camera_worker.rs background thread that owns the camera
  src/image_worker.rs  background thread that decodes pictures
  src/jpeg.rs          JPEG reading and writing (via craft-jpeg)
  src/resize.rs        making pictures smaller (via craft-develop)
  src/photo.rs         stars, labels, marks, crop and perspective, filter and sort
  src/xmp.rs           the XMP sidecar next to each photo
  src/geometry.rs      finds how to level a photo and straighten its lines
  src/fileops.rs       copying, moving and binning photos
  src/export.rs        how exports are finished and named (JPEG, TIFF, HEIF, JPEG XL)
  src/batchfile.rs     exports not yet finished, so a batch can be resumed
  src/shortcuts.rs     keyboard shortcuts (with craft-keymap)
  src/textdraw.rs      text drawn into pictures (cards, sheets)
  src/tools/           the Tools menu's windows, one file each
  src/border.rs        the border around a photo
  src/orientation.rs   how a photo is turned (quarter turns and flips)
  src/samples.rs       recipe sample pictures
  src/slots.rs         what the app knows about the camera's custom slots
  src/theme.rs         dark and light modes and the five appearances
  src/chrome.rs        the app-drawn title bar, window buttons and edges (with craft-window)
  src/windows.rs       window positions, snapping, and the maximise area
  src/pointer.rs       asks the system about the mouse and the monitors
  src/settings.rs      what is remembered between runs (via craft-settings)
  src/paths.rs         where the recipes folder is
packaging/             AppImage build script, desktop entry, udev rule
```

Every source file starts with a plain-language note on what it is for.

## Credits

- Camera protocol knowledge:
  [fujifilm-ptp-reference](https://github.com/zgrimz/fujifilm-ptp-reference)
  by zgrimz, licensed CC BY 4.0.
- `.FP1` vocabulary, and a captured profile used by one optional test: the
  libfuji project (MIT).
- Fujifilm property and operation names: the libgphoto2 project's public
  header.
- Shared libraries: [craft-libs](https://github.com/storytold/craft-libs) by
  the ArtCraft Team and contributors, used under the MIT licence
  (`licenses/craft-libs-LICENSE-MIT.txt`), and its copy of
  [egui](https://github.com/emilk/egui) (MIT OR Apache-2.0).
- Inspired by [grawji](https://github.com/p5k369/grawji). No code from grawji
  or rawji is used. The per-body feature table, the settings-backup
  procedure, and the slot and dial layouts of the X100F, X-T3 and X-E5 that
  grawji's author measured on real cameras are used as published facts, in
  code of our own.

FUJIFILM, X-T4 and X RAW STUDIO are trademarks of FUJIFILM Corporation, used
here only to say what this software works with.

## Licence

MIT. See [LICENSE](LICENSE).
