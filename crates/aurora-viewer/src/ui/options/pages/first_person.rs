//! Independent first-person interaction controls. Uses the preference engine
//! for search, reset, modified values and the existing shortcut recorder.
use super::super::cx::{Custom, Cx, field};

pub fn page(cx: &mut Cx) {
    use aurora_i18n::tr;
    cx.group(tr!("fpi-title"), |cx| {
        cx.toggle(tr!("fpi-enable"), tr!("fpi-enable-tip"), &field!(camera.interaction.enabled));
        let off = !(cx.s.camera.interaction.enabled || cx.s.camera.interaction.demo_enabled);
        cx.subs(off, |cx| {
            cx.toggle(tr!("fpi-windows"), "", &field!(camera.interaction.windows));
            cx.toggle(tr!("fpi-bars"), "", &field!(camera.interaction.bars));
            cx.toggle(tr!("fpi-menus"), "", &field!(camera.interaction.menus));
            cx.toggle(
                tr!("fpi-notifications"),
                tr!("fpi-notifications-tip"),
                &field!(camera.interaction.notifications),
            );
            cx.toggle(tr!("fpi-cursor"), "", &field!(camera.interaction.remember_cursor));
            cx.toggle(tr!("fpi-typing"), tr!("fpi-typing-tip"), &field!(camera.interaction.typing_cursor));
            cx.toggle(tr!("fpi-lock"), "", &field!(camera.interaction.lock_view));
            cx.toggle(tr!("fpi-use"), tr!("fpi-use-tip"), &field!(camera.interaction.use_action));
            cx.toggle(tr!("fpi-hint"), "", &field!(camera.interaction.hint));
            cx.slider(tr!("fpi-delay"), "", &field!(camera.interaction.hold_seconds), 0.1..=1.0, " s");
            cx.slider(tr!("fpi-reach"), "", &field!(camera.interaction.reach), 0.5..=10.0, " m");
            cx.toggle(tr!("fpi-freelook"), tr!("fpi-freelook-tip"), &field!(camera.interaction.freelook));
            cx.slider(tr!("fpi-yaw"), "", &field!(camera.interaction.yaw_limit), 1.0..=150.0, "°");
            cx.slider(tr!("fpi-pitch"), "", &field!(camera.interaction.pitch_limit), 1.0..=89.0, "°");
            cx.toggle(tr!("fpi-zoom"), tr!("fpi-zoom-tip"), &field!(camera.interaction.smooth_zoom));
            cx.slider(tr!("fpi-zoom-fov"), "", &field!(camera.interaction.zoom_fov), 10.0..=100.0, "°");
            cx.slider(tr!("fpi-zoom-time"), "", &field!(camera.interaction.zoom_seconds), 0.0..=1.0, " s");
            cx.slider(tr!("fpi-wheel-step"), "", &field!(camera.interaction.wheel_step), 1.0..=15.0, "°");
        });
    });
    cx.group(tr!("fpi-keys"), |cx| {
        let p = cx.p;
        for (slot, label) in [
            tr!("fpi-key-use"),
            tr!("fpi-key-look"),
            tr!("fpi-key-up"),
            tr!("fpi-key-down"),
            tr!("fpi-key-stand"),
        ]
        .into_iter()
        .enumerate()
        {
            let track = Custom {
                path: [
                    "camera.interaction.bindings.use",
                    "camera.interaction.bindings.freelook",
                    "camera.interaction.bindings.up",
                    "camera.interaction.bindings.down",
                    "camera.interaction.bindings.stand",
                ][slot],
                modified: move |s: &crate::settings::Settings, d: &crate::settings::Settings| {
                    s.camera.interaction.bindings[slot] != d.camera.interaction.bindings[slot]
                },
                reset: move |s: &mut crate::settings::Settings, d: &crate::settings::Settings| {
                    s.camera.interaction.assign(slot, d.camera.interaction.bindings[slot].clone())
                },
            };
            cx.row_with(label, tr!("fpi-keys-tip"), &track, |ui, s, st, _| {
                let mut changed = false;
                let waiting = st.capture == Some(super::super::Capture::FirstPerson(slot));
                let label = if waiting {
                    tr!("fpi-recording").to_owned()
                } else {
                    s.camera.interaction.bindings[slot]
                        .as_ref()
                        .map_or_else(|| tr!("common-disabled").to_owned(), |b| b.label())
                };
                if crate::ui::widgets::flat_button(ui, &p, &label).clicked() {
                    st.capture = Some(super::super::Capture::FirstPerson(slot));
                }
                if crate::ui::widgets::icon_button(ui, &p, "x", tr!("fpi-clear-key"), true) {
                    s.camera.interaction.bindings[slot] = None;
                    changed = true;
                }
                changed
            });
        }
    });
}
