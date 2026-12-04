use super::*;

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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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

