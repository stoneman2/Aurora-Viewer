use super::*;
use crate::client_lights::{Anchor, Mode};

impl App {
    fn client_light_anchor(&self) -> Option<Anchor> {
        let origin = self.world.main_origin()?;
        let transform = self
            .world
            .objects
            .index_of_uuid(&self.world.agent_id)
            .and_then(|idx| Scene::object_transform(&self.world, idx, Instant::now(), 0));
        let (position, yaw) = transform.map_or(
            (self.world.agent.predicted_position(), self.world.agent.yaw),
            |(position, rotation, _)| (position, rotation.to_euler(glam::EulerRot::ZYX).0),
        );
        Some(Anchor { origin, position, yaw })
    }

    pub(super) fn update_client_lights(&mut self, dt: f32) -> Vec<aurora_render::PointLight> {
        let Some(anchor) = self.client_light_anchor() else {
            return Vec::new();
        };
        if self.demo
            && !self.client_lights_demo_done
            && let Ok(mode) = std::env::var("AURORA_DEMO_CLIENT_LIGHTS")
        {
            self.client_lights_demo_done = true;
            let modes = match mode.as_str() {
                "follow" => vec![Mode::Follow],
                "chase" => vec![Mode::Chase],
                "orbit" => vec![Mode::Orbit],
                "all" => vec![Mode::Pinned, Mode::Follow, Mode::Chase, Mode::Orbit],
                _ => vec![Mode::Pinned],
            };
            for (index, mode) in modes.into_iter().enumerate() {
                self.client_lights.summon(anchor);
                if let Some(light) = self.client_lights.selected_mut() {
                    light.place(anchor.position + Vec3::new(1.5, index as f32 * 1.0 - 1.0, 1.2), anchor);
                    light.set_mode(mode, anchor);
                    light.color = [
                        [255, 220, 180, 255],
                        [180, 210, 255, 255],
                        [230, 180, 255, 255],
                        [180, 255, 210, 255],
                    ][index];
                }
            }
            self.panels.client_lights = true;
        }
        if self.interface.ui_off || self.director_playing() {
            self.client_lights_ui.cancel(&mut self.client_lights);
        }
        // TeleportFinish identifies the destination before MovementComplete
        // supplies our position there. Retain the snap until arrival, rather
        // than consuming it against the departing avatar's transform.
        self.client_lights
            .update(anchor, if self.world.tp_show_progress { 0.0 } else { dt });
        self.client_lights.render(anchor)
    }

    pub(super) fn client_lights_window(&mut self, ctx: &egui::Context, p: &Palette, projector: &ui::hud::Projector, photo: bool) {
        let Some(anchor) = self.client_light_anchor() else { return };
        self.client_lights_ui.show(
            ctx,
            p,
            &mut self.panels.client_lights,
            &mut self.client_lights,
            anchor,
            self.settings.local_light_count,
            photo,
        );
        self.client_lights_ui
            .overlay(ctx, p, projector, &mut self.client_lights, anchor, self.panels.client_lights);
    }
}
