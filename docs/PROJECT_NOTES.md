# Project notes

A short handover for anyone (person or AI assistant) picking up work on
X Recipe Bench, so a new working session does not have to rediscover how the
project is run. Keep it current when something here changes.

## How the owner likes to work

- Every question to the owner is asked as a set of choices to pick from.
- "Don't build yet" / "do nothing yet" means: collect the requests, confirm
  understanding, and build only when told.
- Every version delivered comes with a Linux AppImage to test and a zip of the
  source. Version numbers go up with each build (`Cargo.toml`, workspace
  version).
- Explanations in plain language; the owner is not a programmer.
- Source code is written to be edited for years: commented, one plain note at
  the top of every file saying what it is for.
- Rust only. No code from grawji or rawji. Shared code comes from craft-libs
  wherever a crate there does the job (see the README section on it).
- Releases on GitHub are published by the owner on the web; CI attaches the
  AppImage and the experimental Windows `.exe` to a release tagged `v*`.
- Some builds are not to be pushed to GitHub: the owner says so ("just give
  me the download"). 0.23.0 was delivered that way.

## Names used in conversation

- **TMB** (thin menu bar): the bar of tabs down the left edge of the window.
  Each tab opens a *flyout*: Photos, Info · Camera · Log, Camera Slots,
  Histogram. Code: `crates/app/src/flyouts.rs`.
- **Copies**: the 1, 2, 4, 9 or 16 versions of the selected photo in the Preview, each
  with its own recipe. The *highlighted copy* is the one with the outline.
- **Recipes folder**: `Recipes/` beside the program, one `.FP1` file per
  recipe, `categories.txt` for categories, never merged into one file.

## Decisions that stand

- One fixed screen: TMB, Preview in the middle, Recipes, then Editor on the
  right. Only Photos can become a separate window (Undock), which stays open
  when a photo is double-clicked; as a flyout it closes on a double-click.
- The app starts on the monitor under the mouse, maximised, in the default
  layout. Thumbnails start at 10 %, the Preview at 4 copies.
- Interface size follows the monitor's resolution (1920 × 1080 is the
  reference, never below 0.85), plus a size setting and Ctrl + / − / 0.
  Smallest supported screen: 1366 × 768, where every control must be visible
  without scrolling; only lists (photos, recipes, log, slots) scroll. The
  Editor switches to two columns when one does not fit.
- The Editor is only as wide as its controls: names wrap in a fixed name
  column, short sliders with a number beside them, grain strength and size
  in one dropdown, border colour as one dropdown (White, Black, Grey, Custom).
- The desktop's camera service (gvfs) is pushed aside automatically only when
  the app connects at startup; later connections show the "Free the camera
  and connect" button.
- Star filter shows exactly the chosen number of stars, not "that many and up".
- Per-photo notes (stars, colour label, reject, export mark, crop and
  perspective, turn, own exposure) are kept in an XMP sidecar next to each
  RAF (`DSCF1234.xmp`, the Lightroom/digiKam convention). Stars and labels
  use the standard fields; another program's sidecar is only added to.
  The old per-folder `X Recipe Bench.json` is read once and its notes moved.
- The Photos flyout opens at 75 % of the window's width, with a Full width
  button; it goes back to 75 % each time it closes. Pin and Undock unchanged.
- While a changed look develops, a copy keeps its previous render, labelled
  "previous render", never the out-of-camera picture, which could be taken
  for the result. With several copies only the changed one develops again.
- Updates: Help → Check for updates, only when clicked, full releases only.
  Only the AppImage replaces itself (the old file is kept as `.old`).
- Linux is the platform that matters. Windows stays experimental, and the
  owner has nearly given up on cross-platform support (December 2026).
- The Photos flyout's thumbnail grid stays as it is: marks show as small
  badges only on photos that have them; labels, marks and file operations
  are in the right-click menu. No folder tree and no filmstrip (owner's call).
- Keyboard shortcuts come from craft-keymap and are editable (Help →
  Keyboard shortcuts). Defaults: 0–5 stars, F6–F10 labels, X reject,
  E export mark, [ ] exposure, C crop, D develop, \ peek (hold), Z clipping,
  J camera JPEG, H histogram, Ctrl+1–9 recipes on keys.
- The warranty note (Fuji X Weekly, June 2026) shows once at first connect
  and is in the README. Developing RAFs from other bodies ("transplant") was
  deliberately left out.
- The X100F/X-T3 family slot writing and the X-E5 dial positions use layout
  facts measured by grawji's author; they are marked untested in the app.
- Recipe sample pictures are off by default (they need the camera once per
  recipe).

## Confirmed on real hardware (X-T4, firmware 2.12, Linux Mint / Cinnamon)

Developing and exporting; reading and uploading custom slots C1–C7 (kept after
the camera is switched off); shutter-count range of a folder.

Reported by a user (December 2026): X-M5, firmware 1.30, on Pop!_OS
(COSMIC, Wayland) with 0.22.1 – developing and
exporting work, reading the custom slots works, uploading untested.

## Not yet confirmed on real hardware

Anything from 0.19 onwards (craft-libs underneath, flyouts, scaling), group
minimise and snapping with the app-drawn title bar, two-monitor startup,
sample pictures, cropped and batch exports through the camera, and the
Windows build (compiles and passes tests in CI; never run on a real PC).

## How to build and test

- `cargo test --workspace` runs everything, including tests against a
  simulated camera (`crates/camera/src/sim.rs`).
- `XRP_SIMULATED_CAMERA=1` runs the app with the simulated camera. On its
  own it cannot develop real pictures, so previews show "failed"; with
  `XRP_SIMULATED_PICTURES=1` as well, it answers every develop with the
  uploaded RAF's preview JPEG, so the Tools can be tried end to end.
  `XRP_SIMULATED_DELAY_MS=4000` makes each develop take that long, to see
  what the Preview shows meanwhile. `XRB_TEST_RELEASE=file.json` stands in
  for GitHub's latest-release answer in the update check.
- `XRB_TEST_SAVE_DIR`, `XRB_TEST_EDITED` and `XRB_TEST_CARDS` let tests skip
  the tools' file dialogs and pretend a memory card is in.
- `XRP_RECIPES_DIR`, `XDG_CONFIG_HOME` / `X_RECIPE_BENCH_CONFIG_DIR` and
  `XRP_BATCH_DEST` point the app at test folders and skip the batch folder
  dialog.
- Screens can be checked without a desktop: run the app under
  `xvfb-run -s "-screen 0 1366x768x24"` (and 2560x1440), move and click with
  a small python-xlib script, and capture with ImageMagick `import`.
- `cargo run -p xrp-camera --example make_sample_raf -- in.jpg out.RAF` makes
  a stand-in RAF from any JPEG; `cargo run -p xrp-recipes --example parse_all
  -- *.FP1` checks that recipe files read.
- `packaging/appimage/build.sh` builds the AppImage (needs `appimagetool`).

## Ideas raised but not built

Compare slider; snap highlight while dragging; RAFs from other bodies
("transplant", declined); folder tree and filmstrip (declined);
other camera bodies; an on-computer approximation of the film simulations,
calibrated against the camera (discussed at length: possible for colour and
tone, approximate for grain, clarity and sharpening).
