use super::*;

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
    assert!(app.editor.is_some());
    assert!(ctx.memory(|m| m.focused()).is_none());
    frame(
        &mut app,
        &ctx,
        vec![key(Key::Escape, Modifiers::NONE)],
        Modifiers::NONE,
    );
    assert!(app.editor.is_none());
    click_label(&mut app, &ctx, "Undo");
    assert_eq!(app.editor.as_ref().unwrap().form.title, "Draft");
    assert!(app.cancelled_drafts.is_empty());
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
    assert!(app.cancelled_drafts.is_empty());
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
                location: None,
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
                location: None,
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
                location: None,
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

