//! Desktop first-person interaction preferences and transient viewing state.
//! Native mouse capture, dialogs, picking and action permissions remain shared.

use crate::keybinds::{Binding, Input, Mods};
use serde::{Deserialize, Serialize};
use winit::keyboard::KeyCode;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    #[serde(skip)]
    pub(crate) demo_enabled: bool,
    pub windows: bool,
    pub bars: bool,
    pub menus: bool,
    pub notifications: bool,
    pub remember_cursor: bool,
    pub typing_cursor: bool,
    pub lock_view: bool,
    pub use_action: bool,
    pub hint: bool,
    pub hold_seconds: f32,
    pub reach: f32,
    pub freelook: bool,
    pub yaw_limit: f32,
    pub pitch_limit: f32,
    pub smooth_zoom: bool,
    pub zoom_fov: f32,
    pub zoom_seconds: f32,
    pub wheel_step: f32,
    /// Interaction, freelook, jump/up, crouch/down, stand.
    #[serde(deserialize_with = "read_bindings")]
    pub bindings: [Option<Binding>; 5],
}

// Older personal builds saved a sixth (exit) binding. Preserve the other
// overrides when loading that configuration and drop only the removed slot.
fn read_bindings<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<[Option<Binding>; 5], D::Error> {
    let mut saved = Vec::<Option<Binding>>::deserialize(deserializer)?.into_iter();
    Ok(std::array::from_fn(|_| saved.next().flatten()))
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            demo_enabled: false,
            windows: true,
            bars: true,
            menus: true,
            notifications: true,
            remember_cursor: true,
            typing_cursor: true,
            lock_view: true,
            use_action: true,
            hint: true,
            hold_seconds: 0.25,
            reach: 4.5,
            freelook: true,
            yaw_limit: 75.0,
            pitch_limit: 80.0,
            smooth_zoom: true,
            zoom_fov: 35.0,
            zoom_seconds: 0.12,
            wheel_step: 5.0,
            bindings: [KeyCode::KeyE, KeyCode::KeyC, KeyCode::Space, KeyCode::ControlLeft, KeyCode::KeyX]
                .map(|code| Some(Binding::captured(Input::key(code), Mods::default()))),
        }
    }
}

impl Settings {
    pub fn sanitize(&mut self) {
        let d = Self::default();
        let fix = |v: &mut f32, lo: f32, hi: f32, default| {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { default };
        };
        fix(&mut self.hold_seconds, 0.1, 1.0, d.hold_seconds);
        fix(&mut self.reach, 0.5, 10.0, d.reach);
        fix(&mut self.yaw_limit, 1.0, 150.0, d.yaw_limit);
        fix(&mut self.pitch_limit, 1.0, 89.0, d.pitch_limit);
        fix(&mut self.zoom_fov, 10.0, 100.0, d.zoom_fov);
        fix(&mut self.zoom_seconds, 0.0, 1.0, d.zoom_seconds);
        fix(&mut self.wheel_step, 1.0, 15.0, d.wheel_step);
        for slot in 0..self.bindings.len() {
            if self.bindings[slot]
                .as_ref()
                .is_some_and(|b| !matches!(b.input, Input::Key(_)) || b.input == Input::key(KeyCode::Escape))
            {
                self.bindings[slot] = None;
            }
            if self.bindings[slot].is_some() && self.bindings[..slot].contains(&self.bindings[slot]) {
                self.bindings[slot] = None;
            }
        }
    }

    pub fn binding_action(&self, input: &Input, mut mods: Mods) -> Option<usize> {
        if [KeyCode::ControlLeft, KeyCode::ControlRight]
            .iter()
            .any(|&key| input == &Input::key(key))
        {
            mods.ctrl = false;
        }
        if [KeyCode::ShiftLeft, KeyCode::ShiftRight]
            .iter()
            .any(|&key| input == &Input::key(key))
        {
            mods.shift = false;
        }
        if input == &Input::key(KeyCode::AltLeft) {
            return None;
        }
        self.bindings.iter().position(|binding| {
            binding
                .as_ref()
                .is_some_and(|b| b.input == *input && b.ctrl == mods.ctrl && b.alt == mods.alt && b.shift == mods.shift)
        })
    }

    pub fn assign(&mut self, slot: usize, binding: Option<Binding>) {
        if slot >= self.bindings.len() {
            return;
        }
        if binding.is_some() {
            for current in &mut self.bindings {
                if *current == binding {
                    *current = None;
                }
            }
        }
        self.bindings[slot] = binding;
        self.sanitize();
    }
}

#[derive(Clone, Copy)]
pub(super) struct FreeLook {
    pub yaw: f32,
    pub pitch: f32,
    pub heading: f32,
    pub base_pitch: f32,
}

#[derive(Clone, Default)]
pub(super) struct View {
    pub freelook: Option<FreeLook>,
    pub zoom_held: bool,
    wheel: Option<f32>,
    current: Option<f32>,
    velocity: f32,
    normal: f32,
}

impl View {
    pub fn lens(&self) -> Option<f32> {
        self.current
    }

    pub fn wheel(&mut self, clicks: f32, normal: f32, s: &Settings, aspect: f32) {
        if !clicks.is_finite() {
            return;
        }
        let lo = s.zoom_fov.to_radians().min(normal).max(super::mouselook_zoom::min_view(aspect));
        self.wheel = Some((self.wheel.unwrap_or(normal) + clicks * s.wheel_step.to_radians()).clamp(lo, normal.max(lo)));
    }

    pub fn update(&mut self, active: bool, normal: f32, s: &Settings, dt: f32, aspect: f32) {
        if !active || !s.smooth_zoom {
            self.zoom_held = false;
            self.current = None;
            self.wheel = None;
            self.velocity = 0.0;
            return;
        }
        if self.normal != normal {
            self.wheel = None;
            self.normal = normal;
        }
        let lo = super::mouselook_zoom::min_view(aspect);
        let hi = super::mouselook_zoom::max_view(aspect).max(lo);
        let base = self.wheel.unwrap_or(normal).clamp(lo, hi);
        let target = if self.zoom_held {
            s.zoom_fov.to_radians().clamp(lo, base)
        } else {
            base
        };
        let current = self.current.get_or_insert(normal.clamp(lo, hi));
        let dt = if dt.is_finite() { dt.clamp(0.0, 0.2) } else { 0.0 };
        if s.zoom_seconds <= 0.0 {
            *current = target;
            self.velocity = 0.0;
            return;
        }
        // Exact critically damped spring integration; bounded to avoid zoom
        // overshoot on a target reversal or a frame-time spike.
        let omega = 2.0 / s.zoom_seconds;
        let delta = *current - target;
        let c = self.velocity + omega * delta;
        let decay = (-omega * dt).exp();
        let next = target + (delta + c * dt) * decay;
        self.velocity = (self.velocity - omega * c * dt) * decay;
        *current = next.clamp((*current).min(target), (*current).max(target)).clamp(lo, hi);
    }
}

impl super::Camera {
    pub fn interaction_active(&self, s: &super::CameraSettings) -> bool {
        (s.interaction.enabled || s.interaction.demo_enabled)
            && self.mouselook()
            && self.vr_mode.is_none()
            && self.free.is_none()
            && self.flycam.is_none()
            && self.track.is_none()
            && self.fixed_view.is_none()
    }

    pub fn begin_interaction_freelook(&mut self, s: &super::CameraSettings, agent: &crate::agent::AgentState) {
        if self.interaction_active(s) && self.avatar.seat.is_none() {
            self.interaction_view.freelook = Some(FreeLook {
                yaw: 0.0,
                pitch: 0.0,
                heading: agent.yaw,
                base_pitch: agent.pitch,
            });
        }
    }

    pub fn interaction_freelook(&self) -> bool {
        self.interaction_view.freelook.is_some()
    }

    pub fn end_interaction_freelook(&mut self, agent: &mut crate::agent::AgentState) {
        if let Some(look) = self.interaction_view.freelook.take() {
            agent.yaw = look.heading + look.yaw;
            agent.pitch = crate::agent::clamp_pitch(look.base_pitch + look.pitch);
        }
    }

    pub(super) fn interaction_look(&mut self, yaw: f32, pitch: f32) -> bool {
        let Some(look) = self.interaction_view.freelook.as_mut() else {
            return false;
        };
        look.yaw = (look.yaw + yaw).clamp(
            -self.interaction_settings.yaw_limit.to_radians(),
            self.interaction_settings.yaw_limit.to_radians(),
        );
        let limit = self.interaction_settings.pitch_limit.to_radians();
        look.pitch = (look.pitch + pitch).clamp((-limit).max(-1.55 - look.base_pitch), limit.min(1.55 - look.base_pitch));
        true
    }

    pub fn interaction_zoom_button(&mut self, pressed: bool, s: &super::CameraSettings) -> bool {
        if pressed && self.interaction_active(s) && s.interaction.smooth_zoom {
            self.interaction_view.zoom_held = pressed;
            true
        } else if !pressed && self.interaction_view.zoom_held {
            self.interaction_view.zoom_held = false;
            true
        } else {
            false
        }
    }

    pub fn interaction_wheel(&mut self, clicks: f32, s: &super::CameraSettings, aspect: f32) -> bool {
        if !self.interaction_active(s) {
            return false;
        }
        if s.interaction.smooth_zoom {
            self.interaction_view
                .wheel(clicks, self.mouselook_normal_fov(s), &s.interaction, aspect);
            true
        } else {
            s.interaction.lock_view
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fp_interaction_loads_old_six_key_settings_without_the_exit_override() {
        let s = Settings::default();
        let mut saved = serde_json::to_value(&s).unwrap();
        saved["bindings"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::to_value(Binding::captured(Input::key(KeyCode::KeyF), Mods::default())).unwrap());
        let restored: Settings = serde_json::from_value(saved).unwrap();
        assert_eq!(restored.bindings, s.bindings);
        assert_eq!(restored.binding_action(&Input::key(KeyCode::KeyF), Mods::default()), None);
    }
    #[test]
    fn fp_interaction_bindings_are_exclusive_and_left_control_is_a_key() {
        let mut s = Settings::default();
        let mods = Mods {
            ctrl: true,
            ..Default::default()
        };
        assert_eq!(s.binding_action(&Input::key(KeyCode::ControlLeft), mods), Some(3));
        s.assign(0, s.bindings[1].clone());
        assert!(s.bindings[1].is_none());
        assert_eq!(s.binding_action(&Input::key(KeyCode::KeyC), Mods::default()), Some(0));
    }
    #[test]
    fn fp_interaction_zoom_returns_to_wheel_lens_without_overshooting() {
        let s = Settings::default();
        let mut v = View::default();
        let normal = 65.0f32.to_radians();
        v.update(true, normal, &s, 0.016, 1.7);
        v.wheel(-2.0, normal, &s, 1.7);
        for _ in 0..120 {
            v.update(true, normal, &s, 0.016, 1.7);
        }
        let wheel = v.lens().unwrap();
        assert!((wheel.to_degrees() - 55.0).abs() < 0.01);
        v.zoom_held = true;
        for _ in 0..120 {
            v.update(true, normal, &s, 0.016, 1.7);
            assert!(v.lens().unwrap() >= 35.0f32.to_radians());
        }
        v.zoom_held = false;
        for _ in 0..120 {
            v.update(true, normal, &s, 0.016, 1.7);
        }
        assert!((v.lens().unwrap() - wheel).abs() < 1e-5);
        v.update(false, normal, &s, 0.016, 1.7);
        assert!(v.lens().is_none());
    }
}
