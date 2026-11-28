//! Optional desktop first-person comfort, layered on the native camera.
//! The Legacy Viewer separates eye placement from mouse aim in
//! LLAgentCamera::calcCameraPositionTargetGlobal / calcFocusPositionTargetGlobal
//! (indra/newview/llagentcamera.cpp). Stabilization and bounded look are Aurora's.

use super::{Camera, CameraSettings, FrameInput, interpolant};
use crate::agent::AgentState;
use crate::world::World;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub animated_eyes: bool,
    /// Seconds; only avatar-local animation is filtered, never locomotion.
    pub half_life: f32,
    /// Fraction of high-frequency motion retained (0 stable, 1 raw).
    pub motion: f32,
    pub forward: f32,
    pub left: f32,
    pub up: f32,
    /// Additional horizontal clearance while looking down, never a pitch limit.
    pub neck_clearance: f32,
    /// Zero inherits the ordinary lens; otherwise vertical degrees.
    pub fov: f32,
    pub near: f32,
    pub collisions: bool,
    pub clearance: f32,
    pub recovery: f32,
    pub body_follow: bool,
    pub turn_start: f32,
    pub turn_stop: f32,
    /// Degrees per second.
    pub turn_speed: f32,
    pub hold_body: bool,
    pub seated_limits: bool,
    pub look_left: f32,
    pub look_right: f32,
    pub look_up: f32,
    pub look_down: f32,
    pub level_horizon: bool,
    pub hide_head: bool,
    /// Local inventory-item identity; no asset IDs or shared object mutations.
    pub attachments: BTreeMap<Uuid, bool>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            animated_eyes: true,
            half_life: 0.10,
            motion: 0.15,
            forward: 0.02,
            left: 0.0,
            up: 0.0,
            neck_clearance: 0.12,
            fov: 0.0,
            near: 0.025,
            collisions: true,
            clearance: 0.025,
            recovery: 0.12,
            body_follow: true,
            turn_start: 55.0,
            turn_stop: 20.0,
            turn_speed: 180.0,
            hold_body: false,
            seated_limits: true,
            look_left: 75.0,
            look_right: 75.0,
            look_up: 60.0,
            look_down: 85.0,
            level_horizon: true,
            hide_head: true,
            attachments: BTreeMap::new(),
        }
    }
}

impl Settings {
    pub fn sanitize(&mut self) {
        let d = Self::default();
        let fix = |v: &mut f32, min: f32, max: f32, default: f32| {
            *v = if v.is_finite() { v.clamp(min, max) } else { default };
        };
        fix(&mut self.half_life, 0.0, 0.5, d.half_life);
        fix(&mut self.motion, 0.0, 1.0, d.motion);
        fix(&mut self.forward, -0.3, 0.3, d.forward);
        fix(&mut self.left, -0.3, 0.3, d.left);
        fix(&mut self.up, -0.3, 0.3, d.up);
        fix(&mut self.neck_clearance, 0.0, 0.3, d.neck_clearance);
        fix(&mut self.fov, 0.0, 120.0, d.fov);
        if self.fov > 0.0 {
            self.fov = self.fov.max(20.0);
        }
        fix(&mut self.near, 0.005, 0.1, d.near);
        fix(&mut self.clearance, 0.005, 0.1, d.clearance);
        fix(&mut self.recovery, 0.0, 1.0, d.recovery);
        fix(&mut self.turn_start, 1.0, 150.0, d.turn_start);
        fix(
            &mut self.turn_stop,
            0.0,
            self.turn_start - 0.1,
            d.turn_stop.min(self.turn_start - 0.1),
        );
        fix(&mut self.turn_speed, 10.0, 720.0, d.turn_speed);
        fix(&mut self.look_left, 0.0, 170.0, d.look_left);
        fix(&mut self.look_right, 0.0, 170.0, d.look_right);
        fix(&mut self.look_up, 0.0, 89.0, d.look_up);
        fix(&mut self.look_down, 0.0, 89.0, d.look_down);
        self.attachments.retain(|id, _| !id.is_nil());
    }

    pub fn lens(&self, ordinary: f32) -> f32 {
        if self.enabled && self.fov > 0.0 {
            self.fov.to_radians()
        } else {
            ordinary
        }
    }
}

pub(crate) fn signed_angle(angle: f32) -> f32 {
    (angle + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

#[derive(Clone, Default)]
pub(super) struct State {
    pub settings: Settings,
    eye: Option<Vec3>,
    root: Option<Vec3>,
    identity: Option<(Uuid, u64, bool)>,
    pub held_heading: Option<f32>,
    pub held: bool,
    pub restore_near: Option<f32>,
    correction: Vec3,
    collision_eye: Option<Vec3>,
}

impl State {
    fn anchor(&mut self, root: Vec3, local: Vec3, identity: (Uuid, u64, bool), dt: f32) -> Vec3 {
        let reset = self.identity != Some(identity)
            || self.root.is_none_or(|p| p.distance_squared(root) > 16.0)
            || self.eye.is_none_or(|p| p.distance_squared(local) > 0.16);
        let filtered = if reset {
            self.correction = Vec3::ZERO;
            self.collision_eye = None;
            local
        } else {
            self.eye
                .unwrap_or(local)
                .lerp_monotonic(local, interpolant(self.settings.half_life, dt.max(0.0)))
        };
        self.eye = Some(filtered);
        self.root = Some(root);
        self.identity = Some(identity);
        filtered.lerp_monotonic(local, self.settings.motion)
    }
}

impl Camera {
    pub fn immersive_running(&self) -> bool {
        self.immersive.settings.enabled && self.mouselook() && self.vr_mode.is_none()
    }
    pub fn immersive_active(&self, settings: &CameraSettings) -> bool {
        settings.immersive.enabled
            && self.mouselook()
            && self.vr_mode.is_none()
            && self.free.is_none()
            && self.flycam.is_none()
            && self.track.is_none()
            && self.fixed_view.is_none()
    }

    /// Run before body posing too: holding the body must not depend on the last
    /// frame's final camera. No animation-priority guesses for arbitrary AOs.
    pub fn prepare_immersive(&mut self, world: &mut World, settings: &CameraSettings) {
        let active = self.immersive_active(settings);
        if self.immersive.settings != settings.immersive {
            self.immersive.settings = settings.immersive.clone();
        }
        let s = &self.immersive.settings;
        let constrained = world
            .animations
            .get(&world.agent_id)
            .is_some_and(|a| a.iter().any(|a| crate::world::body::NO_ROTATE_ANIMS.contains(&a.id)));
        let held = active && (s.hold_body || constrained || (s.seated_limits && world.agent.is_sitting()));
        if !active {
            self.immersive.eye = None;
            self.immersive.root = None;
            self.immersive.identity = None;
            self.immersive.correction = Vec3::ZERO;
            self.immersive.collision_eye = None;
        }
        // A seat's body frame is obtained fresh each update; standing holds its
        // original direction even while the agent frame follows mouse aim.
        if held && !self.immersive.held {
            let forward = world
                .bodies
                .get(&world.agent_id)
                .map_or(world.agent.forward(), |b| b.rotation * Vec3::X);
            self.immersive.held_heading = Some(forward.y.atan2(forward.x));
        } else if !held {
            self.immersive.held_heading = None;
        }
        self.immersive.held = held;
    }

    pub fn immersive_hold_body(&self) -> bool {
        self.immersive.held
    }

    pub(super) fn mouselook_normal_fov(&self, s: &CameraSettings) -> f32 {
        if self.immersive_active(s) { s.immersive.lens(s.fov) } else { s.fov }
    }

    pub(super) fn clamp_immersive_look(&mut self, agent: &mut AgentState) {
        self.apply_immersive_look(agent, 0.0, 0.0);
    }

    pub(super) fn apply_immersive_look(&mut self, agent: &mut AgentState, yaw_delta: f32, pitch_delta: f32) -> bool {
        if !self.immersive.held {
            return false;
        }
        if agent.is_sitting() && self.avatar.camera_decoupled {
            return false;
        }
        let s = &self.immersive.settings;
        if let (Some(seat_rotation), Some(seat)) = (self.avatar.seat, &mut self.seat) {
            let body = seat_rotation.inverse() * self.avatar.render_rotation * Vec3::X;
            let heading = body.y.atan2(body.x);
            let requested = seat.local_yaw + signed_angle(agent.yaw - seat.written_yaw);
            let angle = (signed_angle(requested - heading) + yaw_delta).clamp(-s.look_right.to_radians(), s.look_left.to_radians());
            seat.local_yaw = heading + angle;
            let world = seat_rotation * Vec3::new(seat.local_yaw.cos(), seat.local_yaw.sin(), 0.0);
            if world.truncate().length_squared() > 1e-6 {
                agent.yaw = world.y.atan2(world.x);
            }
            seat.written_yaw = agent.yaw;
            agent.pitch = (agent.pitch + pitch_delta).clamp(-s.look_down.to_radians(), s.look_up.to_radians());
            return true;
        }
        let body = self.avatar.render_rotation * Vec3::X;
        let heading = if agent.is_sitting() {
            body.y.atan2(body.x)
        } else {
            self.immersive.held_heading.unwrap_or(agent.yaw)
        };
        let offset = (signed_angle(agent.yaw - heading) + yaw_delta).clamp(-s.look_right.to_radians(), s.look_left.to_radians());
        agent.yaw = heading + offset;
        agent.pitch = (agent.pitch + pitch_delta).clamp(-s.look_down.to_radians(), s.look_up.to_radians());
        true
    }

    pub fn recenter_immersive(&mut self, agent: &mut AgentState) {
        let forward = self.avatar.render_rotation * Vec3::X;
        agent.yaw = forward.y.atan2(forward.x);
        agent.pitch = 0.0;
        self.clamp_immersive_look(agent);
    }

    pub(super) fn immersive_eye(&mut self, world: &World, s: &CameraSettings, f: &FrameInput) -> Vec3 {
        let fallback = Vec3::new(0.12, 0.0, super::HEAD_HEIGHT);
        let posed = f.eye_offset.filter(|p| p.is_finite()).unwrap_or(fallback);
        let local = if s.immersive.animated_eyes || world.agent.is_sitting() {
            posed
        } else {
            f.rest_eye_offset.filter(|p| p.is_finite()).unwrap_or(fallback) + Vec3::Z * (posed.z - f.rest_eye_offset.unwrap_or(posed).z)
        };
        let seat_id = world
            .objects
            .index_of_uuid(&world.agent_id)
            .and_then(|i| world.objects.get(i))
            .and_then(|o| world.objects.parent_of(o))
            .and_then(|i| world.objects.get(i))
            .map_or(Uuid::nil(), |o| o.full_id);
        let filtered = self.immersive.anchor(
            self.avatar.render_root,
            local,
            (seat_id, world.appearance_generation(&world.agent_id), world.agent.is_sitting()),
            f.dt,
        );
        let rotation = self.avatar.render_rotation;
        let aim = self.mouselook_aim(&world.agent);
        let up = if world.agent.is_sitting() { rotation * Vec3::Z } else { Vec3::Z };
        let horizontal = (aim - up * aim.dot(up)).normalize_or(rotation * Vec3::X);
        let down = (-aim.dot(up)).clamp(0.0, 1.0);
        let offsets = rotation * Vec3::new(s.immersive.forward, s.immersive.left, s.immersive.up);
        self.avatar.render_root + rotation * filtered + offsets + horizontal * s.immersive.neck_clearance * down * down
    }

    /// Clearance is last, after animation and lens selection. Translate focus
    /// with the eye so a wall never changes mouse aim.
    pub fn collide_immersive(&mut self, world: &World, scene: &crate::scene::Scene, s: &CameraSettings, aspect: f32, dt: f32) {
        if !self.immersive_active(s) || self.anim.is_some() || !s.immersive.collisions {
            self.immersive.correction = Vec3::ZERO;
            self.immersive.collision_eye = None;
            return;
        }
        let desired = self.position;
        let forward = self.forward();
        let up = self.view_up();
        let right = forward.cross(up).normalize_or(Vec3::Y);
        let vertical = right.cross(forward).normalize_or(Vec3::Z);
        let half_height = self.near * (self.fov_y * 0.5).tan();
        let half_width = half_height * aspect.max(0.1);
        let radius = (self.near * self.near + half_width * half_width + half_height * half_height).sqrt() + s.immersive.clearance;
        let from = self
            .immersive
            .collision_eye
            .filter(|p| p.distance_squared(desired) <= 1.0)
            .unwrap_or(desired);
        let candidates = scene.immersive_candidates((from + desired) * 0.5, from.distance(desired) * 0.5 + radius + 0.4);
        let sweep = sweep_clearance(from, desired, [right, vertical, forward], radius, |origin, direction, far| {
            scene.immersive_probe(world, &candidates, origin, direction, far)
        });
        // Query the small local volume only; include near-plane corners. These
        // conservative surface probes are bounded and do not wait on the GPU.
        let correction = sweep
            + clearance_correction(desired + sweep, [right, vertical, forward], radius, |origin, direction, far| {
                scene.immersive_probe(world, &candidates, origin, direction, far)
            });
        let previous = self.immersive.correction;
        let relaxing = correction.length_squared() < previous.length_squared() && correction.dot(previous) >= 0.0;
        let applied = if relaxing {
            previous.lerp_monotonic(correction, interpolant(s.immersive.recovery, dt))
        } else {
            correction
        };
        // A recovery offset itself must still be collision-free.
        let recheck = clearance_correction(desired + applied, [right, vertical, forward], radius, |origin, direction, far| {
            scene.immersive_probe(world, &candidates, origin, direction, far)
        });
        // Never shorten a sweep's stopping offset: doing so could put the eye
        // on the far side of a thin wall after a fast frame.
        self.immersive.correction = applied + recheck;
        self.position += self.immersive.correction;
        self.target += self.immersive.correction;
        self.immersive.collision_eye = Some(self.position);
    }
}

fn sweep_clearance(from: Vec3, to: Vec3, axes: [Vec3; 3], radius: f32, mut probe: impl FnMut(Vec3, Vec3, f32) -> Option<f32>) -> Vec3 {
    let delta = to - from;
    let length = delta.length();
    if length < 1e-6 {
        return Vec3::ZERO;
    }
    let direction = delta / length;
    let mut room = length;
    // Centre and near-volume corners: the lens can change or rotate while
    // moving, so include its full bounding cube rather than only its centre.
    for a in [-1.0, 0.0, 1.0] {
        for b in [-1.0, 0.0, 1.0] {
            for c in [-1.0, 0.0, 1.0] {
                let offset = (axes[0] * a + axes[1] * b + axes[2] * c).normalize_or_zero() * radius;
                if let Some(hit) = probe(from + offset, direction, length + 0.001) {
                    room = room.min((hit - 0.001).max(0.0));
                }
            }
        }
    }
    direction * (room - length)
}

fn clearance_correction(eye: Vec3, axes: [Vec3; 3], radius: f32, mut probe: impl FnMut(Vec3, Vec3, f32) -> Option<f32>) -> Vec3 {
    let mut correction = Vec3::ZERO;
    for axis in [
        axes[0],
        axes[1],
        axes[2],
        (axes[0] + axes[1]).normalize_or_zero(),
        (axes[0] - axes[1]).normalize_or_zero(),
        (axes[0] + axes[2]).normalize_or_zero(),
        (axes[0] - axes[2]).normalize_or_zero(),
        (axes[1] + axes[2]).normalize_or_zero(),
        (axes[1] - axes[2]).normalize_or_zero(),
    ] {
        for sign in [-1.0, 1.0] {
            let dir = axis * sign;
            // Cast inward from the outside too: starting just inside a thin
            // wall must still find its surface, regardless of winding.
            let origin = eye + correction + dir * radius;
            if let Some(distance) = probe(origin, -dir, radius * 2.0)
                && distance < radius
            {
                correction -= dir * (distance + 0.001);
            }
        }
    }
    correction.clamp_length_max(0.35)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn immersive_settings_preserve_old_defaults_and_sanitize_bad_ranges() {
        let old: CameraSettings = serde_json::from_str("{}").unwrap();
        assert!(!old.immersive.enabled);
        let mut s = Settings {
            near: f32::NAN,
            turn_start: 1.0,
            turn_stop: 90.0,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.near, 0.025);
        assert!(s.turn_stop < s.turn_start);
        let restored: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(restored, s);
    }

    #[test]
    fn immersive_anchor_never_smooths_root_motion_and_resets_on_a_new_seat() {
        let mut state = State::default();
        let id = (Uuid::nil(), 1, false);
        let eye = Vec3::new(0.1, 0.0, 0.7);
        assert_eq!(state.anchor(Vec3::ZERO, eye, id, 0.016), eye);
        assert_eq!(state.anchor(Vec3::X * 2.0, eye, id, 0.016), eye);
        let bob = state.anchor(Vec3::X * 2.0, eye + Vec3::Z * 0.05, id, 0.016);
        assert!(bob.z > eye.z && bob.z < eye.z + 0.05);
        let new = eye - Vec3::Z * 0.3;
        assert_eq!(state.anchor(Vec3::X * 2.0, new, (Uuid::from_u128(1), 1, true), 0.016), new);
    }

    #[test]
    fn immersive_animation_filter_is_consistent_across_frame_rates() {
        let run = |fps: u32| {
            let mut state = State::default();
            let id = (Uuid::nil(), 1, false);
            state.anchor(Vec3::ZERO, Vec3::Z, id, 0.0);
            let mut result = Vec3::ZERO;
            for _ in 0..fps {
                result = state.anchor(Vec3::X, Vec3::Z * 1.1, id, 1.0 / fps as f32);
            }
            result
        };
        assert!(run(30).abs_diff_eq(run(144), 1e-5));
    }

    #[test]
    fn immersive_clearance_pushes_away_from_a_wall_from_both_sides() {
        for x in [0.98, 1.02] {
            let eye = Vec3::new(x, 0.0, 0.0);
            let delta = clearance_correction(eye, [Vec3::X, Vec3::Y, Vec3::Z], 0.05, |from, dir, far| {
                if dir.x.abs() < 0.5 {
                    return None;
                }
                let t = (1.0 - from.x) / dir.x;
                (t >= 0.0 && t <= far).then_some(t)
            });
            assert!(((eye + delta).x - 1.0).abs() >= 0.049);
            assert!(delta.length() < 0.04);
        }
    }

    #[test]
    fn immersive_sweep_stops_before_a_thin_wall_between_frames() {
        let from = Vec3::new(0.8, 0.0, 0.0);
        let to = Vec3::new(1.2, 0.0, 0.0);
        let delta = sweep_clearance(from, to, [Vec3::X, Vec3::Y, Vec3::Z], 0.05, |origin, direction, far| {
            if direction.x.abs() < 0.5 {
                return None;
            }
            let t = (1.0 - origin.x) / direction.x;
            (t >= 0.0 && t <= far).then_some(t)
        });
        assert!((to + delta).x < 0.95);
    }

    #[test]
    fn immersive_anchor_at_rest_is_bit_identical_for_uneven_frame_times() {
        let mut state = State::default();
        let eye = Vec3::new(0.1234567, -0.04567, 0.7654321);
        let id = (Uuid::nil(), 1, false);
        state.anchor(Vec3::ZERO, eye, id, 0.0);
        for dt in [0.001, 0.016, 0.039, 0.008, 0.0] {
            assert_eq!(state.anchor(Vec3::ZERO, eye, id, dt), eye);
        }
    }
}
