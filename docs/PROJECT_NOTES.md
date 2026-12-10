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

## Names used in conversation

- **TMB** (thin menu bar): the bar of tabs down the left edge of the window.
  Each tab opens a *flyout*: Photos, Info · Camera · Log, Camera Slots,
  Histogram. Code: `crates/app/src/flyouts.rs`.
- **Copies**: the 1, 2 or 4 versions of the selected photo in the Preview, each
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
- Stars, crops and turns are kept in one `X Recipe Bench.json` per photo folder.
- Recipe sample pictures are off by default (they need the camera once per
  recipe).

## Confirmed on real hardware (X-T4, firmware 2.12, Linux Mint / Cinnamon)

Developing and exporting; reading and uploading custom slots C1–C7 (kept after
the camera is switched off); shutter-count range of a folder.

Reported by a user (December 2026): X-M5 on Linux (X11) – developing and
exporting work, reading the custom slots works, uploading untested.

## Not yet confirmed on real hardware

Anything from 0.19 onwards (craft-libs underneath, flyouts, scaling), group
minimise and snapping with the app-drawn title bar, two-monitor startup,
sample pictures, cropped and batch exports through the camera, and the
Windows build (compiles and passes tests in CI; never run on a real PC).

## How to build and test

- `cargo test --workspace` runs everything, including tests against a
  simulated camera (`crates/camera/src/sim.rs`).
- `XRP_SIMULATED_CAMERA=1` runs the app with the simulated camera. It cannot
  develop real pictures, so previews show "failed" there; that is expected.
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

Compare slider; upload a set of slots at once; snap highlight while dragging;
other camera bodies; an on-computer approximation of the film simulations,
calibrated against the camera (discussed at length: possible for colour and
tone, approximate for grain, clarity and sharpening).
