use super::*;
use crate::test_support::{control_rect, find_label_center, key_event as key, label_center};
use std::time::{Duration as Wait, Instant};

mod calendar;
mod editor;
mod events;
mod finance;
mod layout_perf;
mod list;
mod notifications_undo;
mod reminders;
mod sidebar;
mod transitions;

fn frame(
    app: &mut CalendarApp,
    ctx: &Context,
    mut events: Vec<Event>,
    modifiers: Modifiers,
) -> FullOutput {
    events.insert(0, Event::ModifiersChanged(modifiers));
    let mut out = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
            events,
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    out.textures_delta.clear();
    out
}

fn ready(app: &mut CalendarApp, ctx: &Context) {
    let until = Instant::now() + Wait::from_secs(5);
    loop {
        frame(app, ctx, vec![], Modifiers::NONE);
        if app.snapshot.is_some() && !app.pending && app.completions.pending.is_empty() {
            break;
        }
        assert!(Instant::now() < until, "worker timed out: {:?}", app.error);
        std::thread::sleep(Wait::from_millis(5));
    }
}

fn timed_frame(
    app: &mut CalendarApp,
    ctx: &Context,
    dt: f64,
    mut events: Vec<Event>,
    modifiers: Modifiers,
) -> FullOutput {
    events.insert(0, Event::ModifiersChanged(modifiers));
    let time = ctx.input(|i| i.time) + dt;
    let mut out = ctx.run_ui(
        RawInput {
            time: Some(time),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
            events,
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    out.textures_delta.clear();
    out
}

fn finish_transition(app: &mut CalendarApp, ctx: &Context) {
    for _ in 0..20 {
        timed_frame(app, ctx, 0.1, vec![], Modifiers::NONE);
        if app.stage_zoom.is_none() && app.target_stage.is_none() && app.reveal_stage.is_none() {
            return;
        }
    }
    panic!("transition did not settle");
}

fn wheel(pos: Pos2, modifiers: Modifiers) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            source: MouseWheelSource::Unknown,
            phase: TouchPhase::Move,
            delta: vec2(0.0, -120.0),
            modifiers,
        },
    ]
}

fn scroll_view(app: &mut CalendarApp, ctx: &Context, pos: Pos2) -> FullOutput {
    timed_frame(
        app,
        ctx,
        0.02,
        vec![Event::PointerMoved(pos)],
        Modifiers::NONE,
    );
    timed_frame(app, ctx, 0.02, wheel(pos, Modifiers::NONE), Modifiers::NONE);
    for _ in 0..3 {
        timed_frame(app, ctx, 0.05, vec![], Modifiers::NONE);
    }
    timed_frame(app, ctx, 0.05, vec![], Modifiers::NONE)
}

fn text_positions(out: &FullOutput, prefix: &str) -> BTreeMap<String, f32> {
    out.shapes
        .iter()
        .filter_map(|s| {
            if let Shape::Text(t) = &s.shape {
                (t.galley.text().starts_with(prefix)
                    && s.clip_rect.intersects(s.shape.visual_bounding_rect()))
                .then(|| (t.galley.text().to_owned(), t.pos.y))
            } else {
                None
            }
        })
        .collect()
}

fn edit_button_rect(output: &FullOutput) -> Rect {
    control_rect(output, "Edit Task")
}

fn click_control(app: &mut CalendarApp, ctx: &Context, label: &str) {
    ctx.enable_accesskit();
    let output = frame(app, ctx, vec![], Modifiers::NONE);
    click_at(app, ctx, control_rect(&output, label).center());
}

fn click_label(app: &mut CalendarApp, ctx: &Context, label: &str) {
    let output = frame(app, ctx, vec![], Modifiers::NONE);
    let pos = find_label_center(&output, label)
        .unwrap_or_else(|| label_center(&frame(app, ctx, vec![], Modifiers::NONE), label));
    click_at(app, ctx, pos);
}

fn click_at(app: &mut CalendarApp, ctx: &Context, pos: Pos2) {
    frame(app, ctx, vec![Event::PointerMoved(pos)], Modifiers::NONE);
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            vec![Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
    }
}

