use super::*;
use std::time::{Duration as Wait, Instant};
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
fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    }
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

#[test]
fn month_hover_fades_across_days_and_respects_reduced_motion() {
    let ctx = Context::default();
    let dir = tempfile::tempdir().unwrap();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ctx.global_style_mut(|s| s.animation_time = motion::FEEDBACK);
    ready(&mut app, &ctx);
    let viewport = app.calendar_paint.as_ref().unwrap().bounds;
    let first = *app
        .visible_cards
        .iter()
        .find(|(date, rect)| {
            date.weekday() != chrono::Weekday::Sun
                && date
                    .succ_opt()
                    .is_some_and(|next| next.month() == date.month())
                && viewport.contains_rect(**rect)
        })
        .unwrap()
        .0;
    let second = first.succ_opt().unwrap();
    let a = app.visible_cards[&first].center();
    let b = app.visible_cards[&second].center();
    let fills = |app: &CalendarApp, date| -> Vec<Color32> {
        let element = &app.calendar_paint.as_ref().unwrap().elements[&ElementId::DaySurface(date)];
        element
            .shapes
            .iter()
            .map(|clipped| {
                let Shape::Rect(rect) = &clipped.shape else {
                    panic!("missing cell fill")
                };
                rect.fill
            })
            .collect()
    };
    timed_frame(
        &mut app,
        &ctx,
        0.016,
        vec![Event::PointerMoved(a)],
        Modifiers::NONE,
    );
    assert_eq!(fills(&app, first), vec![HOVER]);
    timed_frame(
        &mut app,
        &ctx,
        0.016,
        vec![Event::PointerMoved(b)],
        Modifiers::NONE,
    );
    assert_eq!(fills(&app, second), vec![HOVER]);
    timed_frame(&mut app, &ctx, 0.06, vec![], Modifiers::NONE);
    let fading = fills(&app, first);
    assert_eq!(fading.len(), 2);
    assert_eq!(fading[0], month_day_fill(first));
    assert!(fading[1].a() > 0 && fading[1].a() < 255);
    assert_eq!(
        fading[1],
        Color32::from_rgba_unmultiplied(HOVER.r(), HOVER.g(), HOVER.b(), fading[1].a())
    );
    assert_eq!(fills(&app, second), vec![HOVER]);
    timed_frame(&mut app, &ctx, 0.19, vec![], Modifiers::NONE);
    assert_eq!(fills(&app, first), vec![month_day_fill(first)]);
    ctx.global_style_mut(|s| s.animation_time = 0.0);
    timed_frame(
        &mut app,
        &ctx,
        0.016,
        vec![Event::PointerMoved(a)],
        Modifiers::NONE,
    );
    assert_eq!(fills(&app, second), vec![month_day_fill(second)]);
    assert_eq!(fills(&app, first), vec![HOVER]);
}

#[test]
fn month_view_shades_weekends_distinctly_from_weekdays() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let _ = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let elements = &app.calendar_paint.as_ref().unwrap().elements;
    let fill = |date| {
        let Shape::Rect(rect) = &elements[&ElementId::DaySurface(date)].shapes[0].shape else {
            panic!("missing day surface fill")
        };
        rect.fill
    };
    let weekday = *app
        .visible_cards
        .keys()
        .find(|d| !matches!(d.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun))
        .unwrap();
    let weekend = *app
        .visible_cards
        .keys()
        .find(|d| matches!(d.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun))
        .unwrap();
    assert_eq!(fill(weekday), BASE);
    assert_eq!(fill(weekend), WEEKEND);
}

#[test]
fn today_scrolls_month_and_year_into_view() {
    for stage in [Stage::Month, Stage::Year] {
        for distance in [-12, -1, 1, 12] {
            let dir = tempfile::tempdir().unwrap();
            let ctx = Context::default();
            let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
            ready(&mut app, &ctx);
            app.stage = stage;
            app.selected = shift_month(
                month(app.today),
                if stage == Stage::Year {
                    12 * distance
                } else {
                    distance
                },
            )
            .unwrap();
            app.reset_calendar();
            ready(&mut app, &ctx);
            let output = timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
            let pos = label_center(&output, "Today");
            timed_frame(
                &mut app,
                &ctx,
                0.02,
                vec![Event::PointerMoved(pos)],
                Modifiers::NONE,
            );
            for pressed in [true, false] {
                timed_frame(
                    &mut app,
                    &ctx,
                    0.02,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                    Modifiers::NONE,
                );
            }

            let offset = |app: &CalendarApp| {
                if stage == Stage::Month {
                    app.month_scroll_top
                } else {
                    app.year_offset.unwrap()
                }
            };
            timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
            assert!(app.calendar_scroll.is_some());
            let start = offset(&app);
            timed_frame(&mut app, &ctx, 0.08, vec![], Modifiers::NONE);
            let middle = offset(&app);
            timed_frame(&mut app, &ctx, 0.30, vec![], Modifiers::NONE);
            let direction = distance.signum() as f32;
            assert!((start - middle) * direction > 0.0);
            assert!((middle - offset(&app)) * direction > 0.0);
            assert!(app.calendar_scroll.is_none());
            assert_eq!(app.selected, app.today);
            let key = if stage == Stage::Year {
                month(app.today)
            } else {
                app.today
            };
            let paint = app.calendar_paint.as_ref().unwrap();
            assert!(paint.bounds.intersects(paint.cards[&key]));
            let marker = if stage == Stage::Year {
                ElementId::MonthName(key)
            } else {
                ElementId::DayNumber(key)
            };
            assert!(paint.bounds.contains_rect(paint.elements[&marker].bounds));
        }
    }
}

#[test]
fn scrolling_interrupts_the_return_to_today() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.navigate(1);
    ready(&mut app, &ctx);
    timed_frame(&mut app, &ctx, 0.35, vec![], Modifiers::NONE);
    app.go_to_today();
    timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
    assert!(app.calendar_scroll.is_some());
    let pos = app.calendar_paint.as_ref().unwrap().bounds.center();
    timed_frame(
        &mut app,
        &ctx,
        0.02,
        vec![Event::PointerMoved(pos)],
        Modifiers::NONE,
    );
    let before = app.month_scroll_top;
    timed_frame(
        &mut app,
        &ctx,
        0.02,
        wheel(pos, Modifiers::NONE),
        Modifiers::NONE,
    );
    for _ in 0..4 {
        timed_frame(&mut app, &ctx, 0.05, vec![], Modifiers::NONE);
    }
    assert!(app.calendar_scroll.is_none());
    assert!(app.month_scroll_top > before);
}

#[test]
fn reduced_motion_settles_stage_navigation_and_period_scrolling() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ctx.global_style_mut(|style| style.animation_time = 0.0);
    ready(&mut app, &ctx);
    let selected = app.selected;
    app.set_stage(Stage::Year);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(app.stage == Stage::Year && app.stage_zoom.is_none());
    assert_eq!(app.selected, selected);
    app.navigate(1);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(app.calendar_scroll.is_none());
    app.set_stage(Stage::Day);
    assert!(app.stage == Stage::Day && app.stage_zoom.is_none());
}

#[test]
fn schedule_summary_names_weekdays_and_end_limits() {
    let today = Date::from_ymd_opt(2026, 11, 23).unwrap();
    let mut form = Form::new(Some(today), today);
    form.unit = RepeatUnit::Weeks;
    form.weekdays = [true, false, true, false, true, false, false];
    form.ending = EndChoice::Count;
    form.count = 6;
    assert_eq!(form.schedule_summary(), "Mon, Wed, Fri · 6 occurrences");
    form.interval = 2;
    form.ending = EndChoice::Date;
    assert_eq!(
        form.schedule_summary(),
        "Every 2 Weeks · Mon, Wed, Fri · until 23 Nov 2026"
    );
}

#[test]
fn today_in_day_selects_today_without_scrolling() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.stage = Stage::Day;
    app.selected = app.today + Duration::days(1);
    app.go_to_today();
    assert!(app.calendar_scroll.is_none());
    assert_eq!(app.selected, app.today);
}

#[test]
fn previous_and_next_scroll_month_and_year_with_buttons_and_keys() {
    for stage in [Stage::Month, Stage::Year] {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
        ready(&mut app, &ctx);
        app.stage = stage;
        app.selected = month(app.today);
        app.reset_calendar();
        let original = app.selected;
        let offset = |app: &CalendarApp| match stage {
            Stage::Month => app.month_scroll_top,
            _ => app.year_offset.unwrap(),
        };
        for (input, direction) in [
            (Some("Next · Right Arrow"), 1),
            (None, -1),
            (Some("Previous · Left Arrow"), -1),
            (None, 1),
        ] {
            let destination = shift_month(
                app.selected,
                direction * if stage == Stage::Month { 1 } else { 12 },
            )
            .unwrap();
            if let Some(button) = input {
                click_control(&mut app, &ctx, button);
            } else {
                let key_code = if direction < 0 {
                    Key::ArrowLeft
                } else {
                    Key::ArrowRight
                };
                timed_frame(
                    &mut app,
                    &ctx,
                    0.02,
                    vec![key(key_code, Modifiers::NONE)],
                    Modifiers::NONE,
                );
            }
            assert_eq!(app.selected, destination);
            assert!(app.calendar_scroll.is_some());
            let start = offset(&app);
            timed_frame(&mut app, &ctx, 0.08, vec![], Modifiers::NONE);
            let middle = offset(&app);
            timed_frame(&mut app, &ctx, 0.30, vec![], Modifiers::NONE);
            assert!((middle - start) * direction as f32 > 0.0);
            assert!((offset(&app) - middle) * direction as f32 > 0.0);
            assert!(app.calendar_scroll.is_none());
            let expected = if stage == Stage::Month {
                app.month_heights
                    .iter()
                    .take(months_between(app.month_start, destination) as usize)
                    .sum::<f32>()
            } else {
                app.year_heights
                    .iter()
                    .take((destination.year() - app.year_start) as usize)
                    .sum::<f32>()
            };
            assert!((offset(&app) - expected).abs() < 1.0);
        }
        assert_eq!(app.selected, original);
    }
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
#[test]
fn ordinary_scrolling_works_in_every_view_and_sidebar() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let selected = month(app.today);
    let mut store = Store::default();
    for n in 0..60 {
        for dated in [true, false] {
            store
                .add(&Draft {
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                    title: format!("{} {n:03}", if dated { "Dated" } else { "Undated" }),
                    notes: String::new(),
                    due: dated.then_some(selected),
                    priority: 5,
                    rule: None,
                    finance: None,
                })
                .unwrap();
        }
    }
    app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));
    app.selected = selected;
    for stage in [Stage::Year, Stage::Month, Stage::Day] {
        app.stage = stage;
        app.reset_calendar();
        for _ in 0..3 {
            timed_frame(&mut app, &ctx, 0.03, vec![], Modifiers::NONE);
        }
        let before = app.calendar_paint.as_ref().unwrap().clone();
        scroll_view(&mut app, &ctx, pos2(400.0, 350.0));
        let after = app.calendar_paint.as_ref().unwrap();
        assert!(
            before.elements.iter().any(|(k, v)| !matches!(
                k,
                ElementId::MonthSurface(_) | ElementId::DaySurface(_)
            ) && after.elements.get(k).is_some_and(|a| a
                .bounds
                .center()
                .y
                < v.bounds.center().y - 1.0)),
            "calendar did not scroll at stage {}",
            stage as u8
        );
    }
    app.list = true;
    app.refresh(true);
    let before = timed_frame(&mut app, &ctx, 0.03, vec![], Modifiers::NONE);
    let after = scroll_view(&mut app, &ctx, pos2(400.0, 350.0));
    let old = text_positions(&before, "Dated");
    let new = text_positions(&after, "Dated");
    assert!(
        old.iter()
            .any(|(k, y)| new.get(k).is_some_and(|n| n < &(y - 1.0))),
        "List did not scroll"
    );
    let dated_top = app.list_state.scroll_top;
    let before = timed_frame(&mut app, &ctx, 0.03, vec![], Modifiers::NONE);
    let after = scroll_view(&mut app, &ctx, pos2(850.0, 350.0));
    let old = text_positions(&before, "Undated");
    let new = text_positions(&after, "Undated");
    assert!(
        old.iter()
            .any(|(k, y)| new.get(k).is_some_and(|n| n < &(y - 1.0))),
        "Undated sidebar did not scroll"
    );
    click_control(&mut app, &ctx, "Completed");
    assert_eq!(app.list_view, ListView::Completed);
    click_control(&mut app, &ctx, "Completed");
    assert_eq!(app.list_view, ListView::Tasks);
    let restored = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!((app.list_state.scroll_top - dated_top).abs() < 1.0);
    assert!(!text_positions(&restored, "Dated").is_empty());
}
#[test]
fn pipeline_visits_month_in_both_directions_and_accepts_new_destination() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.selected = Date::from_ymd_opt(app.today.year(), 1, 7).unwrap();
    app.stage = Stage::Year;
    app.reset_calendar();
    timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
    let date = app.selected;
    app.set_stage(Stage::Day);
    assert!(app.stage == Stage::Month);
    assert!(app.target_stage == Some(Stage::Day));
    timed_frame(&mut app, &ctx, 0.1, vec![], Modifiers::NONE);
    assert!(app.stage_zoom.as_ref().unwrap().middle.is_some());
    let month_scene = app.stage_zoom.as_ref().unwrap().middle.as_ref().unwrap();
    assert!(
        month_scene
            .elements
            .contains_key(&ElementId::DayNumber(date))
    );
    assert!(app.stage_zoom.as_ref().unwrap().started.is_none());
    timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    assert!(app.stage_zoom.as_ref().unwrap().prepared_frame.is_some());
    assert!(app.stage_zoom.as_ref().unwrap().started.is_none());
    timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    let clock = app.stage_zoom.as_ref().unwrap().started;
    for _ in 0..3 {
        timed_frame(&mut app, &ctx, 0.1, vec![], Modifiers::NONE);
        assert_eq!(
            app.stage_zoom.as_ref().unwrap().started,
            clock,
            "the clock must not restart at Month"
        );
    }
    finish_transition(&mut app, &ctx);
    assert!(app.stage == Stage::Day);
    assert_eq!(app.selected, date);
    app.set_stage(Stage::Year);
    assert!(app.stage == Stage::Month);
    finish_transition(&mut app, &ctx);
    assert!(app.stage == Stage::Year);
    assert_eq!(app.selected, date);
    app.set_stage(Stage::Day);
    timed_frame(&mut app, &ctx, 0.1, vec![], Modifiers::NONE);
    app.set_stage(Stage::Year);
    assert!(app.stage_zoom.is_some());
    finish_transition(&mut app, &ctx);
    assert!(app.stage == Stage::Year);
}
#[test]
fn shared_text_stays_inside_calendar_and_toolbar_does_not_animate() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.selected = Date::from_ymd_opt(app.today.year(), 1, 7).unwrap();
    app.stage = Stage::Year;
    app.reset_calendar();
    timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
    let date = app.selected;
    let key = ElementId::MonthName(month(date));
    assert!(
        app.calendar_paint
            .as_ref()
            .unwrap()
            .elements
            .contains_key(&key)
    );
    app.set_stage(Stage::Month);
    timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    let out = timed_frame(
        &mut app,
        &ctx,
        StageZoom::DURATION * 0.15,
        vec![],
        Modifiers::NONE,
    );
    assert!(
        app.calendar_paint
            .as_ref()
            .unwrap()
            .elements
            .contains_key(&key)
    );
    let calendar = app.calendar_paint.as_ref().unwrap().bounds;
    let january: Vec<_> = out
        .shapes
        .iter()
        .filter(|s| {
            calendar.intersects(s.shape.visual_bounding_rect())
                && matches!(&s.shape,Shape::Text(t) if t.galley.text() == "January")
        })
        .collect();
    assert_eq!(
        january.len(),
        1,
        "shared month label should be painted once"
    );
    let rect = january[0].shape.visual_bounding_rect();
    let calendar = app.calendar_paint.as_ref().unwrap().bounds;
    assert!(january[0].clip_rect.intersect(calendar) == january[0].clip_rect);
    assert!(rect.intersects(calendar));
    assert!(out.shapes.iter().any(|s| matches!(&s.shape,Shape::Text(t) if t.galley.text()==date.year().to_string() && s.shape.visual_bounding_rect().bottom() < calendar.top())));
    assert!(january[0].clip_rect.contains(rect.center()));
    for day in 1..=15 {
        let id = ElementId::DayNumber(date.with_day(day).unwrap());
        assert!(
            app.stage_zoom
                .as_ref()
                .unwrap()
                .source
                .elements
                .contains_key(&id)
        );
        assert!(
            app.calendar_paint
                .as_ref()
                .unwrap()
                .elements
                .contains_key(&id)
        );
    }
    finish_transition(&mut app, &ctx);
    app.set_stage(Stage::Day);
    timed_frame(&mut app, &ctx, 0.1, vec![], Modifiers::NONE);
    let paint = app.calendar_paint.as_ref().unwrap();
    assert!(!paint.elements.contains_key(&key));
    assert!(paint.elements.contains_key(&ElementId::DayNumber(date)));
}
#[test]
fn scroll_settles_current_leg_cancels_pipeline_and_scrolls_immediately() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.selected = Date::from_ymd_opt(app.today.year(), 1, 7).unwrap();
    app.stage = Stage::Year;
    app.reset_calendar();
    timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
    app.set_stage(Stage::Day);
    timed_frame(
        &mut app,
        &ctx,
        0.02,
        vec![Event::PointerMoved(pos2(400.0, 350.0))],
        Modifiers::NONE,
    );
    let before = app.calendar_paint.as_ref().unwrap().clone();
    scroll_view(&mut app, &ctx, pos2(400.0, 350.0));
    assert!(app.stage == Stage::Month);
    assert!(app.stage_zoom.is_none() && app.target_stage.is_none());
    let after = app.calendar_paint.as_ref().unwrap();
    assert!(before.elements.iter().any(|(k, v)| {
        matches!(k, ElementId::DayNumber(_))
            && after
                .elements
                .get(k)
                .is_some_and(|a| a.bounds.center().y < v.bounds.center().y - 1.0)
    }));

    timed_frame(
        &mut app,
        &ctx,
        0.02,
        wheel(pos2(400.0, 350.0), Modifiers::ALT),
        Modifiers::ALT,
    );
    finish_transition(&mut app, &ctx);
    assert!(app.stage == Stage::Day);
}

#[test]
fn duplicate_titles_use_task_ids_and_completion_parts_are_retained() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.selected = month(app.today);
    let mut store = Store::default();
    let draft = Draft {
        title: "Same title".into(),
        notes: "Additional detail".into(),
        due: Some(app.selected),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 2,
        rule: None,
        finance: None,
    };
    let first = store.add(&draft).unwrap();
    let second = store.add(&draft).unwrap();
    store.toggle(first).unwrap();
    app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));
    app.reset_calendar();
    for _ in 0..3 {
        timed_frame(&mut app, &ctx, 0.03, vec![], Modifiers::NONE);
    }
    app.set_stage(Stage::Day);
    timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    let output = timed_frame(
        &mut app,
        &ctx,
        StageZoom::DURATION / 2.0,
        vec![],
        Modifiers::NONE,
    );
    let source = &app.stage_zoom.as_ref().unwrap().source;
    let target = app.calendar_paint.as_ref().unwrap();
    for id in [first, second] {
        for key in [ElementId::TaskSurface(id), ElementId::TaskTitle(id)] {
            assert!(source.elements.contains_key(&key));
            assert!(target.elements.contains_key(&key));
        }
        assert!(!source.elements.contains_key(&ElementId::TaskPriority(id)));
        assert!(!target.elements.contains_key(&ElementId::TaskPriority(id)));
    }
    assert!(source.elements.contains_key(&ElementId::TaskStrike(first)));
    assert!(target.elements.contains_key(&ElementId::TaskStrike(first)));
    assert!(!target.elements.contains_key(&ElementId::TaskStrike(second)));

    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0));
    for id in [first, second] {
        let key = ElementId::TaskTitle(id);
        let a = &source.elements[&key];
        let b = &target.elements[&key];
        let middle = interpolate_element(a, b, 0.5, screen);
        assert_eq!(middle.len(), 1);
        assert!(matches!(&middle[0].shape,Shape::Text(t) if t.galley.text() == "Same title"));
    }
    assert!(!output.shapes.is_empty());
}

#[test]
fn offscreen_selection_and_dense_transition_keep_the_pipeline_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.selected = Date::from_ymd_opt(app.today.year(), 12, 17).unwrap();
    let selected = app.selected;
    let mut store = Store::default();
    for n in 0..10_000 {
        store
            .add(&Draft {
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                title: format!("Dense task {n:05}"),
                notes: String::new(),
                due: Some(selected),
                priority: 5,
                rule: None,
                finance: None,
            })
            .unwrap();
    }
    app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));
    app.stage = Stage::Year;
    app.reset_calendar();
    timed_frame(&mut app, &ctx, 0.03, vec![], Modifiers::NONE);
    app.set_stage(Stage::Day);
    let start = Instant::now();
    let mut frames = 0;
    let mut saw_month = false;
    let mut warm_time = Wait::ZERO;
    let mut warm_frames = 0;
    let mut slowest = Wait::ZERO;
    for _ in 0..20 {
        let warm = app.stage_zoom.as_ref().is_some_and(|z| z.started.is_some());
        let frame_start = Instant::now();
        let output = timed_frame(&mut app, &ctx, 0.05, vec![], Modifiers::NONE);
        let elapsed = frame_start.elapsed();
        slowest = slowest.max(elapsed);
        if warm {
            warm_time += elapsed;
            warm_frames += 1;
        }
        frames += 1;
        saw_month |= app.stage == Stage::Month;
        assert!(output.shapes.len() < 3000);
        assert!(app.calendar_paint.as_ref().unwrap().elements.len() < 500);
        if let Some(zoom) = &app.stage_zoom {
            assert!(zoom.source.elements.len() < 500);
        }
        if app.stage_zoom.is_none() && app.target_stage.is_none() {
            break;
        }
    }
    eprintln!(
        "10,000-task pipeline: {frames} frames, mean {:?}",
        start.elapsed() / frames
    );
    eprintln!(
        "Prepared animation frames: {warm_frames}, mean {:?}; slowest frame including layout {:?}",
        warm_time / warm_frames.max(1),
        slowest
    );
    assert!(saw_month && app.stage == Stage::Day);
    assert!(app.stage_zoom.is_none() && app.target_stage.is_none());
    assert_eq!(app.selected, selected);
}

#[test]
fn transition_clock_starts_after_destination_layout_is_prepared() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.set_stage(Stage::Year);
    timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    assert!(app.stage_zoom.as_ref().unwrap().started.is_none());

    timed_frame(&mut app, &ctx, 5.0, vec![], Modifiers::NONE);
    assert_eq!(
        app.stage_zoom
            .as_ref()
            .unwrap()
            .progress(ctx.input(|i| i.time)),
        0.0
    );
    finish_transition(&mut app, &ctx);
    assert!(app.stage == Stage::Year);
}

#[test]
fn day_view_shows_one_date_and_keeps_task_cards_free_of_date_repetition() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    ctx.enable_accesskit();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let date = app.today + Duration::days(2);
    let mut store = Store::default();
    store
        .add(&Draft {
            title: "Ident Meeting".into(),
            notes: "Bring agenda".into(),
            due: Some(date),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 2,
            rule: None,
            finance: None,
        })
        .unwrap();
    app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));
    app.stage = Stage::Day;
    app.selected = date;
    app.reset_calendar();
    let output = timed_frame(&mut app, &ctx, 0.03, vec![], Modifiers::NONE);
    let bounds = app.calendar_paint.as_ref().unwrap().bounds;
    let texts: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|s| {
            if let Shape::Text(t) = &s.shape
                && s.shape
                    .visual_bounding_rect()
                    .intersect(s.clip_rect)
                    .intersects(bounds)
            {
                Some(t.galley.text())
            } else {
                None
            }
        })
        .collect();
    let weekday = date.format("%A").to_string();
    assert_eq!(texts.iter().filter(|s| s.starts_with(&weekday)).count(), 0);
    assert_eq!(texts.iter().filter(|s| **s == "In 2 Days").count(), 1);
    assert!(!texts.contains(&label(date, app.today).as_str()));
    assert!(
        texts.contains(&"Ident Meeting")
            && texts.contains(&"Bring agenda")
            && !texts.contains(&"P2")
    );
    assert!(
        output
            .platform_output
            .accesskit_update
            .as_ref()
            .is_some_and(|update| update.nodes.iter().any(|(_, node)| {
                node.label().is_some_and(|name| {
                    name.contains("Ident Meeting") && name.contains("Priority 2")
                })
            }))
    );
    assert!(bounds.contains(edit_button_rect(&output).center()));

    let heading: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|s| {
            if let Shape::Text(t) = &s.shape
                && s.shape.visual_bounding_rect().bottom() < bounds.top()
            {
                Some(t.galley.text())
            } else {
                None
            }
        })
        .collect();
    assert!(heading.contains(&date.format("%A, ").to_string().as_str()));
    assert!(heading.contains(&date.day().to_string().as_str()));
    assert!(heading.contains(&date.format("%B").to_string().as_str()));
    assert!(heading.contains(&date.year().to_string().as_str()));
    app.list = true;
    app.refresh(true);
    let list = timed_frame(&mut app, &ctx, 0.03, vec![], Modifiers::NONE);
    assert_eq!(
        list.shapes.iter().filter(|shape| matches!(&shape.shape, Shape::Text(t) if t.galley.text() == label(date, app.today))).count(),
        1,
        "date appears only in its List group heading"
    );
    for (offset, expected) in [
        (0, "Today"),
        (1, "Tomorrow"),
        (2, "In 2 Days"),
        (-1, "1 Day Overdue"),
        (-2, "2 Days Overdue"),
    ] {
        assert_eq!(
            relative_label(app.today + Duration::days(offset), app.today),
            expected
        );
    }
}

#[test]
fn offscreen_month_dates_keep_shared_geometry_and_full_opacity_in_both_directions() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);

    let selected = Date::from_ymd_opt(app.today.year(), 3, 7).unwrap();
    app.selected = selected;
    app.stage = Stage::Year;
    app.reset_calendar();
    timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
    app.set_stage(Stage::Month);
    for _ in 0..3 {
        timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    }
    let source = &app.stage_zoom.as_ref().unwrap().source;
    let target = app.calendar_paint.as_ref().unwrap();
    let mut offscreen = 0;
    for day in 1..=31 {
        let date = selected.with_day(day).unwrap();
        let key = ElementId::DayNumber(date);
        let a = &source.elements[&key];
        let b = &target.elements[&key];
        if !b.bounds.intersects(target.bounds) {
            offscreen += 1;
        }
        for (from, to) in [(a, b), (b, a)] {
            let shapes = interpolate_element(from, to, 0.5, target.bounds);
            assert_eq!(shapes.len(), 1);
            let Shape::Text(text) = &shapes[0].shape else {
                panic!("date must remain text");
            };
            assert_eq!(
                text.opacity_factor, 1.0,
                "offscreen dates should move rather than fade"
            );
            assert_eq!(text.galley.text(), day.to_string());
            assert_eq!(shapes[0].clip_rect, target.bounds);
        }
    }
    assert!(offscreen > 0, "fixture must exercise offscreen dates");
    let final_key = ElementId::DayNumber(selected.with_day(31).unwrap());
    let output = timed_frame(&mut app, &ctx, 0.05, vec![], Modifiers::NONE);
    assert!(output.shapes.iter().any(|s| matches!(&s.shape,Shape::Text(t) if t.galley.text()=="31" && t.opacity_factor==1.0 && s.clip_rect==app.calendar_paint.as_ref().unwrap().bounds)));
    finish_transition(&mut app, &ctx);
    app.set_stage(Stage::Year);
    for _ in 0..3 {
        timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    }
    assert!(
        app.stage_zoom
            .as_ref()
            .unwrap()
            .source
            .elements
            .contains_key(&final_key)
    );
    assert!(
        app.calendar_paint
            .as_ref()
            .unwrap()
            .elements
            .contains_key(&final_key)
    );
    finish_transition(&mut app, &ctx);
}

#[test]
fn month_and_day_share_panel_marker_and_task_anchors_with_working_controls() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.selected = month(app.today);
    let date = app.selected;
    let mut store = Store::default();
    let id = store
        .add(&Draft {
            title: "Anchored task".into(),
            notes: "Details inside the panel".into(),
            due: Some(date),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 2,
            rule: None,
            finance: None,
        })
        .unwrap();
    app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));
    app.reset_calendar();
    for _ in 0..3 {
        timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
    }
    let marker = app.calendar_paint.as_ref().unwrap().elements[&ElementId::DayNumber(date)]
        .bounds
        .center();
    for pressed in [true, false] {
        timed_frame(
            &mut app,
            &ctx,
            0.01,
            vec![
                Event::PointerMoved(marker),
                Event::PointerButton {
                    pos: marker,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
            Modifiers::NONE,
        );
    }
    for _ in 0..3 {
        timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    }
    let source = &app.stage_zoom.as_ref().unwrap().source;
    let cell = source.cards[&date];
    let task = source.elements[&ElementId::TaskSurface(id)].bounds;
    assert!((task.left() - cell.left() - DAY_PADDING).abs() < 0.1);
    assert!((cell.right() - task.right() - DAY_PADDING).abs() < 0.1);
    assert!(cell.bottom() - task.bottom() >= DAY_PADDING - 0.1);
    let target = app.calendar_paint.as_ref().unwrap();
    for key in [
        ElementId::DaySurface(date),
        ElementId::DayNumber(date),
        ElementId::TaskSurface(id),
        ElementId::TaskTitle(id),
    ] {
        assert!(
            source.elements.contains_key(&key),
            "missing Month anchor {key:?}"
        );
        assert!(
            target.elements.contains_key(&key),
            "missing Day anchor {key:?}"
        );
    }
    assert!(!source.elements.contains_key(&ElementId::TaskEdit(id)));
    assert!(target.elements.contains_key(&ElementId::TaskEdit(id)));
    let key = ElementId::DaySurface(date);
    let old = &source.elements[&key];
    let new = &target.elements[&key];
    assert!(new.bounds.width() > old.bounds.width());
    let Shape::Rect(a) = &old.shapes[0].shape else {
        panic!("expected Month cell");
    };
    let Shape::Rect(b) = &new.shapes[0].shape else {
        panic!("expected Day panel");
    };
    assert_eq!(a.fill, month_day_fill(date));
    assert_eq!(b.fill, BASE);
    assert_eq!(a.corner_radius, CornerRadius::ZERO);
    assert_eq!(a.stroke, Stroke::NONE);
    assert_eq!(b.corner_radius, PANEL_RADIUS.into());
    assert_eq!(b.stroke, Stroke::new(1.0, LINE));
    assert!(
        new.bounds
            .contains_rect(target.elements[&ElementId::DayNumber(date)].bounds)
    );
    assert!(
        new.bounds
            .contains_rect(target.elements[&ElementId::TaskSurface(id)].bounds)
    );
    finish_transition(&mut app, &ctx);
    let paint = app.calendar_paint.as_ref().unwrap();
    let edit = paint.elements[&ElementId::TaskEdit(id)].bounds.center();
    for pressed in [true, false] {
        timed_frame(
            &mut app,
            &ctx,
            0.02,
            vec![
                Event::PointerMoved(edit),
                Event::PointerButton {
                    pos: edit,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
            Modifiers::NONE,
        );
    }
    assert_eq!(app.editor.as_ref().unwrap().id, Some(id));
    app.editor = None;
    app.set_stage(Stage::Month);
    for _ in 0..3 {
        timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    }
    assert!(
        app.stage_zoom
            .as_ref()
            .unwrap()
            .source
            .elements
            .contains_key(&key)
    );
    assert!(
        app.calendar_paint
            .as_ref()
            .unwrap()
            .elements
            .contains_key(&key)
    );
    finish_transition(&mut app, &ctx);

    app.selected = date + Duration::days(1);
    app.set_stage(Stage::Day);
    finish_transition(&mut app, &ctx);
    let paint = app.calendar_paint.as_ref().unwrap();
    assert!(
        paint
            .elements
            .contains_key(&ElementId::DayNumber(app.selected))
    );
    assert!(
        paint
            .elements
            .contains_key(&ElementId::DaySurface(app.selected))
    );
    assert!(
        !paint
            .elements
            .keys()
            .any(|k| matches!(k, ElementId::TaskSurface(_)))
    );
}

#[test]
fn day_marker_and_today_highlight_remain_fixed_while_tasks_scroll() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let mut store = Store::default();
    for n in 0..40 {
        store
            .add(&Draft {
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                title: format!("Task {n:03}"),
                notes: String::new(),
                due: Some(app.today),
                priority: 5,
                rule: None,
                finance: None,
            })
            .unwrap();
    }
    app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));
    app.stage = Stage::Day;
    app.reset_calendar();
    let before = timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
    let geometry = app.calendar_paint.as_ref().unwrap().clone();
    let panel = geometry.elements[&ElementId::DaySurface(app.today)].bounds;
    let marker = geometry.elements[&ElementId::Highlight(app.today)].bounds;
    assert_eq!(marker.min, panel.min + vec2(16.0, 16.0));
    let card = geometry
        .elements
        .iter()
        .find_map(|(key, element)| {
            matches!(key, ElementId::TaskSurface(_)).then_some(element.bounds)
        })
        .unwrap();
    assert_eq!(card.left() - panel.left(), 16.0);
    assert_eq!(panel.right() - card.right(), 16.0);
    assert_eq!(card.top() - marker.bottom(), 12.0);

    let after = scroll_view(&mut app, &ctx, pos2(400.0, 350.0));
    let paint = app.calendar_paint.as_ref().unwrap();
    for key in [
        ElementId::DaySurface(app.today),
        ElementId::DayNumber(app.today),
        ElementId::Highlight(app.today),
    ] {
        assert_eq!(geometry.elements[&key].bounds, paint.elements[&key].bounds);
    }
    let a = text_positions(&before, "Task");
    let b = text_positions(&after, "Task");
    assert!(
        a.iter()
            .any(|(key, y)| b.get(key).is_some_and(|new| new < y))
    );
}
#[test]
fn partial_neighbor_months_keep_all_dates_and_badges_across_year_boundaries() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    for (month_number, scroll_delta) in [(10, 300.0), (11, -120.0), (12, 300.0), (1, -120.0)] {
        app.stop_transition();
        app.stage = Stage::Month;
        app.selected = Date::from_ymd_opt(2026, month_number, 18).unwrap();
        let mut store = Store::default();
        for offset in [-1, 0, 1] {
            let due = shift_month(month(app.selected), offset).unwrap();
            store
                .add(&Draft {
                    title: "Boundary task".into(),
                    notes: String::new(),
                    due: Some(due),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                    priority: 5,
                    rule: None,
                    finance: None,
                })
                .unwrap();
        }
        app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));
        app.month_layouts.clear();
        app.reset_calendar();
        timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
        app.calendar_offset = Some(if scroll_delta > 0.0 {
            app.month_heights.iter().take(4).sum::<f32>()
                - app.calendar_paint.as_ref().unwrap().bounds.height() * 0.5
        } else {
            app.month_heights.iter().take(3).sum::<f32>() + scroll_delta
        });
        for _ in 0..2 {
            timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
        }
        let source = app.calendar_paint.as_ref().unwrap().clone();
        assert!(
            source.month_sections.len() >= 2,
            "fixture must include partial neighboring months"
        );
        let required = source.month_sections.clone();
        let offscreen = source
            .elements
            .iter()
            .filter(|(key, e)| {
                matches!(key,ElementId::DayNumber(date) if required.contains(&month(*date)))
                    && !e.bounds.intersects(source.bounds)
            })
            .count();
        assert!(offscreen > 0);
        app.set_stage(Stage::Year);
        for _ in 0..3 {
            timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
        }
        let target = app.calendar_paint.as_ref().unwrap();
        for date in &required {
            for day in 1..=31 {
                let Some(date) = date.with_day(day) else {
                    break;
                };
                let key = ElementId::DayNumber(date);
                let from = &source.elements[&key];
                let to = &target.elements[&key];
                for (a, b) in [(from, to), (to, from)] {
                    let painted = interpolate_element(a, b, 0.5, target.bounds);
                    assert_eq!(painted.len(), 1);
                    assert_eq!(painted[0].clip_rect, target.bounds);
                    let Shape::Text(text) = &painted[0].shape else {
                        panic!("date must be text");
                    };
                    assert_eq!(
                        text.opacity_factor, 1.0,
                        "{date} must move rather than fade"
                    );
                }
            }
            for weekday in 0..7 {
                let key = ElementId::Weekday(*date, weekday);
                assert!(source.elements.contains_key(&key));
                assert!(target.elements.contains_key(&key));
            }
            let key = ElementId::TaskBadge(*date);
            assert!(
                target.elements.contains_key(&key),
                "missing badge destination for {date}"
            );
            assert!(
                target
                    .elements
                    .contains_key(&ElementId::MonthSurface(*date))
            );
        }
        if month_number == 12 {
            assert!(required.iter().any(|date| date.year() == 2027));
            let january = Date::from_ymd_opt(2027, 1, 1).unwrap();
            assert!(
                !target.elements[&ElementId::DayNumber(january)]
                    .bounds
                    .intersects(target.bounds),
                "next year's card must be prepared even when fully clipped"
            );
        }
        finish_transition(&mut app, &ctx);
        app.set_stage(Stage::Month);
        for _ in 0..3 {
            timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
        }
        let target = app.calendar_paint.as_ref().unwrap();
        let year = &app.stage_zoom.as_ref().unwrap().source;
        for date in &target.month_sections {
            for day in 1..=31 {
                let Some(date) = date.with_day(day) else {
                    break;
                };
                assert!(
                    year.elements.contains_key(&ElementId::DayNumber(date)),
                    "missing reverse origin for {date}"
                );
            }
        }
        finish_transition(&mut app, &ctx);
    }
}

#[test]
fn visible_digits_are_centered_at_fractional_and_integer_display_scales() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let ctx = Context::default();
        ctx.set_pixels_per_point(scale);
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            for size in [8.0, 10.0, 14.0, 22.0] {
                for number in (1..=31).chain([99, 100, 999, 1000]) {
                    let galley = ui.painter().layout_no_wrap(
                        number.to_string(),
                        FontId::proportional(size),
                        INK,
                    );
                    let center = pos2(125.25, 95.5);
                    let shape = aligned_galley(center, Align2::CENTER_CENTER, galley, INK);
                    assert!(
                        shape.visual_bounding_rect().center().distance(center) < 0.001,
                        "{number} at font {size}, scale {scale}"
                    );
                }
            }

            let galley =
                ui.painter()
                    .layout_no_wrap("November".into(), FontId::proportional(18.0), INK);
            let shape = aligned_galley(pos2(20.0, 40.0), Align2::LEFT_CENTER, galley, INK);
            let bounds = shape.visual_bounding_rect();
            assert!((bounds.left() - 20.0).abs() < 0.001);
            assert!((bounds.center().y - 40.0).abs() < 0.001);
        });
        output.textures_delta.clear();
    }
}

#[test]
fn year_marker_badge_and_prepared_animation_share_exact_glyph_alignment() {
    let ctx = Context::default();
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
    let mut store = Store::default();
    store
        .add(&Draft {
            title: "Counted task".into(),
            notes: String::new(),
            due: Some(today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        })
        .unwrap();
    let snapshot = Snapshot::new(store, today);
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
            ..Default::default()
        },
        |ui| {
            begin_capture(&ctx, today, Default::default());
            capture_enabled(&ctx, true);
            let start = paint_index(ui);
            let rect = Rect::from_min_size(pos2(20.0, 30.0), vec2(280.0, 320.0));
            year_card_geometry(ui, month(today), rect);
            let count_on = |date| snapshot.index.counts.get(&date).copied().unwrap_or(0);
            mini_month(
                ui,
                &count_on,
                &|date| snapshot.index.event_colors_on(&snapshot.store, date),
                month(today),
                today,
                None,
                rect,
                &mut Vec::new(),
            );
            capture_span(ui, start);
            let scene = CalendarPaint::capture(&ctx, ui.clip_rect(), BTreeMap::new());
            let number = &scene.elements[&ElementId::DayNumber(today)];
            let marker = &scene.elements[&ElementId::Highlight(today)];
            assert!(number.bounds.center().distance(marker.bounds.center()) < 0.001);
            let count = &scene.elements[&ElementId::TaskCount(today)];
            let badge = &scene.elements[&ElementId::TaskBadge(today)];
            assert!(count.bounds.center().distance(badge.bounds.center()) < 0.001);
            let mut prepared = scene.clone();
            prepared.elements.clear();
            prepared.complete_year_months(
                ui,
                &[month(today)].into_iter().collect(),
                &count_on,
                today,
            );
            for (key, element) in &scene.elements {
                if let Some(copy) = prepared.elements.get(key) {
                    assert!(
                        element.bounds.min.distance(copy.bounds.min) < 0.001,
                        "{key:?} moved during preparation"
                    );
                    assert!(
                        element.bounds.max.distance(copy.bounds.max) < 0.001,
                        "{key:?} changed size during preparation"
                    );
                }
            }
        },
    );
    output.textures_delta.clear();
}

#[test]
fn title_only_keyboard_entry_saves_and_reopens_from_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, path.clone());
    ready(&mut app, &ctx);
    frame(
        &mut app,
        &ctx,
        vec![key(Key::N, Modifiers::CTRL)],
        Modifiers::CTRL,
    );
    assert!(app.editor.is_some());
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("Call the dentist".into())],
        Modifiers::NONE,
    );
    assert_eq!(app.editor.as_ref().unwrap().form.title, "Call the dentist");
    frame(
        &mut app,
        &ctx,
        vec![key(Key::Enter, Modifiers::CTRL)],
        Modifiers::CTRL,
    );
    ready(&mut app, &ctx);
    assert!(app.editor.is_none());
    let task = app
        .snapshot
        .as_ref()
        .unwrap()
        .store
        .tasks
        .values()
        .next()
        .unwrap();
    assert_eq!(task.title, "Call the dentist");
    assert_eq!(task.due, Some(app.today));
    assert_eq!(task.priority, 5);
    let saved: Store = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(saved.tasks.len(), 1);
}
#[test]
fn year_blocks_task_creation_and_modal_blocks_navigation() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.stage = Stage::Year;
    app.reset_calendar();
    frame(
        &mut app,
        &ctx,
        vec![key(Key::N, Modifiers::CTRL)],
        Modifiers::CTRL,
    );
    assert!(app.editor.is_none());
    app.list = true;
    app.refresh(true);
    frame(
        &mut app,
        &ctx,
        vec![key(Key::N, Modifiers::CTRL)],
        Modifiers::CTRL,
    );
    assert!(app.editor.is_some());
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let before = app.selected;
    frame(
        &mut app,
        &ctx,
        vec![key(Key::ArrowRight, Modifiers::NONE)],
        Modifiers::NONE,
    );
    assert_eq!(app.selected, before);
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("Draft".into())],
        Modifiers::NONE,
    );
    assert_eq!(app.editor.as_ref().unwrap().form.title, "Draft");
    frame(
        &mut app,
        &ctx,
        vec![key(Key::Escape, Modifiers::NONE)],
        Modifiers::NONE,
    );
    assert!(app.editor.is_none());
    click_label(&mut app, &ctx, "Undo");
    assert_eq!(app.editor.as_ref().unwrap().form.title, "Draft");
    assert!(app.cancelled_draft.is_none());
}
#[test]
fn sidebar_only_contains_populated_sections() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    assert!(app.calendar_sidebar.values.is_empty());
    for due in [
        None,
        Some(app.today - Duration::days(1)),
        Some(app.today),
        Some(app.today + Duration::days(1)),
    ] {
        app.send(Command::Add(Draft {
            title: "Task".into(),
            notes: String::new(),
            due,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        }));
        ready(&mut app, &ctx);
        assert_eq!(app.calendar_sidebar.values.len(), 2);
        assert!(matches!(&app.calendar_sidebar.values[0], Row::Undated) == due.is_none());
        assert_eq!(
            matches!(&app.calendar_sidebar.values[0], Row::Today),
            due == Some(app.today)
        );
        assert!(
            matches!(&app.calendar_sidebar.values[0], Row::Later)
                == due.is_some_and(|d| d > app.today)
        );
        assert!(
            matches!(&app.calendar_sidebar.values[0], Row::Heading(s) if s == "Overdue")
                == due.is_some_and(|d| d < app.today)
        );
        let id = *app
            .snapshot
            .as_ref()
            .unwrap()
            .store
            .tasks
            .keys()
            .next()
            .unwrap();
        app.send(Command::Remove(id, false));
        ready(&mut app, &ctx);
        assert!(app.calendar_sidebar.values.is_empty());
    }
}

#[test]
fn today_sidebar_stays_on_the_current_date_and_preserves_priority_order() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    let today = Local::now().date_naive();
    let mut store = Store::default();
    let draft = Draft {
        title: "Today later priority".into(),
        notes: String::new(),
        due: Some(today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    };
    let low = store.add(&draft).unwrap();
    let high = store
        .add(&Draft {
            title: "Today higher priority".into(),
            priority: 1,
            ..draft.clone()
        })
        .unwrap();
    let overdue = store
        .add(&Draft {
            title: "Overdue example".into(),
            due: Some(today - Duration::days(1)),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            ..draft.clone()
        })
        .unwrap();
    let undated = store.add(&Draft { due: None, ..draft }).unwrap();
    let mut app =
        CalendarApp::with_worker(&ctx, today, Worker::start_sample(store, today, ctx.clone()));
    app.stage = Stage::Day;
    app.selected = today + Duration::days(3);
    ready(&mut app, &ctx);
    let expected = [
        Row::Heading("Overdue".into()),
        Row::Task(overdue),
        Row::Today,
        Row::Task(high),
        Row::Task(low),
        Row::Undated,
        Row::Task(undated),
    ];
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    label_center(&output, "Today");
    assert!(app.calendar_sidebar.values == expected);
    for done in [true, false] {
        click_label(&mut app, &ctx, "Today higher priority");
        ready(&mut app, &ctx);
        assert_eq!(app.snapshot.as_ref().unwrap().store.tasks[&high].done, done);
        assert!(app.calendar_sidebar.values == expected);
    }
    app.navigate(1);
    assert!(app.calendar_sidebar.values == expected);
    app.switch_screen(true, 0.0);
    assert_eq!(app.list_state.undated, [undated]);
}

#[test]
fn day_sidebar_excludes_selected_tasks_after_navigation_and_series_completion() {
    let ctx = Context::default();
    let today = Local::now().date_naive();
    let mut store = Store::default();
    let mut draft = Draft {
        title: "Call".into(),
        notes: String::new(),
        due: Some(today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    };
    let today_task = store.add(&draft).unwrap();
    draft.due = Some(today + Duration::days(1));
    let one_off = store.add(&draft).unwrap();
    draft.rule = Some(Rule {
        frequency: Frequency::Days,
        interval: 1,
        ending: Ending::Count(2),
    });
    store.add(&draft).unwrap();
    store.ensure(today + Duration::days(2)).unwrap();
    let series = store
        .tasks
        .values()
        .find(|task| task.occurrence.is_some() && task.due == draft.due)
        .unwrap()
        .id;
    let mut app =
        CalendarApp::with_worker(&ctx, today, Worker::start_sample(store, today, ctx.clone()));
    app.stage = Stage::Day;
    ready(&mut app, &ctx);
    assert!(!app.calendar_sidebar.values.contains(&Row::Today));
    assert!(app.calendar_sidebar.values.contains(&Row::Task(series)));
    app.navigate(1);
    assert!(app.calendar_sidebar.values == [Row::Today, Row::Task(today_task)]);
    assert!(app.day_rows.values.contains(&Row::Task(one_off)));
    assert!(app.day_rows.values.contains(&Row::Task(series)));
    app.act(Action::Toggle(series));
    ready(&mut app, &ctx);
    let next = app
        .snapshot
        .as_ref()
        .unwrap()
        .index
        .on(today + Duration::days(2))[0];
    assert!(app.calendar_sidebar.values.contains(&Row::Task(next)));
    app.navigate(1);
    assert!(!app.calendar_sidebar.values.contains(&Row::Task(next)));
    assert!(app.calendar_sidebar.values.contains(&Row::Task(one_off)));
}

#[test]
fn year_sidebar_can_complete_reopen_and_edit_an_overdue_task() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    ctx.enable_accesskit();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.send(Command::Add(Draft {
        title: "Overdue task".into(),
        notes: String::new(),
        due: Some(app.today - Duration::days(2)),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    }));
    ready(&mut app, &ctx);
    let id = app.sidebar_overdue[0];
    app.send(Command::Add(Draft {
        title: "Another overdue task".into(),
        notes: String::new(),
        due: Some(app.today - Duration::days(1)),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    }));
    ready(&mut app, &ctx);
    let previous_rows = app.calendar_sidebar.values.clone();
    app.set_stage(Stage::Year);
    finish_transition(&mut app, &ctx);
    click_label(&mut app, &ctx, "Overdue task");
    ready(&mut app, &ctx);
    assert!(app.calendar_sidebar.values == previous_rows);
    assert_eq!(app.snapshot.as_ref().unwrap().index.overdue.len(), 1);
    click_label(&mut app, &ctx, "Overdue task");
    ready(&mut app, &ctx);
    assert_eq!(app.snapshot.as_ref().unwrap().index.overdue.len(), 2);
    click_control(&mut app, &ctx, "Edit Task");
    assert_eq!(app.editor.as_ref().unwrap().id, Some(id));
    assert!(app.stage == Stage::Year);
}

#[test]
fn overdue_reopen_updates_the_sidebar_while_saving_and_rolls_back_on_failure() {
    for (has_other_overdue, has_other_sections) in [(false, false), (false, true), (true, true)] {
        let ctx = Context::default();
        style(&ctx);
        let today = Local::now().date_naive();
        let mut store = Store::default();
        let draft = Draft {
            title: "Meeting".into(),
            notes: String::new(),
            due: Some(today - Duration::days(1)),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 2,
            rule: None,
            finance: None,
        };
        let reopened = store.add(&draft).unwrap();
        store.toggle(reopened).unwrap();
        let mut existing = Vec::new();
        if has_other_overdue {
            for (title, priority) in [("Original", 1), ("Follow-up", 3)] {
                existing.push(
                    store
                        .add(&Draft {
                            title: title.into(),
                            priority,
                            ..draft.clone()
                        })
                        .unwrap(),
                );
            }
        }
        let heading = Row::Heading("Overdue".into());
        let mut before: Vec<_> = if has_other_overdue {
            std::iter::once(heading.clone())
                .chain(existing.iter().copied().map(Row::Task))
                .collect()
        } else {
            Vec::new()
        };
        let mut after = if has_other_overdue {
            before.clone()
        } else {
            vec![heading]
        };
        after.insert(if has_other_overdue { 2 } else { 1 }, Row::Task(reopened));
        if has_other_sections {
            let undated = store
                .add(&Draft {
                    title: "An undated task".into(),
                    due: None,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                    ..draft.clone()
                })
                .unwrap();
            let later = store
                .add(&Draft {
                    title: "A future task".into(),
                    due: Some(today + Duration::days(3)),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                    ..draft.clone()
                })
                .unwrap();
            let sections = [
                Row::Undated,
                Row::Task(undated),
                Row::Later,
                Row::Task(later),
            ];
            before.extend_from_slice(&sections);
            after.extend(sections);
        }

        let (send, commands) = std::sync::mpsc::channel();
        let (replies, receive) = std::sync::mpsc::channel();
        let mut app = CalendarApp::with_worker(&ctx, today, Worker { send, receive });
        app.snapshot = Some(Arc::new(Snapshot::new(store.clone(), today)));
        app.refresh(true);
        let reply = |snapshot| {
            replies
                .send(crate::worker::Reply {
                    snapshot,
                    mutation: true,
                    toggle: Some(reopened),
                    warning: None,
                    preview: false,
                    can_undo: false,
                    saved_change: None,
                })
                .unwrap();
        };

        app.act(Action::Toggle(reopened));
        assert!(matches!(commands.try_recv(), Ok(Command::Toggle(id)) if id == reopened));
        assert!(app.calendar_sidebar.values == after);
        let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
        label_center(
            &output,
            if has_other_overdue {
                "Overdue · 3"
            } else {
                "Overdue · 1"
            },
        );
        reply(Err("Disk is full".into()));
        app.poll();
        assert!(app.calendar_sidebar.values == before);
        assert!(app.snapshot.as_ref().unwrap().store.tasks[&reopened].done);

        app.switch_screen(true, 0.0);
        app.act(Action::Toggle(reopened));
        assert!(matches!(commands.try_recv(), Ok(Command::Toggle(id)) if id == reopened));
        app.switch_screen(false, 0.0);
        assert!(app.calendar_sidebar.values == after);
        store.toggle(reopened).unwrap();
        reply(Ok(Arc::new(Snapshot::new(store, today))));
        app.poll();
        assert!(app.calendar_sidebar.values == after);
        assert!(app.sidebar_overdue.contains(&reopened));
    }
}

#[test]
fn returning_to_calendar_refreshes_retained_overdue_cards() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    let today = Local::now().date_naive();
    let mut store = Store::default();
    let draft = Draft {
        title: "Old task".into(),
        notes: String::new(),
        due: Some(today - Duration::days(1)),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    };
    let id = store.add(&draft).unwrap();
    let other = store
        .add(&Draft {
            title: "Still overdue".into(),
            ..draft
        })
        .unwrap();
    let mut app =
        CalendarApp::with_worker(&ctx, today, Worker::start_sample(store, today, ctx.clone()));
    ready(&mut app, &ctx);
    app.switch_screen(true, 0.0);
    app.switch_screen(false, 0.0);
    app.act(Action::Toggle(id));
    ready(&mut app, &ctx);
    assert_eq!(app.snapshot.as_ref().unwrap().index.overdue, vec![other]);
    assert!(app.calendar_sidebar.values.contains(&Row::Task(id)));
    let calendar = app.calendar_paint.as_ref().unwrap().bounds;
    frame(
        &mut app,
        &ctx,
        wheel(calendar.center(), Modifiers::NONE),
        Modifiers::NONE,
    );
    assert!(app.calendar_sidebar.values.contains(&Row::Task(id)));
    app.switch_screen(true, 0.0);
    app.switch_screen(false, 0.0);
    assert!(!app.calendar_sidebar.values.contains(&Row::Task(id)));
    assert!(app.calendar_sidebar.values.contains(&Row::Task(other)));
}

#[test]
fn completing_the_last_overdue_task_hides_the_section_and_reopening_restores_it() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    let today = Local::now().date_naive();
    let overdue_date = today - Duration::days(1);
    let mut store = Store::default();
    let draft = Draft {
        title: "Past-due meeting".into(),
        notes: String::new(),
        due: Some(overdue_date),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    };
    let overdue = store.add(&draft).unwrap();
    let later = store
        .add(&Draft {
            title: "Upcoming meeting".into(),
            due: Some(today + Duration::days(2)),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            ..draft
        })
        .unwrap();
    let (send, _commands) = std::sync::mpsc::channel();
    let (replies, receive) = std::sync::mpsc::channel();
    let mut app = CalendarApp::with_worker(&ctx, today, Worker { send, receive });
    app.snapshot = Some(Arc::new(Snapshot::new(store.clone(), today)));
    app.stage = Stage::Day;
    app.selected = overdue_date;
    app.reset_calendar();
    let reply = |snapshot| {
        replies
            .send(crate::worker::Reply {
                snapshot,
                mutation: true,
                toggle: Some(overdue),
                warning: None,
                preview: false,
                can_undo: false,
                saved_change: None,
            })
            .unwrap();
    };

    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    app.act(Action::Toggle(overdue));
    assert!(app.calendar_sidebar.values == [Row::Later, Row::Task(later)]);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(find_label_center(&output, "Overdue · 0").is_none());
    label_center(&output, "Past-due meeting");
    label_center(&output, "Upcoming meeting");
    reply(Err("Disk is full".into()));
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let output = timed_frame(&mut app, &ctx, 0.2, vec![], Modifiers::NONE);
    assert!(find_label_center(&output, "Overdue · 1").is_none());
    assert!(!app.calendar_sidebar.values.contains(&Row::Task(overdue)));
    app.navigate(1);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let output = timed_frame(&mut app, &ctx, 0.2, vec![], Modifiers::NONE);
    label_center(&output, "Overdue · 1");
    assert!(app.calendar_sidebar.values.contains(&Row::Task(overdue)));

    app.navigate(-1);
    app.act(Action::Toggle(overdue));
    store.toggle(overdue).unwrap();
    reply(Ok(Arc::new(Snapshot::new(store, today))));
    app.poll();
    assert!(app.calendar_sidebar.values == [Row::Later, Row::Task(later)]);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    timed_frame(&mut app, &ctx, 0.2, vec![], Modifiers::NONE);
    click_label(&mut app, &ctx, "Past-due meeting");
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let output = timed_frame(&mut app, &ctx, 0.2, vec![], Modifiers::NONE);
    assert!(find_label_center(&output, "Overdue · 1").is_none());
    assert!(!app.calendar_sidebar.values.contains(&Row::Task(overdue)));
    app.navigate(1);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let output = timed_frame(&mut app, &ctx, 0.2, vec![], Modifiers::NONE);
    label_center(&output, "Overdue · 1");
    assert!(app.calendar_sidebar.values.contains(&Row::Task(overdue)));
}

#[test]
fn month_heading_repeats_toolbar_then_scrolls_away_at_next_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.selected = Date::from_ymd_opt(2026, 10, 18).unwrap();
    app.reset_calendar();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let paint = app.calendar_paint.as_ref().unwrap();
    let heading = &paint.elements[&ElementId::MonthName(month(app.selected))];
    assert!(paint.bounds.contains_rect(heading.bounds));
    assert!((heading.bounds.left() - paint.bounds.left()).abs() < 1.0);
    let offset = app.month_heights.iter().take(4).sum::<f32>()
        - app.calendar_paint.as_ref().unwrap().bounds.height() * 0.5;
    app.calendar_offset = Some(offset);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let out = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let bounds = app.calendar_paint.as_ref().unwrap().bounds;
    let labels: Vec<_> = out
        .shapes
        .iter()
        .filter_map(|s| {
            if let Shape::Text(t) = &s.shape {
                Some((t.galley.text(), s.shape.visual_bounding_rect(), s.clip_rect))
            } else {
                None
            }
        })
        .collect();
    assert!(
        labels
            .iter()
            .any(|(text, rect, _)| *text == "October" && rect.bottom() < bounds.top())
    );
    assert!(
        !labels
            .iter()
            .any(|(text, rect, clip)| text.starts_with("October")
                && rect.intersect(*clip).intersects(bounds))
    );
    assert!(
        labels
            .iter()
            .any(|(text, rect, clip)| *text == "November"
                && rect.intersect(*clip).intersects(bounds))
    );
}

#[test]
fn month_weekdays_stay_pinned_when_timeline_scrolls() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let paint = app.calendar_paint.as_ref().unwrap();
    for day in 1..=7 {
        let date = month(app.selected).with_day(day).unwrap();
        let weekday = &paint.elements
            [&ElementId::Weekday(month(date), date.weekday().num_days_from_monday())];
        let number = &paint.elements[&ElementId::DayNumber(date)];
        assert!((weekday.bounds.center().x - number.bounds.center().x).abs() < 0.1);
    }
    let mut positions = Vec::new();
    for offset in [800.0, 1200.0, 1600.0] {
        app.calendar_offset = Some(offset);
        let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
        let mut row = Vec::new();
        for name in WEEKDAYS {
            let labels: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| {
                    if let epaint::Shape::Text(text) = &shape.shape
                        && text.galley.job.text == name
                    {
                        assert!(
                            shape
                                .clip_rect
                                .contains_rect(Rect::from_min_size(text.pos, text.galley.size()))
                        );
                        Some(text.pos)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(labels.len(), 1, "weekday should appear once: {name}");
            row.push(labels[0]);
        }
        positions.push(row);
    }
    assert_eq!(positions[0], positions[1]);
    assert_eq!(positions[1], positions[2]);
}

#[test]
fn later_keeps_tomorrows_task_when_browsing_other_months() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.send(Command::Add(Draft {
        title: "s".into(),
        notes: String::new(),
        due: Some(app.today + Duration::days(1)),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    }));
    ready(&mut app, &ctx);
    let id = *app
        .snapshot
        .as_ref()
        .unwrap()
        .store
        .tasks
        .keys()
        .next()
        .unwrap();
    for offset in [0, -6, 6] {
        app.selected = shift_month(month(app.today), offset).unwrap();
        app.refresh(true);
        let heading = app
            .calendar_sidebar
            .values
            .iter()
            .position(|r| matches!(r, Row::Later))
            .unwrap();
        assert!(
            app.calendar_sidebar.values[heading + 1..]
                .iter()
                .any(|r| matches!(r, Row::Task(task) if *task == id))
        );
        assert!(
            !frame(&mut app, &ctx, vec![], Modifiers::NONE)
                .shapes
                .is_empty()
        );
    }
}
#[test]
fn all_views_and_editor_render_at_minimum_size() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    for stage in [Stage::Year, Stage::Month, Stage::Day] {
        app.stage = stage;
        app.reset_calendar();
        assert!(
            !frame(&mut app, &ctx, vec![], Modifiers::NONE)
                .shapes
                .is_empty()
        );
    }
    app.list = true;
    app.refresh(true);
    assert!(
        !frame(&mut app, &ctx, vec![], Modifiers::NONE)
            .shapes
            .is_empty()
    );
    app.act(Action::New(Some(app.today)));
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(app.editor.is_some());
}

#[test]
fn month_reclaims_the_pencil_space_and_preserves_completion_and_keyboard_editing() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    let today = Local::now().date_naive();
    let day = month(today);
    let title = "CVEN2303 Submission 2";
    let mut store = Store::default();
    let id = store
        .add(&Draft {
            title: title.into(),
            notes: String::new(),
            due: Some(day),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        })
        .unwrap();
    store.toggle(id).unwrap();
    store
        .add(&Draft {
            title: "Sidebar example".into(),
            notes: String::new(),
            due: None,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        })
        .unwrap();
    let worker = Worker::start_sample(store, today, ctx.clone());
    let mut app = CalendarApp::with_worker(&ctx, today, worker);
    ready(&mut app, &ctx);

    app.selected = day;
    app.reset_calendar();
    let mut card = Rect::NOTHING;
    for width in [900.0, 1600.0, 900.0] {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 500.0))),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
        let day_rect = app.visible_cards[&day];
        assert!(day_rect.width() >= MIN_MONTH_DAY_WIDTH);
        assert_eq!(
            (width - app.month_width - 2.0 * f32::from(OUTER_GUTTER)).round(),
            if width == 900.0 {
                MIN_CALENDAR_SIDEBAR_WIDTH
            } else {
                SIDEBAR_WIDTH
            }
        );
        label_center(&output, "Sidebar example");
        let title = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == title && day_rect.contains(text.pos) => {
                    Some(text)
                }
                _ => None,
            })
            .expect("full Month title");
        assert!(title.galley.rows.len() <= 5);
        let paint = app.calendar_paint.as_ref().unwrap();
        card = paint.elements[&ElementId::TaskSurface(id)].bounds;
        assert!(!paint.elements.contains_key(&ElementId::TaskEdit(id)));
        assert!(edit_button_rect(&output).left() > day_rect.right());
        assert!(card.contains_rect(Rect::from_min_size(title.pos, title.galley.size())));
    }
    for done in [false, true] {
        for pressed in [true, false] {
            frame(
                &mut app,
                &ctx,
                vec![
                    Event::PointerMoved(card.center()),
                    Event::PointerButton {
                        pos: card.center(),
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                Modifiers::NONE,
            );
        }
        ready(&mut app, &ctx);
        assert_eq!(app.snapshot.as_ref().unwrap().store.tasks[&id].done, done);
        assert!(app.editor.is_none());
    }
    let card_focused = || {
        ctx.memory(|memory| memory.focused())
            .and_then(|id| ctx.read_response(id))
            .is_some_and(|response| response.rect == card)
    };
    for _ in 0..60 {
        if card_focused() {
            break;
        }
        frame(
            &mut app,
            &ctx,
            vec![key(Key::Tab, Modifiers::NONE)],
            Modifiers::NONE,
        );
    }
    assert!(card_focused());
    frame(
        &mut app,
        &ctx,
        vec![key(Key::F2, Modifiers::NONE)],
        Modifiers::NONE,
    );
    assert_eq!(app.editor.as_ref().and_then(|editor| editor.id), Some(id));
}

#[test]
fn dense_days_only_paint_visible_content() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let mut store = Store::default();
    for n in 0..10_000 {
        store
            .add(&Draft {
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                title: format!("Task {n} with a long title that must remain fully readable"),
                notes: String::new(),
                due: Some(app.today),
                priority: 5,
                rule: None,
                finance: None,
            })
            .unwrap();
    }
    app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));

    app.month_layouts.clear();
    app.reset_calendar();
    for _ in 0..3 {
        frame(&mut app, &ctx, vec![], Modifiers::NONE);
    }
    let start = Instant::now();
    for _ in 0..20 {
        let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
        assert!(
            output.shapes.len() < 2000,
            "offscreen tasks should not produce paint shapes"
        );
    }
    eprintln!(
        "10,000 tasks on one day, mean cached headless frame: {:?}",
        start.elapsed() / 20
    );
}

#[test]
fn failed_calendar_expansion_can_retry_the_same_period() {
    let dir = tempfile::tempdir().unwrap();
    let active = dir.path().join("active");
    let moved = dir.path().join("moved");
    let path = active.join("tasks.json");
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, path.clone());
    ready(&mut app, &ctx);
    app.send(Command::Add(Draft {
        title: "Monthly".into(),
        notes: String::new(),
        due: Some(app.today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: Some(Rule {
            frequency: Frequency::Months,
            interval: 1,
            ending: Ending::Never,
        }),
        finance: None,
    }));
    ready(&mut app, &ctx);
    let initial = app.ensured;
    std::fs::rename(&active, &moved).unwrap();
    let due = shift_month(app.today, 36).unwrap();
    app.scroll_calendar_to(Stage::Day, due, CalendarAnchor::Date);
    ready(&mut app, &ctx);
    assert_eq!(app.ensured, initial);
    assert!(app.error.is_some() && app.failed_range_at == Some(due));
    std::fs::rename(&moved, &active).unwrap();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(!app.pending);
    click_label(&mut app, &ctx, "Retry Calendar");
    ready(&mut app, &ctx);
    assert_eq!(app.ensured, horizon(due));
    assert_eq!(app.snapshot.as_ref().unwrap().index.on(due).len(), 1);
    assert_eq!(
        app.snapshot.as_ref().unwrap().store,
        serde_json::from_slice::<Store>(&std::fs::read(path).unwrap()).unwrap()
    );
}

#[test]
fn midnight_refresh_retries_after_clock_advances() {
    let dir = tempfile::tempdir().unwrap();
    let active = dir.path().join("active");
    let moved = dir.path().join("moved");
    let path = active.join("tasks.json");
    let ctx = Context::default();
    let now = Local::now().date_naive();
    let earlier = now - Duration::days(2);
    let mut app = CalendarApp::with_worker(
        &ctx,
        earlier,
        crate::worker::Worker::start_optimistic(path, earlier, ctx.clone()),
    );
    app.editor = Some(Editor::new(Some(earlier), earlier));
    ready(&mut app, &ctx);
    app.send(Command::Add(Draft {
        title: "Sparse midnight".into(),
        notes: String::new(),
        due: Some(earlier),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: Some(Rule {
            frequency: Frequency::Months,
            interval: 120,
            ending: Ending::Never,
        }),
        finance: None,
    }));
    ready(&mut app, &ctx);
    app.editor = None;
    std::fs::rename(&active, &moved).unwrap();
    ready(&mut app, &ctx);
    assert_eq!(app.today, earlier);
    assert_eq!(app.failed_range_at, Some(earlier));
    assert_eq!(app.failed_range_clock, Some(now));

    std::fs::rename(&moved, &active).unwrap();
    app.failed_range_clock = Some(now - Duration::days(1));
    ready(&mut app, &ctx);
    assert_eq!(app.today, now);
    assert!(app.failed_range_at.is_none());
    assert!(app.failed_range_clock.is_none());
}

#[test]
fn opening_month_names_today_actions_and_exposes_undated_tasks() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    let today = Local::now().date_naive();
    let mut store = Store::default();
    store
        .add(&Draft {
            title: "First undated".into(),
            notes: String::new(),
            due: None,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        })
        .unwrap();
    let worker = Worker::start_sample(store, today, ctx.clone());
    let mut app = CalendarApp::with_worker(&ctx, today, worker);
    ready(&mut app, &ctx);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let paint = app.calendar_paint.as_ref().unwrap();
    let marker = &paint.elements[&ElementId::DayNumber(today)];
    assert!(paint.bounds.contains_rect(marker.bounds));
    let tree = output.platform_output.accesskit_update.as_ref().unwrap();
    for verb in ["Add Task on", "Open"] {
        let label = format!("{verb} {}", today.format("%A %-d %B %Y"));
        assert!(
            tree.nodes
                .iter()
                .any(|(_, n)| n.role() == Role::Button && n.label() == Some(label.as_str()))
        );
    }
    assert!(find_label_center(&output, "Jump to undated").is_none());
    assert!(tree.nodes.iter().any(|(_, node)| {
        node.label()
            .is_some_and(|label| label.starts_with("First undated"))
            && node
                .description()
                .is_some_and(|description| description.contains("Undated"))
    }));
}

#[test]
#[ignore = "manual release performance measurement"]
fn measure_layout_workloads() {
    for size in [100, 1_000, 10_000] {
        for distribution in ["spread", "one date", "undated"] {
            let dir = tempfile::tempdir().unwrap();
            let ctx = Context::default();
            let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
            ready(&mut app, &ctx);
            let mut store = Store::default();
            for n in 0..size {
                store
                    .add(&Draft {
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                        title: format!(
                            "Task {n:05} with a long title that must remain fully readable"
                        ),
                        notes: "Notes that appear in the expanded day view.".into(),
                        due: match distribution {
                            "undated" => None,
                            "one date" => Some(app.today),
                            _ => Some(app.today + Duration::days(n % 730 - 365)),
                        },
                        priority: 5,
                        rule: None,
                        finance: None,
                    })
                    .unwrap();
            }
            app.snapshot = Some(Arc::new(Snapshot::new(store, app.today)));
            app.month_layouts.clear();
            app.reset_calendar();
            let start = Instant::now();
            frame(&mut app, &ctx, vec![], Modifiers::NONE);
            let cold = start.elapsed();
            let mut warm = Vec::new();
            for _ in 0..20 {
                let start = Instant::now();
                frame(&mut app, &ctx, vec![], Modifiers::NONE);
                warm.push(start.elapsed());
            }
            warm.sort();
            app.completions
                .pending
                .insert(1, PendingCompletion::default());
            let start = Instant::now();
            frame(&mut app, &ctx, vec![], Modifiers::NONE);
            let pending = start.elapsed();

            let mut store = app.snapshot.as_ref().unwrap().store.clone();
            store.toggle(1).unwrap();
            let (send, receive) = std::sync::mpsc::channel();
            app.worker.receive = receive;
            send.send(crate::worker::Reply {
                saved_change: None,
                preview: false,
                can_undo: false,
                snapshot: Ok(Arc::new(Snapshot::new(store, app.today))),
                mutation: true,
                toggle: Some(1),
                warning: None,
            })
            .unwrap();
            let start = Instant::now();
            frame(&mut app, &ctx, vec![], Modifiers::NONE);
            let toggle = start.elapsed();
            let start = Instant::now();
            let _ = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1380.0, 900.0))),
                    ..Default::default()
                },
                |ui| app.show(ui),
            );
            let resize = start.elapsed();
            eprintln!(
                "{size} tasks {distribution}: cold={cold:?}, cached median={:?}, pending={pending:?}, completion reply={toggle:?}, resize={resize:?}",
                warm[10]
            );
        }
    }
}

#[test]
fn list_details_reflows_following_rows_over_time() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    for (title, priority) in [("Task with notes", 1), ("Following task", 2)] {
        app.send(Command::Add(Draft {
            title: title.into(),
            notes: "First line\nSecond line".into(),
            due: Some(app.today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority,
            rule: None,
            finance: None,
        }));
        ready(&mut app, &ctx);
    }
    app.list = true;
    app.refresh(true);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let title_y = label_center(&output, "Task with notes").y;
    let notes_y = label_center(&output, "First line\nSecond line").y;
    let following_y = label_center(&output, "Following task").y;
    assert!(title_y < notes_y && notes_y < following_y);
    assert!(text_positions(&output, "Details").is_empty());
}

#[test]
fn pending_completion_only_changes_its_card_and_rolls_back_on_failure() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let date = month(app.today);
    app.selected = date;
    let mut store = Store::default();
    let draft = Draft {
        title: "Calendar task".into(),
        notes: String::new(),
        due: Some(date),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    };
    let id = store.add(&draft).unwrap();
    let other = store
        .add(&Draft {
            title: "Sidebar task".into(),
            due: None,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            ..draft
        })
        .unwrap();
    app.snapshot = Some(Arc::new(Snapshot::new(store.clone(), app.today)));
    app.reset_calendar();
    let (send, commands) = std::sync::mpsc::channel();
    let (replies, receive) = std::sync::mpsc::channel();
    app.worker = Worker { send, receive };

    let click = |app: &mut CalendarApp, pos| {
        frame(app, &ctx, vec![Event::PointerMoved(pos)], Modifiers::NONE);
        for pressed in [true, false] {
            frame(
                app,
                &ctx,
                vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
                Modifiers::NONE,
            );
        }
    };
    let paint =
        |app: &CalendarApp, element| app.calendar_paint.as_ref().unwrap().elements[&element].bounds;
    let strike = |app: &CalendarApp| {
        app.calendar_paint
            .as_ref()
            .unwrap()
            .elements
            .contains_key(&ElementId::TaskStrike(id))
    };
    let publish = |snapshot, toggle| {
        replies
            .send(crate::worker::Reply {
                saved_change: None,
                preview: false,
                can_undo: false,
                snapshot,
                mutation: true,
                toggle: Some(toggle),
                warning: None,
            })
            .unwrap();
    };

    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let card = paint(&app, ElementId::TaskSurface(id));
    let scroll = app.month_scroll_top;
    let bounds = app.calendar_paint.as_ref().unwrap().bounds;
    click(&mut app, card.center());
    assert!(matches!(commands.try_recv(), Ok(Command::Toggle(task)) if task == id));
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let output = timed_frame(&mut app, &ctx, 0.2, vec![], Modifiers::NONE);
    assert!(strike(&app));
    assert!(!app.snapshot.as_ref().unwrap().store.tasks[&id].done);
    assert_eq!(paint(&app, ElementId::TaskSurface(id)), card);
    assert_eq!(app.month_scroll_top, scroll);
    assert_eq!(app.calendar_paint.as_ref().unwrap().bounds, bounds);
    for label in ["Taskview", "Sidebar task", "New Task"] {
        assert!(
            output.shapes.iter().any(|s| matches!(
                &s.shape, Shape::Text(t) if t.galley.text() == label && t.opacity_factor == 1.0
            )),
            "{label} was dimmed or missing"
        );
    }
    click(&mut app, card.center());
    assert!(commands.try_recv().is_err());

    click_label(&mut app, &ctx, "Sidebar task");
    assert!(matches!(commands.try_recv(), Ok(Command::Toggle(task)) if task == other));
    publish(Err("Disk is full".into()), id);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let output = timed_frame(&mut app, &ctx, 0.2, vec![], Modifiers::NONE);
    assert!(!strike(&app));
    assert_eq!(paint(&app, ElementId::TaskSurface(id)), card);
    assert!(output.shapes.iter().any(|s| matches!(
        &s.shape, Shape::Rect(r) if r.rect == card && r.stroke.color == RED
    )));
    label_center(&output, "Could Not Save Task Completion. Disk is full");
    assert!(app.completions.state(other) == TaskCompletion::Pending);

    click(&mut app, card.center());
    assert!(matches!(commands.try_recv(), Ok(Command::Toggle(task)) if task == id));
    frame(
        &mut app,
        &ctx,
        wheel(bounds.center(), Modifiers::NONE),
        Modifiers::NONE,
    );
    timed_frame(&mut app, &ctx, 0.2, vec![], Modifiers::NONE);
    assert!(app.month_scroll_top > scroll);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    click(&mut app, label_center(&output, "List"));
    assert!(app.list);
    assert_eq!(app.completions.pending.len(), 2);

    store.toggle(other).unwrap();
    publish(Ok(Arc::new(Snapshot::new(store.clone(), app.today))), other);
    store.toggle(id).unwrap();
    publish(Ok(Arc::new(Snapshot::new(store, app.today))), id);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(app.completions.pending.is_empty() && app.completions.failed.is_empty());
    let store = &app.snapshot.as_ref().unwrap().store;
    assert!(store.tasks[&id].done && store.tasks[&other].done);
}

#[test]
fn completion_reuses_layout_but_refreshes_paint_history_and_new_occurrences() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let date = month(app.today);
    app.selected = date;
    let mut store = Store::default();
    let draft = Draft {
        title: "A long task title that wraps onto several lines in a month cell".into(),
        notes: "These notes stay visible in Day".into(),
        due: Some(date),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    };
    let id = store.add(&draft).unwrap();
    let overdue = store
        .add(&Draft {
            due: Some(date - Duration::days(1)),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            ..draft.clone()
        })
        .unwrap();
    app.snapshot = Some(Arc::new(Snapshot::new(store.clone(), app.today)));
    app.month_layouts.clear();
    app.reset_calendar();
    for _ in 0..3 {
        frame(&mut app, &ctx, vec![], Modifiers::NONE);
    }
    let (send, receive) = std::sync::mpsc::channel();
    app.worker.receive = receive;
    let publish = |store: &Store, toggle, app: &mut CalendarApp| {
        send.send(crate::worker::Reply {
            saved_change: None,
            preview: false,
            can_undo: false,
            snapshot: Ok(Arc::new(Snapshot::new(store.clone(), app.today))),
            mutation: true,
            toggle,
            warning: None,
        })
        .unwrap();
        app.poll();
    };
    let before = app.calendar_paint.as_ref().unwrap().elements[&ElementId::TaskSurface(id)].bounds;
    let offsets = app.month_layouts[&month(app.today)].days[&date].clone();
    store.toggle(id).unwrap();
    publish(&store, Some(id), &mut app);
    assert!(app.month_width > 0.0 && app.calendar_sidebar.width > 0.0);
    assert_eq!(app.month_layouts[&month(app.today)].days[&date], offsets);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let strike_width = |app: &CalendarApp| {
        let scene = app.calendar_paint.as_ref().unwrap();
        assert_eq!(scene.elements[&ElementId::TaskSurface(id)].bounds, before);
        scene
            .elements
            .get(&ElementId::TaskStrike(id))
            .map_or(0.0, |strike| strike.bounds.width())
    };
    let initial_width = strike_width(&app);
    timed_frame(&mut app, &ctx, 0.04, vec![], Modifiers::NONE);
    let intermediate_width = strike_width(&app);
    timed_frame(&mut app, &ctx, 0.2, vec![], Modifiers::NONE);
    assert!(initial_width < intermediate_width);
    assert!(intermediate_width < strike_width(&app));
    assert!(
        !app.snapshot
            .as_ref()
            .unwrap()
            .index
            .counts
            .contains_key(&date)
    );

    send.send(crate::worker::Reply {
        saved_change: None,
        preview: false,
        can_undo: false,
        snapshot: Ok(app.snapshot.as_ref().unwrap().clone()),
        mutation: false,
        toggle: None,
        warning: None,
    })
    .unwrap();
    app.poll();
    assert!(app.month_width > 0.0 && app.calendar_sidebar.width > 0.0);

    app.stage = Stage::Day;
    app.reset_calendar();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let offsets = app.day_rows.offsets.clone();
    store.toggle(id).unwrap();
    publish(&store, Some(id), &mut app);
    assert!(app.day_rows.width > 0.0);
    assert_eq!(app.day_rows.offsets, offsets);

    store.toggle(overdue).unwrap();
    publish(&store, Some(overdue), &mut app);
    app.list = true;
    app.list_view = ListView::Completed;
    app.refresh(true);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(
        app.list_state
            .groups
            .iter()
            .any(|g| g.tasks.contains(&overdue))
    );
    store.toggle(overdue).unwrap();
    publish(&store, Some(overdue), &mut app);
    assert!(
        !app.list_state
            .groups
            .iter()
            .any(|g| g.tasks.contains(&overdue))
    );

    app.list = false;
    app.list_view = ListView::Tasks;
    app.stage = Stage::Month;
    app.reset_calendar();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);

    let added = store.add(&draft).unwrap();
    store.toggle(id).unwrap();
    publish(&store, Some(id), &mut app);
    assert!(app.month_layouts.is_empty());
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert_eq!(app.month_layouts[&month(app.today)].days[&date].len(), 3);
    assert!(
        app.snapshot
            .as_ref()
            .unwrap()
            .index
            .on(date)
            .contains(&added)
    );

    store
        .edit(
            added,
            &Draft {
                title: "Changed".into(),
                ..draft
            },
            false,
            horizon(app.today),
        )
        .unwrap();
    publish(&store, None, &mut app);
    assert!(app.month_layouts.is_empty());
}

#[test]
fn task_card_and_edit_button_have_separate_pointer_actions() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    ctx.enable_accesskit();
    let task = Task {
        id: 1,
        title: "Test task".into(),
        notes: String::new(),
        due: None,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        done: false,
        occurrence: None,
        finance: None,
    };
    let today = Local::now().date_naive();
    let render = |events| {
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 300.0))),
                events,
                ..Default::default()
            },
            |ui| {
                draw_task(
                    ui,
                    &task,
                    Rect::from_min_size(pos2(20.0, 20.0), vec2(250.0, 100.0)),
                    today,
                    true,
                    false,
                    TaskView::Sidebar,
                    TaskCompletion::Saved,
                    &mut actions,
                );
            },
        );
        output.textures_delta.clear();
        (actions, output)
    };
    let (_, output) = render(vec![]);
    let edit_rect = edit_button_rect(&output);
    assert_eq!(edit_rect.size(), Vec2::splat(28.0));
    assert_eq!(edit_rect.center().y, 70.0);
    assert_eq!(270.0 - edit_rect.right(), 6.0);
    assert!(find_label_center(&output, "Edit").is_none());
    render(vec![key(Key::Tab, Modifiers::NONE)]);
    for key_code in [Key::Space, Key::Enter] {
        let (actions, _) = render(vec![key(key_code, Modifiers::NONE)]);
        assert!(matches!(actions.as_slice(), [Action::Toggle(1)]));
    }
    let (actions, _) = render(vec![key(Key::F2, Modifiers::NONE)]);
    assert!(matches!(actions.as_slice(), [Action::Edit(1)]));
    render(vec![key(Key::Tab, Modifiers::NONE)]);
    let (actions, _) = render(vec![key(Key::Enter, Modifiers::NONE)]);
    assert!(matches!(actions.as_slice(), [Action::Edit(1)]));
    for (pos, edit) in [
        (pos2(70.0, 40.0), false),
        (edit_rect.center(), true),
        (edit_rect.left_center() + vec2(1.0, 0.0), true),
        (edit_rect.left_center() - vec2(1.0, 0.0), false),
        (edit_rect.right_center() - vec2(1.0, 0.0), true),
        (edit_rect.right_center() + vec2(1.0, 0.0), false),
        (edit_rect.center_top() - vec2(0.0, 1.0), false),
    ] {
        render(vec![Event::PointerMoved(pos)]);
        render(vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }]);
        let (actions, _) = render(vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        assert_eq!(actions.len(), 1);
        assert!(if edit {
            matches!(actions[0], Action::Edit(1))
        } else {
            matches!(actions[0], Action::Toggle(1))
        });
    }
}
#[test]
fn year_cards_and_badges_stay_inside_their_reserved_space() {
    for width in [650.0, 1030.0, 1650.0, 2500.0] {
        for year in [2026, 2027, 2028] {
            let layout = YearLayout::new(year, width);
            assert_eq!(layout.cards.len(), 12);
            for (n, rect) in layout.cards.iter().enumerate() {
                assert!(rect.left() >= 0.0 && rect.right() <= width);
                assert!(rect.width() <= 300.0);
                let date = Date::from_ymd_opt(year, n as u32 + 1, 1).unwrap();
                assert!(rect.height() >= year_month_height(date));
                let markers: Vec<_> = year_date_markers(*rect, date).collect();
                assert_eq!(markers[0].1.center().y - rect.top(), 74.0);
                assert!(rect.bottom() - markers.last().unwrap().1.center().y >= 39.0);
                for (index, (_, marker)) in markers.iter().enumerate() {
                    assert!(rect.contains_rect(*marker));
                    if let Some((_, next_marker)) = markers.get(index + 7) {
                        assert_eq!(next_marker.center().x, marker.center().x);
                        assert_eq!(next_marker.center().y - marker.center().y, 37.0);
                    }
                }
                assert!(rect.bottom() + 36.0 <= layout.height);
                for other in layout.cards.iter().skip(n + 1) {
                    assert!(!rect.intersects(*other));
                    if rect.top() == other.top() {
                        assert_eq!(rect.bottom(), other.bottom());
                    }
                }
            }
        }
    }
    let narrow = YearLayout::new(2026, 650.0);
    let wide = YearLayout::new(2026, 1650.0);
    assert_eq!(narrow.cards[0].top(), narrow.cards[2].top());
    assert!(narrow.cards[3].top() > narrow.cards[0].top());
    assert_eq!(wide.cards[0].top(), wide.cards[3].top());
    assert!(wide.height < narrow.height);
}

#[test]
fn year_resize_keeps_the_visible_year_and_toolbar_in_bounds() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.selected = Date::from_ymd_opt(2026, 7, 1).unwrap();
    app.reset_calendar();
    frame(
        &mut app,
        &ctx,
        vec![key(Key::ArrowUp, Modifiers::ALT)],
        Modifiers::ALT,
    );
    assert!(app.stage == Stage::Year);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    for width in [1000.0, 2000.0, 1000.0] {
        for _ in 0..3 {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 900.0))),
                    ..Default::default()
                },
                |ui| app.show(ui),
            );
            for required in ["Year", "Month", "Day", "Today"] {
                let shapes: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|clipped| match &clipped.shape {
                        epaint::Shape::Text(text) if text.galley.job.text == required => {
                            Some((clipped.clip_rect, text))
                        }
                        _ => None,
                    })
                    .collect();
                assert!(!shapes.is_empty(), "missing control: {required}");
                for (clip, text) in shapes {
                    let bounds = Rect::from_min_size(text.pos, text.galley.size());
                    assert!(
                        bounds.left() >= 0.0 && bounds.right() <= width,
                        "clipped control: {required}"
                    );
                    assert!(
                        clip.expand(1.0).contains_rect(bounds),
                        "control outside its panel: {required}"
                    );
                }
            }
            output.textures_delta.clear();
            assert_eq!(app.selected.year(), 2026);
        }

        let before = app.year_heights.clone();
        let offset = before.iter().take(2).sum::<f32>() + before[2] * 0.35;
        app.year_offset = Some(offset);
    }
}
#[test]
fn date_choices_are_exclusive_and_repeat_needs_an_explicit_start() {
    let today = Date::from_ymd_opt(2026, 11, 16).unwrap();
    let mut form = Form::new(None, today);
    form.title = "Task".into();
    form.due = "hidden invalid date".into();
    assert_eq!(form.draft(true).unwrap().due, None);
    form.choose_date(DateChoice::Today, today);
    assert_eq!(form.draft(true).unwrap().due, Some(today));
    form.in_days = 1;
    form.choose_date(DateChoice::Offset, today);
    assert_eq!(
        form.draft(true).unwrap().due,
        Some(today + Duration::days(1))
    );
    form.in_days = 8;
    form.choose_date(DateChoice::Offset, today);
    assert_eq!(
        form.draft(true).unwrap().due,
        Some(today + Duration::days(8))
    );
    form.choose_date(DateChoice::Date, today);
    form.due = "2026-12-04".into();
    assert_eq!(
        form.draft(true).unwrap().due,
        Some(Date::from_ymd_opt(2026, 12, 4).unwrap())
    );
    form.choose_date(DateChoice::None, today);
    form.repeat = true;
    assert!(form.due.is_empty());
    assert_eq!(
        form.repeat_preview().unwrap_err(),
        form.draft(true).unwrap_err()
    );
    let mut scheduled = form.clone();
    scheduled.choose_date(DateChoice::Today, today);
    let saved_rule = scheduled.draft(true).unwrap().rule.unwrap();
    scheduled.title.clear();
    assert_eq!(scheduled.repeat_preview().unwrap(), (saved_rule, today));
    form.repeat = false;
    form.choose_date(DateChoice::Date, today);
    assert!(
        form.draft(true).is_err(),
        "On a date requires a chosen date"
    );
    let prefilled = Form::new(Some(today), today);
    assert!(prefilled.date_choice == DateChoice::Date);
}

#[test]
fn day_task_entry_defaults_to_selected_day_for_button_and_shortcut() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let selected = app.today + Duration::days(12);
    app.selected = selected;
    app.stage = Stage::Day;
    app.reset_calendar();
    app.act(Action::New(None));
    let form = &app.editor.as_ref().unwrap().form;
    assert!(form.date_choice == DateChoice::Date);
    assert_eq!(form.due, selected.to_string());
    app.editor = None;
    frame(
        &mut app,
        &ctx,
        vec![key(Key::N, Modifiers::CTRL)],
        Modifiers::CTRL,
    );
    let editor = app.editor.as_mut().unwrap();
    assert_eq!(editor.form.due, selected.to_string());
    editor.form.title = "On the viewed day".into();
    let draft = editor.form.draft(true).unwrap();
    assert_eq!(draft.due, Some(selected));
    app.editor = None;
    app.send(Command::Add(draft));
    ready(&mut app, &ctx);
    assert!(
        app.snapshot
            .as_ref()
            .unwrap()
            .store
            .tasks
            .values()
            .any(|t| t.title == "On the viewed day" && t.due == Some(selected))
    );
    for list in [false, true] {
        app.list = list;
        app.stage = if list { Stage::Day } else { Stage::Month };
        app.act(Action::New(None));
        assert_eq!(app.editor.as_ref().unwrap().form.due, app.today.to_string());
        app.editor = None;
    }
    app.list = false;
    app.act(Action::New(Some(selected)));
    assert_eq!(app.editor.as_ref().unwrap().form.due, selected.to_string());
}

#[test]
fn new_task_defaults_to_today_but_edits_preserve_no_date() {
    let today = Date::from_ymd_opt(2026, 11, 17).unwrap();
    let editor = Editor::new(None, today);
    assert!(editor.form.date_choice == DateChoice::Today);
    assert_eq!(editor.form.due, today.to_string());
    let mut tomorrow = editor.form;
    tomorrow.choose_date(DateChoice::Tomorrow, today);
    tomorrow.title = "Tomorrow task".into();
    assert_eq!(tomorrow.draft(false).unwrap().due, today.succ_opt());
    let selected = today + Duration::days(12);
    assert_eq!(
        Editor::new(Some(selected), today).form.due,
        selected.to_string()
    );
    let mut store = Store::default();
    let id = store
        .add(&Draft {
            title: "Undated".into(),
            notes: String::new(),
            due: None,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        })
        .unwrap();
    assert_eq!(
        Editor::edit(id, &store, today)
            .form
            .draft(true)
            .unwrap()
            .due,
        None
    );
}

#[test]
fn modal_shows_the_selected_date_controls_and_optional_task_data() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    let today = Date::from_ymd_opt(2026, 11, 16).unwrap();
    let mut editor = Editor::new(None, today);
    for (choice, expanded) in DateChoice::ALL
        .into_iter()
        .flat_map(|choice| [(choice, false), (choice, true)])
    {
        editor.form.notes = if expanded {
            "Task notes".into()
        } else {
            String::new()
        };
        editor.form.priority = if expanded { 2 } else { 5 };
        editor.form.repeat = expanded;
        editor.form.choose_date(choice, today);
        editor.due_input = components::DateInput::from_text(&editor.form.due, today);
        for pass in 0..3 {
            let mut close = false;
            let mut command = None;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 860.0))),
                    ..Default::default()
                },
                |_| editor.show(&ctx, today, &[], false, &mut close, &mut command),
            );
            output.textures_delta.clear();
            if pass < 2 {
                continue;
            }
            let texts: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|clipped| {
                    if let epaint::Shape::Text(text) = &clipped.shape {
                        Some(text.galley.job.text.as_str())
                    } else {
                        None
                    }
                })
                .collect();
            assert!(!texts.contains(&"Apply"));
            assert!(!texts.contains(&"Add a title. Everything else is optional."));
            if matches!(choice, DateChoice::Today | DateChoice::Tomorrow) {
                let due = parse_date(&editor.form.due).unwrap();
                assert!(texts.contains(&due.format("%A, %-d %B %Y").to_string().as_str()));
                assert!(!texts.contains(&date_label(due, today, true).as_str()));
            }
            let date = label_center(&output, choice.label());
            assert!(output.shapes.iter().any(|shape| {
                matches!(&shape.shape, Shape::Rect(rect) if rect.fill == PAPER
                    && rect.rect.height() == components::ACTION_HEIGHT
                    && rect.rect.contains(date))
            }));
            assert_eq!(
                texts.contains(&"Due In") || texts.contains(&"Starts In"),
                choice == DateChoice::Offset
            );
            assert_eq!(texts.contains(&"/"), choice == DateChoice::Date);
            assert!(
                !texts.contains(&"Mon"),
                "calendar stays in its popup until opened"
            );
            assert!(texts.contains(&"Repeat"));
            assert_eq!(texts.contains(&"Every Day"), expanded);
            assert_eq!(texts.contains(&"Off"), !expanded);
            assert!(texts.contains(&"Notes"));
            assert!(texts.contains(&"Priority"));
            assert!(!texts.contains(&"Ends"));
            for clipped in &output.shapes {
                if let epaint::Shape::Text(text) = &clipped.shape
                    && matches!(text.galley.job.text.as_str(), "Cancel" | "Add Task")
                {
                    let bounds = Rect::from_min_size(text.pos, text.galley.size());
                    assert!(bounds.bottom() <= 860.0 && bounds.right() <= 1000.0);
                    assert!(clipped.clip_rect.expand(1.0).contains_rect(bounds));
                }
            }
            output.textures_delta.clear();
            assert!(!close && command.is_none());
        }
    }
}
fn editor_frame(
    editor: &mut Editor,
    ctx: &Context,
    events: Vec<Event>,
) -> (FullOutput, bool, Option<Command>) {
    editor_frame_with_pending(editor, ctx, events, false)
}
fn editor_frame_with_pending(
    editor: &mut Editor,
    ctx: &Context,
    events: Vec<Event>,
    pending: bool,
) -> (FullOutput, bool, Option<Command>) {
    let mut close = false;
    let mut command = None;
    let mut out = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
            events,
            ..Default::default()
        },
        |_ui| {
            editor.show(
                ctx,
                Date::from_ymd_opt(2026, 11, 18).unwrap(),
                &[],
                pending,
                &mut close,
                &mut command,
            )
        },
    );
    out.textures_delta.clear();
    (out, close, command)
}

fn control_rect(output: &FullOutput, label: &str) -> Rect {
    let node = output
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .map(|(_, node)| node)
        .filter(|node| node.role() == Role::Button && node.label() == Some(label))
        .min_by(|a, b| a.bounds().unwrap().y0.total_cmp(&b.bounds().unwrap().y0))
        .unwrap_or_else(|| panic!("missing accessible control {label}"));
    let rect = node.bounds().unwrap();
    Rect::from_min_max(
        pos2(rect.x0 as f32, rect.y0 as f32),
        pos2(rect.x1 as f32, rect.y1 as f32),
    )
}

fn edit_button_rect(output: &FullOutput) -> Rect {
    control_rect(output, "Edit Task")
}

fn click_control(app: &mut CalendarApp, ctx: &Context, label: &str) {
    ctx.enable_accesskit();
    let output = frame(app, ctx, vec![], Modifiers::NONE);
    click_at(app, ctx, control_rect(&output, label).center());
}
fn label_center(output: &FullOutput, label: &str) -> Pos2 {
    find_label_center(output, label).expect(label)
}

fn repeat_popup_surface(shape: &Shape, mode_button: Pos2) -> Option<Rect> {
    match shape {
        Shape::Rect(rect)
            if rect.fill == BASE
                && (rect.rect.width() - components::REPEAT_PANEL_WIDTH).abs() <= 8.0
                && rect.rect.contains(mode_button) =>
        {
            Some(rect.rect)
        }
        Shape::Vec(shapes) => shapes
            .iter()
            .find_map(|shape| repeat_popup_surface(shape, mode_button)),
        _ => None,
    }
}

fn find_label_center(output: &FullOutput, label: &str) -> Option<Pos2> {
    fn find(shape: &Shape, label: &str) -> Option<Pos2> {
        match shape {
            Shape::Text(text) if text.galley.text() == label => {
                Some(text.pos + text.galley.size() / 2.0)
            }
            Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, label)),
            _ => None,
        }
    }
    output
        .shapes
        .iter()
        .find_map(|clipped| find(&clipped.shape, label))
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

fn editor_click(editor: &mut Editor, ctx: &Context, pos: Pos2) -> FullOutput {
    editor_frame(editor, ctx, vec![Event::PointerMoved(pos)]);
    let mut click = |pressed| {
        editor_frame(
            editor,
            ctx,
            vec![Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            }],
        )
        .0
    };
    click(true);
    click(false)
}

#[test]
fn segmented_due_date_preserves_invalid_input_on_cancel() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    ctx.global_style_mut(|s| s.animation_time = 0.0);
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
    let mut editor = Editor::new(Some(today), today);
    editor.form.title = "Date entry".into();
    editor.original = editor.form.clone();
    editor.focus = false;
    for _ in 0..3 {
        editor_frame(&mut editor, &ctx, vec![]);
    }
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    editor_click(&mut editor, &ctx, label_center(&output, "18"));
    editor_frame(&mut editor, &ctx, vec![Event::Text("31".into())]);
    assert!(editor.due_input.value().is_none());
    assert_eq!(editor.form.due, "31/Nov/2026");
    assert!(editor.changed());
    let (_, close, command) =
        editor_frame(&mut editor, &ctx, vec![key(Key::Enter, Modifiers::CTRL)]);
    assert!(!close && command.is_none());
    let (_, close, _) = editor_frame(&mut editor, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(close);
    assert_eq!(editor.form.due, "31/Nov/2026");
    for _ in 0..3 {
        editor_frame(&mut editor, &ctx, vec![]);
    }
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    editor_click(&mut editor, &ctx, label_center(&output, "Nov"));
    editor_frame(&mut editor, &ctx, vec![Event::Text("Dec".into())]);
    assert_eq!(
        editor.form.draft(true).unwrap().due,
        Date::from_ymd_opt(2026, 12, 31)
    );
}

#[test]
fn calendar_escape_closes_popup_without_cancelling_editor() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    ctx.global_style_mut(|s| s.animation_time = 0.0);
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
    let mut editor = Editor::new(Some(today), today);
    editor.focus = false;
    for _ in 0..3 {
        editor_frame(&mut editor, &ctx, vec![]);
    }
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    let pos = output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            Shape::Path(path)
                if path.closed
                    && path.points.len() >= 4
                    && (path.stroke.width - 1.4).abs() < 0.01 =>
            {
                Some(Rect::from_points(&path.points).center())
            }
            _ => None,
        })
        .expect("calendar icon");
    editor_click(&mut editor, &ctx, pos);
    assert!(Popup::is_any_open(&ctx));
    let (_, close, command) =
        editor_frame(&mut editor, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(!close && command.is_none());
    assert!(!Popup::is_any_open(&ctx));
}

#[test]
fn recurring_end_date_uses_segmented_input_in_saved_draft() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    ctx.global_style_mut(|s| s.animation_time = 0.0);
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
    let mut editor = Editor::new(Some(today), today);
    editor.form.title = "Recurring date".into();
    editor.form.repeat = true;
    editor.form.ending = EndChoice::Date;
    editor.form.until = "2026-12-20".into();
    let mut render = |events| {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
                events,
                ..Default::default()
            },
            |ui| {
                ui.set_width(500.0);
                editor
                    .form
                    .schedule_controls(ui, &mut editor.until_input, today);
            },
        );
        output.textures_delta.clear();
        output
    };
    render(vec![]);
    render(vec![]);
    let output = render(vec![]);
    let pos = label_center(&output, "20");
    render(vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        render(vec![Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        }]);
    }
    render(vec![Event::Text("21".into())]);
    assert_eq!(editor.form.until, "2026-12-21");
    assert_eq!(
        editor.form.draft(true).unwrap().rule.unwrap().ending,
        Ending::Until(Date::from_ymd_opt(2026, 12, 21).unwrap())
    );
}
#[test]
fn production_editor_sizes_to_visible_fields_and_keeps_delete_scope_compact() {
    fn dialog_surface(output: &FullOutput, title: Pos2) -> Rect {
        fn find(shape: &Shape, title: Pos2) -> Option<Rect> {
            match shape {
                Shape::Rect(rect) if rect.fill == BASE && rect.rect.contains(title) => {
                    Some(rect.rect)
                }
                Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, title)),
                _ => None,
            }
        }
        output
            .shapes
            .iter()
            .find_map(|clipped| find(&clipped.shape, title))
            .expect("dialog surface")
    }
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    ctx.global_style_mut(|s| s.animation_time = 0.0);
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
    let mut editor = Editor::new(None, today);
    for _ in 0..20 {
        editor_frame(&mut editor, &ctx, vec![]);
    }
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    let save = label_center(&output, "Add Task");
    assert!(find_label_center(&output, "A title is required to save.").is_none());
    assert!(label_center(&output, "Title").y - label_center(&output, "New Task").y > 25.0);
    let repeat = label_center(&output, "Repeat");
    let off = label_center(&output, "Off");
    assert!(find_label_center(&output, "Every Day").is_none());
    assert!(find_label_center(&output, "Done").is_none());
    editor_click(&mut editor, &ctx, off);
    assert!(!editor.form.repeat);
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    assert!(label_center(&output, "Add Task").distance(save) <= 1.0);
    assert!(label_center(&output, "Repeat").distance(repeat) <= 1.0);
    let edit = label_center(&output, "Off");
    assert!((edit.x - off.x).abs() < 1.0);
    let field = label_center(&output, "Every");
    let frequency_x = field.x;
    let done = label_center(&output, "Done");
    let panel = output
        .shapes
        .iter()
        .find_map(|shape| repeat_popup_surface(&shape.shape, field))
        .expect("opaque repeat popup");
    assert!(panel.left() < edit.x && panel.right() > edit.x);
    assert!(panel.left() >= 0.0);
    assert!(panel.bottom() <= off.y - 19.0 || panel.top() >= off.y + 19.0);
    assert!(done.x > panel.center().x);
    assert!(output.shapes.iter().any(|shape| {
        matches!(&shape.shape, Shape::Rect(rect)
            if rect.fill == PAPER && rect.rect.contains(done)
            && rect.rect.height() == components::ACTION_HEIGHT)
    }));
    label_center(&output, "Ends");
    editor_click(&mut editor, &ctx, label_center(&output, "Days"));
    assert!(Popup::is_any_open(&ctx));
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    let output = editor_click(&mut editor, &ctx, label_center(&output, "Weeks"));
    assert_eq!(
        editor.schedule_draft.as_ref().unwrap().unit,
        RepeatUnit::Weeks
    );
    assert!(editor.repeat_panel_open);
    let field = label_center(&output, "Every");
    assert!((field.x - frequency_x).abs() < 1.0);
    let expanded_panel = output
        .shapes
        .iter()
        .find_map(|shape| repeat_popup_surface(&shape.shape, field))
        .expect("expanded repeat popup");
    assert!(expanded_panel.height() > panel.height());
    assert!((expanded_panel.bottom() - panel.bottom()).abs() <= 1.0);
    assert!(expanded_panel.top() >= 0.0);
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    label_center(&output, "Ends");
    assert!(label_center(&output, "Add Task").distance(save) <= 1.0);
    assert!((label_center(&output, "Off").x - edit.x).abs() < 1.0);
    editor_click(&mut editor, &ctx, label_center(&output, "Weeks"));
    assert!(Popup::is_any_open(&ctx));
    let (_, close, _) = editor_frame(&mut editor, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(editor.repeat_panel_open && !close && !Popup::is_any_open(&ctx));
    let (_, close, _) = editor_frame(&mut editor, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(!editor.repeat_panel_open && !close);
    assert!(!editor.form.repeat);
    let (closed, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    assert!(find_label_center(&closed, "Done").is_none());
    editor_click(&mut editor, &ctx, label_center(&closed, "Off"));
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    editor_click(&mut editor, &ctx, label_center(&output, "Done"));
    assert!(editor.form.repeat);
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    editor_click(&mut editor, &ctx, label_center(&output, "Every Day"));
    assert!(editor.repeat_panel_open);
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    editor_click(&mut editor, &ctx, label_center(&output, "Turn Off"));
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    assert!(!editor.form.repeat && !editor.repeat_panel_open);
    assert!(find_label_center(&output, "Done").is_none());
    assert!(find_label_center(&output, "Every Week").is_none());
    let tall_frame = |editor: &mut Editor| -> FullOutput {
        let mut close = false;
        let mut command = None;
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0))),
                ..Default::default()
            },
            |_ui| editor.show(&ctx, today, &[], false, &mut close, &mut command),
        );
        out.textures_delta.clear();
        out
    };
    for _ in 0..3 {
        tall_frame(&mut editor);
    }
    let tall_out = tall_frame(&mut editor);
    let tall_outer = dialog_surface(&tall_out, label_center(&tall_out, "New Task"));
    let tall_save = label_center(&tall_out, "Add Task");
    editor.form.notes = "Task notes\n".repeat(12);
    for _ in 0..3 {
        tall_frame(&mut editor);
    }
    let output = tall_frame(&mut editor);
    let expanded = dialog_surface(&output, label_center(&output, "New Task"));
    assert!(expanded.height() > tall_outer.height());
    let expanded_save = label_center(&output, "Add Task");
    assert!(
        (expanded.bottom() - expanded_save.y - (tall_outer.bottom() - tall_save.y)).abs() < 1.0
    );
    editor.id = Some(1);
    editor.delete = true;
    for _ in 0..3 {
        editor_frame(&mut editor, &ctx, vec![]);
    }
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    let heading = label_center(&output, "Delete Recurring Task");
    let confirmation = dialog_surface(&output, heading);
    assert!(confirmation.height() < expanded.height() * 0.5);
    let action = label_center(&output, "Delete");
    assert!(confirmation.contains(action));
    assert!((confirmation.bottom() - action.y - 43.0).abs() < 3.0);
}

#[test]
fn repeat_panel_stays_above_the_backdrop_through_pointer_dismissal() {
    for label in [Some("Every Day"), Some("Priority"), None] {
        let ctx = Context::default();
        style(&ctx);
        let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
        let mut editor = Editor::new(None, today);
        editor.form.repeat = true;
        editor.repeat_panel_open = true;
        for _ in 0..20 {
            editor_frame(&mut editor, &ctx, vec![]);
        }
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        let pos = label.map_or(pos2(110.0, 300.0), |label| label_center(&output, label));
        editor_frame(&mut editor, &ctx, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            let (output, close, _) = editor_frame(
                &mut editor,
                &ctx,
                vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                }],
            );
            assert!(!close);
            assert_eq!(editor.repeat_panel_open, pressed);
            let field = label_center(&output, "Every");
            let backdrop = output
                .shapes
                .iter()
                .position(|shape| {
                    matches!(&shape.shape, Shape::Rect(rect)
                    if rect.fill == Color32::from_black_alpha(100)
                    && rect.rect.size() == vec2(1000.0, 650.0))
                })
                .expect("editor backdrop");
            let panel = output
                .shapes
                .iter()
                .position(|shape| repeat_popup_surface(&shape.shape, field).is_some())
                .expect("opaque repeat panel");
            assert!(panel > backdrop, "{label:?}, pressed={pressed}");
        }
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        assert!(find_label_center(&output, "Done").is_none());
    }
}

#[test]
fn calendar_popup_stays_above_modal_and_repeat_panel_through_pointer_dismissal() {
    fn contains_label(shape: &Shape, label: &str) -> bool {
        match shape {
            Shape::Text(text) => text.galley.text() == label,
            Shape::Vec(shapes) => shapes.iter().any(|shape| contains_label(shape, label)),
            _ => false,
        }
    }
    fn backdrop_index(output: &FullOutput) -> usize {
        output
            .shapes
            .iter()
            .position(|shape| {
                matches!(&shape.shape, Shape::Rect(rect)
                if rect.fill == Color32::from_black_alpha(100)
                && rect.rect.size() == vec2(1000.0, 650.0))
            })
            .expect("editor backdrop")
    }
    fn calendar_icon_center(output: &FullOutput) -> Pos2 {
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Path(path)
                    if path.closed
                        && path.points.len() >= 4
                        && (path.stroke.width - 1.4).abs() < 0.01 =>
                {
                    Some(Rect::from_points(&path.points).center())
                }
                _ => None,
            })
            .expect("calendar icon")
    }

    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();

    for target in [Some("Priority"), Some("CalendarIcon"), None] {
        let ctx = Context::default();
        style(&ctx);
        let mut editor = Editor::new(Some(today), today);
        editor.focus = false;
        for _ in 0..20 {
            editor_frame(&mut editor, &ctx, vec![]);
        }
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        let icon = calendar_icon_center(&output);
        editor_click(&mut editor, &ctx, icon);
        for _ in 0..5 {
            editor_frame(&mut editor, &ctx, vec![]);
        }
        assert!(Popup::is_any_open(&ctx));
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        let pos = match target {
            Some("CalendarIcon") => icon,
            Some(label) => label_center(&output, label),
            None => pos2(110.0, 300.0),
        };
        editor_frame(&mut editor, &ctx, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            let (output, close, _) = editor_frame(
                &mut editor,
                &ctx,
                vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                }],
            );
            assert!(!close);
            let calendar = output
                .shapes
                .iter()
                .position(|shape| contains_label(&shape.shape, "November 2026"));
            if pressed || target != Some("CalendarIcon") {
                let calendar = calendar.expect("calendar popup still painted");
                assert!(
                    calendar > backdrop_index(&output),
                    "due date calendar fell behind backdrop: target={target:?}, pressed={pressed}"
                );
            }
        }
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        assert!(!Popup::is_any_open(&ctx));
        assert!(find_label_center(&output, "November 2026").is_none());
    }

    for target in [Some("Every"), Some("Title"), None] {
        let ctx = Context::default();
        style(&ctx);
        let mut editor = Editor::new(None, today);
        editor.focus = false;
        editor.form.repeat = true;
        editor.form.ending = EndChoice::Date;
        editor.repeat_panel_open = true;
        for _ in 0..20 {
            editor_frame(&mut editor, &ctx, vec![]);
        }
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        let icon = calendar_icon_center(&output);
        editor_click(&mut editor, &ctx, icon);
        for _ in 0..5 {
            editor_frame(&mut editor, &ctx, vec![]);
        }
        assert!(Popup::is_any_open(&ctx));
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        let pos = target.map_or(pos2(110.0, 300.0), |label| label_center(&output, label));
        editor_frame(&mut editor, &ctx, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            let (output, close, _) = editor_frame(
                &mut editor,
                &ctx,
                vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                }],
            );
            assert!(!close);
            assert!(editor.repeat_panel_open);
            let backdrop = backdrop_index(&output);
            let field = label_center(&output, "Every");
            let panel = output
                .shapes
                .iter()
                .position(|shape| repeat_popup_surface(&shape.shape, field).is_some())
                .expect("opaque repeat panel");
            let calendar = output
                .shapes
                .iter()
                .position(|shape| contains_label(&shape.shape, "November 2026"))
                .expect("nested calendar popup still painted");
            assert!(
                panel > backdrop && calendar > panel,
                "nested calendar fell behind repeat panel or backdrop: target={target:?}, pressed={pressed}, backdrop={backdrop}, panel={panel}, calendar={calendar}"
            );
        }
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        assert!(!Popup::is_any_open(&ctx));
        assert!(editor.repeat_panel_open);
        assert!(find_label_center(&output, "November 2026").is_none());
    }
}

#[test]
fn dropdown_menu_stays_above_modal_and_repeat_panel_through_pointer_dismissal() {
    fn contains_label(shape: &Shape, label: &str) -> bool {
        match shape {
            Shape::Text(text) => text.galley.text() == label,
            Shape::Vec(shapes) => shapes.iter().any(|shape| contains_label(shape, label)),
            _ => false,
        }
    }
    fn backdrop_index(output: &FullOutput) -> usize {
        output
            .shapes
            .iter()
            .position(|shape| {
                matches!(&shape.shape, Shape::Rect(rect)
                if rect.fill == Color32::from_black_alpha(100)
                && rect.rect.size() == vec2(1000.0, 650.0))
            })
            .expect("editor backdrop")
    }

    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();

    for target in [Some("Title"), None] {
        let ctx = Context::default();
        style(&ctx);
        let mut editor = Editor::new(None, today);
        editor.focus = false;
        for _ in 0..20 {
            editor_frame(&mut editor, &ctx, vec![]);
        }
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        editor_click(&mut editor, &ctx, label_center(&output, "Today"));
        for _ in 0..5 {
            editor_frame(&mut editor, &ctx, vec![]);
        }
        assert!(Popup::is_any_open(&ctx));
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        let pos = target.map_or(pos2(110.0, 300.0), |label| label_center(&output, label));
        editor_frame(&mut editor, &ctx, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            let (output, close, _) = editor_frame(
                &mut editor,
                &ctx,
                vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                }],
            );
            assert!(!close);
            let menu = output
                .shapes
                .iter()
                .position(|shape| contains_label(&shape.shape, "On a Date"))
                .expect("due date menu still painted");
            assert!(
                menu > backdrop_index(&output),
                "due date menu fell behind backdrop: target={target:?}, pressed={pressed}"
            );
        }
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        assert!(!Popup::is_any_open(&ctx));
        assert!(find_label_center(&output, "On a Date").is_none());
    }

    for target in [Some("Every"), None] {
        let ctx = Context::default();
        style(&ctx);
        let mut editor = Editor::new(None, today);
        editor.focus = false;
        editor.form.repeat = true;
        editor.repeat_panel_open = true;
        for _ in 0..20 {
            editor_frame(&mut editor, &ctx, vec![]);
        }
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        editor_click(&mut editor, &ctx, label_center(&output, "Never"));
        for _ in 0..5 {
            editor_frame(&mut editor, &ctx, vec![]);
        }
        assert!(Popup::is_any_open(&ctx));
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        let pos = target.map_or(pos2(110.0, 300.0), |label| label_center(&output, label));
        editor_frame(&mut editor, &ctx, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            let (output, close, _) = editor_frame(
                &mut editor,
                &ctx,
                vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                }],
            );
            assert!(!close);
            assert!(editor.repeat_panel_open);
            let backdrop = backdrop_index(&output);
            let field = label_center(&output, "Every");
            let panel = output
                .shapes
                .iter()
                .position(|shape| repeat_popup_surface(&shape.shape, field).is_some())
                .expect("opaque repeat panel");
            let menu = output
                .shapes
                .iter()
                .position(|shape| contains_label(&shape.shape, "After"))
                .expect("nested ends menu still painted");
            assert!(
                panel > backdrop && menu > panel,
                "nested ends menu fell behind repeat panel or backdrop: target={target:?}, pressed={pressed}"
            );
        }
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        assert!(!Popup::is_any_open(&ctx));
        assert!(editor.repeat_panel_open);
        assert!(find_label_center(&output, "After").is_none());
    }
}

#[test]
fn recurring_deletion_submits_only_when_confirmed_with_the_selected_scope() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    ctx.global_style_mut(|s| s.animation_time = 0.0);
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
    let mut editor = Editor::new(Some(today), today);
    editor.id = Some(7);
    editor.delete = true;
    editor_frame(&mut editor, &ctx, vec![]);

    let mut click = |label| {
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        let pos = label_center(&output, label);
        let button = |pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        editor_frame(
            &mut editor,
            &ctx,
            vec![Event::PointerMoved(pos), button(true)],
        );
        editor_frame(&mut editor, &ctx, vec![button(false)]).2
    };

    assert!(click("This and Future Occurrences").is_none());
    assert!(matches!(click("Delete"), Some(Command::Remove(7, true))));
    assert!(click("Only This Occurrence").is_none());
    assert!(matches!(click("Delete"), Some(Command::Remove(7, false))));
}

#[test]
fn copying_the_new_task_title_keeps_the_draft_open() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    frame(
        &mut app,
        &ctx,
        vec![key(Key::N, Modifiers::CTRL)],
        Modifiers::CTRL,
    );
    for _ in 0..3 {
        frame(&mut app, &ctx, vec![], Modifiers::NONE);
    }
    let title = "Keep this draft";
    frame(
        &mut app,
        &ctx,
        vec![Event::Text(title.into())],
        Modifiers::NONE,
    );
    let command = Modifiers::CTRL | Modifiers::COMMAND;
    frame(&mut app, &ctx, vec![key(Key::A, command)], command);
    let output = frame(&mut app, &ctx, vec![Event::Copy], command);
    assert!(
        output
            .platform_output
            .commands
            .iter()
            .any(|command| { matches!(command, OutputCommand::CopyText(text) if text == title) })
    );
    assert_eq!(app.editor.as_ref().unwrap().form.title, title);
    assert!(app.cancelled_draft.is_none());
}

#[test]
fn priority_rejects_non_digit_input_without_replacing_the_selection() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    ctx.global_style_mut(|s| s.animation_time = 0.0);
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
    let mut editor = Editor::new(None, today);
    for _ in 0..3 {
        editor_frame(&mut editor, &ctx, vec![]);
    }
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    editor_click(&mut editor, &ctx, label_center(&output, "5"));
    let (output, _, _) = editor_frame(
        &mut editor,
        &ctx,
        vec![
            Event::Text("a".into()),
            Event::Text("-".into()),
            Event::Paste("1e3".into()),
            Event::Paste("42\n".into()),
        ],
    );
    assert_eq!(editor.form.priority, 5);
    label_center(&output, "5");
    editor_frame(&mut editor, &ctx, vec![Event::Text("12".into())]);
    assert_eq!(editor.form.priority, 12);
    let (output, _, _) = editor_frame(
        &mut editor,
        &ctx,
        vec![
            key(Key::A, Modifiers::COMMAND),
            Event::Paste(u32::MAX.to_string()),
        ],
    );
    assert_eq!(editor.form.priority, u32::MAX);
    label_center(&output, &u32::MAX.to_string());
}

#[test]
fn priority_field_uses_task_card_colors_and_stepper_arrows() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    ctx.global_style_mut(|s| s.animation_time = 0.0);
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
    let mut editor = Editor::new(None, today);
    let fill_under = |output: &FullOutput, pos: Pos2| {
        output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Rect(r) if r.rect.contains(pos) && r.fill != Color32::TRANSPARENT => {
                    Some((r.rect.area(), r.fill))
                }
                _ => None,
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, fill)| fill)
            .expect("priority field fill")
    };

    for _ in 0..3 {
        editor_frame(&mut editor, &ctx, vec![]);
    }
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    let value_pos = label_center(&output, "5");
    assert_eq!(
        fill_under(&output, value_pos),
        task_card_colors(5, false, false).0
    );

    editor_click(
        &mut editor,
        &ctx,
        control_rect(&output, "Decrease Priority").center(),
    );
    assert_eq!(editor.form.priority, 6);
    for _ in 0..3 {
        editor_frame(&mut editor, &ctx, vec![]);
    }
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    assert_eq!(
        fill_under(&output, label_center(&output, "6")),
        task_card_colors(6, false, false).0
    );

    for expected in (1..=5).rev() {
        editor_click(
            &mut editor,
            &ctx,
            control_rect(&output, "Increase Priority").center(),
        );
        assert_eq!(editor.form.priority, expected);
    }
    editor_click(
        &mut editor,
        &ctx,
        control_rect(&output, "Increase Priority").center(),
    );
    assert_eq!(editor.form.priority, 1);

    for _ in 0..3 {
        editor_frame(&mut editor, &ctx, vec![]);
    }
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    assert_eq!(
        fill_under(&output, label_center(&output, "1")),
        task_card_colors(1, false, false).0
    );

    editor.form.choose_date(DateChoice::Date, today);
    editor.form.due = (today - Duration::days(1)).to_string();
    for _ in 0..3 {
        editor_frame(&mut editor, &ctx, vec![]);
    }
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    assert_eq!(
        fill_under(&output, label_center(&output, "1")),
        task_card_colors(1, true, false).0
    );
}

#[test]
fn priority_stepper_position_stays_fixed_when_clicked() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();

    for due in [Some(today), None] {
        let mut editor = Editor::new(due, today);
        let (mut before, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        for _ in 0..3 {
            (before, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        }
        let title_before = label_center(&before, "Title");
        let inc_before = control_rect(&before, "Increase Priority");
        let dec_before = control_rect(&before, "Decrease Priority");

        editor_click(&mut editor, &ctx, inc_before.center());
        let (after, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        assert_eq!(label_center(&after, "Title"), title_before);
        assert_eq!(control_rect(&after, "Increase Priority"), inc_before);
        assert_eq!(control_rect(&after, "Decrease Priority"), dec_before);
    }
}

#[test]
fn schedule_number_fields_reject_mixed_input_and_accept_digits() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    ctx.global_style_mut(|s| s.animation_time = 0.0);
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
    let mut editor = Editor::new(None, today);
    editor.form.title = "Test recurrence".into();
    editor.form.in_days = 71;
    editor.form.choose_date(DateChoice::Offset, today);
    editor.form.repeat = true;
    editor.form.interval = 17;
    editor.form.ending = EndChoice::Count;
    editor.form.count = 31;
    editor.repeat_panel_open = true;
    for _ in 0..4 {
        editor_frame(&mut editor, &ctx, vec![]);
    }
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    let ending_row = label_center(&output, "Ends").y;
    for label in ["After", "31", "Tasks Total"] {
        assert!((label_center(&output, label).y - ending_row).abs() < 2.0);
    }
    let draft = editor.form.draft(true).unwrap();
    let dates = draft.rule.unwrap().preview(draft.due.unwrap());
    let positions: Vec<_> = dates
        .iter()
        .map(|date| label_center(&output, &date.format("%a %-d %b %Y").to_string()))
        .collect();
    let done = label_center(&output, "Done");
    assert!(positions.iter().all(|date| date.x < done.x));
    assert!((positions[0].y..=positions.last().unwrap().y).contains(&done.y));
    for (label, value) in [("17", "8"), ("31", "9"), ("71", "0")] {
        if label == "71" {
            let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
            editor_click(&mut editor, &ctx, label_center(&output, "Done"));
        }
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
        editor_click(&mut editor, &ctx, label_center(&output, label));
        let (output, _, _) = editor_frame(
            &mut editor,
            &ctx,
            vec![Event::Text("x".into()), Event::Paste("1e2".into())],
        );
        label_center(&output, label);
        let (output, _, _) = editor_frame(&mut editor, &ctx, vec![Event::Paste(value.into())]);
        label_center(&output, value);
    }
    let draft = editor.form.draft(true).unwrap();
    assert_eq!(draft.due, Some(today));
    let rule = draft.rule.unwrap();
    assert_eq!(rule.interval, 8);
    assert_eq!(rule.ending, Ending::Count(9));
}

#[test]
fn pending_storage_allows_cancelling_a_draft_but_defers_submission() {
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
    for id in [None, Some(42)] {
        let ctx = Context::default();
        style(&ctx);
        let mut editor = Editor::new(None, today);
        editor.id = id;
        editor.form.title = "Only one save".into();
        for _ in 0..3 {
            editor_frame_with_pending(&mut editor, &ctx, vec![], true);
        }
        for event in [
            key(Key::Enter, Modifiers::CTRL),
            key(Key::Enter, Modifiers::CTRL),
            key(Key::Enter, Modifiers::NONE),
        ] {
            let (_, close, command) =
                editor_frame_with_pending(&mut editor, &ctx, vec![event], true);
            assert!(command.is_none() && !close);
        }
        let (_, close, command) = editor_frame_with_pending(
            &mut editor,
            &ctx,
            vec![key(Key::Escape, Modifiers::NONE)],
            true,
        );
        assert!(command.is_none() && close);
        let (_, _, command) = editor_frame_with_pending(
            &mut editor,
            &ctx,
            vec![key(Key::Enter, Modifiers::CTRL)],
            false,
        );
        match (id, command) {
            (None, Some(Command::Add(_))) => {}
            (Some(expected), Some(Command::Edit(actual, _, _))) => assert_eq!(expected, actual),
            _ => panic!("save should work once pending clears"),
        }
    }
}

#[test]
fn application_dispatch_allows_only_one_request_until_reply() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let (send, commands) = std::sync::mpsc::channel();
    let (replies, receive) = std::sync::mpsc::channel();
    app.worker = Worker { send, receive };
    let draft = Draft {
        title: "One request".into(),
        notes: String::new(),
        due: None,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    };
    app.send(Command::Add(draft.clone()));
    app.send(Command::Add(draft.clone()));
    assert!(app.pending);
    assert!(matches!(commands.try_recv(), Ok(Command::Add(_))));
    assert!(matches!(
        commands.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    ));
    replies
        .send(crate::worker::Reply {
            saved_change: None,
            preview: false,
            can_undo: false,
            snapshot: Err("Save failed before replacement".into()),
            mutation: true,
            toggle: None,
            warning: None,
        })
        .unwrap();
    app.poll();
    assert!(!app.pending);
    app.send(Command::Add(draft));
    assert!(matches!(commands.try_recv(), Ok(Command::Add(_))));
}

#[test]
fn loading_does_not_open_an_editor_before_initial_reply() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    assert!(app.snapshot.is_none());
    app.act(Action::New(None));
    assert!(app.editor.is_none());
}

#[test]
fn optimistic_add_keeps_navigation_live_and_recovers_a_failed_draft() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let (send, commands) = std::sync::mpsc::channel();
    let (replies, receive) = std::sync::mpsc::channel();
    app.worker = Worker { send, receive };
    app.act(Action::New(None));
    let editor = app.editor.as_mut().unwrap();
    editor.form.title = "Recover this task".into();
    editor.form.notes = "Keep these notes".into();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    frame(
        &mut app,
        &ctx,
        vec![key(Key::Enter, Modifiers::CTRL)],
        Modifiers::CTRL,
    );
    assert!(app.editor.is_none() && app.pending);
    let Command::Add(draft) = commands.try_recv().unwrap() else {
        panic!("expected add");
    };
    let mut store = app.snapshot.as_ref().unwrap().store.clone();
    let id = store.add(&draft).unwrap();
    replies
        .send(crate::worker::Reply {
            saved_change: None,
            preview: true,
            can_undo: false,
            snapshot: Ok(Arc::new(Snapshot::new(store, app.today))),
            mutation: true,
            toggle: None,
            warning: None,
        })
        .unwrap();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(app.pending && app.snapshot.as_ref().unwrap().store.tasks.contains_key(&id));
    click_label(&mut app, &ctx, "List");
    assert!(app.list && app.pending);
    replies
        .send(crate::worker::Reply {
            saved_change: None,
            preview: false,
            can_undo: false,
            snapshot: Err("Write failed before replacement".into()),
            mutation: true,
            toggle: None,
            warning: None,
        })
        .unwrap();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let message = label_center(&output, "Couldn’t Save “Recover this task”");
    assert!(!app.snapshot.as_ref().unwrap().store.tasks.contains_key(&id));

    let pos = output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            Shape::Text(text) if text.galley.text() == "Recover Draft" => {
                let center = text.pos + text.galley.size() / 2.0;
                ((center.y - message.y).abs() < 24.0).then_some(center)
            }
            _ => None,
        })
        .unwrap();
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(pos)],
        Modifiers::NONE,
    );
    for pressed in [true, false] {
        frame(
            &mut app,
            &ctx,
            vec![Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
    }
    let editor = app.editor.as_ref().unwrap();
    assert_eq!(editor.form.title, draft.title);
    assert_eq!(editor.form.notes, draft.notes);
    assert_eq!(
        editor.error.as_deref(),
        Some("Write failed before replacement")
    );
}

#[test]
fn offscreen_add_jumps_to_the_saved_task_and_visible_adds_stay_quiet() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.list = true;
    app.list_view = ListView::Completed;
    app.refresh(true);
    let due = app.today + Duration::days(250);
    app.send(Command::Add(Draft {
        title: "Book dentist".into(),
        notes: String::new(),
        due: Some(due),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    }));
    ready(&mut app, &ctx);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    label_center(
        &output,
        &format!("Added “Book dentist” for {}", due.format("%-d %B")),
    );
    assert!(app.list_view == ListView::Completed);
    click_label(&mut app, &ctx, "Show Task");
    assert!(app.list_view == ListView::Tasks && app.list);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    label_center(&output, "Book dentist");
    app.send(Command::Add(Draft {
        title: "Visible task".into(),
        notes: String::new(),
        due: Some(due),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    }));
    ready(&mut app, &ctx);
    assert!(app.task_notices.is_empty());
}

#[test]
fn show_task_reveals_offscreen_dated_and_undated_cards_from_calendar() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let ctx = Context::default();
    let today = Local::now().date_naive();
    let mut store = Store::default();
    for n in 0..25 {
        store
            .add(&Draft {
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                title: format!("Earlier undated task {n}"),
                notes: String::new(),
                due: None,
                priority: 1,
                rule: None,
                finance: None,
            })
            .unwrap();
    }
    let (file, _) = crate::persistence::TaskFile::open(&path).unwrap();
    file.save(&store).unwrap();
    drop(file);
    let mut app = CalendarApp::from_context(&ctx, path);
    ready(&mut app, &ctx);

    let due = today + Duration::days(45);
    app.send(Command::Add(Draft {
        title: "Open my calendar day".into(),
        notes: String::new(),
        due: Some(due),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 12,
        rule: None,
        finance: None,
    }));
    ready(&mut app, &ctx);
    click_label(&mut app, &ctx, "Show Task");
    assert!(app.stage == Stage::Day && app.selected == due);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    label_center(&output, "Open my calendar day");

    ready(&mut app, &ctx);
    assert!(app.send(Command::Add(Draft {
        title: "Open my undated task".into(),
        notes: String::new(),
        due: None,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 12,
        rule: None,
        finance: None,
    })));
    ready(&mut app, &ctx);
    click_label(&mut app, &ctx, "Show Task");
    timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
    assert!(app.calendar_sidebar.reveal.is_some());
    let start = app.calendar_sidebar.scroll_top;
    timed_frame(&mut app, &ctx, 0.08, vec![], Modifiers::NONE);
    let middle = app.calendar_sidebar.scroll_top;
    let output = timed_frame(&mut app, &ctx, 0.30, vec![], Modifiers::NONE);
    assert!(start < middle && middle < app.calendar_sidebar.scroll_top);
    assert!(app.calendar_sidebar.reveal.is_none());
    let center = label_center(&output, "Open my undated task");
    assert!(center.x > 700.0 && (0.0..650.0).contains(&center.y));
    app.switch_screen(true, ctx.input(|i| i.time));
    app.set_list_view(ListView::Completed);
    let id = app
        .snapshot
        .as_ref()
        .unwrap()
        .index
        .undated
        .last()
        .copied()
        .unwrap();
    app.show_task(id);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert_eq!(app.list_view, ListView::Tasks);
    assert!(app.list_state.undated_reveal.is_none() && app.list_state.undated_scroll_top > 0.0);
    let undated_center = label_center(&output, "Open my undated task");
    assert!(undated_center.x > 700.0);
    assert!(app.stage == Stage::Day && app.selected == due);
}

#[test]
fn show_task_scrolls_and_focuses_in_the_current_day_and_list() {
    fn has_reveal(app: &CalendarApp, list: bool) -> bool {
        if list {
            app.list_state.reveal.is_some()
        } else {
            app.day_rows.reveal.is_some()
        }
    }
    fn scroll_top(app: &CalendarApp, list: bool) -> f32 {
        if list {
            app.list_state.scroll_top
        } else {
            app.day_rows.scroll_top
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let ctx = Context::default();
    let today = Local::now().date_naive();
    let mut store = Store::default();
    for n in 0..25 {
        store
            .add(&Draft {
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                title: format!("Earlier dated task {n}"),
                notes: String::new(),
                due: Some(today),
                priority: 1,
                rule: None,
                finance: None,
            })
            .unwrap();
    }
    let id = store
        .add(&Draft {
            title: "Task to reveal".into(),
            notes: String::new(),
            due: Some(today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 12,
            rule: None,
            finance: None,
        })
        .unwrap();
    let (file, _) = crate::persistence::TaskFile::open(&path).unwrap();
    file.save(&store).unwrap();
    drop(file);
    let mut app = CalendarApp::from_context(&ctx, path);
    ready(&mut app, &ctx);
    app.stage = Stage::Day;
    app.reset_calendar();
    for list in [false, true] {
        app.switch_screen(list, ctx.input(|i| i.time));
        timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
        app.show_task(id);
        timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
        assert!(has_reveal(&app, list));
        let start = scroll_top(&app, list);
        timed_frame(&mut app, &ctx, 0.08, vec![], Modifiers::NONE);
        let middle = scroll_top(&app, list);
        let output = timed_frame(&mut app, &ctx, 0.30, vec![], Modifiers::NONE);
        let center = label_center(&output, "Task to reveal");
        assert!((0.0..650.0).contains(&center.y));
        assert!(start < middle && middle < scroll_top(&app, list));
        assert!(!has_reveal(&app, list));
        timed_frame(
            &mut app,
            &ctx,
            0.02,
            vec![key(Key::F2, Modifiers::NONE)],
            Modifiers::NONE,
        );
        assert_eq!(app.editor.as_ref().and_then(|editor| editor.id), Some(id));
        app.editor = None;
    }
}

#[test]
fn moved_task_banner_undoes_a_committed_date_edit() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.send(Command::Add(Draft {
        title: "Pay rent".into(),
        notes: String::new(),
        due: Some(app.today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    }));
    ready(&mut app, &ctx);
    let task = app
        .snapshot
        .as_ref()
        .unwrap()
        .store
        .tasks
        .values()
        .next()
        .unwrap();
    let id = task.id;
    let due = app.today + Duration::days(3);
    let mut draft = Draft::from(task);
    draft.due = Some(due);
    app.send(Command::Edit(id, draft, false));
    ready(&mut app, &ctx);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    label_center(
        &output,
        &format!("Moved “Pay rent” to {}", due.format("%A, %-d %B")),
    );
    click_label(&mut app, &ctx, "Undo");
    ready(&mut app, &ctx);
    assert_eq!(
        app.snapshot.as_ref().unwrap().store.tasks[&id].due,
        Some(app.today)
    );
    assert!(
        app.task_notices
            .iter()
            .all(|notice| !matches!(notice.action, TaskNoticeAction::UndoMove(_)))
    );
}

#[test]
fn delete_applies_directly_and_footer_undo_restores_the_same_task() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, path.clone());
    ready(&mut app, &ctx);
    app.send(Command::Add(Draft {
        title: "Restore this task".into(),
        notes: "Notes survive".into(),
        due: Some(app.today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 2,
        rule: None,
        finance: None,
    }));
    ready(&mut app, &ctx);
    let original = app
        .snapshot
        .as_ref()
        .unwrap()
        .store
        .tasks
        .values()
        .next()
        .unwrap()
        .clone();
    app.act(Action::Edit(original.id));
    for _ in 0..3 {
        frame(&mut app, &ctx, vec![], Modifiers::NONE);
    }
    click_label(&mut app, &ctx, "Delete");
    assert!(app.editor.is_none());
    ready(&mut app, &ctx);
    assert!(
        !app.snapshot
            .as_ref()
            .unwrap()
            .store
            .tasks
            .contains_key(&original.id)
    );
    app.act(Action::New(None));
    let editor = app.editor.as_mut().unwrap();
    editor.form.title = "Keep this draft".into();
    editor.form.notes = "Keep these notes".into();
    let mut input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
        ..Default::default()
    };
    input
        .viewports
        .get_mut(&ViewportId::ROOT)
        .unwrap()
        .events
        .push(ViewportEvent::Close);
    let mut output = ctx.run_ui(input.clone(), |ui| app.show(ui));
    output.textures_delta.clear();
    assert!(
        output.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::CancelClose)
    );
    assert!(app.editor.is_none());
    assert!(app.cancelled_draft.is_some());
    let output = ctx.run_ui(input, |ui| app.show(ui));
    assert!(
        !output.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::CancelClose)
    );
    click_label(&mut app, &ctx, "Undo");
    let editor = app.editor.as_ref().unwrap();
    assert_eq!(editor.form.title, "Keep this draft");
    assert_eq!(editor.form.notes, "Keep these notes");
    assert!(app.can_undo);
    frame(
        &mut app,
        &ctx,
        vec![key(Key::Enter, Modifiers::CTRL)],
        Modifiers::CTRL,
    );
    ready(&mut app, &ctx);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    label_center(&output, "Deleted “Restore this task”");
    click_label(&mut app, &ctx, "Undo");
    ready(&mut app, &ctx);
    assert!(!app.can_undo);
    let disk: Store = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(disk.tasks[&original.id], original);
}

#[test]
fn undo_timeout_reveals_the_earlier_action_with_its_remaining_time() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ctx.global_style_mut(|s| s.animation_time = motion::FEEDBACK);
    ready(&mut app, &ctx);
    app.can_undo = true;
    app.deletion_notice = Some(app.undo_notice("Deleted “Earlier task”"));
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    timed_frame(&mut app, &ctx, 2.0, vec![], Modifiers::NONE);

    app.act(Action::New(None));
    app.editor.as_mut().unwrap().form.title = "Discarded later".into();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    frame(
        &mut app,
        &ctx,
        vec![key(Key::Escape, Modifiers::NONE)],
        Modifiers::NONE,
    );
    let newest = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(find_label_center(&newest, "Draft Discarded").is_some());
    assert!(find_label_center(&newest, "Deleted “Earlier task”").is_none());
    timed_frame(&mut app, &ctx, 8.1, vec![], Modifiers::NONE);
    assert!(app.cancelled_draft.is_none());

    let falling = timed_frame(&mut app, &ctx, 0.1, vec![], Modifiers::NONE);
    assert!(find_label_center(&falling, "Deleted “Earlier task”").is_none());
    let older = timed_frame(&mut app, &ctx, 0.5, vec![], Modifiers::NONE);
    assert!(find_label_center(&older, "Deleted “Earlier task”").is_some());
    timed_frame(&mut app, &ctx, 5.5, vec![], Modifiers::NONE);
    assert!(app.deletion_notice.is_some());
    timed_frame(&mut app, &ctx, 0.8, vec![], Modifiers::NONE);
    assert!(app.deletion_notice.is_none());
    let cleared = timed_frame(&mut app, &ctx, 0.6, vec![], Modifiers::NONE);
    assert!(find_label_center(&cleared, "Undo").is_none());
}

#[test]
fn a_flying_draft_waits_to_expire_and_can_be_caught_and_undone() {
    for catch in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
        ready(&mut app, &ctx);
        app.can_undo = true;
        app.deletion_notice = Some(app.undo_notice("Deleted “Earlier task”"));
        frame(&mut app, &ctx, vec![], Modifiers::NONE);

        app.act(Action::New(None));
        app.editor.as_mut().unwrap().form.title = "Catch this draft".into();
        frame(&mut app, &ctx, vec![], Modifiers::NONE);
        frame(
            &mut app,
            &ctx,
            vec![key(Key::Escape, Modifiers::NONE)],
            Modifiers::NONE,
        );
        let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
        let start = label_center(&output, "Draft Discarded");
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        timed_frame(
            &mut app,
            &ctx,
            0.016,
            vec![Event::PointerMoved(start)],
            Modifiers::NONE,
        );
        timed_frame(
            &mut app,
            &ctx,
            0.016,
            vec![button(start, true)],
            Modifiers::NONE,
        );
        let end = start + vec2(35.0, -90.0);
        timed_frame(
            &mut app,
            &ctx,
            0.08,
            vec![Event::PointerMoved(end), button(end, false)],
            Modifiers::NONE,
        );
        let flying = timed_frame(&mut app, &ctx, 0.04, vec![], Modifiers::NONE);
        assert!(app.cancelled_draft.is_some());
        assert!(find_label_center(&flying, "Deleted “Earlier task”").is_none());

        if catch {
            let point = flying
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Shape::Text(text) if text.galley.text() == "Draft Discarded" => {
                        Some(clipped.shape.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap();
            timed_frame(
                &mut app,
                &ctx,
                0.016,
                vec![Event::PointerMoved(point), button(point, true)],
                Modifiers::NONE,
            );
            timed_frame(
                &mut app,
                &ctx,
                0.016,
                vec![button(point, false)],
                Modifiers::NONE,
            );
            timed_frame(&mut app, &ctx, 1.0, vec![], Modifiers::NONE);
            assert!(app.editor.is_none());
            assert!(app.cancelled_draft.is_some());
            click_label(&mut app, &ctx, "Undo");
            assert_eq!(app.editor.as_ref().unwrap().form.title, "Catch this draft");
        } else {
            timed_frame(&mut app, &ctx, 2.0, vec![], Modifiers::NONE);
            assert!(app.cancelled_draft.is_none());
            let next = frame(&mut app, &ctx, vec![], Modifiers::NONE);
            assert!(find_label_center(&next, "Deleted “Earlier task”").is_some());
        }
    }
}

#[test]
fn committed_storage_warning_accepts_save_and_is_visible_until_durable_reply() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let (send, receive) = std::sync::mpsc::channel();
    app.worker.receive = receive;
    let mut store = app.snapshot.as_ref().unwrap().store.clone();
    store
        .add(&Draft {
            title: "Saved once".into(),
            notes: String::new(),
            due: None,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        })
        .unwrap();
    let snapshot = Arc::new(Snapshot::new(store.clone(), app.today));
    let warning = "Changes are saved, but storage durability could not be confirmed: test warning";
    app.submitted_editor = Some(Editor::new(None, app.today));
    app.pending = true;
    send.send(crate::worker::Reply {
        saved_change: None,
        preview: false,
        can_undo: false,
        snapshot: Ok(snapshot.clone()),
        mutation: true,
        toggle: None,
        warning: Some(warning.into()),
    })
    .unwrap();
    app.poll();
    assert!(!app.pending && app.editor.is_none());
    assert_eq!(app.save_warning.as_deref(), Some(warning));
    assert_eq!(app.snapshot.as_ref().unwrap().store, store);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(
        output.shapes.iter().any(
            |shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text() == warning)
        )
    );
    send.send(crate::worker::Reply {
        saved_change: None,
        preview: false,
        can_undo: false,
        snapshot: Ok(snapshot),
        mutation: false,
        toggle: None,
        warning: Some(warning.into()),
    })
    .unwrap();
    app.poll();
    assert_eq!(app.save_warning.as_deref(), Some(warning));
    send.send(crate::worker::Reply {
        saved_change: None,
        preview: false,
        can_undo: false,
        snapshot: Ok(Arc::new(Snapshot::new(store, app.today))),
        mutation: true,
        toggle: None,
        warning: None,
    })
    .unwrap();
    app.poll();
    assert!(app.save_warning.is_none());
}
#[test]
fn new_task_floats_during_calendar_transitions_and_works_in_list() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let button = "New Task";
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let position = label_center(&output, button);
    let viewport = app.calendar_paint.as_ref().unwrap().bounds;
    assert!(viewport.contains(position));
    assert!(viewport.bottom() - position.y < components::ACTION_HEIGHT);
    assert!(position.x > viewport.center().x);
    for (next, progress) in [(Stage::Year, 0.28), (Stage::Month, 0.72)] {
        app.set_stage(next);
        for _ in 0..8 {
            timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
            if app
                .stage_zoom
                .as_ref()
                .is_some_and(|zoom| zoom.started.is_some())
            {
                break;
            }
        }
        let zoom = app.stage_zoom.as_ref().unwrap();
        let elapsed = ctx.input(|input| input.time) - zoom.started.unwrap();
        let dt = zoom.duration() * progress - elapsed;
        let slide = timed_frame(&mut app, &ctx, dt, vec![], Modifiers::NONE);
        let moving = label_center(&slide, button);
        assert_eq!(moving.x, position.x);
        assert!(moving.y > position.y);
        assert_eq!(app.calendar_paint.as_ref().unwrap().bounds, viewport);
        finish_transition(&mut app, &ctx);
        let done = frame(&mut app, &ctx, vec![], Modifiers::NONE);
        assert_eq!(app.calendar_paint.as_ref().unwrap().bounds, viewport);
        assert_eq!(
            find_label_center(&done, button),
            (next != Stage::Year).then_some(position)
        );
    }

    for next in [Stage::Day, Stage::Month] {
        app.set_stage(next);
        for _ in 0..20 {
            let moving = timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
            assert_eq!(label_center(&moving, button), position);
            if app.stage_zoom.is_none() {
                break;
            }
        }
        assert!(app.stage_zoom.is_none() && app.stage == next);
        let done = frame(&mut app, &ctx, vec![], Modifiers::NONE);
        assert_eq!(label_center(&done, button), position);
        if next == Stage::Day {
            let panel = app.calendar_paint.as_ref().unwrap().cards[&app.selected];
            let button_rect = done.shapes.iter().find_map(|painted| match &painted.shape {
                Shape::Rect(shape) if shape.fill == ACCENT && shape.rect.contains(position) => {
                    Some(shape.rect)
                }
                _ => None,
            });
            assert_eq!(panel.max - button_rect.unwrap().max, vec2(8.0, 8.0));
        }
    }

    app.list = true;
    app.refresh(true);
    let list = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let pos = label_center(&list, button);
    assert_eq!(pos, position);
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(pos)],
        Modifiers::NONE,
    );
    for pressed in [true, false] {
        frame(
            &mut app,
            &ctx,
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
    }
    assert!(app.editor.is_some());
}

#[test]
fn floating_new_task_shows_feedback_and_receives_clicks_over_a_calendar_cell() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.selected = Date::from_ymd_opt(2025, 6, 1).unwrap();
    app.reset_calendar();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let pos = label_center(&output, "New Task");
    let button = |output: &FullOutput| {
        output
            .shapes
            .iter()
            .rev()
            .find_map(|painted| match &painted.shape {
                Shape::Rect(shape)
                    if shape.rect.contains(pos)
                        && shape.rect.height() == components::ACTION_HEIGHT
                        && shape.fill != Color32::TRANSPARENT =>
                {
                    Some((shape.rect, shape.fill))
                }
                _ => None,
            })
            .unwrap()
    };
    let (bounds, rest) = button(&output);
    assert_eq!(rest, ACCENT);
    let (&covered, _) = app
        .visible_cards
        .iter()
        .find(|(_, card)| card.contains(pos))
        .unwrap();
    assert_ne!(covered, app.today);
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(pos)],
        Modifiers::NONE,
    );
    let hovered = timed_frame(&mut app, &ctx, 0.12, vec![], Modifiers::NONE);
    assert_eq!(button(&hovered), (bounds, PRIMARY_HOVER));
    let pointer = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    timed_frame(&mut app, &ctx, 0.02, vec![pointer(true)], Modifiers::NONE);
    let pressed = timed_frame(&mut app, &ctx, 0.12, vec![], Modifiers::NONE);
    assert_eq!(button(&pressed), (bounds, PRIMARY_PRESSED));
    timed_frame(&mut app, &ctx, 0.02, vec![pointer(false)], Modifiers::NONE);
    assert!(app.editor.as_ref().unwrap().form.date_choice == DateChoice::Today);
}

#[test]
fn switching_screens_places_cards_immediately_while_the_selector_slides() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    let titles = ["Dated task", "Overdue task", "Undated task"];
    for (title, due) in
        titles
            .into_iter()
            .zip([Some(app.today), Some(app.today - Duration::days(1)), None])
    {
        app.send(Command::Add(Draft {
            title: title.into(),
            notes: String::new(),
            due,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        }));
        ready(&mut app, &ctx);
    }
    app.stage = Stage::Day;
    app.selected = app.today;
    app.reset_calendar();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let rest = timed_frame(&mut app, &ctx, 0.2, vec![], Modifiers::NONE);
    let indicator = |output: &FullOutput| {
        let y = label_center(output, "List").y;
        let positions: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|entry| match &entry.shape {
                Shape::Rect(rect)
                    if rect.fill == SELECTION && (rect.rect.center().y - y).abs() < 2.0 =>
                {
                    Some(rect.rect.center().x)
                }
                _ => None,
            })
            .collect();
        assert_eq!(positions.len(), 1);
        positions[0]
    };
    let from = indicator(&rest);
    let click = |app: &mut CalendarApp, position| {
        frame(
            app,
            &ctx,
            vec![Event::PointerMoved(position)],
            Modifiers::NONE,
        );
        for pressed in [true, false] {
            frame(
                app,
                &ctx,
                vec![Event::PointerButton {
                    pos: position,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
                Modifiers::NONE,
            );
        }
    };
    click(&mut app, label_center(&rest, "List"));
    assert!(app.list && app.view_switch_started.is_some());
    let mid = timed_frame(&mut app, &ctx, 0.035, vec![], Modifiers::NONE);
    let end = timed_frame(&mut app, &ctx, 0.15, vec![], Modifiers::NONE);
    assert!(app.view_switch_started.is_none());
    assert_eq!(
        label_center(&mid, "Undated task"),
        label_center(&end, "Undated task")
    );
    for title in &titles[..2] {
        let destination = label_center(&end, title);
        assert_ne!(label_center(&rest, title), destination);
        assert_eq!(label_center(&mid, title), destination);
    }
    assert!(find_label_center(&mid, "Overdue · 1").is_none());
    assert_eq!(label_center(&mid, "Tasks"), label_center(&end, "Tasks"));
    assert!(from < indicator(&mid) && indicator(&mid) < indicator(&end));

    click(&mut app, label_center(&end, "Calendar"));
    assert!(!app.list && app.view_switch_started.is_some());
    let reverse = timed_frame(&mut app, &ctx, 0.035, vec![], Modifiers::NONE);
    for title in titles {
        assert_eq!(label_center(&reverse, title), label_center(&rest, title));
    }
    assert!(from < indicator(&reverse) && indicator(&reverse) < indicator(&end));
    let pos = app.calendar_paint.as_ref().unwrap().bounds.center();
    timed_frame(
        &mut app,
        &ctx,
        0.01,
        wheel(pos, Modifiers::NONE),
        Modifiers::NONE,
    );
    assert!(app.view_switch_started.is_none());
}

#[test]
fn calendar_and_list_restore_their_own_scroll_positions_and_view_state() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let today = Local::now().date_naive();
    let mut store = Store::default();
    for n in 0..40 {
        let id = store
            .add(&Draft {
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                title: format!("History task {n:02}"),
                notes: "Notes for this task".into(),
                due: Some(today - Duration::days(n + 1)),
                priority: 5,
                rule: None,
                finance: None,
            })
            .unwrap();
        store.toggle(id).unwrap();
        store
            .add(&Draft {
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                title: format!("Rail task {n:02}"),
                notes: String::new(),
                due: None,
                priority: 5,
                rule: None,
                finance: None,
            })
            .unwrap();
    }
    let (file, _) = crate::persistence::TaskFile::open(&path).unwrap();
    file.save(&store).unwrap();
    drop(file);
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, path);
    ready(&mut app, &ctx);

    let visible_tasks = |output: &FullOutput, prefix: &str| -> Vec<(String, Pos2)> {
        output
            .shapes
            .iter()
            .filter_map(|entry| {
                let Shape::Text(text) = &entry.shape else {
                    return None;
                };
                let center = text.pos + text.galley.size() / 2.0;
                (text.galley.text().starts_with(prefix) && entry.clip_rect.contains(center))
                    .then(|| (text.galley.text().to_owned(), center))
            })
            .collect()
    };
    let scroll = |app: &mut CalendarApp, position| {
        timed_frame(
            app,
            &ctx,
            0.02,
            wheel(position, Modifiers::NONE),
            Modifiers::NONE,
        );
        for _ in 0..6 {
            timed_frame(app, &ctx, 0.1, vec![], Modifiers::NONE);
        }
        timed_frame(app, &ctx, 0.1, vec![], Modifiers::NONE)
    };
    let original_calendar_top = app.month_scroll_top;
    scroll(&mut app, pos2(340.0, 380.0));
    let calendar = scroll(&mut app, pos2(855.0, 390.0));
    let calendar_rail = visible_tasks(&calendar, "Rail task");
    let calendar_top = app.month_scroll_top;
    let selected = app.selected;
    assert_ne!(calendar_top, original_calendar_top);

    click_label(&mut app, &ctx, "List");
    let list = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(!visible_tasks(&list, "Rail task").is_empty());
    click_label(&mut app, &ctx, "Completed");
    let list = scroll(&mut app, pos2(350.0, 390.0));
    let list_content = visible_tasks(&list, "History task");
    assert!(!list_content.is_empty());
    assert!(visible_tasks(&list, "Rail task").is_empty());

    click_label(&mut app, &ctx, "Calendar");
    let calendar = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(app.stage == Stage::Month && app.selected == selected);
    assert_eq!(app.month_scroll_top, calendar_top);
    assert_eq!(visible_tasks(&calendar, "Rail task"), calendar_rail);
    click_label(&mut app, &ctx, "List");
    let list = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(app.list_view == ListView::Completed);
    assert_eq!(visible_tasks(&list, "History task"), list_content);
    assert!(visible_tasks(&list, "Rail task").is_empty());

    assert!(app.send(Command::Add(Draft {
        title: "Saved while Calendar is hidden".into(),
        notes: String::new(),
        due: None,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    })));
    ready(&mut app, &ctx);
    click_label(&mut app, &ctx, "Calendar");
    let snapshot = app.snapshot.as_ref().unwrap();
    assert!(app.calendar_sidebar.values.iter().any(|row| {
        matches!(row, Row::Task(id) if snapshot.store.tasks[id].title == "Saved while Calendar is hidden")
    }));
    assert_eq!(app.month_scroll_top, calendar_top);
}

#[test]
fn previous_and_next_change_dates_immediately() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.stage = Stage::Day;
    app.selected = app.today - Duration::days(1);
    app.go_to_today();
    app.navigate(1);
    assert_eq!(app.selected, app.today + Duration::days(1));
    app.navigate(-1);
    assert_eq!(app.selected, app.today);
}

#[test]
fn stage_highlight_uses_the_calendar_clock_in_all_directions() {
    fn highlight(output: &FullOutput) -> Rect {
        let y = label_center(output, "Month").y;
        let rects: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Rect(rect)
                    if rect.fill == SELECTION && (rect.rect.center().y - y).abs() < 2.0 =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .collect();
        assert_eq!(rects.len(), 1);
        rects[0]
    }
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    for (from, to) in [
        (Stage::Year, Stage::Month),
        (Stage::Month, Stage::Day),
        (Stage::Day, Stage::Month),
        (Stage::Month, Stage::Year),
        (Stage::Year, Stage::Day),
        (Stage::Day, Stage::Year),
    ] {
        app.stop_transition();
        app.stage = from;
        app.selected = app.today;
        app.reset_calendar();
        for _ in 0..2 {
            timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
        }
        let source = highlight(&timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE));
        app.set_stage(to);
        for _ in 0..8 {
            timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
            if app
                .stage_zoom
                .as_ref()
                .is_some_and(|zoom| zoom.started.is_some())
            {
                break;
            }
        }
        let zoom = app.stage_zoom.as_ref().unwrap();
        let duration = zoom.duration();
        let started = zoom.started.unwrap();
        assert_eq!(
            duration,
            if (from as u8).abs_diff(to as u8) == 2 {
                0.30
            } else {
                0.20
            }
        );
        let elapsed = ctx.input(|input| input.time) - started;
        let midway = timed_frame(
            &mut app,
            &ctx,
            duration * 0.5 - elapsed,
            vec![],
            Modifiers::NONE,
        );
        let t = app
            .stage_zoom
            .as_ref()
            .unwrap()
            .progress(ctx.input(|input| input.time));
        let middle = highlight(&midway);
        let end = highlight(&timed_frame(
            &mut app,
            &ctx,
            duration * 0.5 + 0.01,
            vec![],
            Modifiers::NONE,
        ));
        assert!(app.stage_zoom.is_none());
        assert!((middle.min - source.min.lerp(end.min, t)).length() < 0.1);
        assert!((middle.max - source.max.lerp(end.max, t)).length() < 0.1);
        for label in ["Year", "Month", "Day"] {
            assert_eq!(
                label_center(&midway, label),
                label_center(
                    &timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE),
                    label
                )
            );
        }
    }
    app.set_stage(Stage::Month);
    for _ in 0..4 {
        timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    }
    let pos = app.calendar_paint.as_ref().unwrap().bounds.center();
    let output = timed_frame(
        &mut app,
        &ctx,
        0.1,
        wheel(pos, Modifiers::NONE),
        Modifiers::NONE,
    );
    assert!(app.stage_zoom.is_none());
    let label = match app.stage {
        Stage::Year => "Year",
        Stage::Month => "Month",
        Stage::Day => "Day",
    };
    assert!((highlight(&output).center() - label_center(&output, label)).length() < 2.0);
}

#[test]
fn list_feed_is_chronological_hides_empty_overdue_and_future_and_always_shows_today() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.switch_screen(true, 0.0);

    assert_eq!(app.list_state.groups.len(), 1);
    assert_eq!(app.list_state.groups[0].date, app.today);
    assert!(app.list_state.groups[0].tasks.is_empty());
    assert!(!app.list_state.has_sidebar());
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    label_center(&output, "Today");
    label_center(&output, "Nothing scheduled today.");

    let overdue_old = app.today - Duration::days(3);
    let overdue_recent = app.today - Duration::days(1);
    let future_date = app.today + Duration::days(4);
    for (title, due) in [
        ("Future review", Some(future_date)),
        ("Older overdue", Some(overdue_old)),
        ("Recent overdue", Some(overdue_recent)),
        ("Done today", Some(app.today)),
        ("Backlog item", None),
    ] {
        app.send(Command::Add(Draft {
            title: title.into(),
            notes: String::new(),
            due,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        }));
        ready(&mut app, &ctx);
    }
    let done_today_id = app
        .snapshot
        .as_ref()
        .unwrap()
        .store
        .tasks
        .values()
        .find(|t| t.title == "Done today")
        .unwrap()
        .id;
    app.act(Action::Toggle(done_today_id));
    ready(&mut app, &ctx);

    let dates: Vec<Date> = app.list_state.groups.iter().map(|g| g.date).collect();
    assert_eq!(
        dates,
        vec![overdue_old, overdue_recent, app.today, future_date]
    );
    assert!(app.list_state.groups[2].tasks.is_empty());
    assert!(app.list_state.has_sidebar());
    assert_eq!(app.list_state.undated.len(), 1);

    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 900.0))),
            time: Some(1.0),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    output.textures_delta.clear();
    let old_y = label_center(&output, "Older overdue").y;
    let recent_y = label_center(&output, "Recent overdue").y;
    let today_y = label_center(&output, "Today").y;
    let future_y = label_center(&output, "Future review").y;
    assert!(old_y < recent_y && recent_y < today_y && today_y < future_y);
    assert!(text_positions(&output, "Done today").is_empty());
    let sidebar_x = label_center(&output, "Backlog item").x;
    assert!(sidebar_x > 700.0);
}

#[test]
fn list_completed_toggle_stays_in_place_shows_reverse_chronological_completed_and_restores_scroll()
{
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let today = Local::now().date_naive();
    let mut store = Store::default();
    let older_done = store
        .add(&Draft {
            title: "Finished older".into(),
            notes: String::new(),
            due: Some(today - Duration::days(5)),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        })
        .unwrap();
    let newer_done = store
        .add(&Draft {
            title: "Finished newer".into(),
            notes: String::new(),
            due: Some(today + Duration::days(1)),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        })
        .unwrap();
    let undated_done = store
        .add(&Draft {
            title: "Finished undated".into(),
            notes: String::new(),
            due: None,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        })
        .unwrap();
    for id in [older_done, newer_done, undated_done] {
        store.toggle(id).unwrap();
    }
    for n in 0..30 {
        store
            .add(&Draft {
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                title: format!("Active task {n:02}"),
                notes: String::new(),
                due: Some(today + Duration::days(n + 1)),
                priority: 5,
                rule: None,
                finance: None,
            })
            .unwrap();
    }
    let (file, _) = crate::persistence::TaskFile::open(&path).unwrap();
    file.save(&store).unwrap();
    drop(file);

    let ctx = Context::default();
    ctx.enable_accesskit();
    let mut app = CalendarApp::from_context(&ctx, path);
    ready(&mut app, &ctx);
    app.switch_screen(true, 0.0);
    let initial = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let completed_rect_tasks = control_rect(&initial, "Completed");

    scroll_view(&mut app, &ctx, pos2(350.0, 350.0));
    let scrolled_top = app.list_state.scroll_top;
    assert!(scrolled_top > 10.0);

    click_control(&mut app, &ctx, "Completed");
    assert_eq!(app.list_view, ListView::Completed);
    let completed_out = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let completed_rect_done = control_rect(&completed_out, "Completed");
    assert!((completed_rect_tasks.center() - completed_rect_done.center()).length() < 1.0);

    let newer_y = label_center(&completed_out, "Finished newer").y;
    let older_y = label_center(&completed_out, "Finished older").y;
    assert!(newer_y < older_y);
    assert!(label_center(&completed_out, "Finished undated").x > 700.0);
    assert!(text_positions(&completed_out, "Overdue").is_empty());

    click_control(&mut app, &ctx, "Completed");
    assert_eq!(app.list_view, ListView::Tasks);
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!((app.list_state.scroll_top - scrolled_top).abs() < 1.0);
}

#[test]
fn list_completion_animates_card_into_completed_and_respects_reduced_motion() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    for title in ["Complete with flight", "Complete reduced motion"] {
        app.send(Command::Add(Draft {
            title: title.into(),
            notes: String::new(),
            due: Some(app.today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        }));
        ready(&mut app, &ctx);
    }
    app.switch_screen(true, 0.0);
    timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);

    click_label(&mut app, &ctx, "Complete with flight");
    assert!(app.list_state.has_active_flights());
    assert_eq!(app.list_state.groups[0].tasks.len(), 1);
    timed_frame(&mut app, &ctx, 0.16, vec![], Modifiers::NONE);
    assert!(app.list_state.has_active_flights());
    timed_frame(&mut app, &ctx, 0.30, vec![], Modifiers::NONE);
    assert!(!app.list_state.has_active_flights());
    ready(&mut app, &ctx);

    ctx.global_style_mut(|s| s.animation_time = 0.0);
    timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
    click_label(&mut app, &ctx, "Complete reduced motion");
    assert!(!app.list_state.has_active_flights());
    assert!(app.list_state.groups[0].tasks.is_empty());
    ready(&mut app, &ctx);

    click_control(&mut app, &ctx, "Completed");
    frame(&mut app, &ctx, vec![], Modifiers::NONE);
    click_label(&mut app, &ctx, "Complete with flight");
    ready(&mut app, &ctx);
    click_control(&mut app, &ctx, "Completed");
    assert_eq!(app.list_view, ListView::Tasks);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    label_center(&output, "Complete with flight");
}

#[test]
fn undated_sidebar_keeps_exact_position_when_switching_between_calendar_and_list() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.send(Command::Add(Draft {
        title: "Get a Job".into(),
        notes: String::new(),
        due: None,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 5,
        rule: None,
        finance: None,
    }));
    ready(&mut app, &ctx);

    let render_wide = |app: &mut CalendarApp, time: f64| {
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
                time: Some(time),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        out.textures_delta.clear();
        out
    };

    render_wide(&mut app, 0.02);
    let cal = render_wide(&mut app, 0.04);
    let cal_heading = label_center(&cal, "Undated · 1");
    let cal_task = label_center(&cal, "Get a Job");

    app.switch_screen(true, 0.04);
    let list_first = render_wide(&mut app, 0.05);
    let list_settled = render_wide(&mut app, 0.25);
    for out in [&list_first, &list_settled] {
        let list_heading = label_center(out, "Undated · 1");
        let list_task = label_center(out, "Get a Job");
        assert!(
            (cal_heading - list_heading).length() < 0.5,
            "heading shifted: cal={cal_heading:?}, list={list_heading:?}"
        );
        assert!(
            (cal_task - list_task).length() < 0.5,
            "task shifted: cal={cal_task:?}, list={list_task:?}"
        );
    }

    let today_x = label_center(&list_settled, "Nothing scheduled today.").x;
    assert!(
        today_x > 300.0 && today_x < 900.0,
        "expected centered List feed, got x={today_x}"
    );
}

#[test]
fn year_to_month_transition_does_not_paint_grid_dividers_over_day_cells() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);
    app.stage = Stage::Month;
    app.reset_calendar();
    frame(&mut app, &ctx, vec![], Modifiers::NONE);

    fn covers_cell_interior(shape: &Shape) -> bool {
        match shape {
            Shape::Rect(rect) => {
                rect.fill.a() > 0 && rect.rect.width() > 2.0 && rect.rect.height() > 2.0
            }
            Shape::Vec(shapes) => shapes.iter().any(covers_cell_interior),
            _ => false,
        }
    }
    let paint = app.calendar_paint.as_ref().unwrap();
    assert!(
        !paint
            .background()
            .iter()
            .any(|s| covers_cell_interior(&s.shape)),
        "Month background contains a filled rectangle that would dim day cells during transitions"
    );
}

#[test]
fn error_notifications_do_not_expire_and_dismiss_explicitly_at_window_bottom() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    ctx.enable_accesskit();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);

    let resting = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(text_positions(&resting, "Unfinished").is_empty());

    let message = "Could Not Save Task Completion. Disk full";
    app.error_notice(message.into(), TaskNoticeAction::CompletionError);
    timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
    let initial = timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
    let label_pos = label_center(&initial, message);

    assert!(
        label_pos.y > 570.0 && label_pos.y < 645.0,
        "expected banner anchored to window bottom, got y={}",
        label_pos.y
    );

    assert!(initial.shapes.iter().any(|s| matches!(
        &s.shape,
        Shape::Rect(rect) if rect.fill == ERROR_FILL && rect.stroke.color == RED
    )));

    let later = timed_frame(&mut app, &ctx, 60.0, vec![], Modifiers::NONE);
    label_center(&later, message);

    ctx.global_style_mut(|s| s.animation_time = 0.0);
    click_control(&mut app, &ctx, "Dismiss");
    let after_dismiss = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    assert!(find_label_center(&after_dismiss, message).is_none());
}

#[test]
fn task_cards_use_priority_and_overdue_tints_with_ink_titles_and_no_priority_footer() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);

    let today = app.today;
    let overdue_date = today - Duration::days(1);
    let mut store = Store::default();
    for (title, due, priority) in [
        ("Alpha", Some(today), 1),
        ("Bravo", Some(today), 3),
        ("Charlie", Some(today), 5),
        ("Delta", Some(today), 6),
        ("Echo", Some(overdue_date), 1),
        ("Foxtrot", Some(overdue_date), 5),
    ] {
        store
            .add(&Draft {
                title: title.into(),
                notes: String::new(),
                due,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                priority,
                rule: None,
                finance: None,
            })
            .unwrap();
    }
    app.snapshot = Some(Arc::new(Snapshot::new(store, today)));
    app.selected = today;
    app.reset_calendar();
    app.calendar_scroll = Some(CalendarScroll {
        anchor: CalendarAnchor::Date,
        motion: motion::Scroll::Requested { approach: None },
    });
    let mut output = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    for _ in 0..20 {
        output = timed_frame(&mut app, &ctx, 0.05, vec![], Modifiers::NONE);
    }

    let find_text = |needle: &str| {
        output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == needle => {
                    Some((t.pos, t.override_text_color.unwrap_or(t.fallback_color)))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing text {needle}"))
    };
    let card_fill_under = |pos: Pos2| {
        output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Rect(r) if r.rect.contains(pos) && r.fill != Color32::TRANSPARENT => {
                    Some((r.rect.area(), r.fill))
                }
                Shape::Path(p)
                    if p.visual_bounding_rect().contains(pos) && p.fill != Color32::TRANSPARENT =>
                {
                    Some((p.visual_bounding_rect().area(), p.fill))
                }
                _ => None,
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, fill)| fill)
            .expect("card shape under text")
    };

    for (title, expected_fill) in [
        ("Alpha", task_card_colors(1, false, false).0),
        ("Bravo", task_card_colors(3, false, false).0),
        ("Charlie", task_card_colors(5, false, false).0),
        ("Delta", task_card_colors(6, false, false).0),
        ("Echo", task_card_colors(1, true, false).0),
        ("Foxtrot", task_card_colors(5, true, false).0),
    ] {
        let (pos, color) = find_text(title);
        assert_eq!(
            card_fill_under(pos),
            expected_fill,
            "fill mismatch for {title}"
        );
        assert_eq!(color, INK, "title color mismatch for {title}");
    }

    for tag in ["P1", "P3", "P6"] {
        assert!(
            text_positions(&output, tag).is_empty(),
            "unexpected priority footer text {tag}"
        );
    }
}

#[test]
fn day_and_sidebar_fly_tasks_across_the_boundary_on_stage_and_date_changes() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);

    let today = app.today;
    let tomorrow = today + Duration::days(1);
    let mut store = Store::default();
    let today_id = store
        .add(&Draft {
            title: "Today Flight Task".into(),
            notes: "Day panel notes".into(),
            due: Some(today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 2,
            rule: None,
            finance: None,
        })
        .unwrap();
    let tomorrow_id = store
        .add(&Draft {
            title: "Tomorrow Flight Task".into(),
            notes: String::new(),
            due: Some(tomorrow),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        })
        .unwrap();
    store
        .add(&Draft {
            title: "Keep Sidebar Open".into(),
            notes: String::new(),
            due: None,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        })
        .unwrap();

    app.snapshot = Some(Arc::new(Snapshot::new(store, today)));
    app.selected = today;
    app.reset_calendar();
    app.go_to_today();
    for _ in 0..20 {
        timed_frame(&mut app, &ctx, 0.05, vec![], Modifiers::NONE);
    }

    app.set_stage(Stage::Day);
    timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    assert!(app.day_flights.active.is_empty());
    finish_transition(&mut app, &ctx);
    assert!(app.day_flights.active.is_empty());

    app.navigate(1);
    let mid = timed_frame(&mut app, &ctx, 0.05, vec![], Modifiers::NONE);
    let leaving_today = app
        .day_flights
        .active
        .iter()
        .find(|f| f.id == today_id)
        .expect("today_id should fly Day -> Sidebar");
    let entering_tomorrow = app
        .day_flights
        .active
        .iter()
        .find(|f| f.id == tomorrow_id)
        .expect("tomorrow_id should fly Sidebar -> Day");
    assert!(!leaving_today.to_day);
    assert!(leaving_today.from.center().x < leaving_today.to.center().x);
    assert!(entering_tomorrow.to_day);
    assert!(entering_tomorrow.from.center().x > entering_tomorrow.to.center().x);
    assert!(app.day_rows.hidden.contains(&tomorrow_id));
    assert!(app.calendar_sidebar.hidden.contains(&today_id));
    assert!(!mid.shapes.is_empty());

    for _ in 0..5 {
        timed_frame(&mut app, &ctx, 0.06, vec![], Modifiers::NONE);
    }
    assert!(app.day_flights.active.is_empty());
    assert!(app.day_rows.hidden.is_empty());
    assert!(app.calendar_sidebar.hidden.is_empty());

    app.set_stage(Stage::Month);
    timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    assert!(app.day_flights.active.is_empty());
    finish_transition(&mut app, &ctx);
    assert!(app.day_flights.active.is_empty());
}

#[test]
fn day_sidebar_flights_handle_offscreen_virtual_rects_edits_and_reduced_motion() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = CalendarApp::from_context(&ctx, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);

    let today = app.today;
    let later = today + Duration::days(3);
    for i in 0..24 {
        app.send(Command::Add(Draft {
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            title: format!("Undated filler {i}"),
            notes: String::new(),
            due: None,
            priority: 5,
            rule: None,
            finance: None,
        }));
        ready(&mut app, &ctx);
    }
    app.send(Command::Add(Draft {
        title: "Offscreen Later Task".into(),
        notes: String::new(),
        due: Some(later),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
        priority: 3,
        rule: None,
        finance: None,
    }));
    ready(&mut app, &ctx);
    let offscreen_id = *app
        .snapshot
        .as_ref()
        .unwrap()
        .store
        .tasks
        .iter()
        .find(|(_, t)| t.title == "Offscreen Later Task")
        .unwrap()
        .0;

    app.stage = Stage::Day;
    app.selected = later - Duration::days(1);
    app.reset_calendar();
    for _ in 0..3 {
        timed_frame(&mut app, &ctx, 0.03, vec![], Modifiers::NONE);
    }

    app.navigate(1);
    timed_frame(&mut app, &ctx, 0.01, vec![], Modifiers::NONE);
    let flight = app
        .day_flights
        .active
        .iter()
        .find(|f| f.id == offscreen_id)
        .expect("offscreen sidebar task should still launch a flight in Day <-> Day");
    assert!(
        flight.from.top() > 650.0,
        "expected virtual offscreen start y > 650, got {}",
        flight.from.top()
    );
    for _ in 0..5 {
        timed_frame(&mut app, &ctx, 0.06, vec![], Modifiers::NONE);
    }
    assert!(app.day_flights.active.is_empty());

    app.act(Action::Edit(offscreen_id));
    let mut editor = app.editor.take().unwrap();
    editor.form.choose_date(DateChoice::Date, today);
    editor.form.due = (later + Duration::days(1)).to_string();
    let draft = editor.form.draft(true).unwrap();
    app.send(Command::Edit(offscreen_id, draft, false));
    ready(&mut app, &ctx);
    let edit_flight = app
        .day_flights
        .active
        .iter()
        .find(|f| f.id == offscreen_id)
        .expect("due-date edit off selected Day should fly card back to sidebar");
    assert!(!edit_flight.to_day);
    for _ in 0..6 {
        timed_frame(&mut app, &ctx, 0.06, vec![], Modifiers::NONE);
    }
    assert!(app.day_flights.active.is_empty());

    ctx.global_style_mut(|s| s.animation_time = 0.0);
    app.navigate(1);
    timed_frame(&mut app, &ctx, 0.02, vec![], Modifiers::NONE);
    assert!(app.day_flights.active.is_empty());
    assert!(app.day_rows.hidden.is_empty());
    assert!(app.calendar_sidebar.hidden.is_empty());
}

#[test]
fn window_too_small_replaces_calendar_content() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = CalendarApp::new(&cc, dir.path().join("tasks.json"));
    ready(&mut app, &ctx);

    for (w, h) in [(256.0, 256.0), (899.0, 500.0), (900.0, 499.0)] {
        let mut small_output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        small_output.textures_delta.clear();
        let texts: Vec<String> = small_output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(texts.iter().any(|t| t == "Window Too Small"));
        assert!(texts.iter().any(|t| t == &format!("{w:.0} × {h:.0}")));
        let corner_brackets = small_output
            .shapes
            .iter()
            .filter(|s| matches!(&s.shape, Shape::Path(p) if p.points.len() == 3))
            .count();
        assert_eq!(corner_brackets, 4);
    }

    let mut min_output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                vec2(MIN_WINDOW_SIZE[0], MIN_WINDOW_SIZE[1]),
            )),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    min_output.textures_delta.clear();
    let has_small_msg_normal = min_output.shapes.iter().any(
        |s| matches!(&s.shape, Shape::Text(t) if t.galley.text().contains("Window Too Small")),
    );
    assert!(!has_small_msg_normal);

    let mut prev = super::corner_push_pose(0.0);
    let mut max_rebound = 0.0_f32;
    for step in 1..=460 {
        let cur = super::corner_push_pose(step as f64 * 0.005);
        assert!(
            (cur.0 - prev.0).abs() < 1.25,
            "gap jumped from {} to {} at step {step}",
            prev.0,
            cur.0
        );
        assert!(
            (cur.1 - prev.1).abs() < 0.25,
            "squish jumped from {} to {} at step {step}",
            prev.1,
            cur.1
        );
        if (0.90..=1.30).contains(&(step as f64 * 0.005)) {
            max_rebound = max_rebound.max(cur.0);
        }
        prev = cur;
    }
    assert!(max_rebound > 3.0 && max_rebound <= 5.0);

    let green = Color32::from_rgb(30, 122, 75);
    let min_col = super::hot_cold_color(256.0, 256.0, 900.0);
    assert_eq!(min_col, Color32::from_rgb(178, 48, 68));
    let almost_col = super::hot_cold_color(899.0, 256.0, 900.0);
    assert!(
        almost_col.r() > almost_col.g(),
        "below target should remain warm amber, got {almost_col:?}"
    );
    assert_ne!(almost_col, green);
    assert_eq!(super::hot_cold_color(900.0, 256.0, 900.0), green);
    assert_eq!(super::hot_cold_color(1000.0, 256.0, 900.0), green);
}

#[test]
fn month_grid_dividers_are_pixel_aligned_and_uniform() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let today = Local::now().date_naive();
    let mut store = Store::default();
    for i in 0..5 {
        store
            .add(&Draft {
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
                title: format!("Task {i} with a longer title to grow row height"),
                notes: String::new(),
                due: Some(today),
                priority: 3,
                rule: None,
                finance: None,
            })
            .unwrap();
    }
    let (file, _) = crate::persistence::TaskFile::open(&path).unwrap();
    file.save(&store).unwrap();
    drop(file);

    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        for width in [1000.0_f32, 1003.0, 1137.0] {
            let ctx = Context::default();
            ctx.set_pixels_per_point(scale);
            let mut app = CalendarApp::from_context(&ctx, path.clone());
            let until = Instant::now() + Wait::from_secs(5);
            let out = loop {
                let mut out = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 720.0))),
                        ..Default::default()
                    },
                    |ui| app.show(ui),
                );
                out.textures_delta.clear();
                if app.snapshot.is_some() && !app.pending && app.completions.pending.is_empty() {
                    break out;
                }
                assert!(Instant::now() < until, "worker timed out: {:?}", app.error);
                std::thread::sleep(Wait::from_millis(5));
            };

            let paint = app.calendar_paint.as_ref().unwrap();
            let bounds = paint.bounds;
            let expected_px = (MONTH_GAP * scale).round().max(1.0);
            let is_pixel_aligned = |v: f32| (v * scale - (v * scale).round()).abs() < 1e-3;

            for clipped in &out.shapes {
                let Shape::Rect(rect_shape) = &clipped.shape else {
                    continue;
                };
                if rect_shape.fill == LINE
                    && rect_shape.corner_radius == CornerRadius::ZERO
                    && bounds.intersects(rect_shape.rect)
                {
                    let r = rect_shape.rect;
                    assert!(
                        !(r.height() <= 2.5 && r.width() > 10.0)
                            && !(r.width() <= 2.5 && r.height() > 10.0),
                        "unexpected LINE divider {r:?} at scale={scale}, width={width}"
                    );
                }
            }

            let mut surfaces = BTreeMap::new();
            for (date, card) in &app.visible_cards {
                if let Some(el) = paint.elements.get(&ElementId::DaySurface(*date)) {
                    let Shape::Rect(rect_shape) = &el.shapes[0].shape else {
                        panic!("missing day surface rect for {date}");
                    };
                    let r = rect_shape.rect;
                    assert!(
                        is_pixel_aligned(r.min.x)
                            && is_pixel_aligned(r.max.x)
                            && is_pixel_aligned(r.min.y)
                            && is_pixel_aligned(r.max.y),
                        "day surface {date} {r:?} not pixel-aligned at scale={scale}, width={width}"
                    );
                    assert_eq!(
                        *card, r,
                        "visible_cards[{date}] drifted from drawn DaySurface at scale={scale}, width={width}"
                    );
                    surfaces.insert(*date, r);
                }
            }

            let mut h_gaps = 0;
            let mut v_gaps = 0;
            for (&date, &rect) in &surfaces {
                if let Some(next_day) = date.succ_opt()
                    && next_day.month() == date.month()
                    && date.weekday() != chrono::Weekday::Sun
                    && let Some(&right_rect) = surfaces.get(&next_day)
                {
                    v_gaps += 1;
                    let gap_px = ((right_rect.min.x - rect.max.x) * scale).round();
                    assert_eq!(
                        gap_px, expected_px,
                        "vertical gap between {date} and {next_day} is {gap_px}px != {expected_px}px at scale={scale}, width={width}"
                    );
                }
                let next_week = date + Duration::days(7);
                if next_week.month() == date.month()
                    && let Some(&below_rect) = surfaces.get(&next_week)
                {
                    h_gaps += 1;
                    let gap_px = ((below_rect.min.y - rect.max.y) * scale).round();
                    assert_eq!(
                        gap_px, expected_px,
                        "horizontal gap between {date} and {next_week} is {gap_px}px != {expected_px}px at scale={scale}, width={width}"
                    );
                }
            }
            assert!(
                h_gaps > 0,
                "expected horizontal gaps at scale={scale}, width={width}"
            );
            assert!(
                v_gaps > 0,
                "expected vertical gaps at scale={scale}, width={width}"
            );
        }
    }
}

#[test]
fn finance_screen_renders_chart_categories_and_opens_expanded_editor() {
    let ctx = Context::default();
    style(&ctx);
    let today = Date::from_ymd_opt(2026, 12, 1).unwrap();
    let mut store = Store::default();
    store
        .add(&Draft {
            title: "Rent".into(),
            notes: String::new(),
            due: Some(today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 2,
            rule: None,
            finance: Some(FinanceEntry {
                kind: FlowKind::Expense,
                cents: 180_000,
                category: Some("Housing".into()),
            }),
        })
        .unwrap();
    store
        .add(&Draft {
            title: "Salary".into(),
            notes: String::new(),
            due: Some(today + Duration::days(3)),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: Some(FinanceEntry {
                kind: FlowKind::Income,
                cents: 250_000,
                category: Some("Salary".into()),
            }),
        })
        .unwrap();
    store
        .add(&Draft {
            title: "Monitor".into(),
            notes: String::new(),
            due: None,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: Some(FinanceEntry {
                kind: FlowKind::Expense,
                cents: 45_000,
                category: Some("Tech".into()),
            }),
        })
        .unwrap();

    let worker = Worker::start_sample(store, today, ctx.clone());
    let mut app = CalendarApp::with_worker(&ctx, today, worker);
    for _ in 0..5 {
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        out.textures_delta.clear();
        if app.snapshot.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(app.snapshot.is_some());

    app.switch_to_screen(Screen::Finance, 0.0);
    let mut wide_out = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1200.0))),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    wide_out.textures_delta.clear();
    let mut out = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0))),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    out.textures_delta.clear();
    fn collect_texts<'a>(shape: &'a epaint::Shape, out: &mut Vec<&'a str>) {
        match shape {
            epaint::Shape::Text(text) => out.push(text.galley.job.text.as_str()),
            epaint::Shape::Vec(shapes) => {
                for s in shapes {
                    collect_texts(s, out);
                }
            }
            _ => {}
        }
    }
    let mut texts = Vec::new();
    for clipped in &wide_out.shapes {
        collect_texts(&clipped.shape, &mut texts);
    }
    assert!(texts.contains(&"Finance"));
    assert!(!texts.contains(&"Set Balance"));
    assert!(!texts.contains(&"Update Balance"));
    assert!(texts.contains(&"1W"));
    assert!(texts.contains(&"1M"));
    assert!(texts.contains(&"3M"));
    assert!(texts.contains(&"6M"));
    assert!(texts.contains(&"12M"));
    assert!(texts.contains(&"Money In"));
    assert!(texts.contains(&"Money Out"));
    assert!(texts.contains(&"Window Net"));
    assert!(texts.contains(&"Monthly Cashflow"));
    assert!(texts.contains(&"Ledger"));
    assert!(texts.contains(&"Undated"));
    assert!(texts.iter().any(|t| t.contains("-$1,800")));
    assert!(texts.iter().any(|t| t.contains("+$2,500")));
    assert!(texts.iter().any(|t| t.contains("Housing")));

    app.act(Action::New(None));
    let editor = app.editor.as_ref().expect("editor should open");
    assert!(editor.finance_expanded);
    assert!(!editor.changed());
}

#[test]
fn finance_redesign_dedupes_date_range_uses_neutral_zero_and_received_income() {
    let ctx = Context::default();
    style(&ctx);
    let today = Date::from_ymd_opt(2026, 12, 1).unwrap();

    let empty_worker = Worker::start_sample(Store::default(), today, ctx.clone());
    let mut empty_app = CalendarApp::with_worker(&ctx, today, empty_worker);
    for _ in 0..30 {
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0))),
                ..Default::default()
            },
            |ui| empty_app.show(ui),
        );
        out.textures_delta.clear();
        if empty_app.snapshot.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(empty_app.snapshot.is_some());
    empty_app.switch_to_screen(Screen::Finance, 0.0);
    let mut empty_out = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0))),
            ..Default::default()
        },
        |ui| empty_app.show(ui),
    );
    empty_out.textures_delta.clear();

    fn collect_texts_and_strokes<'a>(
        shape: &'a epaint::Shape,
        texts: &mut Vec<&'a str>,
        curve_colors: &mut Vec<Color32>,
    ) {
        match shape {
            epaint::Shape::Text(text) => texts.push(text.galley.job.text.as_str()),
            epaint::Shape::LineSegment { stroke, .. } if (stroke.width - 2.2).abs() < 0.05 => {
                curve_colors.push(stroke.color);
            }
            epaint::Shape::Vec(shapes) => {
                for s in shapes {
                    collect_texts_and_strokes(s, texts, curve_colors);
                }
            }
            _ => {}
        }
    }

    let mut texts = Vec::new();
    let mut curve_colors = Vec::new();
    for clipped in &empty_out.shapes {
        collect_texts_and_strokes(&clipped.shape, &mut texts, &mut curve_colors);
    }

    let vp = empty_app.finance_state.active_viewport(empty_app.today);
    let expected_range = format!(
        "{} – {}",
        vp.start.format("%-d %b"),
        vp.end().format("%-d %b %Y")
    );
    let range_count = texts.iter().filter(|&&t| t == expected_range).count();
    assert_eq!(
        range_count, 1,
        "date range '{expected_range}' should appear exactly once, got texts: {texts:?}"
    );
    assert!(texts.contains(&"No cashflow activity in this window."));
    assert!(
        !curve_colors.is_empty(),
        "expected balance curve segments to be painted"
    );
    assert!(
        curve_colors.contains(&MUTED),
        "expected past $0 curve segments in MUTED"
    );
    assert!(
        curve_colors.contains(&FINANCE_NEUTRAL_FORECAST),
        "expected future $0 curve segments in FINANCE_NEUTRAL_FORECAST"
    );
    assert!(
        curve_colors
            .iter()
            .all(|&c| c == MUTED || c == FINANCE_NEUTRAL_FORECAST),
        "flat $0 curve should not use green or red: {curve_colors:?}"
    );

    let mut store = Store::default();
    let salary_id = store
        .add(&Draft {
            title: "Salary".into(),
            notes: String::new(),
            due: Some(today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule: None,
            finance: Some(FinanceEntry {
                kind: FlowKind::Income,
                cents: 250_000,
                category: Some("Salary".into()),
            }),
        })
        .unwrap();
    store.toggle(salary_id).unwrap();

    let worker = Worker::start_sample(store, today, ctx.clone());
    let mut app = CalendarApp::with_worker(&ctx, today, worker);
    for _ in 0..30 {
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 1200.0))),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        out.textures_delta.clear();
        if app.snapshot.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(app.snapshot.is_some());
    app.switch_to_screen(Screen::Finance, 0.0);
    let mut out = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 1200.0))),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    out.textures_delta.clear();

    let mut income_texts = Vec::new();
    let mut ignored_colors = Vec::new();
    for clipped in &out.shapes {
        collect_texts_and_strokes(&clipped.shape, &mut income_texts, &mut ignored_colors);
    }
    assert!(income_texts.contains(&"Received"));
    assert!(!income_texts.contains(&"Paid"));
}

fn has_label(output: &FullOutput, label: &str) -> bool {
    output
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .any(|(_, node)| node.label() == Some(label) || node.value() == Some(label))
}

fn row_text_input_rect(output: &FullOutput, row_center_y: f32) -> Rect {
    output
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .map(|(_, node)| node)
        .filter(|node| node.role() == Role::TextInput)
        .filter_map(|node| node.bounds())
        .map(|b| {
            Rect::from_min_max(
                pos2(b.x0 as f32, b.y0 as f32),
                pos2(b.x1 as f32, b.y1 as f32),
            )
        })
        .find(|rect| (rect.center().y - row_center_y).abs() < 4.0)
        .expect("missing TextInput on row")
}

#[test]
fn editor_amount_row_is_always_visible_with_fixed_kind_toggle_and_conditional_category() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    ctx.global_style_mut(|s| s.animation_time = 0.0);
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();

    let run = |editor: &mut Editor, events: Vec<Event>| -> (FullOutput, bool, Option<Command>) {
        let mut close = false;
        let mut command = None;
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 900.0))),
                events,
                ..Default::default()
            },
            |_ui| {
                editor.show(&ctx, today, &[], false, &mut close, &mut command);
            },
        );
        out.textures_delta.clear();
        (out, close, command)
    };
    let click = |editor: &mut Editor, pos: Pos2| {
        run(editor, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            run(
                editor,
                vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
    };

    let mut editor = Editor::new(Some(today), today);
    editor.form.title = "Groceries".into();
    editor.focus = false;
    for _ in 0..3 {
        run(&mut editor, vec![]);
    }
    let (output, _, _) = run(&mut editor, vec![]);

    assert!(!has_label(&output, "Add Amount"));
    assert!(!has_label(&output, "Remove Amount"));
    assert!(!has_label(&output, "Category"));

    let priority_dec = control_rect(&output, "Decrease Priority");
    let priority_left = priority_dec.right() - 100.0;
    let expense_rect = control_rect(&output, "Expense");
    let amount_rect_before = row_text_input_rect(&output, expense_rect.center().y);
    assert!(expense_rect.top() > priority_dec.bottom());
    assert!((amount_rect_before.left() - priority_left).abs() < 1.0);
    assert!(expense_rect.left() > amount_rect_before.right());
    assert!((expense_rect.height() - components::ACTION_HEIGHT).abs() < 0.1);

    click(&mut editor, expense_rect.center());
    assert_eq!(editor.form.finance_kind, FlowKind::Income);
    let (output, _, _) = run(&mut editor, vec![]);
    let income_rect = control_rect(&output, "Income");
    assert_eq!(income_rect, expense_rect);
    let amount_rect_after = row_text_input_rect(&output, income_rect.center().y);
    assert_eq!(amount_rect_after, amount_rect_before);

    assert!(editor.form.draft(true).unwrap().finance.is_none());
    let (_, _, command) = run(&mut editor, vec![key(Key::Enter, Modifiers::CTRL)]);
    match command {
        Some(Command::Add(draft)) => assert!(draft.finance.is_none()),
        _ => panic!("expected Command::Add"),
    }

    editor.form.finance_amount = "42.50".into();
    editor.form.finance_category = "Food".into();
    let (output, _, _) = run(&mut editor, vec![]);
    assert!(has_label(&output, "Category"));
    let draft = editor.form.draft(true).unwrap();
    let finance = draft.finance.expect("expected finance entry");
    assert_eq!(finance.kind, FlowKind::Income);
    assert_eq!(finance.cents, 4250);
    assert_eq!(finance.category.as_deref(), Some("Food"));

    editor.form.finance_amount.clear();
    let (output, _, _) = run(&mut editor, vec![]);
    assert!(!has_label(&output, "Category"));
    assert!(editor.form.draft(true).unwrap().finance.is_none());

    let mut store = Store::default();
    let id = store
        .add(&Draft {
            title: "Dinner".into(),
            notes: String::new(),
            due: Some(today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 2,
            rule: None,
            finance: Some(FinanceEntry {
                kind: FlowKind::Expense,
                cents: 1250,
                category: Some("Dining".into()),
            }),
        })
        .unwrap();
    let mut edit = Editor::edit(id, &store, today);
    edit.focus = false;
    for _ in 0..3 {
        run(&mut edit, vec![]);
    }
    let (output, _, _) = run(&mut edit, vec![]);

    assert!(has_label(&output, "Category"));
    assert!(!edit.changed());
    let edit_expense_rect = control_rect(&output, "Expense");
    let edit_amount_before = row_text_input_rect(&output, edit_expense_rect.center().y);
    click(&mut edit, edit_expense_rect.center());
    assert_eq!(edit.form.finance_kind, FlowKind::Income);
    assert!(edit.changed());
    let (output, _, _) = run(&mut edit, vec![]);
    let edit_income_rect = control_rect(&output, "Income");
    assert_eq!(edit_income_rect, edit_expense_rect);
    assert_eq!(
        row_text_input_rect(&output, edit_income_rect.center().y),
        edit_amount_before
    );

    edit.form.finance_amount.clear();
    assert!(edit.changed());
    let (output, _, _) = run(&mut edit, vec![]);
    assert!(!has_label(&output, "Category"));
    assert!(edit.form.draft(true).unwrap().finance.is_none());
}

#[test]
fn amount_input_leading_sign_switches_expense_and_income() {
    let today = Date::from_ymd_opt(2026, 11, 25).unwrap();
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    ctx.global_style_mut(|s| s.animation_time = 0.0);

    let run = |editor: &mut Editor, events: Vec<Event>| {
        let mut close = false;
        let mut command = None;
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 900.0))),
                events,
                ..Default::default()
            },
            |_ui| editor.show(&ctx, today, &[], false, &mut close, &mut command),
        );
        out.textures_delta.clear();
        out
    };
    let click = |editor: &mut Editor, pos: Pos2| {
        run(editor, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            run(
                editor,
                vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
    };

    let mut task_editor = Editor::new(Some(today), today);
    task_editor.focus = false;
    for _ in 0..3 {
        run(&mut task_editor, vec![]);
    }
    let output = run(&mut task_editor, vec![]);
    let expense_rect = control_rect(&output, "Expense");
    let amount_rect = row_text_input_rect(&output, expense_rect.center().y);
    click(&mut task_editor, amount_rect.center());

    run(&mut task_editor, vec![Event::Text("+".into())]);
    assert_eq!(task_editor.form.finance_kind, FlowKind::Income);
    assert_eq!(task_editor.form.finance_amount, "");

    run(&mut task_editor, vec![Event::Text("2".into())]);
    assert_eq!(task_editor.form.finance_amount, "2");
    run(&mut task_editor, vec![Event::Text("5".into())]);
    assert_eq!(task_editor.form.finance_amount, "25");

    run(&mut task_editor, vec![Event::Text(".".into())]);
    run(&mut task_editor, vec![Event::Text("5".into())]);
    run(&mut task_editor, vec![Event::Text(".".into())]);
    run(&mut task_editor, vec![Event::Text("a".into())]);
    assert_eq!(task_editor.form.finance_amount, "25.5");

    run(&mut task_editor, vec![Event::Text("-".into())]);
    assert_eq!(task_editor.form.finance_kind, FlowKind::Expense);
    assert_eq!(task_editor.form.finance_amount, "25.5");

    for _ in 0..4 {
        run(&mut task_editor, vec![key(Key::Backspace, Modifiers::NONE)]);
    }
    assert_eq!(task_editor.form.finance_amount, "");
    run(&mut task_editor, vec![Event::Text("7".into())]);
    assert_eq!(task_editor.form.finance_amount, "7");

    run(
        &mut task_editor,
        vec![
            key(Key::A, Modifiers::COMMAND),
            Event::Paste("+10.50".into()),
        ],
    );
    assert_eq!(task_editor.form.finance_kind, FlowKind::Income);
    assert_eq!(task_editor.form.finance_amount, "10.50");
}

#[test]
fn events_pin_above_tasks_across_day_sidebar_and_list_and_open_editor_on_click() {
    let today: Date = "2026-12-03".parse().unwrap();
    let tomorrow: Date = "2026-12-04".parse().unwrap();
    let day_after: Date = "2026-12-05".parse().unwrap();
    let mut store = Store::default();
    let task_id = store
        .add(&Draft {
            title: "Wrap Presents".into(),
            notes: String::new(),
            due: Some(today),
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 1,
            rule: None,
            finance: None,
        })
        .unwrap();
    let festival_id = store
        .add_event(&EventDraft {
            title: "Winter Festival".into(),
            notes: "3-day celebration".into(),
            start: today,
            end: Some(day_after),
                start_time: None,
                end_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
            color: EventColor::Amber,
            rule: None,
        })
        .unwrap();
    let holiday_id = store
        .add_event(&EventDraft {
            title: "Public Holiday".into(),
            notes: String::new(),
            start: tomorrow,
            end: None,
                start_time: None,
                end_time: None,
                timezone: None,
                location: None,
                url: None,
                ics_uid: None,
            color: EventColor::Sky,
            rule: None,
        })
        .unwrap();

    let ctx = Context::default();
    components::configure(&ctx);
    let mut app = CalendarApp::with_worker(&ctx, today, Worker::start_sample(store, today, ctx.clone()));
    ready(&mut app, &ctx);

    assert_eq!(
        app.calendar_sidebar.values,
        vec![
            Row::Today,
            Row::Event(festival_id, today),
            Row::Task(task_id),
            Row::Later,
            Row::Event(holiday_id, tomorrow),
        ]
    );
    assert_eq!(
        app.day_rows.values,
        vec![Row::Event(festival_id, today), Row::Task(task_id)]
    );

    let out = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let event_pos = label_center(&out, "Winter Festival");
    let _ = frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(event_pos),
            Event::PointerButton {
                pos: event_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerButton {
                pos: event_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
        Modifiers::NONE,
    );
    let _ = frame(&mut app, &ctx, vec![], Modifiers::NONE);
    let editor = app.editor.as_ref().expect("clicking event card opens editor");
    assert_eq!(editor.id, Some(festival_id));
    assert_eq!(editor.original_kind, EditorKind::Event);
    app.editor = None;

    app.list = true;
    app.rebuild_list();
    assert_eq!(
        app.list_state.groups,
        vec![
            DateGroup {
                date: today,
                events: vec![festival_id],
                tasks: vec![task_id],
            },
            DateGroup {
                date: tomorrow,
                events: vec![festival_id, holiday_id],
                tasks: Vec::new(),
            },
            DateGroup {
                date: day_after,
                events: vec![festival_id],
                tasks: Vec::new(),
            },
        ]
    );

    app.list_view = ListView::Completed;
    app.rebuild_list();
    assert!(app.list_state.groups.is_empty());
}

#[test]
fn list_view_deduplicates_recurring_events_only() {
    let today: Date = "2026-12-03".parse().unwrap();
    let xmas_2026: Date = "2026-12-25".parse().unwrap();
    let xmas_2027: Date = "2027-12-25".parse().unwrap();
    let fest_start: Date = "2026-12-02".parse().unwrap();
    let fest_end: Date = "2026-12-04".parse().unwrap();
    let task_start: Date = "2026-12-10".parse().unwrap();
    let task_second: Date = "2026-12-17".parse().unwrap();
    let horizon: Date = "2028-01-01".parse().unwrap();

    let mut store = Store::default();
    store
        .add_event(&EventDraft {
            title: "Christmas".into(),
            notes: String::new(),
            start: xmas_2026,
            end: None,
            start_time: None,
            end_time: None,
            timezone: None,
            location: None,
            url: None,
            ics_uid: None,
            color: EventColor::Sage,
            rule: Some(Rule {
                frequency: Frequency::Years,
                interval: 1,
                ending: Ending::Never,
            }),
        })
        .unwrap();
    store
        .add_event(&EventDraft {
            title: "Winter Festival".into(),
            notes: String::new(),
            start: fest_start,
            end: Some(fest_end),
            start_time: None,
            end_time: None,
            timezone: None,
            location: None,
            url: None,
            ics_uid: None,
            color: EventColor::Amber,
            rule: Some(Rule {
                frequency: Frequency::Years,
                interval: 1,
                ending: Ending::Never,
            }),
        })
        .unwrap();
    store
        .add(&Draft {
            title: "Weekly review".into(),
            notes: String::new(),
            due: Some(task_start),
            due_time: None,
            timezone: None,
            url: None,
            ics_uid: None,
            priority: 5,
            rule: Some(Rule {
                frequency: Frequency::Days,
                interval: 7,
                ending: Ending::Count(2),
            }),
            finance: None,
        })
        .unwrap();
    store.ensure(horizon).unwrap();

    let xmas_2026_id = store
        .events
        .iter()
        .find_map(|(&id, e)| (e.title == "Christmas" && e.start == xmas_2026).then_some(id))
        .expect("2026 Christmas materialized");
    assert!(store.events.values().any(|e| e.title == "Christmas" && e.start == xmas_2027));
    let fest_2026_id = store
        .events
        .iter()
        .find_map(|(&id, e)| (e.title == "Winter Festival" && e.start == fest_start).then_some(id))
        .expect("2026 Winter Festival materialized");
    let task_first_id = store
        .tasks
        .iter()
        .find_map(|(&id, t)| (t.title == "Weekly review" && t.due == Some(task_start)).then_some(id))
        .expect("first recurring task occurrence materialized");
    let task_second_id = store
        .tasks
        .iter()
        .find_map(|(&id, t)| (t.title == "Weekly review" && t.due == Some(task_second)).then_some(id))
        .expect("second recurring task occurrence materialized");

    let ctx = Context::default();
    components::configure(&ctx);
    let mut app = CalendarApp::with_worker(&ctx, today, Worker::start_sample(store, today, ctx.clone()));
    ready(&mut app, &ctx);

    app.list = true;
    app.rebuild_list();

    assert_eq!(
        app.list_state.groups,
        vec![
            DateGroup {
                date: today,
                events: vec![fest_2026_id],
                tasks: Vec::new(),
            },
            DateGroup {
                date: fest_end,
                events: vec![fest_2026_id],
                tasks: Vec::new(),
            },
            DateGroup {
                date: task_start,
                events: Vec::new(),
                tasks: vec![task_first_id],
            },
            DateGroup {
                date: task_second,
                events: Vec::new(),
                tasks: vec![task_second_id],
            },
            DateGroup {
                date: xmas_2026,
                events: vec![xmas_2026_id],
                tasks: Vec::new(),
            },
        ]
    );
}
