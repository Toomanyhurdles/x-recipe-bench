//! Exports that were asked for and have not finished, kept in a file so a
//! batch cut short (the app closed, the camera unplugged) can be resumed.
//! Each export is listed when queued and removed when its file is written
//! or it fails; whatever is left when the app opens again is offered in
//! the Batch export window.

use crate::camera_worker::RecipeJob;
use crate::export::{ExportOptions, Finish, Meta};
use crate::orientation::Orientation;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const FILE: &str = "unfinished exports.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub raf: PathBuf,
    pub dest: PathBuf,
    /// The look: recipe file name, name, and its settings as FP1 fields.
    pub recipe: Option<(String, String, Vec<(String, String)>)>,
    pub orientation: Orientation,
    pub crop: Option<crate::photo::Crop>,
    pub border: crate::border::Border,
    pub options: ExportOptions,
    pub artist: String,
    pub copyright: String,
    pub stars: u8,
    pub label: Option<crate::photo::Label>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Unfinished {
    pub entries: Vec<Entry>,
}

fn path() -> PathBuf {
    crate::paths::config_dir().join(FILE)
}

impl Unfinished {
    pub fn load() -> Unfinished {
        std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let path = path();
        if self.entries.is_empty() {
            let _ = std::fs::remove_file(&path);
            return;
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_vec_pretty(self) {
            let _ = craft_atomic::atomic_write(&path, &text);
        }
    }

    pub fn add(&mut self, raf: &Path, recipe: &Option<RecipeJob>, dest: &Path, finish: &Finish) {
        self.entries.retain(|e| e.dest != dest);
        self.entries.push(Entry {
            raf: raf.to_path_buf(),
            dest: dest.to_path_buf(),
            recipe: recipe.as_ref().map(|j| (j.file_name.clone(), j.name.clone(), j.settings.to_fields())),
            orientation: finish.orientation,
            crop: finish.crop,
            border: finish.border,
            options: finish.options.clone(),
            artist: finish.meta.artist.clone(),
            copyright: finish.meta.copyright.clone(),
            stars: finish.meta.stars,
            label: finish.meta.label,
        });
    }

    /// Takes an export off the list (it finished or failed).
    pub fn done(dest: &Path) {
        let mut list = Unfinished::load();
        let before = list.entries.len();
        list.entries.retain(|e| e.dest != dest);
        if list.entries.len() != before {
            list.save();
        }
    }

    /// Takes off every export of `raf` with this look (a failure is only
    /// known by photo and look, not by file).
    pub fn failed(raf: &Path, recipe: Option<&str>) {
        let mut list = Unfinished::load();
        let before = list.entries.len();
        list.entries.retain(|e| !(e.raf == raf && e.recipe.as_ref().map(|r| r.0.as_str()) == recipe));
        if list.entries.len() != before {
            list.save();
        }
    }

    pub fn clear() {
        Unfinished::default().save();
    }
}

impl Entry {
    /// The export again: photo, look, file and finishing.
    pub fn command(&self) -> crate::camera_worker::CameraCommand {
        let recipe = self.recipe.as_ref().map(|(file_name, name, fields)| {
            let text = xrp_recipes::Recipe::build(name, "", "", fields);
            let settings = xrp_recipes::Recipe::parse(&text).map(|r| xrp_recipes::Settings::from_recipe(&r)).unwrap_or_default();
            RecipeJob { file_name: file_name.clone(), name: name.clone(), settings }
        });
        let finish = Finish {
            orientation: self.orientation,
            crop: self.crop,
            border: self.border,
            options: self.options.clone(),
            meta: Meta { artist: self.artist.clone(), copyright: self.copyright.clone(), recipe: None, stars: self.stars, label: self.label },
        };
        crate::camera_worker::CameraCommand::Export { raf: self.raf.clone(), recipe, dest: self.dest.clone(), finish }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_round_trips_into_the_same_export() {
        let mut s = xrp_recipes::Settings::default();
        s.film_simulation = Some(0x0B);
        s.highlight = Some(-15);
        let job = Some(RecipeJob { file_name: "A.FP1".into(), name: "A".into(), settings: s.clone() });
        let finish = Finish {
            orientation: Orientation::default().rotated_cw(),
            crop: None,
            border: Default::default(),
            options: Default::default(),
            meta: Meta { stars: 3, ..Default::default() },
        };
        let mut list = Unfinished::default();
        list.add(Path::new("/p/a.RAF"), &job, Path::new("/out/a.jpg"), &finish);
        let text = serde_json::to_string(&list).unwrap();
        let back: Unfinished = serde_json::from_str(&text).unwrap();
        match back.entries[0].command() {
            crate::camera_worker::CameraCommand::Export { recipe, finish: f, .. } => {
                assert_eq!(recipe.unwrap().settings.highlight, Some(-15));
                assert_eq!(f.orientation, finish.orientation);
                assert_eq!(f.meta.stars, 3);
            }
            _ => panic!("not an export"),
        }
    }
}
