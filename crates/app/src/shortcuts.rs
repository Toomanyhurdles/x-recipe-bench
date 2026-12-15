//! Keyboard shortcuts, with craft-keymap: the list of commands with their
//! usual keys, the user's changes (kept in the settings), the Keyboard
//! Shortcuts window for changing them, and turning key presses into
//! commands each frame.
//!
//! Arrow keys (moving through the photos), Ctrl+Z / Ctrl+Y in the Editor
//! and Ctrl + / − / 0 for the interface size stay fixed.

use craft_keymap::{Active, Bindable, Binding, CommandRef, Keymap, Overrides, Scope, Scopes};
use eframe::egui;

/// What a shortcut does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Stars(u8),
    Label(usize),
    Reject,
    ExportMark,
    ExposureUp,
    ExposureDown,
    Peek,
    Zebras,
    CameraJpeg,
    Crop,
    Histogram,
    Recipe(u8),
    Develop,
}

fn catalog() -> Vec<Bindable> {
    let key = |text: &str| Binding::parse(text).expect("a valid default shortcut");
    let app = Scope::app;
    let mut list = Vec::new();
    for n in 0..=5u8 {
        let label = if n == 0 { "No stars".to_string() } else { format!("{n} stars") };
        list.push(Bindable::new(CommandRef::new(format!("photo.stars{n}")), label, app()).with_path(vec!["Photo".into(), "Stars".into()]).with_default(key(&n.to_string())));
    }
    for (i, label) in crate::photo::Label::ALL.iter().enumerate() {
        list.push(
            Bindable::new(CommandRef::new(format!("photo.label{i}")), format!("{} label", label.name()), app())
                .with_path(vec!["Photo".into(), "Colour label".into()])
                .with_default(key(&format!("F{}", i + 6))),
        );
    }
    let photo = |id: &str, label: &str, default: &str| {
        Bindable::new(id, label, Scope::app()).with_path(vec!["Photo".into(), label.into()]).with_default(Binding::parse(default).expect("a valid default shortcut"))
    };
    list.push(photo("photo.reject", "Reject", "X"));
    list.push(photo("photo.export", "Mark for export", "E"));
    list.push(photo("photo.exposure_up", "Exposure +⅓", "]"));
    list.push(photo("photo.exposure_down", "Exposure −⅓", "["));
    list.push(photo("photo.crop", "Crop and straighten", "C"));
    list.push(photo("photo.develop", "Develop", "D"));
    let view = |id: &str, label: &str, default: &str| {
        Bindable::new(id, label, Scope::app()).with_path(vec!["View".into(), label.into()]).with_default(Binding::parse(default).expect("a valid default shortcut"))
    };
    list.push(view("view.peek", "Peek at the original (hold)", "\\"));
    list.push(view("view.zebras", "Clipping marks", "Z"));
    list.push(view("view.camera_jpeg", "Camera JPEG as the original", "J"));
    list.push(view("view.histogram", "Histogram", "H"));
    for n in 1..=9u8 {
        list.push(
            Bindable::new(CommandRef::new(format!("recipe.hotkey{n}")), format!("Recipe on key {n}"), app())
                .with_path(vec!["Recipes".into(), format!("Recipe on key {n}")])
                .with_default(key(&format!("Ctrl+{n}"))),
        );
    }
    list
}

fn command_of(id: &str) -> Option<Command> {
    if let Some(n) = id.strip_prefix("photo.stars") {
        return n.parse().ok().map(Command::Stars);
    }
    if let Some(n) = id.strip_prefix("photo.label") {
        return n.parse().ok().map(Command::Label);
    }
    if let Some(n) = id.strip_prefix("recipe.hotkey") {
        return n.parse().ok().map(Command::Recipe);
    }
    Some(match id {
        "photo.reject" => Command::Reject,
        "photo.export" => Command::ExportMark,
        "photo.exposure_up" => Command::ExposureUp,
        "photo.exposure_down" => Command::ExposureDown,
        "photo.crop" => Command::Crop,
        "photo.develop" => Command::Develop,
        "view.peek" => Command::Peek,
        "view.zebras" => Command::Zebras,
        "view.camera_jpeg" => Command::CameraJpeg,
        "view.histogram" => Command::Histogram,
        _ => return None,
    })
}

pub struct Shortcuts {
    pub keymap: Keymap,
    dispatcher: craft_keymap::egui::Dispatcher,
    /// The Keyboard Shortcuts window, while it is open.
    pub dialog: Option<craft_keymap::ui::DialogState>,
    /// The key being held for "peek", until it is let go.
    peek_key: Option<egui::Key>,
}

impl Shortcuts {
    pub fn new(overrides: Overrides, ctx: &egui::Context) -> Shortcuts {
        let platform = craft_keymap::egui::platform(ctx);
        let keymap = Keymap::new(catalog(), Scopes::new(), platform).with_overrides(overrides);
        Shortcuts { keymap, dispatcher: craft_keymap::egui::Dispatcher::new(), dialog: None, peek_key: None }
    }

    /// The user's changes, for the settings.
    pub fn overrides(&self) -> Overrides {
        self.keymap.overrides().clone()
    }

    /// The commands pressed this frame. Nothing while text is being typed
    /// or the shortcuts window is open. `peek` is true while the peek key is held.
    pub fn commands(&mut self, ctx: &egui::Context) -> (Vec<Command>, bool) {
        if self.dialog.is_some() {
            return (Vec::new(), false);
        }
        let typing = ctx.egui_wants_keyboard_input();
        let active = Active { panel: None, contexts: &[], typing };
        let hits = ctx.input_mut(|input| self.dispatcher.dispatch(input, &self.keymap, &active));
        let mut commands = Vec::new();
        for hit in hits {
            if let Some(command) = command_of(&hit.command.key()) {
                if command == Command::Peek {
                    self.peek_key = Some(hit.trigger.chord.key.to_egui());
                }
                commands.push(command);
            }
        }
        let held = self.peek_key.is_some_and(|key| ctx.input(|i| i.key_down(key)));
        if !held {
            self.peek_key = None;
        }
        (commands, held)
    }

    /// The text of the first key for a command, for hints ("Ctrl+3").
    pub fn key_text(&self, id: &str) -> String {
        let platform = self.keymap.platform();
        self.keymap.bindings(&CommandRef::new(id)).first().map(|b| b.trigger.display(platform)).unwrap_or_default()
    }

    /// Shows the Keyboard Shortcuts window while it is open. Returns true
    /// when it closed with OK (the overrides should be saved).
    pub fn show_dialog(&mut self, ctx: &egui::Context) -> bool {
        let Some(state) = &mut self.dialog else { return false };
        let outcome = craft_keymap::ui::ShortcutsDialog::new(&mut self.keymap, &craft_keymap::ui::English).show(ctx, state);
        let saved = matches!(outcome, Some(craft_keymap::ui::Outcome::Ok));
        if !state.is_open() {
            self.dialog = None;
        }
        saved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_shortcut_parses_and_maps_to_a_command() {
        let list = catalog();
        assert!(list.len() > 25);
        for b in &list {
            assert!(command_of(&b.command.key()).is_some(), "{}", b.command.key());
        }
        let keymap = Keymap::new(list, Scopes::new(), craft_keymap::Platform::Linux);
        assert!(keymap.problems().is_empty());
    }
}
