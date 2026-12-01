//! Session-only lamps. Positions use global metres; handles and rendering use
//! the current region's frame. Nothing here creates an object or a net command.

use aurora_render::{LightSource, PointLight};
use glam::{DVec3, Quat, Vec3};

pub type Id = u64;
pub const LIMIT: usize = aurora_render::MAX_POINT_LIGHTS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Pinned,
    Follow,
    Chase,
    Orbit,
}

#[derive(Clone, Copy, Debug)]
pub struct Anchor {
    pub origin: (u32, u32),
    pub position: Vec3,
    pub yaw: f32,
}

impl Anchor {
    pub fn global(self, position: Vec3) -> DVec3 {
        DVec3::new(
            self.origin.0 as f64 + position.x as f64,
            self.origin.1 as f64 + position.y as f64,
            position.z as f64,
        )
    }

    pub fn local(self, position: DVec3) -> Vec3 {
        (position - DVec3::new(self.origin.0 as f64, self.origin.1 as f64, 0.0)).as_vec3()
    }
}

#[derive(Clone, Debug)]
pub struct Light {
    pub id: Id,
    pub enabled: bool,
    pub color: [u8; 4],
    pub intensity: f32,
    pub radius: f32,
    pub falloff: f32,
    pub mode: Mode,
    pub position: DVec3,
    pub offset: Vec3,
    pub rotate_with_avatar: bool,
    pub responsiveness: f32,
    pub orbit_radius: f32,
    pub orbit_height: f32,
    pub orbit_speed: f32,
    pub phase: f32,
    pub active: bool,
}

impl Light {
    fn new(id: Id, anchor: Anchor) -> Self {
        let offset = Vec3::new(1.5, 0.0, 1.2);
        let position = anchor.global(anchor.position + Quat::from_rotation_z(anchor.yaw) * offset);
        Self {
            id,
            enabled: true,
            color: [255; 4],
            intensity: 1.0,
            radius: 5.0,
            falloff: 0.75,
            mode: Mode::Pinned,
            position,
            offset,
            rotate_with_avatar: true,
            responsiveness: 6.0,
            orbit_radius: 1.5,
            orbit_height: 1.2,
            orbit_speed: 45.0,
            phase: anchor.yaw,
            active: false,
        }
    }

    fn basis(&self, anchor: Anchor) -> Quat {
        Quat::from_rotation_z(if self.rotate_with_avatar { anchor.yaw } else { 0.0 })
    }

    /// Adopt a placement without a jump when changing mode, dragging, or typing
    /// coordinates. Orbit retains its phase rather than restarting at +X.
    pub fn place(&mut self, position: Vec3, anchor: Anchor) {
        self.position = anchor.global(position);
        let delta = position - anchor.position;
        self.offset = self.basis(anchor).inverse() * delta;
        self.orbit_radius = delta.truncate().length();
        self.orbit_height = delta.z;
        if self.orbit_radius > 1e-4 {
            self.phase = delta.y.atan2(delta.x);
        }
    }

    pub fn set_mode(&mut self, mode: Mode, anchor: Anchor) {
        self.mode = mode;
        self.place(anchor.local(self.position), anchor);
    }

    fn target(&self, anchor: Anchor) -> DVec3 {
        let offset = match self.mode {
            Mode::Orbit => Vec3::new(
                self.phase.cos() * self.orbit_radius,
                self.phase.sin() * self.orbit_radius,
                self.orbit_height,
            ),
            _ => self.basis(anchor) * self.offset,
        };
        anchor.global(anchor.position + offset)
    }

    fn update(&mut self, anchor: Anchor, dt: f32, snap: bool) {
        if self.mode == Mode::Pinned || dt <= 0.0 {
            return;
        }
        if self.mode == Mode::Orbit {
            self.phase = (self.phase + self.orbit_speed.to_radians() * dt).rem_euclid(std::f32::consts::TAU);
        }
        let target = self.target(anchor);
        self.position = if self.mode == Mode::Chase && !snap {
            self.position.lerp(target, f64::from(1.0 - (-self.responsiveness * dt).exp()))
        } else {
            target
        };
    }

    pub fn render(&self, anchor: Anchor) -> Option<PointLight> {
        let [r, g, b, _] = self.color;
        let linear = egui::Rgba::from(egui::Color32::from_rgb(r, g, b)).to_array();
        let color = Vec3::new(linear[0], linear[1], linear[2]) * self.intensity;
        if !self.enabled || self.intensity < 0.001 || color.length_squared() < 0.001 || self.radius <= 0.0 {
            return None;
        }
        Some(PointLight {
            position: anchor.local(self.position),
            // Same punctual-light units as scene/lights.rs: SL radius and
            // falloff converted to their deferred values, linear PBR intensity.
            radius: (self.radius * 1.5).clamp(0.1, 30.0),
            color: color * 3.25,
            falloff: self.falloff * 0.5,
            projector: None,
            source_radius: 0.0,
            source: LightSource::Client(self.id),
        })
    }
}

#[derive(Default)]
pub struct Lights {
    pub lights: Vec<Light>,
    pub selected: Option<Id>,
    pub held: Option<Id>,
    pub snap: bool,
    next_id: Id,
}

impl Lights {
    pub fn summon(&mut self, anchor: Anchor) -> Option<Id> {
        if self.lights.len() >= LIMIT {
            return None;
        }
        let id = self.next_id.checked_add(1)?;
        self.next_id = id;
        self.lights.push(Light::new(id, anchor));
        self.selected = Some(id);
        Some(id)
    }

    pub fn remove(&mut self, id: Id) {
        self.lights.retain(|light| light.id != id);
        if self.selected == Some(id) {
            self.selected = self.lights.last().map(|light| light.id);
        }
        if self.held == Some(id) {
            self.held = None;
        }
    }

    pub fn clear(&mut self) {
        self.lights.clear();
        self.selected = None;
        self.held = None;
        // IDs are never reused while the renderer may retain shadow history.
    }

    pub fn selected_mut(&mut self) -> Option<&mut Light> {
        let selected = self.selected?;
        self.lights.iter_mut().find(|light| light.id == selected)
    }

    pub fn update(&mut self, anchor: Anchor, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let snap = std::mem::take(&mut self.snap);
        for light in &mut self.lights {
            if Some(light.id) != self.held {
                light.update(anchor, dt.min(0.2), snap);
            }
        }
    }

    pub fn render(&self, anchor: Anchor) -> Vec<PointLight> {
        self.lights.iter().filter_map(|light| light.render(anchor)).collect()
    }

    pub fn note_active(&mut self, rendered: &[PointLight]) {
        for light in &mut self.lights {
            light.active = rendered.iter().any(|render| render.source == LightSource::Client(light.id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anchor() -> Anchor {
        Anchor {
            origin: (1024, 2048),
            position: Vec3::new(10.0, 20.0, 30.0),
            yaw: 0.0,
        }
    }

    #[test]
    fn client_lights_pinned_positions_survive_region_rebasing() {
        let a = anchor();
        let light = Light::new(1, a);
        let b = Anchor {
            origin: (1280, 2048),
            position: a.position - Vec3::X * 256.0,
            ..a
        };
        assert!(
            light
                .render(b)
                .unwrap()
                .position
                .abs_diff_eq(light.render(a).unwrap().position - Vec3::X * 256.0, 1e-5)
        );
    }

    #[test]
    fn client_lights_follow_rotates_offsets_and_mode_changes_keep_placement() {
        let a = anchor();
        let mut light = Light::new(1, a);
        let before = light.position;
        light.set_mode(Mode::Follow, a);
        assert_eq!(light.position, before);
        let b = Anchor {
            yaw: std::f32::consts::FRAC_PI_2,
            ..a
        };
        light.update(b, 0.1, false);
        assert!(b.local(light.position).abs_diff_eq(b.position + Vec3::new(0.0, 1.5, 1.2), 1e-5));
        light.rotate_with_avatar = false;
        light.place(b.position + Vec3::X * 2.0, b);
        light.update(a, 0.1, false);
        assert!(a.local(light.position).abs_diff_eq(a.position + Vec3::X * 2.0, 1e-5));
    }

    #[test]
    fn client_lights_chase_is_frame_rate_independent_and_snaps_on_arrival() {
        let a = anchor();
        let mut once = Light::new(1, a);
        once.set_mode(Mode::Chase, a);
        let mut many = once.clone();
        let b = Anchor {
            position: a.position + Vec3::X * 5.0,
            ..a
        };
        once.update(b, 0.2, false);
        for _ in 0..24 {
            many.update(b, 0.2 / 24.0, false);
        }
        assert!(once.position.abs_diff_eq(many.position, 1e-5));
        assert!(once.position.x < once.target(b).x);
        once.update(b, 0.1, true);
        assert_eq!(once.position, once.target(b));
    }

    #[test]
    fn client_lights_orbit_and_drag_keep_radius_height_and_phase() {
        let a = anchor();
        let mut light = Light::new(1, a);
        light.set_mode(Mode::Orbit, a);
        light.place(a.position + Vec3::new(0.0, 2.0, 3.0), a);
        assert!((light.phase - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        light.orbit_speed = -90.0;
        light.update(a, 0.1, false);
        let delta = a.local(light.position) - a.position;
        assert!((delta.truncate().length() - 2.0).abs() < 1e-5);
        assert!((delta.z - 3.0).abs() < 1e-5);
        assert!(delta.x > 0.0);
    }

    #[test]
    fn client_lights_freeze_drag_lifecycle_and_ids() {
        let a = anchor();
        let mut lights = Lights::default();
        let first = lights.summon(a).unwrap();
        lights.selected_mut().unwrap().set_mode(Mode::Orbit, a);
        let before = lights.lights[0].position;
        lights.snap = true;
        lights.update(a, 0.0);
        assert_eq!(lights.lights[0].position, before);
        assert!(lights.snap, "a frozen or travelling frame cannot consume the arrival snap");
        lights.held = Some(first);
        lights.update(a, 0.1);
        assert_eq!(lights.lights[0].position, before);
        lights.held = None;
        lights.update(a, 0.1);
        assert_ne!(lights.lights[0].position, before);
        lights.clear();
        assert!(lights.summon(a).unwrap() > first);
        for _ in 1..LIMIT {
            assert!(lights.summon(a).is_some());
        }
        assert!(lights.summon(a).is_none());
        lights.remove(lights.selected.unwrap());
        assert_eq!(lights.lights.len(), LIMIT - 1);
    }

    #[test]
    fn client_lights_render_linear_color_and_disable_without_an_object() {
        let a = anchor();
        let mut light = Light::new(1, a);
        light.color = [128, 0, 0, 255];
        let rendered = light.render(a).unwrap();
        assert!(rendered.color.x > 0.69 && rendered.color.x < 0.71);
        assert_eq!(rendered.source, LightSource::Client(1));
        assert_eq!(rendered.source_radius, 0.0);
        light.enabled = false;
        assert!(light.render(a).is_none());
    }
}
