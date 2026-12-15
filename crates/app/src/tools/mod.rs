//! The Tools menu: windows that use the camera to make something from the
//! selected photo, and helpers for the camera and the library.
//!
//! - [`card`]: a recipe card (the photo with the recipe's settings) to share.
//! - [`sheet`]: a contact sheet: one photo with many recipes.
//! - [`compare`]: before and after, as a split picture or a wiping GIF.
//! - [`sweep`]: one setting stepped across its range.
//! - [`blind`]: a blind A/B test between recipes.
//! - [`matcher`]: finds the recipe closest to an edited picture.
//! - [`lut`]: a recipe as a 3D LUT (.cube) for other programs.
//! - [`stats`]: what the photos in a folder were shot with.
//! - [`cardimport`]: copies new RAFs from a memory card.
//! - [`link`]: reads a recipe from a web page.
//! - [`slotsets`]: named sets of the camera's C1–C7 slots.
//!
//! The camera develops pictures for the tools through
//! `CameraCommand::Render`; [`Renders`] tags each request so the answer
//! goes back to the tool that asked.

pub mod blind;
pub mod card;
pub mod cardimport;
pub mod compare;
pub mod link;
pub mod lut;
pub mod matcher;
pub mod sheet;
pub mod slotsets;
pub mod stats;
pub mod sweep;

use crate::camera_worker::{CameraCommand, RecipeJob};
use crate::state::AppState;
use eframe::egui;
use image::RgbImage;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Which tool asked for something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Owner {
    Card,
    Sheet,
    Compare,
    Sweep,
    Blind,
    Matcher,
    Lut,
    CardImport,
}

/// What a file dialog opened by a tool is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Save the tool's picture (PNG or JPEG by the name's ending).
    SavePicture,
    /// Save the tool's animation (GIF).
    SaveAnimation,
    /// Save a LUT.
    SaveLut,
    /// The edited picture to match.
    OpenEdited,
    /// The folder new photos are copied into.
    ChooseFolder,
}

/// Requests to the camera on the tools' behalf.
#[derive(Default)]
pub struct Renders {
    next: u64,
    owners: HashMap<u64, (Owner, usize)>,
}

impl Renders {
    /// Asks the camera to develop `raf` with `recipe` (`None` = as shot) for
    /// `owner`, which will get the picture back with `index`.
    pub fn ask(&mut self, state: &AppState, owner: Owner, index: usize, raf: &Path, recipe: Option<RecipeJob>, full: bool) {
        self.next += 1;
        self.owners.insert(self.next, (owner, index));
        state.send_camera(CameraCommand::Render { tag: self.next, raf: raf.to_path_buf(), recipe, full });
    }

    /// Forgets the requests of `owner` that have not been answered: their
    /// pictures are dropped when they come.
    pub fn forget(&mut self, owner: Owner) {
        self.owners.retain(|_, (o, _)| *o != owner);
    }

    pub fn waiting(&self, owner: Owner) -> usize {
        self.owners.values().filter(|(o, _)| *o == owner).count()
    }
}

/// Every tool window.
#[derive(Default)]
pub struct Tools {
    pub renders: Renders,
    pub card: card::Card,
    pub sheet: sheet::Sheet,
    pub compare: compare::Compare,
    pub sweep: sweep::Sweep,
    pub blind: blind::Blind,
    pub matcher: matcher::Matcher,
    pub lut: lut::Lut,
    pub stats: stats::Stats,
    pub card_import: cardimport::CardImport,
    pub link: link::Link,
    pub slot_sets: slotsets::SlotSets,
}

impl Tools {
    /// The Tools menu's items.
    pub fn menu(&mut self, ui: &mut egui::Ui, state: &mut AppState) {
        let item = |ui: &mut egui::Ui, label: &str, hover: &str, open: &mut bool| {
            if ui.button(label).on_hover_text(hover).clicked() {
                *open = true;
                ui.close();
            }
        };
        ui.label(egui::RichText::new("Share").weak());
        item(ui, "Recipe card…", "The photo with the recipe's name and settings, as one picture to share.", &mut self.card.open);
        item(ui, "Contact sheet…", "One photo developed with many recipes, in a labelled grid.", &mut self.sheet.open);
        item(ui, "Before and after…", "The original and the recipe side by side, or as a wiping animation.", &mut self.compare.open);
        ui.separator();
        ui.label(egui::RichText::new("Learn").weak());
        item(ui, "Setting sweep…", "One setting stepped across its range, to see what it does.", &mut self.sweep.open);
        item(ui, "Blind A/B test…", "Pick the better of two looks without seeing their names.", &mut self.blind.open);
        item(ui, "Recipe from an edit…", "Find the camera recipe closest to a picture you edited elsewhere.", &mut self.matcher.open);
        item(ui, "Usage statistics…", "Which film simulations, recipes and lenses you shoot most.", &mut self.stats.open);
        ui.separator();
        ui.label(egui::RichText::new("Recipes and camera").weak());
        item(ui, "Recipe from a link…", "Paste a link to a recipe page; its settings become a recipe.", &mut self.link.open);
        item(ui, "Export recipe as LUT…", "The recipe as a 3D LUT (.cube) for Lightroom, Resolve and video editors.", &mut self.lut.open);
        item(ui, "Slot sets…", "Save the camera's C1–C7 as a named set, and put a set back.", &mut self.slot_sets.open);
        item(ui, "Import from memory card…", "Copy new RAW photos from a memory card, and develop them.", &mut self.card_import.settings_open);
        let _ = state;
    }

    /// Shows the open tool windows.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) {
        self.card.show(ctx, state, &mut self.renders);
        self.sheet.show(ctx, state, &mut self.renders);
        self.compare.show(ctx, state, &mut self.renders);
        self.sweep.show(ctx, state, &mut self.renders);
        self.blind.show(ctx, state, &mut self.renders);
        self.matcher.show(ctx, state, &mut self.renders);
        self.lut.show(ctx, state, &mut self.renders);
        self.stats.show(ctx, state);
        self.card_import.show(ctx, state);
        self.link.show(ctx, state);
        self.slot_sets.show(ctx, state);
    }

    /// A picture the camera developed for a tool.
    pub fn rendered(&mut self, ctx: &egui::Context, state: &mut AppState, tag: u64, result: Result<RgbImage, String>) {
        let Some((owner, index)) = self.renders.owners.remove(&tag) else { return };
        match owner {
            Owner::Card => self.card.received(ctx, state, result),
            Owner::Sheet => self.sheet.received(ctx, state, index, result),
            Owner::Compare => self.compare.received(ctx, index, result),
            Owner::Sweep => self.sweep.received(ctx, index, result),
            Owner::Blind => self.blind.received(ctx, index, result),
            Owner::Matcher => self.matcher.received(ctx, state, &mut self.renders, index, result),
            Owner::Lut => self.lut.received(state, &mut self.renders, index, result),
            Owner::CardImport => {}
        }
    }

    /// A file or folder picked for a tool.
    pub fn picked(&mut self, ctx: &egui::Context, state: &mut AppState, owner: Owner, purpose: Purpose, path: PathBuf) {
        match (owner, purpose) {
            (Owner::Matcher, Purpose::OpenEdited) => self.matcher.target_picked(ctx, state, &path),
            (Owner::Lut, Purpose::SaveLut) => self.lut.save(state, &path),
            (Owner::CardImport, Purpose::ChooseFolder) => self.card_import.folder_picked(state, path),
            (owner, Purpose::SaveAnimation) if owner == Owner::Compare => self.compare.save_animation(state, &path),
            (owner, Purpose::SavePicture) => {
                let picture = match owner {
                    Owner::Card => self.card.picture.clone(),
                    Owner::Sheet => self.sheet.picture.clone(),
                    Owner::Compare => self.compare.picture.clone(),
                    Owner::Sweep => self.sweep.picture.clone(),
                    _ => None,
                };
                if let Some(picture) = picture {
                    save_picture(state, &picture, &path);
                }
            }
            _ => {}
        }
    }
}

/// A tool window, first shown in the middle of the main window.
pub fn window(ctx: &egui::Context, title: &'static str, width: f32) -> egui::Window<'static> {
    let screen = ctx.content_rect();
    let at = egui::pos2((screen.center().x - width / 2.0).max(screen.left() + 40.0), screen.top() + 80.0);
    egui::Window::new(title).default_width(width).default_pos(at).max_height(screen.height() - 100.0)
}

/// Asks where to save something for a tool. In automated tests
/// (`XRB_TEST_SAVE_DIR`), it goes straight into that folder instead.
pub fn ask_save(state: &mut AppState, owner: Owner, purpose: Purpose, title: &str, name: &str, filter: (&str, &[&str])) {
    if let Some(dir) = std::env::var_os("XRB_TEST_SAVE_DIR") {
        state.events.send(crate::events::AppEvent::ToolPicked { owner, purpose, path: PathBuf::from(dir).join(name) });
        return;
    }
    let mut dialog = craft_dialogs::FileDialog::save().title(title).file_name(name).filter(filter.0, filter.1);
    if let Some(dir) = &state.folder {
        dialog = dialog.directory(dir);
    }
    state.dialogs.ask(dialog, crate::state::Asked::Tool { owner, purpose });
}

/// Saves a tool's picture as PNG, or as JPEG when the name ends so.
pub fn save_picture(state: &mut AppState, picture: &RgbImage, path: &Path) {
    let jpeg = path.extension().map(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg")).unwrap_or(false);
    let bytes = if jpeg {
        crate::jpeg::encode(picture, 94, None)
    } else {
        let mut out = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut out, image::ImageFormat::Png).map(|_| out.into_inner()).map_err(|e| e.to_string())
    };
    let line = match bytes.and_then(|b| craft_atomic::atomic_write(path, &b).map_err(|e| e.to_string())) {
        Ok(()) => format!("Saved {}.", path.display()),
        Err(e) => format!("Could not save {}: {e}", path.display()),
    };
    state.log(line);
}

/// A picture as a texture to show.
pub fn texture(ctx: &egui::Context, name: &str, picture: &RgbImage) -> egui::TextureHandle {
    let image = egui::ColorImage::from_rgb([picture.width() as usize, picture.height() as usize], picture.as_raw());
    ctx.load_texture(name, image, egui::TextureOptions::LINEAR)
}

/// Shows a texture as large as fits in `max`, keeping its shape.
pub fn show_texture(ui: &mut egui::Ui, texture: &egui::TextureHandle, max: egui::Vec2) {
    let size = texture.size_vec2();
    let scale = (max.x / size.x).min(max.y / size.y).min(1.0);
    ui.image((texture.id(), size * scale));
}

/// Makes a picture smaller to fit `side` on its long side (never larger).
pub fn shrink(picture: &RgbImage, side: u32) -> RgbImage {
    if picture.width().max(picture.height()) <= side {
        return picture.clone();
    }
    crate::resize::fit(picture, side, crate::resize::Quality::Best)
}

/// The selected photo, or a hint why a tool cannot start.
pub fn photo_or_hint(ui: &mut egui::Ui, state: &AppState) -> Option<PathBuf> {
    let Some(raf) = state.selected.clone() else {
        ui.label(egui::RichText::new("Choose a photo first (Photos, on the left).").weak());
        return None;
    };
    if !state.camera.ready() {
        ui.label(egui::RichText::new("Connect the camera: it develops the pictures.").weak());
        return None;
    }
    Some(raf)
}

/// The recipes a tool works on: those ticked in the Recipe Manager, or a category's.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum RecipeChoice {
    #[default]
    Ticked,
    Category(String),
}

/// A pick-list of where the recipes come from; returns the recipe jobs.
pub fn recipe_choice(ui: &mut egui::Ui, id: &str, state: &AppState, choice: &mut RecipeChoice) -> Vec<RecipeJob> {
    let Ok(library) = &state.recipes.library else { return Vec::new() };
    let shown = match choice {
        RecipeChoice::Ticked => format!("Ticked in the Recipe Manager ({})", state.recipes.selected.len()),
        RecipeChoice::Category(name) => format!("Category: {name}"),
    };
    egui::ComboBox::from_id_salt(id).selected_text(shown).width(260.0).show_ui(ui, |ui| {
        ui.selectable_value(choice, RecipeChoice::Ticked, "Ticked in the Recipe Manager");
        for category in &library.categories {
            ui.selectable_value(choice, RecipeChoice::Category(category.name.clone()), format!("Category: {}", category.name));
        }
        ui.selectable_value(choice, RecipeChoice::Category(xrp_recipes::ALL_RECIPES.to_string()), "Every recipe");
    });
    let entries: Vec<&xrp_recipes::RecipeEntry> = match choice {
        RecipeChoice::Ticked => state.recipes.selected.iter().filter_map(|f| library.find(f)).collect(),
        RecipeChoice::Category(name) => library.recipes_in(name),
    };
    entries
        .into_iter()
        .filter(|e| e.recipe.is_ok())
        .map(|e| RecipeJob { file_name: e.file_name.clone(), name: e.display_name(), settings: e.settings.clone() })
        .collect()
}

/// A recipe job with the selected photo's own exposure added.
pub fn for_photo(state: &AppState, raf: &Path, job: Option<RecipeJob>) -> Option<RecipeJob> {
    state.with_photo_exposure(job, raf)
}

/// A small random number generator, for shuffling (no need for anything stronger).
pub struct Shuffle(u64);

impl Shuffle {
    pub fn new() -> Shuffle {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7);
        Shuffle(seed | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn coin(&mut self) -> bool {
        self.next() & 1 == 1
    }
}
