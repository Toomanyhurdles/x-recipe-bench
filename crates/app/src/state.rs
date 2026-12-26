//! The data every panel reads and changes.

use crate::camera_worker::{CameraCommand, RecipeJob};
use crate::events::{EmbeddedKind, EventSender, PreviewKey};
use crate::image_worker::ImageRequest;
use eframe::egui::TextureHandle;
use craft_dialogs::FileDialog;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use xrp_camera::profile::Profile;
use crate::orientation::Orientation;
use crate::photo::{Crop, Facts, Filter, FolderNotes, PhotoNote};
use std::collections::BTreeSet;
use xrp_camera::exif::Exif;
use xrp_recipes::{Library, Settings, ALL_RECIPES};

#[derive(Debug, Clone, PartialEq)]
pub enum CameraStatus {
    Disconnected,
    Connecting,
    NotFound,
    Connected { model: String, firmware: String, mode: String, ready: bool },
    Busy { holder: Option<String> },
    Failed(String),
}

impl CameraStatus {
    /// Connected and able to develop.
    pub fn ready(&self) -> bool {
        matches!(self, CameraStatus::Connected { ready: true, .. })
    }
    pub fn short_label(&self) -> String {
        match self {
            CameraStatus::Disconnected => "Not connected".into(),
            CameraStatus::Connecting => "Connecting…".into(),
            CameraStatus::NotFound => "No camera found".into(),
            CameraStatus::Connected { model, ready: true, .. } => format!("{model} ready"),
            CameraStatus::Connected { model, .. } => format!("{model}: wrong USB mode"),
            CameraStatus::Busy { .. } => "Camera in use by another program".into(),
            CameraStatus::Failed(_) => "Camera problem".into(),
        }
    }
}

/// A picture that is requested once and then kept.
pub enum Slot {
    Loading,
    Ready(TextureHandle),
    Missing,
}

/// How many camera-developed previews to keep in memory.
const DEVELOPED_CACHE: usize = 40;

/// The most copies of the photo the Preview panel can show side by side.
pub const MAX_COPIES: usize = 16;

/// The look on one copy of the photo in the Preview panel.
///
/// The copy that is being worked on (the "active" one) has its look held
/// live in `recipes.active` and `editor`, where the recipe picker and the
/// Editor change it. The other copies' looks are parked in these.
#[derive(Clone, Default)]
pub struct CopyLook {
    /// Recipe file name, or `None` for no recipe.
    pub recipe: Option<String>,
    pub settings: Settings,
    pub saved: Settings,
    pub name: String,
}

/// Which looks a batch export uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BatchLooks {
    /// The look on the highlighted copy in the Preview.
    #[default]
    Highlighted,
    /// Every look shown in the Preview's copies.
    AllCopies,
}

#[derive(Default)]
pub struct BatchState {
    /// The batch export window is open.
    pub open: bool,
    /// Every photo in the folder, not only the selected one.
    pub all_photos: bool,
    /// Only the photos marked for export (with `all_photos`).
    pub marked_only: bool,
    pub looks: BatchLooks,
    /// How many exports the running batch started with.
    pub total: usize,
    pub running: bool,
}

/// Label used for a recipe that has not been saved to a file yet.
pub const NEW_RECIPE: &str = "(new recipe)";

/// What an unaltered copy of the photo is called.
pub const ORIGINAL: &str = "Original";

/// The recipe being adjusted in the Editor panel.
#[derive(Default)]
pub struct EditorState {
    /// The Editor is laid out in two columns because one did not fit the
    /// window's height (the app widens the panel for it).
    pub two_columns: bool,
    /// When the Editor last switched between one and two columns.
    pub layout_changed_at: f64,
    /// The settings as currently shown on the sliders.
    pub settings: Settings,
    /// The settings as last loaded from or saved to the recipe file.
    pub saved: Settings,
    /// Name used by "Save as new".
    pub name: String,
    pub auto_render: bool,
    /// When a slider last moved, while a preview for it is still owed.
    pub pending_since: Option<std::time::Instant>,
    pub message: Option<String>,
    /// Earlier states of the settings, for Undo; and undone ones, for Redo.
    pub undo: Vec<Settings>,
    pub redo: Vec<Settings>,
    /// The settings as the Editor last left them. If they differ when it
    /// next looks, something else changed them (another recipe was picked)
    /// and the history no longer applies.
    pub history_base: Settings,
    /// When the settings were last changed in the Editor; changes close
    /// together (dragging a slider) count as one step.
    pub last_edit: Option<std::time::Instant>,
}

impl EditorState {
    /// True when the sliders differ from the recipe file.
    pub fn dirty(&self) -> bool {
        self.settings != self.saved
    }
}

/// Everything the Recipes panel needs.
pub struct RecipeState {
    /// The recipes folder, or why it could not be opened.
    pub library: Result<Library, String>,
    /// Recipe applied to the selected photo (file name), or `None` for as shot.
    pub active: Option<String>,
    /// Category whose recipes are listed.
    pub category: String,
    pub search: String,
    /// Text being typed for a new category.
    pub new_category: String,
    /// Recipes ticked in the Recipe Manager (file names).
    pub selected: BTreeSet<String>,
    /// Recipe text pasted into the Recipe Manager, and where it should go.
    /// The "Recipe from text" window is open.
    pub paste_open: bool,
    pub paste_text: String,
    pub paste_category: String,
    /// Description being edited: (recipe file name, text).
    pub description_draft: Option<(String, String)>,
    /// Result of the last action, shown at the bottom of the panel.
    pub message: Option<String>,
    /// Notes from the camera about each recipe (file name → notes).
    pub notes: HashMap<String, Vec<String>>,
}

/// What a photo file says about itself, read without the camera.
pub struct PhotoInfo {
    pub file_size: u64,
    /// `None` if the file carries no readable details.
    pub exif: Option<Exif>,
    /// The look it was shot with, when the camera recorded one.
    pub look: Option<Settings>,
}

impl RecipeState {
    pub fn new(library: Result<Library, String>) -> Self {
        RecipeState {
            library,
            active: None,
            category: ALL_RECIPES.to_string(),
            search: String::new(),
            new_category: String::new(),
            selected: BTreeSet::new(),
            paste_open: false,
            paste_text: String::new(),
            paste_category: String::new(),
            description_draft: None,
            message: None,
            notes: HashMap::new(),
        }
    }
}

pub struct AppState {
    pub folder: Option<PathBuf>,
    pub files: Vec<PathBuf>,
    pub selected: Option<PathBuf>,
    /// Details of the selected photo.
    pub info: Option<PhotoInfo>,
    /// How photos have been turned by the user, by file path.
    pub orientations: HashMap<PathBuf, Orientation>,

    pub thumbnails: HashMap<PathBuf, Slot>,
    /// Large embedded picture of the selected file.
    pub embedded: Option<(PathBuf, Slot)>,
    /// Camera-developed previews, newest last.
    pub developed: Vec<(PreviewKey, TextureHandle)>,
    /// The histograms of those previews (same keys, same limit).
    pub histograms: Vec<(PreviewKey, crate::histogram::Histogram)>,
    /// The histogram of the selected photo's embedded picture.
    pub embedded_histogram: Option<(PathBuf, crate::histogram::Histogram)>,
    /// A photo was double-clicked in the Photos list this frame (the
    /// Photos flyout closes on it).
    pub photo_double_clicked: bool,
    /// Previews the camera has been asked for and not yet delivered.
    pub developing: Vec<PreviewKey>,
    /// Previews that failed, and why.
    pub develop_errors: Vec<(PreviewKey, String)>,
    /// How many copies of the photo the Preview panel shows: 1, 2, 4, 9 or 16.
    pub copies: usize,
    /// Which copy recipes and the Editor apply to.
    pub active_copy: usize,
    /// The looks of the copies that are not the active one (see [`CopyLook`]).
    /// The entry at `active_copy` is unused while that copy is active.
    pub parked: [CopyLook; MAX_COPIES],
    /// The last picture the camera made for each copy, kept on screen while
    /// it develops the next one, so a change never flashes back to the
    /// out-of-camera look. Only used while it is of the same photo.
    pub held: Vec<Option<(PreviewKey, TextureHandle)>>,
    /// The settings the photo last loaded into the camera was shot with.
    pub as_shot: Option<(PathBuf, Profile)>,
    pub recipes: RecipeState,
    pub editor: EditorState,
    /// Number of exports in progress.
    pub exporting: usize,

    pub camera: CameraStatus,
    pub log: Vec<String>,
    /// A problem was logged since the Log was last looked at.
    pub unseen_problem: bool,
    /// How quickly the flyouts open and close.
    pub flyout_timing: crate::flyouts::Timing,
    /// How big the interface is drawn.
    pub scale: crate::scale::Scale,

    pub thumbnail_size: f32,
    pub develop_on_select: bool,
    pub connect_on_start: bool,
    /// Windows snap together and move as a group; and how close edges must be.
    pub snap_windows: bool,
    pub snap_distance: f32,
    /// Stars (1–5) and crops of photos in the open folder.
    pub stars: HashMap<PathBuf, u8>,
    pub crops: HashMap<PathBuf, Crop>,
    /// Colour labels, reject and export marks, and each photo's own
    /// exposure (only those fields of each note are used here).
    pub marks: HashMap<PathBuf, PhotoNote>,
    /// Each photo's notes as last written to its sidecar, so only changed
    /// sidecars are written.
    pub saved_notes: HashMap<PathBuf, PhotoNote>,
    /// Photo files moved to the bin, newest last, for "Undo".
    pub trashed: Vec<crate::fileops::Trashed>,
    /// While the peek key is held: show the camera's own picture instead
    /// of the developed one.
    pub peek: bool,
    /// Mark clipped highlights (red) and crushed shadows (blue) on the photo.
    pub zebras: bool,
    /// The clipping marks of developed previews and of the embedded
    /// picture, by preview key (the embedded one under a key with no recipe
    /// and variant `u64::MAX`).
    pub clipping: Vec<(PreviewKey, TextureHandle)>,
    /// The selected photo's embedded picture as pixels (for auto-level and
    /// perspective), upright as the camera recorded.
    pub embedded_pixels: Option<(PathBuf, std::sync::Arc<image::RgbImage>)>,
    /// Show the JPEG a RAW+JPEG shot left beside its RAF as the original look.
    pub camera_jpeg_view: bool,
    pub camera_jpeg: Option<(PathBuf, Slot)>,
    /// Recipes on the number keys: hotkey (1–9) → recipe file name.
    pub recipe_hotkeys: std::collections::BTreeMap<u8, String>,
    /// Open the "Recipe from a link" window (asked from the Recipes tab).
    pub open_link_tool: bool,
    /// The memory-card import's settings.
    pub card_import: crate::tools::cardimport::CardImportSettings,
    /// Shooting details of the photos in the open folder, as they are read.
    pub facts: HashMap<PathBuf, Facts>,
    /// Which photos Browse shows, and in what order.
    pub filter: Filter,
    /// Stars, a crop or a turn changed and the folder's file must be written.
    pub notes_dirty: bool,
    /// False once writing the folder's file has failed; the notes are then
    /// kept in the app's settings (`kept_notes`).
    pub folder_writable: bool,
    /// Notes for photos in folders that cannot be written to, by full path.
    pub kept_notes: HashMap<String, PhotoNote>,
    /// The crop being adjusted in the Preview, if any.
    pub crop_edit: Option<crate::panels::crop::CropEdit>,
    /// Recipe sample pictures.
    pub samples: crate::samples::SamplesState,
    /// The camera's custom slots (Camera Slots panel).
    pub slots: crate::slots::SlotsState,
    /// Resize, quality and file naming for exports.
    pub export: crate::export::ExportOptions,
    /// The batch export window and its progress.
    pub batch: BatchState,
    /// How far the Preview is zoomed in (1 = whole photo) and where it is
    /// looking: the offset of the photo's centre, as a fraction of its size.
    pub zoom: f32,
    pub pan: eframe::egui::Vec2,
    /// Screen points per pixel of the previewed photo at zoom 1 (for "1:1").
    pub fit_scale: Option<f32>,
    /// The white border shown around the photo and added to exports.
    pub border: crate::border::Border,
    pub appearance: crate::theme::Appearance,
    pub dark_mode: bool,
    /// The Settings window is open.
    pub settings_open: bool,

    pub camera_tx: Sender<CameraCommand>,
    pub image_tx: Sender<ImageRequest>,
    pub events: EventSender,
    /// File and folder dialogs (craft-dialogs): asked for here, shown by the
    /// app at the end of a frame, answered on a later frame.
    pub dialogs: craft_dialogs::Dialogs<Asked>,
}

/// What a file dialog was asked for, so its answer goes to the right place.
pub enum Asked {
    PhotoFolder,
    RecipesToImport,
    PhotosForRecipes,
    RecipeExportFolder,
    BatchFolder,
    ExportDest { raf: PathBuf, recipe: Option<crate::camera_worker::RecipeJob>, finish: crate::export::Finish },
    Tool { owner: crate::tools::Owner, purpose: crate::tools::Purpose },
    /// Where to save the camera's settings.
    CameraSettingsSave,
    /// Which saved settings to put back on the camera.
    CameraSettingsRestore,
    /// Where to copy or move a photo (`keep` = copy).
    PhotoTo { raf: PathBuf, keep: bool },
}

impl AppState {
    pub fn log(&mut self, line: impl Into<String>) {
        let line = line.into();
        if is_problem(&line) {
            // Marked on the Info · Camera · Log tab until that flyout is opened.
            self.unseen_problem = true;
        }
        self.log.push(line);
        if self.log.len() > 2000 {
            self.log.drain(..500);
        }
    }

    /// The Recipes folder, if it could be opened.
    pub fn recipes_folder(&self) -> Option<PathBuf> {
        self.recipes.library.as_ref().ok().map(|l| l.folder.clone())
    }

    pub fn send_camera(&self, command: CameraCommand) {
        let _ = self.camera_tx.send(command);
    }

    /// Lists the RAF files in `folder` (not its subfolders).
    pub fn open_folder(&mut self, folder: PathBuf) {
        let mut files: Vec<PathBuf> = std::fs::read_dir(&folder)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.is_file()
                            && p.extension()
                                .map(|x| x.to_string_lossy().eq_ignore_ascii_case("raf"))
                                .unwrap_or(false)
                    })
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        self.log(format!("Opened {} ({} RAF files).", folder.display(), files.len()));
        // The photos' notes: from each photo's sidecar; for photos without
        // one, from the folder file earlier versions wrote, or from the
        // app's settings if the folder could not be written to.
        self.stars.clear();
        self.crops.clear();
        self.marks.clear();
        self.saved_notes.clear();
        self.facts.clear();
        self.crop_edit = None;
        self.folder_writable = true;
        let legacy = FolderNotes::load(&folder);
        let mut migrate = false;
        for file in &files {
            let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let kept = self.kept_notes.get(&file.to_string_lossy().to_string()).copied();
            let note = match crate::xmp::read(file) {
                Some(note) => {
                    self.saved_notes.insert(file.clone(), note);
                    Some(note)
                }
                None => {
                    let older = legacy.photos.get(&name).copied().filter(|n| !n.is_empty());
                    migrate |= older.is_some();
                    older
                }
            };
            // Notes kept in the settings are newer than anything in the folder.
            if let Some(note) = kept.or(note) {
                self.take_note(file, note);
            }
        }
        // Turns remembered by earlier versions (and notes from the folder
        // file) move into sidecars.
        self.notes_dirty = migrate || files.iter().any(|f| self.orientations.contains_key(f));

        // Read every photo's details in the background, for filters and sorting.
        let (events, list) = (self.events.clone(), files.clone());
        std::thread::spawn(move || {
            for path in list {
                if let Ok(Some(exif)) = xrp_camera::exif::read_file(&path) {
                    events.send(crate::events::AppEvent::Facts(path, Facts::from_exif(&exif)));
                }
            }
        });

        self.folder = Some(folder);
        self.files = files;
        self.thumbnails.clear();
        self.selected = None;
        self.info = None;
        self.embedded = None;
    }

    /// Puts a note's parts where the app keeps them.
    fn take_note(&mut self, file: &Path, note: PhotoNote) {
        if note.stars > 0 {
            self.stars.insert(file.to_path_buf(), note.stars.min(5));
        }
        if let Some(crop) = note.crop.filter(|c| !c.is_none()) {
            self.crops.insert(file.to_path_buf(), crop);
        }
        if !note.orientation.is_identity() {
            self.orientations.insert(file.to_path_buf(), note.orientation);
        }
        let marks = PhotoNote {
            label: note.label,
            rejected: note.rejected,
            export_mark: note.export_mark,
            exposure_thirds: note.exposure_thirds,
            ..Default::default()
        };
        if !marks.is_empty() {
            self.marks.insert(file.to_path_buf(), marks);
        }
    }

    /// Everything noted about a photo.
    pub fn note_of(&self, raf: &Path) -> PhotoNote {
        let marks = self.marks.get(raf).copied().unwrap_or_default();
        PhotoNote {
            stars: self.stars_of(raf),
            crop: self.crop_of(raf),
            orientation: self.orientation_of(raf),
            ..marks
        }
    }

    /// Changes a photo's label, reject or export mark, or exposure.
    pub fn change_marks(&mut self, raf: &Path, change: impl FnOnce(&mut PhotoNote)) {
        let mut marks = self.marks.get(raf).copied().unwrap_or_default();
        change(&mut marks);
        marks.exposure_thirds = marks.exposure_thirds.clamp(-9, 9);
        if marks.is_empty() {
            self.marks.remove(raf);
        } else {
            self.marks.insert(raf.to_path_buf(), marks);
        }
        self.notes_dirty = true;
    }

    /// A photo's own exposure change, in thirds of a stop.
    pub fn exposure_of(&self, raf: &Path) -> i32 {
        self.marks.get(raf).map(|m| m.exposure_thirds).unwrap_or(0)
    }

    pub fn stars_of(&self, raf: &Path) -> u8 {
        self.stars.get(raf).copied().unwrap_or(0)
    }

    pub fn set_stars(&mut self, raf: &Path, stars: u8) {
        if stars == 0 {
            self.stars.remove(raf);
        } else {
            self.stars.insert(raf.to_path_buf(), stars.min(5));
        }
        self.notes_dirty = true;
    }

    pub fn crop_of(&self, raf: &Path) -> Option<Crop> {
        self.crops.get(raf).copied()
    }

    /// Sets or (with `None`) removes a photo's crop.
    pub fn set_crop(&mut self, raf: &Path, crop: Option<Crop>) {
        match crop.filter(|c| !c.is_none()) {
            Some(crop) => self.crops.insert(raf.to_path_buf(), crop),
            None => self.crops.remove(raf),
        };
        self.notes_dirty = true;
    }

    /// The photos Browse shows, filtered and in order.
    pub fn visible_files(&self) -> Vec<PathBuf> {
        self.filter.apply(&self.files, |p| self.note_of(p), &self.facts)
    }

    /// Writes the sidecars of photos whose notes changed. If the folder
    /// cannot be written to, the notes are kept in the app's settings.
    pub fn save_notes(&mut self) {
        self.notes_dirty = false;
        let Some(folder) = self.folder.clone() else { return };
        let mut problem = None;
        for file in self.files.clone() {
            let note = self.note_of(&file);
            let key = file.to_string_lossy().to_string();
            if self.saved_notes.get(&file).copied().unwrap_or_default() == note && !self.kept_notes.contains_key(&key) {
                continue;
            }
            match crate::xmp::write(&file, &note) {
                Ok(()) => {
                    self.saved_notes.insert(file.clone(), note);
                    self.kept_notes.remove(&key);
                }
                Err(why) => {
                    problem.get_or_insert(why);
                    if note.is_empty() {
                        self.kept_notes.remove(&key);
                    } else {
                        self.kept_notes.insert(key, note);
                    }
                }
            }
        }
        match problem {
            None => {
                self.folder_writable = true;
                // Everything is in sidecars now: the old folder file can go.
                let legacy = folder.join(crate::photo::FOLDER_FILE);
                if legacy.exists() && std::fs::remove_file(&legacy).is_ok() {
                    self.log("Moved this folder's stars, crops and turns into a sidecar beside each photo.");
                }
            }
            Some(why) => {
                if self.folder_writable {
                    self.log(format!("{why} Notes for photos in this folder are kept in the app's settings instead."));
                }
                self.folder_writable = false;
            }
        }
    }

    /// How the user has turned this photo.
    pub fn orientation_of(&self, raf: &Path) -> Orientation {
        self.orientations.get(raf).copied().unwrap_or_default()
    }

    /// Changes how the selected photo is turned.
    pub fn turn_selected(&mut self, change: impl Fn(Orientation) -> Orientation) {
        let Some(raf) = self.selected.clone() else { return };
        let turned = change(self.orientation_of(&raf));
        // A crop is drawn on the photo as it stands; turned, it no longer fits.
        if self.crops.remove(&raf).is_some() {
            self.log("The crop was removed because the photo was turned.");
        }
        self.notes_dirty = true;
        if turned.is_identity() {
            self.orientations.remove(&raf);
        } else {
            self.orientations.insert(raf, turned);
        }
    }

    pub fn select(&mut self, raf: &Path) {
        if self.selected.as_deref() == Some(raf) {
            return;
        }
        self.selected = Some(raf.to_path_buf());
        // The details sit at the start of the file, so reading them is quick.
        let exif = xrp_camera::exif::read_file(raf).ok().flatten();
        self.info = Some(PhotoInfo {
            file_size: std::fs::metadata(raf).map(|m| m.len()).unwrap_or(0),
            look: exif.as_ref().and_then(xrp_recipes::from_photo::look),
            exif,
        });
        self.embedded = Some((raf.to_path_buf(), Slot::Loading));
        self.embedded_pixels = None;
        self.camera_jpeg = None;
        let _ = self.image_tx.send(ImageRequest { raf: raf.to_path_buf(), kind: EmbeddedKind::Large });
        if self.develop_on_select {
            self.request_preview();
        }
    }

    /// Moves the selection by `step` files (negative = earlier).
    pub fn select_relative(&mut self, step: isize) {
        let files = self.visible_files();
        if files.is_empty() {
            return;
        }
        let current = self.selected.as_ref().and_then(|s| files.iter().position(|f| f == s));
        let next = match current {
            Some(i) => (i as isize + step).clamp(0, files.len() as isize - 1) as usize,
            None => 0,
        };
        let path = files[next].clone();
        self.select(&path);
    }

    /// The look on copy `index`: live for the active copy, parked otherwise.
    pub fn look_of(&self, index: usize) -> CopyLook {
        if index == self.active_copy {
            CopyLook {
                recipe: self.recipes.active.clone(),
                settings: self.editor.settings.clone(),
                saved: self.editor.saved.clone(),
                name: self.editor.name.clone(),
            }
        } else {
            self.parked[index.min(MAX_COPIES - 1)].clone()
        }
    }

    /// Makes copy `index` the one that recipes and the Editor apply to.
    pub fn set_active_copy(&mut self, index: usize) {
        let index = index.min(self.copies.saturating_sub(1));
        if index == self.active_copy {
            return;
        }
        self.parked[self.active_copy] = self.look_of(self.active_copy);
        let look = std::mem::take(&mut self.parked[index]);
        self.active_copy = index;
        self.recipes.active = look.recipe;
        self.editor.settings = look.settings;
        self.editor.saved = look.saved;
        self.editor.name = look.name;
        self.editor.pending_since = None;
        self.editor.message = None;
        self.recipes.description_draft = None;
    }

    /// Shows 1, 2, 4, 9 (3×3) or 16 (4×4) copies of the photo.
    pub fn set_copies(&mut self, copies: usize) {
        let copies = match copies {
            0 | 1 => 1,
            2 | 3 => 2,
            4..=8 => 4,
            9..=15 => 9,
            _ => 16,
        };
        if self.active_copy >= copies {
            // The highlighted copy would disappear. Keep its look instead:
            // it becomes the first copy, replacing the look that was there.
            // Its old place is left with no recipe.
            self.parked[self.active_copy] = CopyLook::default();
            self.active_copy = 0;
        }
        self.copies = copies;
        if self.develop_on_select {
            self.request_preview();
        }
    }

    /// The recipe copy `index` is developed with: its settings as they stand,
    /// which are its recipe's unless they have been changed. `None` = original.
    pub fn job_of(&self, index: usize) -> Option<RecipeJob> {
        let look = self.look_of(index);
        let job = if look.recipe.is_none() && look.settings.is_empty() {
            None
        } else {
            Some(RecipeJob {
                file_name: look.recipe.clone().unwrap_or_else(|| NEW_RECIPE.to_string()),
                name: self.look_name_of(index),
                settings: look.settings,
            })
        };
        match &self.selected {
            Some(raf) => self.with_photo_exposure(job, raf),
            None => job,
        }
    }

    /// A look with the photo's own exposure change added to the recipe's.
    /// The original look of a photo with its own exposure becomes a look
    /// that changes only the exposure.
    pub fn with_photo_exposure(&self, job: Option<RecipeJob>, raf: &Path) -> Option<RecipeJob> {
        let extra = self.exposure_of(raf);
        if extra == 0 {
            return job;
        }
        let mut job = job.unwrap_or_else(|| RecipeJob {
            file_name: ORIGINAL.to_string(),
            name: ORIGINAL.to_string(),
            settings: Settings::default(),
        });
        job.settings.exposure_thirds = Some((job.settings.exposure_thirds.unwrap_or(0) + extra).clamp(-9, 9));
        Some(job)
    }

    /// The recipe the active copy is developed with.
    pub fn active_job(&self) -> Option<RecipeJob> {
        self.job_of(self.active_copy)
    }

    /// Name of the look on copy `index`, for labels and export file names.
    pub fn look_name_of(&self, index: usize) -> String {
        let look = self.look_of(index);
        let base = match &look.recipe {
            Some(file_name) => self
                .recipes
                .library
                .as_ref()
                .ok()
                .and_then(|l| l.find(file_name))
                .map(|r| r.display_name())
                .unwrap_or_else(|| file_name.clone()),
            None if look.settings.is_empty() => return ORIGINAL.to_string(),
            None if !look.name.trim().is_empty() => look.name.trim().to_string(),
            None => "New recipe".to_string(),
        };
        if look.recipe.is_some() && look.settings != look.saved {
            format!("{base} (edited)")
        } else {
            base
        }
    }

    /// Name of the active copy's look.
    pub fn look_name(&self) -> String {
        self.look_name_of(self.active_copy)
    }

    /// The selected photo with the look of copy `index`.
    pub fn key_of(&self, index: usize) -> Option<PreviewKey> {
        let job = self.job_of(index);
        Some(PreviewKey {
            raf: self.selected.clone()?,
            recipe: job.as_ref().map(|j| j.file_name.clone()),
            variant: job.as_ref().map(|j| j.settings.fingerprint()).unwrap_or(0),
        })
    }

    /// The selected photo with the active copy's look.
    pub fn current_key(&self) -> Option<PreviewKey> {
        self.key_of(self.active_copy)
    }

    pub fn developed_for(&self, key: &PreviewKey) -> Option<&TextureHandle> {
        self.developed.iter().find(|(k, _)| k == key).map(|(_, t)| t)
    }

    /// The histogram of the picture the highlighted copy shows: its
    /// developed picture, or the embedded one while that is all there is.
    pub fn shown_histogram(&self) -> Option<&crate::histogram::Histogram> {
        let key = self.current_key()?;
        if self.developed_for(&key).is_some() {
            return self.histograms.iter().find(|(k, _)| k == &key).map(|(_, h)| h);
        }
        // While a change develops, the previous picture stays on screen: so
        // does its histogram.
        if let Some((held, _)) = self.held_for(self.active_copy, &key) {
            if let Some((_, h)) = self.histograms.iter().find(|(k, _)| k == held) {
                return Some(h);
            }
        }
        match &self.embedded_histogram {
            Some((raf, h)) if raf == &key.raf => Some(h),
            _ => None,
        }
    }

    pub fn store_histogram(&mut self, key: PreviewKey, histogram: crate::histogram::Histogram) {
        self.histograms.retain(|(k, _)| k != &key);
        self.histograms.push((key, histogram));
        if self.histograms.len() > DEVELOPED_CACHE {
            self.histograms.remove(0);
        }
    }

    /// The key under which the embedded picture's clipping marks are kept.
    pub fn embedded_key(raf: &Path) -> PreviewKey {
        PreviewKey { raf: raf.to_path_buf(), recipe: None, variant: u64::MAX }
    }

    pub fn store_clipping(&mut self, key: PreviewKey, texture: TextureHandle) {
        self.clipping.retain(|(k, _)| k != &key);
        self.clipping.push((key, texture));
        if self.clipping.len() > DEVELOPED_CACHE + 2 {
            drop(self.clipping.remove(0));
        }
    }

    pub fn clipping_for(&self, key: &PreviewKey) -> Option<&TextureHandle> {
        self.clipping.iter().find(|(k, _)| k == key).map(|(_, t)| t)
    }

    /// A photo that left the folder (moved or binned): out of the lists.
    pub fn forget_photo(&mut self, raf: &Path) {
        self.files.retain(|f| f != raf);
        self.thumbnails.remove(raf);
        self.stars.remove(raf);
        self.crops.remove(raf);
        self.marks.remove(raf);
        self.saved_notes.remove(raf);
        if self.selected.as_deref() == Some(raf) {
            self.selected = None;
            self.info = None;
            self.embedded = None;
        }
    }

    /// Changes the colour label: the same label again takes it off.
    pub fn toggle_label(&mut self, raf: &Path, label: crate::photo::Label) {
        self.change_marks(raf, |m| m.label = if m.label == Some(label) { None } else { Some(label) });
    }

    /// Changes the photo's own exposure by `thirds` and develops it again.
    pub fn nudge_exposure(&mut self, raf: &Path, thirds: i32) {
        self.change_marks(raf, |m| m.exposure_thirds += thirds);
        if self.develop_on_select {
            self.request_preview();
        }
    }

    /// Sends a photo (and its sidecar and camera JPEG) to the bin.
    pub fn trash_photo(&mut self, raf: &Path) {
        match crate::fileops::trash(raf) {
            Ok(trashed) => {
                self.log(format!("Moved {} to the bin (File → Undo can take it back).", raf.display()));
                self.trashed.push(trashed);
                self.forget_photo(raf);
            }
            Err(e) => self.log(e),
        }
    }

    /// Takes the last photo sent to the bin back out.
    pub fn untrash_last(&mut self) {
        let Some(trashed) = self.trashed.pop() else { return };
        match crate::fileops::untrash(&trashed) {
            Ok(()) => {
                self.log(format!("Took {} back out of the bin.", trashed.files[0].display()));
                if let Some(folder) = self.folder.clone() {
                    let selected = self.selected.clone();
                    self.open_folder(folder);
                    if let Some(s) = selected {
                        self.select(&s);
                    }
                }
            }
            Err(e) => self.log(e),
        }
    }

    pub fn store_developed(&mut self, key: PreviewKey, texture: TextureHandle) {
        self.developed.retain(|(k, _)| k != &key);
        self.developed.push((key, texture));
        if self.developed.len() > DEVELOPED_CACHE {
            // Forget the oldest picture that no copy is showing, so that
            // with 9 or 16 copies the other copies never need developing again.
            let shown: Vec<PreviewKey> = (0..self.copies).filter_map(|i| self.key_of(i)).collect();
            let oldest = self.developed.iter().position(|(k, _)| !shown.contains(k)).unwrap_or(0);
            drop(self.developed.remove(oldest));
        }
    }

    /// Remembers the picture copy `index` is showing, for `held_for`.
    pub fn hold(&mut self, index: usize, key: PreviewKey, texture: TextureHandle) {
        if self.held.len() < MAX_COPIES {
            self.held.resize(MAX_COPIES, None);
        }
        self.held[index] = Some((key, texture));
    }

    /// The previous picture of copy `index`, while `key` (the same photo
    /// with a changed look) is still being developed or has not been.
    pub fn held_for(&self, index: usize, key: &PreviewKey) -> Option<&(PreviewKey, TextureHandle)> {
        self.held.get(index)?.as_ref().filter(|(k, _)| k.raf == key.raf && k != key)
    }

    /// Forgets previews made with recipes, after recipe files changed.
    pub fn forget_recipe_previews(&mut self) {
        self.developed.retain(|(k, _)| k.recipe.is_none());
        self.histograms.retain(|(k, _)| k.recipe.is_none());
    }

    /// Asks which recipe files to import. Several can be chosen at once.
    pub fn pick_recipes_to_import(&mut self) {
        let dialog = FileDialog::open_many()
            .title("Import recipe files")
            .filter("X RAW Studio recipes", &["FP1", "fp1", "FP2", "fp2", "FP3", "fp3"]);
        self.dialogs.ask(dialog, Asked::RecipesToImport);
    }

    /// Asks for a folder; every recipe file in it, at any depth, is imported.
    pub fn pick_recipe_folder_to_import(&mut self) {
        self.dialogs.ask(FileDialog::folder().title("Import a folder of recipes"), Asked::RecipesToImport);
    }

    /// Asks which photos to read recipes from.
    pub fn pick_photos_for_recipes(&mut self) {
        let dialog = FileDialog::open_many()
            .title("Make recipes from Fujifilm photos")
            .filter("Fujifilm photos", &["JPG", "jpg", "JPEG", "jpeg", "RAF", "raf"]);
        self.dialogs.ask(dialog, Asked::PhotosForRecipes);
    }

    /// Asks where to copy the ticked recipes to.
    pub fn pick_recipe_export_folder(&mut self) {
        self.dialogs.ask(FileDialog::folder().title("Copy the selected recipes to a folder"), Asked::RecipeExportFolder);
    }

    /// Makes a recipe from each photo's recorded look.
    pub fn recipes_from_photos(&mut self, photos: &[PathBuf]) {
        let Ok(library) = &mut self.recipes.library else { return };
        let (mut made, mut skipped) = (Vec::new(), Vec::new());
        for photo in photos {
            let shown = photo.file_name().unwrap_or_default().to_string_lossy().to_string();
            let exif = xrp_camera::exif::read_file(photo).ok().flatten();
            let Some(look) = exif.as_ref().and_then(xrp_recipes::from_photo::look) else {
                skipped.push(shown);
                continue;
            };
            let stem = photo.file_stem().unwrap_or_default().to_string_lossy().to_string();
            let name = format!("{stem} look");
            let device = exif.map(|e| e.model).unwrap_or_default();
            let text =
                xrp_recipes::Recipe::build(&name, &device, &format!("Read from {shown}."), &look.to_fields());
            match library.create(&name, &text) {
                Ok(file_name) => made.push(file_name),
                Err(problem) => skipped.push(format!("{shown} ({problem})")),
            }
        }
        let mut text = match made.len() {
            0 => "No recipes were made.".to_string(),
            1 => format!("Made {}.", made[0]),
            n => format!("Made {n} recipes."),
        };
        if !skipped.is_empty() {
            text.push_str(&format!(" No Fujifilm settings found in: {}.", skipped.join(", ")));
        }
        self.recipes.message = Some(text.clone());
        self.log(text);
    }

    /// Copies the ticked recipes into `dest`.
    pub fn export_selected_recipes(&mut self, dest: &Path) {
        let Ok(library) = &self.recipes.library else { return };
        let names: Vec<String> = self.recipes.selected.iter().cloned().collect();
        let text = match library.export_copies(&names, dest) {
            Ok(n) => format!("Copied {n} recipes to {}.", dest.display()),
            Err(problem) => problem,
        };
        self.recipes.message = Some(text.clone());
        self.log(text);
    }

    /// Copies recipe files into the library and reports the result.
    pub fn import_recipes(&mut self, files: &[PathBuf]) {
        let Ok(library) = &mut self.recipes.library else { return };
        let (added, problems) = library.import(files);
        let mut text = match added.len() {
            0 => "No recipes were imported.".to_string(),
            1 => format!("Imported {}.", added[0]),
            n => format!("Imported {n} recipes."),
        };
        for problem in &problems {
            text.push_str(&format!(" Skipped {problem}."));
        }
        self.recipes.message = Some(text.clone());
        self.log(text);
    }

    /// Makes `recipe` (a file name, or `None` for as shot) the active one and
    /// loads its settings into the editor, discarding unsaved edits.
    pub fn use_recipe(&mut self, recipe: Option<String>) {
        let entry = recipe
            .as_ref()
            .and_then(|f| self.recipes.library.as_ref().ok().and_then(|l| l.find(f)));
        let settings = entry.map(|e| e.settings.clone()).unwrap_or_default();
        self.editor.name = entry.map(|e| e.display_name()).unwrap_or_default();
        self.editor.saved = settings.clone();
        self.editor.settings = settings;
        self.editor.pending_since = None;
        self.editor.message = None;
        self.recipes.active = recipe;
        self.recipes.description_draft = None;
        if self.develop_on_select {
            self.request_preview();
        }
    }

    /// After recipe files changed on disk: reload each copy's recipe, unless
    /// that copy has unsaved edits.
    pub fn refresh_editor_from_library(&mut self) {
        let Ok(library) = &self.recipes.library else { return };
        let refresh = |look: &mut CopyLook| {
            let Some(file_name) = look.recipe.clone() else { return };
            match library.find(&file_name) {
                Some(entry) if look.settings == look.saved => {
                    look.saved = entry.settings.clone();
                    look.settings = entry.settings.clone();
                }
                Some(entry) => look.saved = entry.settings.clone(),
                // The file is gone: keep the settings as an unsaved recipe.
                None => look.recipe = None,
            }
        };
        for (index, parked) in self.parked.iter_mut().enumerate() {
            if index != self.active_copy {
                refresh(parked);
            }
        }
        let mut live = CopyLook {
            recipe: self.recipes.active.clone(),
            settings: self.editor.settings.clone(),
            saved: self.editor.saved.clone(),
            name: self.editor.name.clone(),
        };
        refresh(&mut live);
        self.recipes.active = live.recipe;
        self.editor.settings = live.settings;
        self.editor.saved = live.saved;
    }

    /// Asks the camera for the preview of every copy shown that it has not
    /// made yet, if that makes sense now.
    pub fn request_preview(&mut self) {
        if !self.camera.ready() {
            return;
        }
        for index in 0..self.copies {
            let Some(key) = self.key_of(index) else { return };
            if self.developed_for(&key).is_some() || self.developing.contains(&key) {
                continue;
            }
            self.develop_errors.retain(|(k, _)| k != &key);
            self.developing.push(key.clone());
            let recipe = self.job_of(index);
            self.send_camera(CameraCommand::Preview { slot: index, raf: key.raf, recipe });
        }
    }

    /// What is done to an export of `raf` after the camera has made it.
    pub fn finish_for(&self, raf: &Path) -> crate::export::Finish {
        let note = self.note_of(raf);
        crate::export::Finish {
            orientation: self.orientation_of(raf),
            crop: self.crop_of(raf),
            border: self.border,
            options: self.export.clone(),
            meta: crate::export::Meta {
                artist: self.export.artist.trim().to_string(),
                copyright: self.export.copyright.trim().to_string(),
                recipe: None,
                stars: if self.export.describe { note.stars } else { 0 },
                label: if self.export.describe { note.label } else { None },
            },
        }
    }

    /// The looks a batch export would use, as the batch window is set.
    /// `None` is the original look.
    pub fn batch_looks(&self) -> Vec<Option<RecipeJob>> {
        let mut looks: Vec<Option<RecipeJob>> = match self.batch.looks {
            BatchLooks::Highlighted => vec![self.active_job()],
            BatchLooks::AllCopies => (0..self.copies).map(|i| self.job_of(i)).collect(),
        };
        // The same look twice would only make the same file twice.
        let mut seen: Vec<(Option<String>, u64)> = Vec::new();
        looks.retain(|look| {
            let id = (look.as_ref().map(|j| j.name.clone()), look.as_ref().map(|j| j.settings.fingerprint()).unwrap_or(0));
            let new = !seen.contains(&id);
            seen.push(id);
            new
        });
        looks
    }

    /// The photos a batch export would cover.
    pub fn batch_photos(&self) -> Vec<PathBuf> {
        if self.batch.all_photos && self.batch.marked_only {
            self.files.iter().filter(|f| self.note_of(f).export_mark).cloned().collect()
        } else if self.batch.all_photos {
            self.visible_files()
        } else {
            self.selected.clone().into_iter().collect()
        }
    }

    pub fn pick_batch_folder(&mut self) {
        // For automated tests, which cannot work a folder dialog.
        if let Some(dest) = std::env::var_os("XRP_BATCH_DEST") {
            self.events.send(crate::events::AppEvent::BatchFolderPicked(PathBuf::from(dest)));
            return;
        }
        let mut dialog = FileDialog::folder().title("Folder for the exported JPEGs");
        if let Some(dir) = &self.folder {
            dialog = dialog.directory(dir);
        }
        self.dialogs.ask(dialog, Asked::BatchFolder);
    }

    /// Queues one export per photo and look into `dest`. Files already
    /// there are never replaced: a number is added to the name instead.
    pub fn start_batch(&mut self, dest: &Path) {
        let (photos, looks) = (self.batch_photos(), self.batch_looks());
        // The looks carry the highlighted photo's own exposure; take it out
        // so each photo in the batch gets its own instead.
        let own = self.selected.as_ref().map(|s| self.exposure_of(s)).unwrap_or(0);
        let looks: Vec<Option<RecipeJob>> = looks
            .into_iter()
            .map(|look| {
                look.map(|mut job| {
                    job.settings.exposure_thirds = job.settings.exposure_thirds.map(|e| e - own).filter(|e| *e != 0);
                    job
                })
                .filter(|job| !(job.file_name == ORIGINAL && job.settings.is_empty()))
            })
            .collect();
        let queued = self.queue_exports(&photos, &looks, dest);
        self.batch.total = queued;
        self.batch.running = queued > 0;
    }

    /// Queues an export of each photo with each look (and the photo's own
    /// exposure) into `dest`, made if needed. Returns how many were queued.
    pub fn queue_exports(&mut self, photos: &[PathBuf], looks: &[Option<RecipeJob>], dest: &Path) -> usize {
        if let Err(e) = std::fs::create_dir_all(dest) {
            self.log(format!("Could not make {}: {e}", dest.display()));
            return 0;
        }
        let mut taken: Vec<PathBuf> = Vec::new();
        let mut queued = 0;
        let extension = self.export.format.extension();
        let mut unfinished = crate::batchfile::Unfinished::load();
        for raf in photos {
            let stem = raf.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "photo".into());
            for look in looks {
                let name = self.export.file_name(&stem, look.as_ref().map(|j| j.name.as_str()));
                let mut path = dest.join(&name);
                let mut n = 2;
                while path.exists() || taken.contains(&path) {
                    path = dest.join(format!("{} ({n}).{extension}", name.trim_end_matches(&format!(".{extension}"))));
                    n += 1;
                }
                taken.push(path.clone());
                let recipe = self.with_photo_exposure(look.clone(), raf);
                let finish = self.finish_for(raf);
                unfinished.add(raf, &recipe, &path, &finish);
                self.send_camera(CameraCommand::Export { raf: raf.clone(), recipe, dest: path, finish });
                queued += 1;
            }
        }
        unfinished.save();
        self.exporting += queued;
        self.log(format!("Exporting {queued} pictures to {}…", dest.display()));
        queued
    }

    /// Asks where to save, then exports the selected file at full size.
    pub fn export_selected(&mut self) {
        let Some(raf) = self.selected.clone() else { return };
        let recipe = self.active_job();
        let finish = self.finish_for(&raf);
        let stem = raf.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "export".into());
        let name = self.export.file_name(&stem, recipe.as_ref().map(|j| j.name.as_str()));
        let format = self.export.format;
        let mut dialog = FileDialog::save()
            .title(format!("Export full-size {}", format.label()))
            .file_name(name)
            .filter(format.label(), &[format.extension()]);
        if let Some(dir) = raf.parent() {
            dialog = dialog.directory(dir);
        }
        self.dialogs.ask(dialog, Asked::ExportDest { raf, recipe, finish });
    }

    pub fn pick_folder(&mut self) {
        let mut dialog = FileDialog::folder().title("Open a folder of RAF files");
        if let Some(dir) = &self.folder {
            dialog = dialog.directory(dir);
        }
        self.dialogs.ask(dialog, Asked::PhotoFolder);
    }

    /// Turns the answers of file dialogs that closed into the app's events.
    pub fn collect_dialog_answers(&mut self) {
        for (asked, answer) in self.dialogs.take_answers() {
            let paths = match answer {
                craft_dialogs::Answer::Paths(paths) if !paths.is_empty() => paths,
                craft_dialogs::Answer::Unavailable(why) => {
                    self.log(format!("The file dialog could not be shown: {why}"));
                    continue;
                }
                _ => continue,
            };
            let first = paths[0].clone();
            use crate::events::AppEvent as E;
            self.events.send(match asked {
                Asked::PhotoFolder => E::FolderPicked(first),
                Asked::RecipesToImport => E::RecipesPicked(paths),
                Asked::PhotosForRecipes => E::PhotosPickedForRecipes(paths),
                Asked::RecipeExportFolder => E::RecipeExportFolderPicked(first),
                Asked::BatchFolder => E::BatchFolderPicked(first),
                Asked::ExportDest { raf, recipe, finish } => E::ExportDestPicked { raf, recipe, dest: first, finish },
                Asked::Tool { owner, purpose } => E::ToolPicked { owner, purpose, path: first },
                Asked::CameraSettingsSave => E::CameraSettingsPicked { path: first, restore: false },
                Asked::CameraSettingsRestore => E::CameraSettingsPicked { path: first, restore: true },
                Asked::PhotoTo { raf, keep } => E::PhotoDestPicked { raf, dest: first, keep },
            });
        }
    }
}

/// Whether a Log line reports something that went wrong.
fn is_problem(line: &str) -> bool {
    let lower = line.to_lowercase();
    lower.starts_with("could not") || lower.starts_with("error") || lower.contains(" failed") || lower.contains("refused")
}
