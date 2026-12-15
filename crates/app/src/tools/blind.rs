//! A blind A/B test: the selected photo is developed with each chosen
//! recipe, then shown two at a time with the names hidden and the sides
//! shuffled. The one picked goes on to the next round, until one is left.

use super::{photo_or_hint, Owner, RecipeChoice, Renders, Shuffle};
use crate::state::AppState;
use eframe::egui;
use image::RgbImage;

#[derive(Default)]
pub struct Blind {
    pub open: bool,
    choice: RecipeChoice,
    names: Vec<String>,
    textures: Vec<Option<egui::TextureHandle>>,
    /// Still in the running, in the order they meet.
    round: Vec<usize>,
    /// Through to the next round.
    next_round: Vec<usize>,
    /// The pair being shown: which entrant is on the left, which on the right.
    pair: Option<(usize, usize)>,
    /// Knocked out, first out first.
    out: Vec<usize>,
    winner: Option<usize>,
    shuffle: Option<Shuffle>,
}

impl Blind {
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState, renders: &mut Renders) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        super::window(ctx, "Blind A/B test", 980.0).open(&mut open).show(ctx, |ui| {
            ui.label("Pick the better of two looks without knowing which recipe is which. The winner of each pair goes on until one is left.");
            let Some(raf) = photo_or_hint(ui, state) else { return };
            let busy = renders.waiting(Owner::Blind) > 0;
            ui.horizontal(|ui| {
                ui.label("Recipes");
                let jobs = super::recipe_choice(ui, "blind_recipes", state, &mut self.choice);
                let ok = (2..=16).contains(&jobs.len()) && !busy;
                let start = ui.add_enabled(ok, egui::Button::new(format!("Start ({} recipes)", jobs.len())));
                if start.on_disabled_hover_text("Choose 2 to 16 recipes.").clicked() {
                    *self = Blind { open: true, choice: self.choice.clone(), ..Default::default() };
                    self.names = jobs.iter().map(|j| j.name.clone()).collect();
                    self.textures = vec![None; jobs.len()];
                    renders.forget(Owner::Blind);
                    for (index, job) in jobs.into_iter().enumerate() {
                        renders.ask(state, Owner::Blind, index, &raf, super::for_photo(state, &raf, Some(job)), false);
                    }
                }
                if busy {
                    ui.spinner();
                    ui.label(format!("{} of {} developed…", self.textures.iter().filter(|t| t.is_some()).count(), self.textures.len()));
                }
            });
            ui.separator();
            if let Some(winner) = self.winner {
                ui.heading(format!("Your pick: {}", self.names[winner]));
                if let Some(t) = &self.textures[winner] {
                    super::show_texture(ui, t, egui::vec2(ui.available_width(), 380.0));
                }
                ui.label("Knocked out, in order:");
                for (place, index) in self.out.iter().rev().enumerate() {
                    ui.label(format!("{}. {}", place + 2, self.names[*index]));
                }
                return;
            }
            if self.pair.is_none() && !self.textures.is_empty() && self.textures.iter().all(|t| t.is_some()) {
                self.start_rounds();
            }
            if let Some((a, b)) = self.pair {
                let left = self.round.len() + self.next_round.len() + 2;
                ui.label(format!("Which looks better? ({left} still in)"));
                let width = (ui.available_width() - 20.0) / 2.0;
                let mut picked = None;
                ui.horizontal(|ui| {
                    for (side, index) in [("A", a), ("B", b)] {
                        ui.vertical(|ui| {
                            if let Some(t) = &self.textures[index] {
                                let size = t.size_vec2();
                                let scale = (width / size.x).min(420.0 / size.y);
                                let response = ui.add(egui::Image::new((t.id(), size * scale)).sense(egui::Sense::click()));
                                if response.on_hover_text(format!("Pick {side}")).clicked() {
                                    picked = Some(index);
                                }
                            }
                            if ui.button(format!("{side} is better")).clicked() {
                                picked = Some(index);
                            }
                        });
                    }
                });
                if let Some(index) = picked {
                    let loser = if index == a { b } else { a };
                    self.out.push(loser);
                    self.next_round.push(index);
                    self.next_pair();
                }
            }
        });
        self.open = open;
    }

    fn start_rounds(&mut self) {
        let mut shuffle = Shuffle::new();
        let mut order: Vec<usize> = (0..self.names.len()).collect();
        for i in (1..order.len()).rev() {
            let j = (shuffle.next() % (i as u64 + 1)) as usize;
            order.swap(i, j);
        }
        self.shuffle = Some(shuffle);
        self.round = order;
        self.next_pair();
    }

    fn next_pair(&mut self) {
        if self.round.len() < 2 {
            // An odd one out goes through unopposed.
            self.next_round.append(&mut self.round);
            if self.next_round.len() == 1 {
                self.winner = self.next_round.pop();
                self.pair = None;
                return;
            }
            self.round = std::mem::take(&mut self.next_round);
        }
        let (a, b) = (self.round.remove(0), self.round.remove(0));
        let swap = self.shuffle.as_mut().map(|s| s.coin()).unwrap_or(false);
        self.pair = Some(if swap { (b, a) } else { (a, b) });
    }

    pub fn received(&mut self, ctx: &egui::Context, index: usize, result: Result<RgbImage, String>) {
        if let (Some(slot), Ok(picture)) = (self.textures.get_mut(index), result) {
            *slot = Some(super::texture(ctx, &format!("blind {index}"), &super::shrink(&picture, 1200)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_knockout_ends_with_one_winner() {
        let mut blind = Blind { names: (0..5).map(|i| format!("R{i}")).collect(), ..Default::default() };
        blind.start_rounds();
        let mut picks = 0;
        while let Some((a, _)) = blind.pair {
            // Always prefer the lower-numbered recipe.
            let (x, y) = blind.pair.unwrap();
            let pick = x.min(y);
            let loser = if pick == a { blind.pair.unwrap().1 } else { a };
            blind.out.push(loser);
            blind.next_round.push(pick);
            blind.next_pair();
            picks += 1;
        }
        assert_eq!(blind.winner, Some(0));
        assert_eq!(picks, 4, "five recipes need four picks");
        assert_eq!(blind.out.len(), 4);
    }
}
