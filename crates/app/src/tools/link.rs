//! Recipe from a link: paste the address of a recipe page; the app fetches
//! the page, reads the recipe's settings from its text (see the recipes
//! crate's `link` and `text_import`), and shows them before anything is
//! saved. The page is fetched only when "Read the page" is pressed, and
//! only from the address given.

use crate::panels::TextMenu;
use crate::events::AppEvent;
use crate::state::AppState;
use eframe::egui;
use xrp_recipes::link::FromPage;

/// The most of a page that is read.
const MOST_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Default)]
pub struct Link {
    pub open: bool,
    url: String,
    fetching: bool,
    page: Option<FromPage>,
    name: String,
    message: Option<String>,
}

/// Fetches a page in the background and reports it as an event.
fn fetch(url: String, events: crate::events::EventSender) {
    std::thread::spawn(move || {
        let result = (|| -> Result<String, String> {
            let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(20)).build();
            let response = agent
                .get(&url)
                .set("User-Agent", concat!("X Recipe Bench/", env!("CARGO_PKG_VERSION")))
                .call()
                .map_err(|e| format!("could not fetch the page ({e})"))?;
            let mut body = String::new();
            use std::io::Read;
            response.into_reader().take(MOST_BYTES).read_to_string(&mut body).map_err(|e| format!("could not read the page ({e})"))?;
            Ok(body)
        })();
        events.send(AppEvent::PageFetched { url, result });
    });
}

impl Link {
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        super::window(ctx, "Recipe from a link", 560.0).open(&mut open).show(ctx, |ui| {
            ui.label("Paste the address of a web page with a recipe on it (for example a Fuji X Weekly recipe). The settings are read from the page's text; check them before adding the recipe.");
            ui.horizontal(|ui| {
                ui.label("Address");
                let edit = ui.add(egui::TextEdit::singleline(&mut self.url).desired_width(360.0).hint_text("https://…")).with_text_menu();
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let ok = self.url.trim().starts_with("http") && !self.fetching;
                if ui.add_enabled(ok, egui::Button::new("Read the page")).clicked() || (enter && ok) {
                    self.fetching = true;
                    self.page = None;
                    self.message = None;
                    fetch(self.url.trim().to_string(), state.events.clone());
                }
                if self.fetching {
                    ui.spinner();
                }
            });
            if let Some(message) = &self.message {
                ui.colored_label(ui.visuals().warn_fg_color, message);
            }
            let Some(page) = &self.page else { return };
            ui.separator();
            if page.imported.understood == 0 {
                ui.label("No recipe settings were found on that page.");
                return;
            }
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut self.name).with_text_menu();
            });
            egui::Grid::new("link_settings").striped(true).show(ui, |ui| {
                for (label, value) in page.imported.settings.summary() {
                    ui.label(label);
                    ui.label(value);
                    ui.end_row();
                }
            });
            if !page.imported.skipped.is_empty() {
                ui.collapsing(format!("{} lines not understood", page.imported.skipped.len()), |ui| {
                    for line in page.imported.skipped.iter().take(30) {
                        ui.label(egui::RichText::new(line).weak());
                    }
                });
            }
            if ui.button("Add to my recipes").clicked() {
                let description = format!("From {}", self.url.trim());
                let text = xrp_recipes::Recipe::build(&self.name, "", &description, &page.imported.settings.to_fields());
                let line = match state.recipes.library.as_mut().map_err(|e| e.clone()).and_then(|l| l.create(&self.name, &text)) {
                    Ok(file) => format!("Added the recipe {file}."),
                    Err(e) => format!("Could not add the recipe: {e}"),
                };
                state.log(line.clone());
                self.message = Some(line);
            }
        });
        self.open = open;
    }

    /// The fetched page (or why it could not be).
    pub fn fetched(&mut self, url: String, result: Result<String, String>) {
        if url != self.url.trim() {
            return;
        }
        self.fetching = false;
        match result {
            Ok(html) => {
                let page = xrp_recipes::link::read(&html);
                self.name = page.name.clone();
                self.page = Some(page);
            }
            Err(e) => self.message = Some(format!("The page {e}.")),
        }
    }
}
