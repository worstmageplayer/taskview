use super::*;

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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
fn list_view_deduplicates_recurring_events_only() {
    use crate::test_support::{AppHarness, draft, event_draft};

    let today = Local::now().date_naive();
    let xmas_first = today + Duration::days(22);
    let fest_start = today - Duration::days(1);
    let fest_end = today + Duration::days(1);
    let task_start = today + Duration::days(7);
    let task_second = today + Duration::days(14);
    let horizon = today + Duration::days(400);

    let mut store = Store::default();
    store
        .add_event(&EventDraft {
            color: EventColor::Sage,
            rule: Some(Rule {
                frequency: Frequency::Years,
                interval: 1,
                ending: Ending::Never,
            }),
            ..event_draft("Christmas", xmas_first)
        })
        .unwrap();
    store
        .add_event(&EventDraft {
            end: Some(fest_end),
            color: EventColor::Amber,
            rule: Some(Rule {
                frequency: Frequency::Years,
                interval: 1,
                ending: Ending::Never,
            }),
            ..event_draft("Winter Festival", fest_start)
        })
        .unwrap();
    store
        .add(&Draft {
            rule: Some(Rule {
                frequency: Frequency::Days,
                interval: 7,
                ending: Ending::Count(2),
            }),
            ..draft("Weekly review", Some(task_start))
        })
        .unwrap();
    store.ensure(horizon).unwrap();

    let xmas_first_id = store
        .events
        .iter()
        .find_map(|(&id, e)| (e.title == "Christmas" && e.start == xmas_first).then_some(id))
        .expect("first Christmas materialized");
    assert!(
        store
            .events
            .values()
            .filter(|e| e.title == "Christmas")
            .count()
            >= 2
    );
    let fest_first_id = store
        .events
        .iter()
        .find_map(|(&id, e)| (e.title == "Winter Festival" && e.start == fest_start).then_some(id))
        .expect("first Winter Festival materialized");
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

    let mut harness = AppHarness::sample(store, today);
    harness.app.list = true;
    harness.app.rebuild_list();

    assert_eq!(
        harness.app.list_state.groups,
        vec![
            DateGroup {
                date: today,
                events: vec![fest_first_id],
                tasks: Vec::new(),
            },
            DateGroup {
                date: fest_end,
                events: vec![fest_first_id],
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
                date: xmas_first,
                events: vec![xmas_first_id],
                tasks: Vec::new(),
            },
        ]
    );
}

