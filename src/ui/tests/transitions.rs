use super::*;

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
                location: None,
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
                location: None,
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
                location: None,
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
                &|date| {
                    snapshot
                        .index
                        .event_colors_on(&snapshot.store, date)
                        .into_iter()
                        .map(theme::event_color)
                        .collect()
                },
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
                location: None,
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

