use super::*;

#[test]
fn client_lights_move_handles_commit_offsets_and_escape_restores_each_mode() {
    for mode in [Mode::Pinned, Mode::Follow, Mode::Chase, Mode::Orbit] {
        let ctx = egui::Context::default();
        let theme = crate::theme::Theme::default();
        theme.apply(&ctx, 1.0);
        let palette = theme.palette();
        let anchor = Anchor {
            origin: (1024, 2048),
            position: Vec3::ZERO,
            yaw: 0.0,
        };
        let mut lights = Lights::default();
        lights.summon(anchor);
        lights.selected_mut().unwrap().set_mode(mode, anchor);
        let pivot = anchor.local(lights.lights[0].position);
        let eye = pivot + Vec3::new(3.0, -4.0, 3.0);
        let fov = 0.8;
        let proj = Projector {
            view_proj: glam::camera::rh::proj::directx::perspective_infinite_reverse(fov, 16.0 / 9.0, 0.05)
                * glam::camera::rh::view::look_to_mat4(eye, (pivot - eye).normalize(), Vec3::Z),
            width: 1600.0,
            height: 900.0,
            ppp: 1.0,
        };
        let length = eye.distance(pivot) * (50.0 / 900.0 * fov).tan();
        let at = |point| proj.project(point).expect("visible handle").0;
        let start = at(pivot + Vec3::X * length * 0.85);
        let end = at(pivot + Vec3::X * (length * 0.85 + 0.3));
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut editor = Editor::default();
        let mut time = 0.0;
        let mut frame = |editor: &mut Editor, lights: &mut Lights, events| {
            time += 1.0 / 60.0;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1600.0, 900.0))),
                    events,
                    time: Some(time),
                    ..Default::default()
                },
                |ui| editor.overlay(ui.ctx(), &palette, &proj, lights, anchor, true),
            );
            output.textures_delta.clear();
        };
        frame(&mut editor, &mut lights, vec![]);
        let before = lights.lights[0].position;
        frame(
            &mut editor,
            &mut lights,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        assert_eq!(lights.held, lights.selected, "{mode:?}: capture the light, not the avatar");
        frame(&mut editor, &mut lights, vec![egui::Event::PointerMoved(end)]);
        let moved = lights.lights[0].position;
        assert!(moved.distance(before) > 0.25, "{mode:?}: handle moves the lamp");
        lights.update(anchor, 0.1);
        assert_eq!(lights.lights[0].position, moved, "automatic movement pauses while dragging");
        frame(
            &mut editor,
            &mut lights,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(lights.lights[0].position, before, "{mode:?}: Escape restores the whole placement");
        assert!(lights.held.is_none());
        frame(&mut editor, &mut lights, vec![button(end, false)]);
        frame(
            &mut editor,
            &mut lights,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut editor, &mut lights, vec![egui::Event::PointerMoved(end)]);
        frame(&mut editor, &mut lights, vec![button(end, false)]);
        assert!(lights.held.is_none());
        let committed = lights.lights[0].position;
        assert!(committed.distance(before) > 0.25);
        if mode != Mode::Orbit {
            lights.update(anchor, 0.1);
            assert!(
                lights.lights[0].position.abs_diff_eq(committed, 1e-5),
                "{mode:?}: releasing retains the new offset"
            );
        }
        editor.cancel(&mut lights);
        assert_eq!(lights.lights[0].position, committed, "closing an idle editor keeps its lights");
    }
}

#[test]
fn client_lights_window_draws_empty_and_populated_without_creating_scene_objects() {
    let ctx = egui::Context::default();
    let theme = crate::theme::Theme::default();
    theme.apply(&ctx, 1.0);
    let palette = theme.palette();
    let anchor = Anchor {
        origin: (0, 0),
        position: Vec3::ZERO,
        yaw: 0.0,
    };
    let mut editor = Editor::default();
    let mut lights = Lights::default();
    let mut open = true;
    for populated in [false, true] {
        if populated {
            lights.summon(anchor);
        }
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1280.0, 900.0))),
                ..Default::default()
            },
            |ui| editor.show(ui.ctx(), &palette, &mut open, &mut lights, anchor, 64, false),
        );
        output.textures_delta.clear();
        assert!(open);
    }
    assert_eq!(lights.lights.len(), 1);
}
