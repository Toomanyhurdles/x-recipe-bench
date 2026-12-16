//! Slot sets: the camera's custom slots (C1–C7) saved together under a
//! name ("Summer", "Street", "Night"), and put back on the camera in one
//! go. Each set is a folder of recipe files in `Recipes/Slot sets/`, one
//! per slot, named "C1 …", "C2 …", so they can be looked at and edited
//! like any recipe.

use crate::panels::TextMenu;
use crate::camera_worker::{CameraCommand, RecipeJob};
use crate::state::AppState;
use eframe::egui;
use std::path::{Path, PathBuf};
use xrp_recipes::{Recipe, Settings};

#[derive(Default)]
pub struct SlotSets {
    pub open: bool,
    new_name: String,
    /// The set waiting for "Yes, replace the slots".
    confirm: Option<PathBuf>,
    message: Option<String>,
}

/// The saved sets, by folder.
pub fn sets() -> Vec<PathBuf> {
    let mut sets: Vec<PathBuf> = std::fs::read_dir(crate::paths::slot_sets_folder())
        .map(|e| e.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default();
    sets.sort();
    sets
}

/// The slots of a set: (slot number, recipe name, settings).
pub fn slots_of(set: &Path) -> Vec<(u16, String, Settings)> {
    let mut out: Vec<(u16, String, Settings)> = std::fs::read_dir(set)
        .map(|e| e.flatten().map(|e| e.path()).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|p| xrp_recipes::library::is_importable(p))
        .filter_map(|p| {
            let stem = p.file_stem()?.to_string_lossy().to_string();
            let number: u16 = stem.strip_prefix('C')?.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok()?;
            let recipe = Recipe::parse(&std::fs::read_to_string(&p).ok()?).ok()?;
            let settings = Settings::from_recipe(&recipe);
            Some((number, recipe.name, settings))
        })
        .collect();
    out.sort_by_key(|s| s.0);
    out
}

fn safe(name: &str) -> String {
    name.trim().chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect::<String>().trim_matches(['.', ' ']).to_string()
}

impl SlotSets {
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        super::window(ctx, "Slot sets", 520.0).open(&mut open).show(ctx, |ui| {
            ui.label("Save the camera's custom slots together under a name, and put a saved set back on the camera in one go.");
            ui.separator();
            ui.strong("Save the camera's slots as a set");
            let slots = state.slots.list.clone().unwrap_or_default();
            let readable = slots.iter().any(|s| !s.read.values.is_empty());
            if slots.is_empty() {
                ui.label(egui::RichText::new("Read the slots first (Camera Slots, on the left).").weak());
            } else if !readable {
                ui.label(egui::RichText::new("This camera's slot settings cannot be read over USB, so they cannot be saved as a set.").weak());
            } else {
                ui.horizontal(|ui| {
                    ui.label("Name");
                    ui.add(egui::TextEdit::singleline(&mut self.new_name).hint_text("Summer").desired_width(200.0)).with_text_menu();
                    let ok = !safe(&self.new_name).is_empty();
                    if ui.add_enabled(ok, egui::Button::new(format!("Save {} slots", slots.len()))).clicked() {
                        self.message = Some(self.save(state, &slots));
                    }
                });
            }
            ui.separator();
            ui.strong("Saved sets");
            let all = sets();
            if all.is_empty() {
                ui.label(egui::RichText::new("None yet.").weak());
            }
            for set in all {
                let name = set.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let slots = slots_of(&set);
                ui.label(egui::RichText::new(&name).strong());
                ui.add(egui::Label::new(egui::RichText::new(slots.iter().map(|(n, r, _)| format!("C{n} {r}")).collect::<Vec<_>>().join(" · ")).weak()).wrap());
                ui.horizontal(|ui| {
                    let ready = state.camera.ready() && !state.slots.busy;
                    if ui.add_enabled(ready && !slots.is_empty(), egui::Button::new("Put on the camera…")).on_disabled_hover_text("Connect the camera first.").clicked() {
                        self.confirm = Some(set.clone());
                    }
                    if ui.button("Show the files").clicked() {
                        crate::paths::show_folder(&set);
                    }
                });
                if self.confirm.as_ref() == Some(&set) {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        format!("This replaces {} on the camera. What each slot holds now is saved as a recipe first.", slots.iter().map(|s| format!("C{}", s.0)).collect::<Vec<_>>().join(", ")),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Yes, replace the slots").clicked() {
                            self.send(state, &slots, &name);
                            self.confirm = None;
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm = None;
                        }
                    });
                }
            }
            if let Some(message) = &self.message {
                ui.separator();
                ui.label(message);
            }
        });
        self.open = open;
    }

    fn save(&mut self, state: &mut AppState, slots: &[crate::slots::SlotInfo]) -> String {
        let name = safe(&self.new_name);
        let folder = crate::paths::slot_sets_folder().join(&name);
        if folder.exists() {
            return format!("There is already a set called \"{name}\".");
        }
        if let Err(e) = std::fs::create_dir_all(&folder) {
            return format!("Could not make {}: {e}", folder.display());
        }
        let model = match &state.camera {
            crate::state::CameraStatus::Connected { model, .. } => model.clone(),
            _ => String::new(),
        };
        let mut saved = 0;
        for slot in slots {
            let label = match slot.read.name.trim() {
                "" => format!("C{}", slot.read.number),
                n => n.to_string(),
            };
            let text = Recipe::build(&label, &model, &format!("Slot C{} of the set \"{name}\".", slot.read.number), &slot.settings.to_fields());
            if xrp_recipes::library::write_recipe_file(&folder, &format!("C{} {label}", slot.read.number), &text).is_ok() {
                saved += 1;
            }
        }
        self.new_name.clear();
        let line = format!("Saved {saved} slots as the set \"{name}\".");
        state.log(line.clone());
        line
    }

    fn send(&mut self, state: &mut AppState, slots: &[(u16, String, Settings)], set: &str) {
        let Some(backup_folder) = state.recipes_folder() else { return };
        for (number, name, settings) in slots {
            let job = RecipeJob { file_name: format!("{set} C{number}"), name: name.clone(), settings: settings.clone() };
            state.send_camera(CameraCommand::WriteSlot { number: *number, name: name.clone(), job, backup_folder: backup_folder.clone() });
        }
        state.slots.busy = true;
        let line = format!("Putting the set \"{set}\" on the camera ({} slots)…", slots.len());
        state.log(line.clone());
        self.message = Some(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sets_slots_are_read_by_their_numbers() {
        let dir = std::env::temp_dir().join(format!("xrb-set-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = Settings { film_simulation: Some(0x0B), ..Default::default() };
        for (n, name) in [(2, "Street"), (1, "Warm")] {
            let text = Recipe::build(name, "X-T4", "", &s.to_fields());
            xrp_recipes::library::write_recipe_file(&dir, &format!("C{n} {name}"), &text).unwrap();
        }
        let slots = slots_of(&dir);
        assert_eq!(slots.iter().map(|s| (s.0, s.1.as_str())).collect::<Vec<_>>(), vec![(1, "Warm"), (2, "Street")]);
        assert_eq!(slots[0].2.film_simulation, Some(0x0B));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
