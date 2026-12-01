//! Client lamp controls and world-space editing using the same move handles
//! as the Director. Handles are UI only, so they never enter scene captures.

use super::{
    hud::Projector,
    widgets::{self, ActionKind, Floater},
};
use crate::{
    client_lights::{Anchor, Light, Lights, Mode},
    ik_edit::gizmo::{Geometry, Gizmo, Pose, Tool},
    theme::Palette,
};
use egui::{Id, Vec2};
use glam::{Quat, Vec3};

pub const WINDOW: &str = "client_lights";

pub struct Editor {
    pub show_handles: bool,
    gizmo: Gizmo,
    start: Option<Light>,
    origin: Option<(u32, u32)>,
}

#[cfg(test)]
mod tests;

impl Default for Editor {
    fn default() -> Self {
        Self {
            show_handles: true,
            gizmo: Gizmo::default(),
            start: None,
            origin: None,
        }
    }
}

fn name(id: u64) -> String {
    aurora_i18n::tr!("client-lights-name", number = id.to_string())
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Pinned => aurora_i18n::tr!("client-lights-pinned"),
        Mode::Follow => aurora_i18n::tr!("client-lights-follow"),
        Mode::Chase => aurora_i18n::tr!("client-lights-chase"),
        Mode::Orbit => aurora_i18n::tr!("client-lights-orbit"),
    }
}

fn vector(ui: &mut egui::Ui, label: &str, value: &mut Vec3) -> bool {
    let before = *value;
    let mut changed = false;
    ui.label(label);
    ui.horizontal_wrapped(|ui| {
        for (axis, v) in ["X", "Y", "Z"].into_iter().zip(value.as_mut()) {
            ui.label(axis);
            changed |= ui.add(egui::DragValue::new(v).speed(0.02).max_decimals(3)).changed();
        }
    });
    if !value.is_finite() {
        *value = before;
        return false;
    }
    changed
}

impl Editor {
    pub fn cancel(&mut self, lights: &mut Lights) {
        if let Some(start) = self.start.take()
            && let Some(light) = lights.lights.iter_mut().find(|light| light.id == start.id)
        {
            *light = start;
        }
        self.gizmo.cancel();
        lights.held = None;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        p: &Palette,
        open: &mut bool,
        lights: &mut Lights,
        anchor: Anchor,
        limit: u32,
        photo: bool,
    ) {
        if !*open {
            self.cancel(lights);
            return;
        }
        let screen = ctx.content_rect();
        let mut floater = Floater::new(
            WINDOW,
            aurora_i18n::tr!("client-lights-title"),
            screen.min + Vec2::new(24.0, 90.0),
            Vec2::new(370.0, 720.0),
        );
        floater.min_size = Vec2::new(320.0, 280.0);
        if photo {
            floater.order = egui::Order::Foreground;
        }
        floater.show(ctx, p, open, |ui| {
            egui::ScrollArea::vertical().id_salt("client-lights-body").show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if widgets::action_button_if(
                        ui,
                        p,
                        "bulb-filled",
                        aurora_i18n::tr!("client-lights-summon"),
                        ActionKind::Primary,
                        Vec2::new(0.0, 28.0),
                        lights.lights.len() < crate::client_lights::LIMIT,
                    )
                    .clicked()
                    {
                        self.cancel(lights);
                        lights.summon(anchor);
                    }
                    if widgets::action_button_if(
                        ui,
                        p,
                        "trash-filled",
                        aurora_i18n::tr!("client-lights-clear"),
                        ActionKind::Danger,
                        Vec2::new(0.0, 28.0),
                        !lights.lights.is_empty(),
                    )
                    .clicked()
                    {
                        self.cancel(lights);
                        lights.clear();
                    }
                });
                widgets::switch_labeled(ui, p, &mut self.show_handles, aurora_i18n::tr!("client-lights-handles"));
                ui.label(egui::RichText::new(aurora_i18n::tr!("client-lights-budget", limit = limit.to_string())).color(p.muted));
                widgets::divider(ui, p);
                egui::ScrollArea::vertical()
                    .id_salt("client-light-list")
                    .max_height(140.0)
                    .show(ui, |ui| {
                        for light in &lights.lights {
                            ui.horizontal(|ui| {
                                widgets::radio_value(ui, p, &mut lights.selected, Some(light.id), name(light.id));
                                ui.label(egui::RichText::new(mode_name(light.mode)).color(p.muted));
                            });
                        }
                    });
                if lights.lights.is_empty() {
                    ui.label(aurora_i18n::tr!("client-lights-empty"));
                    return;
                }
                widgets::divider(ui, p);
                let Some(light) = lights.selected_mut() else { return };
                ui.horizontal(|ui| {
                    widgets::switch_labeled(ui, p, &mut light.enabled, aurora_i18n::tr!("client-lights-enabled"));
                    ui.label(aurora_i18n::tr!("common-color"));
                    widgets::color_button(ui, p, ("client-light-color", light.id), &mut light.color, false);
                });
                ui.add(egui::Slider::new(&mut light.intensity, 0.0..=1.0).text(aurora_i18n::tr!("client-lights-intensity")));
                ui.add(egui::Slider::new(&mut light.radius, 0.1..=20.0).text(aurora_i18n::tr!("client-lights-radius")));
                ui.add(egui::Slider::new(&mut light.falloff, 0.0..=2.0).text(aurora_i18n::tr!("client-lights-falloff")));
                let mut mode = light.mode;
                ui.horizontal_wrapped(|ui| {
                    for option in [Mode::Pinned, Mode::Follow, Mode::Chase, Mode::Orbit] {
                        widgets::radio_value(ui, p, &mut mode, option, mode_name(option));
                    }
                });
                if mode != light.mode {
                    light.set_mode(mode, anchor);
                }
                if matches!(mode, Mode::Follow | Mode::Chase) {
                    if widgets::switch_labeled(ui, p, &mut light.rotate_with_avatar, aurora_i18n::tr!("client-lights-rotate")).changed() {
                        light.place(anchor.local(light.position), anchor);
                    }
                    vector(ui, aurora_i18n::tr!("client-lights-offset"), &mut light.offset);
                    if mode == Mode::Chase {
                        ui.add(
                            egui::Slider::new(&mut light.responsiveness, 0.1..=20.0).text(aurora_i18n::tr!("client-lights-responsiveness")),
                        );
                    }
                } else if mode == Mode::Orbit {
                    ui.add(egui::Slider::new(&mut light.orbit_radius, 0.0..=20.0).text(aurora_i18n::tr!("client-lights-orbit-radius")));
                    ui.add(egui::Slider::new(&mut light.orbit_height, -5.0..=10.0).text(aurora_i18n::tr!("client-lights-orbit-height")));
                    ui.add(egui::Slider::new(&mut light.orbit_speed, -180.0..=180.0).text(aurora_i18n::tr!("client-lights-orbit-speed")));
                }
                let mut position = anchor.local(light.position);
                if vector(ui, aurora_i18n::tr!("client-lights-position"), &mut position) && position.is_finite() {
                    light.place(position, anchor);
                }
                if light.enabled && !light.active {
                    ui.label(egui::RichText::new(aurora_i18n::tr!("client-lights-inactive")).color(p.muted));
                }
                ui.label(egui::RichText::new(aurora_i18n::tr!("client-lights-session")).color(p.muted));
                let remove = widgets::action_button(
                    ui,
                    p,
                    "trash-filled",
                    aurora_i18n::tr!("client-lights-delete"),
                    ActionKind::Danger,
                    Vec2::new(0.0, 28.0),
                )
                .clicked();
                let id = light.id;
                if remove {
                    self.cancel(lights);
                    lights.remove(id);
                }
            });
        });
        if !*open || !self.show_handles {
            self.cancel(lights);
        }
    }

    pub fn overlay(&mut self, ctx: &egui::Context, p: &Palette, proj: &Projector, lights: &mut Lights, anchor: Anchor, shown: bool) {
        if self.origin != Some(anchor.origin) {
            // The shared gizmo captures its plane in render coordinates.
            // A region-origin change cancels that plane, preserving the
            // light's original global placement instead of jumping 256 m.
            self.cancel(lights);
            self.origin = Some(anchor.origin);
        }
        if !shown || !self.show_handles {
            self.cancel(lights);
            return;
        }
        if self.start.as_ref().is_some_and(|start| Some(start.id) != lights.selected) {
            self.cancel(lights);
        }
        if self.gizmo.dragging() && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.cancel(lights);
            return;
        }
        for light in &lights.lights {
            let Some((at, _)) = proj.project(anchor.local(light.position)) else {
                continue;
            };
            let id = Id::unique(("client-light-marker", light.id));
            let response = egui::Area::new(id)
                .order(egui::Order::Background)
                .fixed_pos(at - Vec2::splat(10.0))
                .constrain(false)
                .show(ctx, |ui| {
                    let (rect, response) = ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::click());
                    let [r, g, b, _] = light.color;
                    ui.painter().circle_filled(rect.center(), 6.0, egui::Color32::from_rgb(r, g, b));
                    ui.painter().circle_stroke(
                        rect.center(),
                        8.0,
                        egui::Stroke::new(1.5, if lights.selected == Some(light.id) { p.violet } else { p.ink }),
                    );
                    response.on_hover_text(name(light.id))
                })
                .inner;
            if response.hovered() {
                widgets::solid_background(ctx, id);
            }
            if response.clicked() {
                lights.selected = Some(light.id);
            }
        }
        let Some(light) = lights.selected_mut() else { return };
        let pose = Pose {
            position: anchor.local(light.position),
            rotation: Quat::IDENTITY,
        };
        let Some(geometry) = Geometry::new(proj, pose.position, Quat::IDENTITY, Tool::Move) else {
            return;
        };
        let was = self.gizmo.dragging();
        let (owns, change) = self
            .gizmo
            .show(ctx, p, geometry, pose, true, crate::ik_edit::gizmo::DEFAULT_SENSITIVITY);
        if self.gizmo.dragging() && !was {
            self.start = Some(light.clone());
        }
        if let Some((pose, _)) = change {
            light.place(pose.position, anchor);
        }
        let held = light.id;
        lights.held = self.gizmo.dragging().then_some(held);
        if !self.gizmo.dragging() {
            self.start = None;
        }
        if owns && let Some(at) = ctx.input(|input| input.pointer.hover_pos()) {
            let id = Id::unique("client-light-handles");
            widgets::solid_background(ctx, id);
            egui::Area::new(id)
                .order(egui::Order::Background)
                .pivot(egui::Align2::CENTER_CENTER)
                .fixed_pos(at)
                .constrain(false)
                .show(ctx, |ui| ui.allocate_response(Vec2::splat(24.0), egui::Sense::click_and_drag()));
        }
    }
}
