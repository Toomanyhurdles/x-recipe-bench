//! Import from a memory card: while switched on, the app looks every few
//! seconds for a memory card (a mounted disk with a DCIM folder) holding
//! RAW photos it has not imported before, and offers to copy them into a
//! folder. After copying it opens that folder, and can develop the new
//! photos with the highlighted copy's look straight away.
//!
//! Photos are remembered by name and size, so a card can stay in the
//! reader without being offered again. Nothing on the card is changed.

use crate::state::AppState;
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CardImportSettings {
    pub enabled: bool,
    /// Where photos are copied to.
    pub dest: Option<PathBuf>,
    /// Into a folder for the day they were copied (2026-12-15).
    pub by_date: bool,
    /// Develop the new photos with the highlighted look after copying.
    pub develop_after: bool,
    /// Photos already imported, as "name size".
    pub known: BTreeSet<String>,
}

impl Default for CardImportSettings {
    fn default() -> Self {
        CardImportSettings { enabled: false, dest: None, by_date: true, develop_after: false, known: BTreeSet::new() }
    }
}

/// The places where desktops put memory cards.
fn mount_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if cfg!(target_os = "windows") {
        for letter in b'D'..=b'Z' {
            roots.push(PathBuf::from(format!("{}:\\", letter as char)));
        }
        return roots;
    }
    if cfg!(target_os = "macos") {
        roots.push(PathBuf::from("/Volumes"));
        return roots;
    }
    let user = std::env::var("USER").unwrap_or_default();
    for base in ["/media", "/run/media"] {
        roots.push(Path::new(base).join(&user));
    }
    if let Some(dir) = std::env::var_os("XRB_TEST_CARDS") {
        roots.insert(0, PathBuf::from(dir));
    }
    roots
}

/// Cards: mounted disks with a DCIM folder.
fn cards() -> Vec<PathBuf> {
    let mut found = Vec::new();
    for root in mount_roots() {
        if root.join("DCIM").is_dir() {
            found.push(root.clone());
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                if entry.path().join("DCIM").is_dir() {
                    found.push(entry.path());
                }
            }
        }
    }
    found
}

/// The RAW photos on a card, with their sizes.
fn raws_on(card: &Path) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let Ok(folders) = std::fs::read_dir(card.join("DCIM")) else { return out };
    for folder in folders.flatten() {
        let Ok(files) = std::fs::read_dir(folder.path()) else { continue };
        for file in files.flatten() {
            let path = file.path();
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("raf")) {
                let size = file.metadata().map(|m| m.len()).unwrap_or(0);
                out.push((path, size));
            }
        }
    }
    out.sort();
    out
}

fn key(path: &Path, size: u64) -> String {
    format!("{} {size}", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())
}

/// Today's date as "2026-12-15", from the system clock (UTC).
fn today() -> String {
    let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() / 86_400).unwrap_or(0) as i64;
    // Civil date from days since 1970 (Howard Hinnant's method).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

/// A copy in progress: how many are done, and at the end the copied files.
enum Progress {
    Copied(usize),
    Done { copied: Vec<PathBuf>, problems: Vec<String> },
}

#[derive(Default)]
pub struct CardImport {
    pub settings_open: bool,
    last_look: Option<Instant>,
    /// A card with new photos, waiting for an answer.
    offer: Option<(PathBuf, Vec<(PathBuf, u64)>)>,
    /// Cards the user said "not now" to, until they are taken out.
    declined: BTreeSet<PathBuf>,
    copying: Option<(Receiver<Progress>, usize, usize)>,
}

impl CardImport {
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) {
        self.look_for_cards(ctx, state);
        self.follow_copy(ctx, state);
        self.offer_window(ctx, state);
        if self.settings_open {
            let mut open = true;
            super::window(ctx, "Import from memory card", 460.0).open(&mut open).show(ctx, |ui| {
                let s = &mut state.card_import;
                ui.label("While this is on, the app watches for memory cards with new RAW photos and offers to copy them.");
                ui.checkbox(&mut s.enabled, "Watch for memory cards");
                ui.horizontal(|ui| {
                    ui.label("Copy to");
                    ui.label(s.dest.as_ref().map(|d| d.display().to_string()).unwrap_or_else(|| "(choose a folder)".into()));
                });
                let choose = ui.button("Choose folder…").clicked();
                let s = &mut state.card_import;
                ui.checkbox(&mut s.by_date, "Into a folder for each day");
                ui.checkbox(&mut s.develop_after, "Develop the new photos with the highlighted look afterwards")
                    .on_hover_text("Needs the camera connected; the JPEGs go into a \"Developed\" folder beside the photos.");
                ui.label(egui::RichText::new(format!("{} photos remembered as imported.", s.known.len())).weak());
                if ui.button("Forget them").on_hover_text("Offer every photo on a card again.").clicked() {
                    s.known.clear();
                    self.declined.clear();
                }
                if choose {
                    state.dialogs.ask(
                        craft_dialogs::FileDialog::folder().title("Folder for photos from memory cards"),
                        crate::state::Asked::Tool { owner: super::Owner::CardImport, purpose: super::Purpose::ChooseFolder },
                    );
                }
            });
            self.settings_open = open;
        }
    }

    pub fn folder_picked(&mut self, state: &mut AppState, path: PathBuf) {
        state.card_import.dest = Some(path);
    }

    fn look_for_cards(&mut self, ctx: &egui::Context, state: &mut AppState) {
        if !state.card_import.enabled {
            return;
        }
        ctx.request_repaint_after(Duration::from_secs(3));
        if self.last_look.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) || self.offer.is_some() || self.copying.is_some() {
            return;
        }
        self.last_look = Some(Instant::now());
        let present = cards();
        // A card taken out may be offered again when it comes back.
        self.declined.retain(|c| present.contains(c));
        for card in present {
            if self.declined.contains(&card) {
                continue;
            }
            let new: Vec<(PathBuf, u64)> = raws_on(&card).into_iter().filter(|(p, s)| !state.card_import.known.contains(&key(p, *s))).collect();
            if !new.is_empty() {
                self.offer = Some((card, new));
                return;
            }
        }
    }

    fn offer_window(&mut self, ctx: &egui::Context, state: &mut AppState) {
        let Some((card, new)) = self.offer.clone() else { return };
        let mut answer = None;
        egui::Window::new("New photos on a memory card").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).show(ctx, |ui| {
            ui.label(format!("{} new RAW photos on {}.", new.len(), card.display()));
            match &state.card_import.dest {
                Some(dest) => ui.label(format!("Copy them to {}?", dest.display())),
                None => ui.label("Choose a folder to copy them to in Tools → Import from memory card."),
            };
            ui.horizontal(|ui| {
                if ui.add_enabled(state.card_import.dest.is_some(), egui::Button::new("Copy them")).clicked() {
                    answer = Some(true);
                }
                if ui.button("Not now").on_hover_text("Asks again when the card is put back in.").clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => {
                self.offer = None;
                self.start_copy(ctx, state, new);
            }
            Some(false) => {
                self.offer = None;
                self.declined.insert(card);
            }
            None => {}
        }
    }

    fn start_copy(&mut self, ctx: &egui::Context, state: &mut AppState, files: Vec<(PathBuf, u64)>) {
        let Some(mut dest) = state.card_import.dest.clone() else { return };
        if state.card_import.by_date {
            dest = dest.join(today());
        }
        for (path, size) in &files {
            state.card_import.known.insert(key(path, *size));
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let total = files.len();
        let ctx = ctx.clone();
        state.log(format!("Copying {total} photos from the memory card to {}…", dest.display()));
        std::thread::spawn(move || {
            let (mut copied, mut problems) = (Vec::new(), Vec::new());
            if let Err(e) = std::fs::create_dir_all(&dest) {
                problems.push(format!("Could not make {}: {e}", dest.display()));
            }
            for (i, (path, _)) in files.iter().enumerate() {
                let target = dest.join(path.file_name().unwrap_or_default());
                if target.exists() {
                    problems.push(format!("{} was already there; left alone.", target.display()));
                } else {
                    match std::fs::copy(path, &target) {
                        Ok(_) => copied.push(target),
                        Err(e) => problems.push(format!("Could not copy {}: {e}", path.display())),
                    }
                }
                let _ = tx.send(Progress::Copied(i + 1));
                ctx.request_repaint();
            }
            let _ = tx.send(Progress::Done { copied, problems });
            ctx.request_repaint();
        });
        self.copying = Some((rx, 0, total));
    }

    fn follow_copy(&mut self, ctx: &egui::Context, state: &mut AppState) {
        let Some((rx, done, total)) = &mut self.copying else { return };
        let mut finished = None;
        while let Ok(progress) = rx.try_recv() {
            match progress {
                Progress::Copied(n) => *done = n,
                Progress::Done { copied, problems } => finished = Some((copied, problems)),
            }
        }
        let (done, total) = (*done, *total);
        egui::Area::new(egui::Id::unique("card_import_progress")).anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -16.0)).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!("Copying photos from the card: {done} of {total}"));
                });
            });
        });
        let Some((copied, problems)) = finished else { return };
        self.copying = None;
        for p in problems {
            state.log(p);
        }
        state.log(format!("Copied {} photos from the memory card.", copied.len()));
        let Some(folder) = copied.first().and_then(|f| f.parent()).map(Path::to_path_buf) else { return };
        state.open_folder(folder.clone());
        if state.card_import.develop_after {
            if state.camera.ready() {
                let look = state.active_job();
                state.queue_exports(&copied, &[look], &folder.join("Developed"));
            } else {
                state.log("The new photos were not developed: the camera is not connected.");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todays_date_looks_like_a_date() {
        let d = today();
        assert_eq!(d.len(), 10);
        assert!(d.starts_with("20"));
    }

    #[test]
    fn a_card_and_its_raws_are_found() {
        let root = std::env::temp_dir().join(format!("xrb-cards-{}", std::process::id()));
        let card = root.join("CARD");
        std::fs::create_dir_all(card.join("DCIM").join("100_FUJI")).unwrap();
        std::fs::write(card.join("DCIM").join("100_FUJI").join("DSCF0001.RAF"), b"x").unwrap();
        std::fs::write(card.join("DCIM").join("100_FUJI").join("DSCF0001.JPG"), b"x").unwrap();
        let raws = raws_on(&card);
        assert_eq!(raws.len(), 1);
        assert_eq!(key(&raws[0].0, raws[0].1), "DSCF0001.RAF 1");
        let _ = std::fs::remove_dir_all(&root);
    }
}
