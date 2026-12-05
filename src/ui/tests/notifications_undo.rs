use super::*;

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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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
                location: None,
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

