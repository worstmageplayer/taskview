use super::*;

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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
            .any(|g| g.items.contains(&DayItem::Task(overdue)))
    );
    store.toggle(overdue).unwrap();
    publish(&store, Some(overdue), &mut app);
    assert!(
        !app.list_state
            .groups
            .iter()
            .any(|g| g.items.contains(&DayItem::Task(overdue)))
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

