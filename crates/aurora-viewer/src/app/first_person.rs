//! First-person input ownership layered on the existing click/menu tools.
use super::*;
use crate::keybinds::{Binding, Mods};

#[derive(Default)]
pub(super) struct FirstPerson {
    held: [Option<Input>; 5],
    use_since: Option<Instant>,
    pub dial: bool,
    pub menu_pending: bool,
    pick_generation: u64,
    pub saved_cursor: Option<(f32, f32)>,
    typing: bool,
    pub hint: Option<String>,
}

impl App {
    pub(super) fn fp_active(&self) -> bool {
        self.in_world() && self.camera.interaction_active(&self.settings.camera)
    }

    pub(super) fn fp_keep_bars(&self) -> bool {
        if self.fp_active() {
            self.settings.camera.interaction.bars
        } else {
            self.settings.camera.show_interface_in_mouselook
        }
    }

    /// Called before native keys reach egui or global shortcuts. A release is
    /// always owned by its press, even after a mode/focus/modifier change.
    pub(super) fn fp_key(&mut self, input: Input, pressed: bool, repeat: bool, mods: Mods) -> bool {
        if !pressed {
            if let Some(slot) = self.first_person.held.iter().position(|key| key.as_ref() == Some(&input)) {
                self.first_person.held[slot] = None;
                if slot == 0 {
                    let tap = self.first_person.use_since.take().is_some() && !self.first_person.dial;
                    if self.first_person.dial {
                        self.fp_close_dial();
                    } else if tap && self.fp_keyboard_available() {
                        self.fp_pick(false);
                    }
                }
                if slot == 1 {
                    self.camera.end_interaction_freelook(&mut self.world.agent);
                }
                return true;
            }
            return false;
        }
        if !self.fp_keyboard_available() || self.options_ui.capture.is_some() || self.toolbar_ui.shortcut_capturing() {
            return false;
        }
        // Left Ctrl is a held crouch key in this mode. Ctrl+W while crouch
        // walking must remain movement, not the global Close Window shortcut.
        if self.fp_crouch_modifier()
            && [
                Action::Forward,
                Action::Back,
                Action::Left,
                Action::Right,
                Action::StrafeLeft,
                Action::StrafeRight,
            ]
            .into_iter()
            .any(|a| self.settings.keybinds.uses_input(a, &input))
        {
            self.down.insert(input);
            return true;
        }
        let Some(slot) = self.settings.camera.interaction.binding_action(&input, mods) else {
            return false;
        };
        if (slot == 0 && !self.settings.camera.interaction.use_action) || (slot == 1 && !self.settings.camera.interaction.freelook) {
            return false;
        }
        if repeat || self.first_person.held[slot].is_some() {
            return true;
        }
        self.first_person.held[slot] = Some(input);
        match slot {
            0 => self.first_person.use_since = Some(Instant::now()),
            1 if !self.world.agent.is_sitting() => self.camera.begin_interaction_freelook(&self.settings.camera, &self.world.agent),
            4 if self.world.agent.is_sitting() => self.stand_fly_action(ui::stand_fly::Action::Stand),
            _ => {}
        }
        true
    }

    fn fp_keyboard_available(&self) -> bool {
        self.fp_active()
            && self.focused
            && !self.exit_prompt.open
            && !self.avatar_studio.active
            && !self.egui_ctx.egui_wants_keyboard_input()
            && !self.web_has_focus()
            && self.media.focus.is_none()
            && (!egui::Popup::is_any_open(&self.egui_ctx) || self.first_person.dial)
            && (!self.alt_cursor.free() || self.first_person.dial)
            && !self.alt
            && !self.alt_graph
            && !self.build.open
            && !self.left_down
    }

    pub(super) fn fp_movement(&self, input: &mut MoveInput) {
        if !self.fp_active() {
            return;
        }
        // Consume only overridden keys; do not replace other movement bindings.
        let s = &self.settings.camera.interaction;
        let overridden = |action: Action| {
            s.bindings
                .iter()
                .flatten()
                .any(|b| self.down.contains(&b.input) && self.settings.keybinds.uses_input(action, &b.input))
        };
        if overridden(Action::Up) {
            input.up = false;
        }
        if overridden(Action::Down) {
            input.down = false;
        }
        if overridden(Action::StopMoving) {
            input.stop = false;
        }
        if self.fp_keyboard_available() {
            input.up |= self.first_person.held[2].is_some();
            input.down |= self.first_person.held[3].is_some();
        }
    }

    pub(super) fn fp_crouch_modifier(&self) -> bool {
        self.fp_active() && self.first_person.held[3].as_ref() == Some(&Input::key(winit::keyboard::KeyCode::ControlLeft))
    }

    pub(super) fn fp_tick(&mut self) {
        if !self.fp_active() || !self.focused || self.exit_prompt.open {
            self.fp_cancel();
            return;
        }
        if !self.fp_keyboard_available() && !self.first_person.dial {
            self.first_person.use_since = None;
            self.first_person.held = Default::default();
            self.camera.end_interaction_freelook(&mut self.world.agent);
        }
        if self.first_person.use_since.is_some()
            && !self.first_person.dial
            && self.first_person.held[0]
                .as_ref()
                .is_some_and(|key| self.settings.camera.interaction.binding_action(key, self.mods()) != Some(0))
        {
            self.first_person.use_since = None;
        }
        if self
            .first_person
            .use_since
            .is_some_and(|t| t.elapsed().as_secs_f32() >= self.settings.camera.interaction.hold_seconds)
            && !self.first_person.dial
            && self.fp_keyboard_available()
        {
            self.first_person.dial = true;
            self.fp_pick(true);
        }
        if self.first_person.dial && !self.first_person.menu_pending && self.context_menu.is_none() {
            self.first_person.dial = false;
            self.first_person.use_since = None;
        }
    }

    pub(super) fn fp_cancel(&mut self) {
        self.fp_close_dial();
        self.first_person.pick_generation = self.first_person.pick_generation.wrapping_add(1);
        self.first_person.held = Default::default();
        self.first_person.use_since = None;
        self.first_person.typing = false;
        self.first_person.hint = None;
        self.camera.end_interaction_freelook(&mut self.world.agent);
        self.camera.interaction_zoom_button(false, &self.settings.camera);
    }

    pub(super) fn fp_close_dial(&mut self) {
        self.first_person.pick_generation = self.first_person.pick_generation.wrapping_add(1);
        if self.first_person.dial || self.first_person.menu_pending {
            self.context_menu = None;
            self.build.release_menu_selection(&self.world);
        }
        self.first_person.dial = false;
        self.first_person.menu_pending = false;
        self.first_person.use_since = None;
    }

    fn fp_pick(&mut self, menu: bool) {
        if !self.fp_active() || self.clicks.waiting() {
            if menu {
                self.fp_close_dial();
            }
            return;
        }
        let Some(gfx) = &self.gfx else {
            return;
        };
        let (w, h) = gfx.renderer.size();
        let center = (w as f32 * 0.5, h as f32 * 0.5);
        let saved = self.cursor_pos;
        self.cursor_pos = center;
        self.first_person.menu_pending = menu;
        self.first_person.pick_generation = self.first_person.pick_generation.wrapping_add(1);
        self.click(click_pick::Click::FirstPerson {
            menu,
            generation: self.first_person.pick_generation,
        });
        self.cursor_pos = saved;
    }

    /// Use the ordinary GPU-aware selection path; never guess a mesh surface
    /// from its bounding box. Async menu results are ignored after key release.
    pub(super) fn fp_use_pick(&mut self, menu: bool, generation: u64) {
        if generation != self.first_person.pick_generation
            || !self.fp_active()
            || !self.focused
            || self.exit_prompt.open
            || (!menu && (self.egui_ctx.egui_wants_keyboard_input() || self.alt_cursor.free()))
            || (menu && (!self.first_person.dial || !self.first_person.menu_pending))
        {
            return;
        }
        let Some(picked) = self.click_pick() else {
            return;
        };
        let (hit, target) = self.scene.selection_pick(
            &self.world,
            picked.ray,
            picked.depth,
            false,
            false,
            self.settings.camera.interaction.reach,
        );
        let designated = self.designate(crate::scene::drawn::Gesture::Menu, &picked, hit, target);
        let surface = designated.as_ref().map(|d| (d.idx, d.hit.point)).or_else(|| target.zip(hit));
        let Some((idx, point)) = surface else {
            if menu {
                self.fp_close_dial();
            }
            return;
        };
        if point.distance(self.camera.position) > self.settings.camera.interaction.reach || !self.world.rlva_can_designate(idx, Some(point))
        {
            if menu {
                self.fp_close_dial();
            }
            return;
        }
        if menu {
            self.world_menu();
            self.first_person.menu_pending = false;
            self.first_person.use_since = None;
            self.release_cursor(false);
            if let Some(menu) = &self.context_menu {
                let ppp = self.egui_ctx.pixels_per_point();
                self.move_cursor((menu.pos.x * ppp, menu.pos.y * ppp));
            }
        } else if let Some(target) = crate::interaction::target(&self.world, idx, &self.interactions.props) {
            let shown = designated.as_ref().and_then(|d| self.scene.drawn_surface(&self.world, d));
            self.activate_object_action_at(target, idx, point, picked.ray, shown);
            self.release_object_hold();
            self.left_down = false;
        }
    }

    /// A passive text editor only acquires this lease after an explicit click.
    pub(super) fn fp_cursor_lease(&mut self) -> bool {
        if !self.fp_active() {
            self.first_person.typing = false;
            return false;
        }
        let typing = self.settings.camera.interaction.typing_cursor
            && (self.egui_ctx.egui_wants_keyboard_input() || self.web_has_focus() || self.media.focus.is_some());
        self.first_person.typing = typing;
        self.first_person.dial || typing
    }

    pub(super) fn fp_world_focus_click(&mut self) -> bool {
        if !self.fp_active() || self.alt || !self.first_person.typing {
            return false;
        }
        self.egui_ctx.memory_mut(|m| m.stop_text_input());
        self.media.unfocus();
        self.chat_ui.let_keyboard_go();
        self.first_person.typing = false;
        true
    }

    pub(super) fn fp_ui(&self, ctx: &egui::Context, p: &crate::theme::Palette) {
        if !self.fp_active() || !self.settings.camera.interaction.hint || self.alt_cursor.free() {
            return;
        }
        let text = if self.demo && std::env::var("AURORA_DEMO_CAMERA").as_deref() == Ok("interaction-ui") {
            aurora_i18n::tr!("fpi-touch")
        } else {
            self.first_person.hint.as_deref().unwrap_or("")
        };
        if text.is_empty() {
            return;
        }
        let pos = ctx.content_rect().center() + egui::vec2(0.0, 22.0);
        egui::Area::new(egui::Id::unique("fp_action_hint"))
            .fixed_pos(pos)
            .pivot(egui::Align2::CENTER_TOP)
            .interactable(false)
            .show(ctx, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(text).color(p.ink)).wrap_mode(egui::TextWrapMode::Extend));
            });
    }
}

pub(super) fn key_binding(input: Input, mods: Mods) -> Binding {
    let mut binding = Binding::captured(input.clone(), mods);
    // The interaction preset distinguishes Left Ctrl from Right Ctrl; the
    // ordinary shortcut recorder intentionally folds their physical sides.
    binding.input = input;
    binding
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fp_recording_right_control_preserves_left_control_crouch() {
        let mut settings = crate::camera::interaction::Settings::default();
        let ctrl = Mods {
            ctrl: true,
            ..Default::default()
        };
        settings.assign(1, Some(key_binding(Input::key(KeyCode::ControlRight), ctrl)));
        assert_eq!(settings.binding_action(&Input::key(KeyCode::ControlLeft), ctrl), Some(3));
        assert_eq!(settings.binding_action(&Input::key(KeyCode::ControlRight), ctrl), Some(1));
        assert_eq!(settings.binding_action(&Input::key(KeyCode::KeyC), Mods::default()), None);
    }
}
