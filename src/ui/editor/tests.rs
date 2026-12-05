use super::*;
use crate::test_support::{
    EditorHarness, control_rect, date, find_label_center, has_label, key_event as key,
    label_center, priced_draft, row_text_input_rect,
};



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
fn recurring_scope_switch_without_edits_does_not_mark_draft_changed() {
    let today = Date::from_ymd_opt(2026, 11, 25).unwrap();
    let mut store = Store::default();
    store
        .add(&Draft {
            title: "Standup".into(),
            notes: "Team sync".into(),
            due: Some(today),
            due_time: None,
            timezone: None,
            location: None,
            url: None,
            ics_uid: None,
            priority: 3,
            rule: Some(Rule {
                frequency: Frequency::Weeks {
                    weekdays: std::collections::BTreeSet::from([0, 2]),
                },
                interval: 2,
                ending: Ending::Count(4),
            }),
            finance: None,
        })
        .unwrap();
    store.ensure(today).unwrap();
    let id = *store.tasks.keys().next().unwrap();

    let mut editor = Editor::edit(id, &store, today);
    assert!(!editor.changed());

    editor.future = true;
    editor.form.set_rule(editor.series_rule.as_ref().unwrap());
    assert!(!editor.changed());

    editor.future = false;
    editor.form.repeat = false;
    assert!(!editor.changed());

    editor.future = true;
    editor.form.set_rule(editor.series_rule.as_ref().unwrap());
    editor.form.interval = 3;
    assert!(editor.changed());

    editor.form.repeat = false;
    assert!(editor.changed());

    let mut one_off = Editor::new(Some(today), today);
    assert!(!one_off.changed());
    one_off.form.repeat = true;
    one_off.form.interval = 3;
    assert!(one_off.changed());
    one_off.form.repeat = false;
    assert!(!one_off.changed());
}

#[test]
fn ctrl_enter_does_not_save_while_repeat_popup_is_open() {
    let ctx = Context::default();
    components::configure(&ctx);
    let today = Date::from_ymd_opt(2026, 11, 25).unwrap();
    let mut editor = Editor::new(Some(today), today);
    editor.form.title = "Weekly review".into();
    editor.repeat_panel_open = true;
    let mut schedule = editor.form.clone();
    schedule.interval = 3;
    editor.schedule_draft = Some(schedule);

    let ctrl_enter = Event::Key {
        key: Key::Enter,
        physical_key: Some(Key::Enter),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::CTRL,
    };

    let run = |editor: &mut Editor, events: Vec<Event>| {
        let mut close = false;
        let mut command = None;
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 650.0))),
                events,
                ..Default::default()
            },
            |_ui| {
                editor.show(&ctx, today, &[], false, &mut close, &mut command);
            },
        );
        output.textures_delta.clear();
        (close, command)
    };

    let (close, command) = run(&mut editor, vec![]);
    assert!(!close && command.is_none());
    let (close, command) = run(&mut editor, vec![ctrl_enter.clone()]);
    assert!(!close);
    assert!(command.is_none());
    assert!(editor.repeat_panel_open);
    assert_eq!(
        editor.schedule_draft.as_ref().map(|draft| draft.interval),
        Some(3)
    );

    editor.repeat_panel_open = false;
    editor.schedule_draft = None;
    let _ = run(&mut editor, vec![]);
    let (close, command) = run(&mut editor, vec![ctrl_enter]);
    assert!(!close);
    assert!(matches!(command, Some(Command::Add(_))));
}

#[test]
fn weekly_weekdays_smart_swap_and_lock_starts_on_day() {
    let tue = Date::from_ymd_opt(2026, 11, 24).unwrap();
    let thu = Date::from_ymd_opt(2026, 11, 26).unwrap();

    let mut form = Form::new(Some(tue), tue);
    assert_eq!(
        form.weekdays,
        [false, true, false, false, false, false, false]
    );
    form.choose_date(DateChoice::Date, tue);
    form.due = thu.to_string();
    form.sync_weekdays();
    assert_eq!(
        form.weekdays,
        [false, false, false, true, false, false, false]
    );

    form.repeat = true;
    form.unit = RepeatUnit::Weeks;
    form.choose_date(DateChoice::Today, tue);
    assert_eq!(
        form.weekdays,
        [false, true, false, false, false, false, false]
    );

    form.weekdays[4] = true;
    form.in_days = 2;
    form.choose_date(DateChoice::Offset, tue);
    assert_eq!(
        form.weekdays,
        [false, true, false, true, true, false, false]
    );
}

#[test]
fn weekly_after_weeks_summary_draft_and_edit_remaining_weeks() {
    let thu = Date::from_ymd_opt(2026, 11, 26).unwrap();
    let mut form = Form::new(Some(thu), thu);
    form.title = "Gym".into();
    form.repeat = true;
    form.unit = RepeatUnit::Weeks;
    form.weekdays = [true, false, false, true, false, false, false];
    form.ending = EndChoice::Count;
    form.count = 3;
    form.after_weeks = true;

    assert_eq!(form.schedule_summary(), "Mon, Thu · 3 weeks");
    let draft = form.draft(true).unwrap();
    assert_eq!(draft.rule.as_ref().unwrap().ending, Ending::Weeks(3));

    let mut store = Store::default();
    store.add(&draft).unwrap();
    store
        .ensure(Date::from_ymd_opt(2026, 12, 31).unwrap())
        .unwrap();
    let mut occs: Vec<_> = store.tasks.values().collect();
    occs.sort_by_key(|t| t.occurrence.as_ref().unwrap().index);

    assert_eq!(occs.len(), 5);

    let mut editor = Editor::edit(occs[1].id, &store, thu);
    editor.future = true;
    editor.form.set_rule(editor.series_rule.as_ref().unwrap());
    assert!(editor.form.after_weeks);
    assert_eq!(editor.form.count, 2);
    assert!(!editor.changed());
}

#[test]
fn weekly_controls_lock_start_weekday_and_disable_conflicting_preset() {
    let ctx = Context::default();
    components::configure(&ctx);

    let tue = Date::from_ymd_opt(2026, 11, 24).unwrap();
    let sat = Date::from_ymd_opt(2026, 11, 28).unwrap();

    let mut form = Form::new(Some(tue), tue);
    form.repeat = true;
    form.unit = RepeatUnit::Weeks;
    form.weekdays = [false, true, false, false, false, false, false];

    let render = |form: &mut Form, events: Vec<Event>| {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
                events,
                ..Default::default()
            },
            |ui| {
                form.weekly_controls(ui);
            },
        );
        output.textures_delta.clear();
        output
    };
    let label_pos = |output: &FullOutput, label: &str| {
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.pos + text.galley.size() / 2.0)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing label {label}"))
    };
    let click = |form: &mut Form, pos: Pos2| {
        render(form, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            render(
                form,
                vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
    };

    let out = render(&mut form, vec![]);

    click(&mut form, label_pos(&out, "Tue"));
    assert!(form.weekdays[1]);

    click(&mut form, label_pos(&out, "Weekends"));
    assert_eq!(
        form.weekdays,
        [false, true, false, false, false, false, false]
    );

    click(&mut form, label_pos(&out, "Weekdays"));
    assert_eq!(form.weekdays, [true, true, true, true, true, false, false]);

    form.choose_date(DateChoice::Date, sat);
    form.due = sat.to_string();
    form.weekdays = [false, false, false, false, false, true, false];
    let out = render(&mut form, vec![]);
    click(&mut form, label_pos(&out, "Weekdays"));
    assert_eq!(
        form.weekdays,
        [false, false, false, false, false, true, false]
    );
    click(&mut form, label_pos(&out, "Weekends"));
    assert_eq!(
        form.weekdays,
        [false, false, false, false, false, true, true]
    );
}

#[test]
fn weekly_controls_keep_high_contrast_fills_across_rest_hover_and_press() {
    let ctx = Context::default();
    components::configure(&ctx);
    let tue = Date::from_ymd_opt(2026, 11, 24).unwrap();
    let mut form = Form::new(Some(tue), tue);
    form.repeat = true;
    form.unit = RepeatUnit::Weeks;

    form.weekdays = [false, true, true, false, false, false, false];

    let mut time = 0.0;
    let mut render = |events: Vec<Event>| {
        time += 0.2;
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| {
                form.weekly_controls(ui);
            },
        );
        output.textures_delta.clear();
        output
    };
    let label_pos = |output: &FullOutput, label: &str| {
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.pos + text.galley.size() / 2.0)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing label {label}"))
    };
    let button_fills = |output: &FullOutput, pos: Pos2| -> Vec<Color32> {
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Rect(rect)
                    if rect.rect.contains(pos)
                        && (rect.rect.height() - components::ACTION_HEIGHT).abs() < 1.0
                        && rect.fill != Color32::TRANSPARENT =>
                {
                    Some(rect.fill)
                }
                _ => None,
            })
            .collect()
    };

    let rest = render(vec![]);
    let wed = label_pos(&rest, "Wed");
    let thu = label_pos(&rest, "Thu");
    let tue_pos = label_pos(&rest, "Tue");

    assert_eq!(button_fills(&rest, wed), vec![ACCENT]);
    assert_eq!(button_fills(&rest, tue_pos), vec![ACCENT]);
    assert!(button_fills(&rest, thu).is_empty());

    render(vec![Event::PointerMoved(wed)]);
    let wed_hovered = render(vec![]);
    assert_eq!(button_fills(&wed_hovered, wed), vec![PRIMARY_HOVER]);

    render(vec![Event::PointerButton {
        pos: wed,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    let wed_pressed = render(vec![]);
    assert_eq!(button_fills(&wed_pressed, wed), vec![PRIMARY_PRESSED]);

    render(vec![Event::PointerButton {
        pos: wed,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    render(vec![Event::PointerMoved(thu)]);
    let thu_hovered = render(vec![]);
    assert_eq!(button_fills(&thu_hovered, thu), vec![HOVER]);

    render(vec![Event::PointerMoved(tue_pos)]);
    let tue_hovered = render(vec![]);
    assert_eq!(button_fills(&tue_hovered, tue_pos), vec![ACCENT]);
}

#[test]
fn transaction_editor_requires_amount_hides_priority_and_switches_kind() {
    let today: Date = "2026-12-03".parse().unwrap();
    let mut editor = Editor::new_transaction(today, today);
    editor.form.title = "Coffee".into();

    assert!(editor.form.transaction_draft(true).is_err());

    editor.form.finance_amount = "5.50".into();
    let tx_draft = editor.form.transaction_draft(true).unwrap();
    assert_eq!(tx_draft.title, "Coffee");
    assert_eq!(tx_draft.date, today);
    assert_eq!(tx_draft.finance.cents, 550);
    assert_eq!(tx_draft.finance.kind, FlowKind::Expense);

    let ctx = Context::default();
    components::configure(&ctx);
    let mut close = false;
    let mut command = None;
    let categories = vec!["Groceries".to_owned()];

    fn collect_texts(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(t) => out.push(t.galley.text().to_owned()),
            Shape::Vec(items) => {
                for item in items {
                    collect_texts(item, out);
                }
            }
            _ => {}
        }
    }

    let mut run_frame = |editor: &mut Editor| {
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 720.0))),
                ..Default::default()
            },
            |ui| {
                editor.show(
                    ui.ctx(),
                    today,
                    &categories,
                    false,
                    &mut close,
                    &mut command,
                );
            },
        );
        out.textures_delta.clear();
        let mut texts = Vec::new();
        for clipped in &out.shapes {
            collect_texts(&clipped.shape, &mut texts);
        }
        texts
    };

    let _ = run_frame(&mut editor);
    let tx_texts = run_frame(&mut editor);
    assert!(tx_texts.iter().any(|t| t == "New Transaction"));
    assert!(tx_texts.iter().any(|t| t == "Add Transaction"));
    assert!(!tx_texts.iter().any(|t| t == "Priority"));

    editor.form.kind = EditorKind::Task;
    let _ = run_frame(&mut editor);
    let task_texts = run_frame(&mut editor);
    assert!(task_texts.iter().any(|t| t == "New Task"));
    assert!(task_texts.iter().any(|t| t == "Add Task"));
    assert!(task_texts.iter().any(|t| t == "Priority"));

    let past: Date = "2026-12-01".parse().unwrap();
    let mut past_editor = Editor::new_transaction(past, today);
    let _ = run_frame(&mut past_editor);
    let past_tx_texts = run_frame(&mut past_editor);
    assert!(past_tx_texts.iter().any(|t| t.contains("2 Days Ago")));
    assert!(!past_tx_texts.iter().any(|t| t.contains("Overdue")));

    past_editor.form.kind = EditorKind::Task;
    let _ = run_frame(&mut past_editor);
    let past_task_texts = run_frame(&mut past_editor);
    assert!(past_task_texts.iter().any(|t| t.contains("2 Days Overdue")));
}

#[test]
fn event_editor_supports_multi_day_yearly_repeat_and_hides_priority_and_finance() {
    let today: Date = "2026-12-03".parse().unwrap();
    let mut editor = Editor::new(Some(today), today);
    editor.form.kind = EditorKind::Event;
    editor.form.title = "Chinese New Year".into();
    editor.form.multi_day = true;
    editor.form.event_end = "2026-12-07".into();
    editor.form.repeat = true;
    editor.form.unit = RepeatUnit::Years;
    editor.form.interval = 1;

    let ev_draft = editor.form.event_draft(true).unwrap();
    assert_eq!(ev_draft.title, "Chinese New Year");
    assert_eq!(ev_draft.start, today);
    assert_eq!(ev_draft.end, Some("2026-12-07".parse().unwrap()));
    assert_eq!(
        ev_draft.rule.as_ref().map(|r| &r.frequency),
        Some(&Frequency::Years)
    );
    assert_eq!(editor.form.schedule_summary(), "Every Year");

    let ctx = Context::default();
    components::configure(&ctx);
    let run_frame = |editor: &mut Editor| -> Vec<String> {
        let mut close = false;
        let mut command = None;
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 760.0))),
                ..Default::default()
            },
            |_ui| editor.show(&ctx, today, &[], false, &mut close, &mut command),
        );
        out.textures_delta.clear();
        let mut texts = Vec::new();
        fn collect_texts(shape: &Shape, out: &mut Vec<String>) {
            match shape {
                Shape::Text(text) => out.push(text.galley.job.text.clone()),
                Shape::Vec(shapes) => {
                    for child in shapes {
                        collect_texts(child, out);
                    }
                }
                _ => {}
            }
        }
        for clipped in &out.shapes {
            collect_texts(&clipped.shape, &mut texts);
        }
        texts
    };

    let _ = run_frame(&mut editor);
    let texts = run_frame(&mut editor);
    assert!(texts.iter().any(|t| t == "New Event"));
    assert!(texts.iter().any(|t| t == "Add Event"));
    assert!(texts.iter().any(|t| t == "Multi-day"));
    assert!(texts.iter().any(|t| t == "End Date"));
    assert!(texts.iter().any(|t| t == "5 days"));
    assert!(!texts.iter().any(|t| t == "Priority"));
    assert!(!texts.iter().any(|t| t == "Amount"));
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
                location: None,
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
    assert!(!close);
    assert!(ctx.memory(|m| m.focused()).is_none());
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
fn editor_modal_sizes_to_visible_fields_with_compact_delete_scope() {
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
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 900.0))),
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
    assert!(crate::test_support::find_control_rect(&output, "Increase Priority").is_none());
    assert!(crate::test_support::find_control_rect(&output, "Decrease Priority").is_none());
    let value_pos = label_center(&output, "5");
    assert_eq!(
        fill_under(&output, value_pos),
        task_card_colors(5, false, false).0
    );

    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![Event::PointerMoved(value_pos)]);
    editor_click(
        &mut editor,
        &ctx,
        control_rect(&output, "Decrease Priority").center(),
    );
    assert_eq!(editor.form.priority, 6);
    for _ in 0..3 {
        editor_frame(&mut editor, &ctx, vec![]);
    }
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![Event::PointerMoved(Pos2::ZERO)]);
    assert_eq!(
        fill_under(&output, label_center(&output, "6")),
        task_card_colors(6, false, false).0
    );

    let value_pos = label_center(&output, "6");
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![Event::PointerMoved(value_pos)]);
    let inc_center = control_rect(&output, "Increase Priority").center();
    for expected in (1..=5).rev() {
        editor_click(&mut editor, &ctx, inc_center);
        assert_eq!(editor.form.priority, expected);
    }
    editor_click(&mut editor, &ctx, inc_center);
    assert_eq!(editor.form.priority, 1);

    for _ in 0..3 {
        editor_frame(&mut editor, &ctx, vec![Event::PointerMoved(Pos2::ZERO)]);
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
    let tall_frame = |editor: &mut Editor, events: Vec<Event>| {
        let mut close = false;
        let mut command = None;
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 820.0))),
                events,
                ..Default::default()
            },
            |_ui| {
                editor.show(&ctx, today, &[], false, &mut close, &mut command);
            },
        );
        out.textures_delta.clear();
        out
    };

    for due in [Some(today), None] {
        let mut editor = Editor::new(due, today);
        let mut before = tall_frame(&mut editor, vec![]);
        for _ in 0..3 {
            before = tall_frame(&mut editor, vec![]);
        }
        let title_before = label_center(&before, "Title");
        let value_pos = label_center(&before, "5");
        let hovered = tall_frame(&mut editor, vec![Event::PointerMoved(value_pos)]);
        let inc_before = control_rect(&hovered, "Increase Priority");
        let dec_before = control_rect(&hovered, "Decrease Priority");

        tall_frame(&mut editor, vec![Event::PointerMoved(inc_before.center())]);
        tall_frame(
            &mut editor,
            vec![Event::PointerButton {
                pos: inc_before.center(),
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
        );
        tall_frame(
            &mut editor,
            vec![Event::PointerButton {
                pos: inc_before.center(),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        let after = tall_frame(&mut editor, vec![Event::PointerMoved(inc_before.center())]);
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
fn repeat_panel_hover_steppers_step_without_closing_and_suppress_modal_fields_behind() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    style(&ctx);
    ctx.global_style_mut(|s| s.animation_time = 0.0);
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
    let mut editor = Editor::new(Some(today), today);
    editor.form.title = "Repeat stepper".into();
    editor.form.repeat = true;
    editor.form.interval = 2;
    editor.repeat_panel_open = true;
    for _ in 0..4 {
        editor_frame(&mut editor, &ctx, vec![]);
    }
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![]);
    let priority_pos = label_center(&output, "5");
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![Event::PointerMoved(priority_pos)]);
    assert!(crate::test_support::find_control_rect(&output, "Increase Priority").is_none());

    let interval_pos = label_center(&output, "2");
    let (output, _, _) = editor_frame(&mut editor, &ctx, vec![Event::PointerMoved(interval_pos)]);
    let inc_interval = control_rect(&output, "Increase Interval");
    editor_click(&mut editor, &ctx, inc_interval.center());
    let _ = editor_frame(&mut editor, &ctx, vec![]);
    assert!(editor.repeat_panel_open);
    assert_eq!(
        editor.schedule_draft.as_ref().map(|draft| draft.interval),
        Some(3)
    );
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
fn editor_amount_row_toggles_kind_without_shifting_layout() {
    let today = date("2026-11-18");
    let mut editor = Editor::new(Some(today), today);
    editor.form.title = "Groceries".into();
    editor.focus = false;
    let mut harness = EditorHarness::new(editor, today);
    let output = harness.settle();

    assert!(!has_label(&output, "Add Amount"));
    assert!(!has_label(&output, "Remove Amount"));
    assert!(!has_label(&output, "Category"));

    let priority_pos = label_center(&output, "5");
    let priority_rect = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Rect(r) if r.rect.contains(priority_pos) && r.stroke.width > 0.0 => {
                Some((r.rect.area(), r.rect))
            }
            _ => None,
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, rect)| rect)
        .expect("priority field rect");
    let expense_rect = control_rect(&output, "Expense");
    let amount_rect_before = row_text_input_rect(&output, expense_rect.center().y);
    assert!(expense_rect.top() > priority_rect.bottom());
    assert!((amount_rect_before.left() - priority_rect.left()).abs() < 1.0);
    assert!(expense_rect.left() > amount_rect_before.right());
    assert!((expense_rect.height() - components::ACTION_HEIGHT).abs() < 0.1);

    harness.click(expense_rect.center());
    assert_eq!(harness.editor.form.finance_kind, FlowKind::Income);
    let (output, _, _) = harness.frame(vec![]);
    let income_rect = control_rect(&output, "Income");
    assert_eq!(income_rect, expense_rect);
    assert_eq!(
        row_text_input_rect(&output, income_rect.center().y),
        amount_rect_before
    );
}

#[test]
fn editor_category_field_shows_only_when_amount_is_entered() {
    let today = date("2026-11-18");
    let mut editor = Editor::new(Some(today), today);
    editor.form.title = "Groceries".into();
    editor.form.finance_kind = FlowKind::Income;
    editor.focus = false;
    let mut harness = EditorHarness::new(editor, today);
    let output = harness.settle();

    assert!(!has_label(&output, "Category"));
    assert!(harness.editor.form.draft(true).unwrap().finance.is_none());
    let (_, _, command) = harness.frame(vec![key(Key::Enter, Modifiers::CTRL)]);
    match command {
        Some(Command::Add(draft)) => assert!(draft.finance.is_none()),
        _ => panic!("expected Command::Add"),
    }

    harness.editor.form.finance_amount = "42.50".into();
    harness.editor.form.finance_category = "Food".into();
    let (output, _, _) = harness.frame(vec![]);
    assert!(has_label(&output, "Category"));
    let draft = harness.editor.form.draft(true).unwrap();
    let finance = draft.finance.expect("expected finance entry");
    assert_eq!(finance.kind, FlowKind::Income);
    assert_eq!(finance.cents, 4250);
    assert_eq!(finance.category.as_deref(), Some("Food"));

    harness.editor.form.finance_amount.clear();
    let (output, _, _) = harness.frame(vec![]);
    assert!(!has_label(&output, "Category"));
    assert!(harness.editor.form.draft(true).unwrap().finance.is_none());
}

#[test]
fn editor_existing_priced_task_tracks_finance_changes_and_clearing_amount() {
    let today = date("2026-11-18");
    let mut store = Store::default();
    let id = store
        .add(&Draft {
            priority: 2,
            ..priced_draft(
                "Dinner",
                Some(today),
                FlowKind::Expense,
                1250,
                Some("Dining"),
                None,
            )
        })
        .unwrap();
    let mut edit = Editor::edit(id, &store, today);
    edit.focus = false;
    let mut harness = EditorHarness::new(edit, today);
    let output = harness.settle();

    assert!(has_label(&output, "Category"));
    assert!(!harness.editor.changed());
    let edit_expense_rect = control_rect(&output, "Expense");
    let edit_amount_before = row_text_input_rect(&output, edit_expense_rect.center().y);
    harness.click(edit_expense_rect.center());
    assert_eq!(harness.editor.form.finance_kind, FlowKind::Income);
    assert!(harness.editor.changed());
    let (output, _, _) = harness.frame(vec![]);
    let edit_income_rect = control_rect(&output, "Income");
    assert_eq!(edit_income_rect, edit_expense_rect);
    assert_eq!(
        row_text_input_rect(&output, edit_income_rect.center().y),
        edit_amount_before
    );

    harness.editor.form.finance_amount.clear();
    assert!(harness.editor.changed());
    let (output, _, _) = harness.frame(vec![]);
    assert!(!has_label(&output, "Category"));
    assert!(harness.editor.form.draft(true).unwrap().finance.is_none());
}

#[test]
fn amount_input_leading_sign_switches_expense_and_income() {
    let today = date("2026-11-25");
    let mut task_editor = Editor::new(Some(today), today);
    task_editor.focus = false;
    let mut harness = EditorHarness::new(task_editor, today);
    let output = harness.settle();

    let expense_rect = control_rect(&output, "Expense");
    let amount_rect = row_text_input_rect(&output, expense_rect.center().y);
    harness.click(amount_rect.center());

    harness.frame(vec![Event::Text("+".into())]);
    assert_eq!(harness.editor.form.finance_kind, FlowKind::Income);
    assert_eq!(harness.editor.form.finance_amount, "");

    harness.frame(vec![Event::Text("2".into())]);
    assert_eq!(harness.editor.form.finance_amount, "2");
    harness.frame(vec![Event::Text("5".into())]);
    assert_eq!(harness.editor.form.finance_amount, "25");

    harness.frame(vec![Event::Text(".".into())]);
    harness.frame(vec![Event::Text("5".into())]);
    harness.frame(vec![Event::Text(".".into())]);
    harness.frame(vec![Event::Text("a".into())]);
    assert_eq!(harness.editor.form.finance_amount, "25.5");

    harness.frame(vec![Event::Text("-".into())]);
    assert_eq!(harness.editor.form.finance_kind, FlowKind::Expense);
    assert_eq!(harness.editor.form.finance_amount, "25.5");

    for _ in 0..4 {
        harness.frame(vec![key(Key::Backspace, Modifiers::NONE)]);
    }
    assert_eq!(harness.editor.form.finance_amount, "");
    harness.frame(vec![Event::Text("7".into())]);
    assert_eq!(harness.editor.form.finance_amount, "7");

    harness.frame(vec![
        key(Key::A, Modifiers::COMMAND),
        Event::Paste("+10.50".into()),
    ]);
    assert_eq!(harness.editor.form.finance_kind, FlowKind::Income);
    assert_eq!(harness.editor.form.finance_amount, "10.50");

    harness.frame(vec![
        key(Key::A, Modifiers::COMMAND),
        Event::Paste("-$1,800.50".into()),
    ]);
    assert_eq!(harness.editor.form.finance_kind, FlowKind::Expense);
    assert_eq!(harness.editor.form.finance_amount, "1800.50");

    harness.frame(vec![
        key(Key::A, Modifiers::COMMAND),
        Event::Paste("+$2,400".into()),
    ]);
    assert_eq!(harness.editor.form.finance_kind, FlowKind::Income);
    assert_eq!(harness.editor.form.finance_amount, "2400");
}

#[test]
fn amount_input_normalizes_valid_values_on_blur_and_keeps_invalid_text() {
    let today = date("2026-11-25");
    let mut task_editor = Editor::new(Some(today), today);
    task_editor.focus = false;
    let mut harness = EditorHarness::new(task_editor, today);
    let output = harness.settle();

    let expense_rect = control_rect(&output, "Expense");
    let amount_rect = row_text_input_rect(&output, expense_rect.center().y);

    for (raw, expected) in [
        ("12.5", "12.50"),
        ("12.00", "12"),
        ("005", "5"),
        (".5", "0.50"),
        ("12.", "12"),
        ("0", "0"),
        ("12.345", "12.345"),
    ] {
        harness.editor.form.finance_amount = raw.into();
        harness.click(amount_rect.center());
        harness.frame(vec![key(Key::Tab, Modifiers::NONE)]);
        harness.frame(vec![]);
        assert_eq!(harness.editor.form.finance_amount, expected);
    }
}

#[test]
fn editor_amount_validation_renders_inline_below_amount_field() {
    let today = date("2026-11-25");
    let mut editor = Editor::new_transaction(today, today);
    editor.form.title = "Coffee".into();
    editor.focus = false;
    let mut harness = EditorHarness::new(editor, today);
    let output = harness.settle();

    let add_rect = control_rect(&output, "Add Transaction");
    harness.click(add_rect.center());
    let (output, _, _) = harness.frame(vec![]);
    let texts = crate::test_support::collect_texts(&output);
    assert_eq!(
        texts
            .iter()
            .filter(|t| t.as_str() == "Enter an amount greater than $0.")
            .count(),
        1
    );
    let amount_y = control_rect(&output, "Expense").bottom();
    let error_y = label_center(&output, "Enter an amount greater than $0.").y;
    let category_y = label_center(&output, "Category").y;
    assert!(error_y > amount_y && error_y < category_y);
}

#[test]
fn editor_category_suggestions_filter_as_user_types() {
    let today = date("2026-11-25");
    let mut editor = Editor::new_transaction(today, today);
    editor.focus = false;
    let mut harness = EditorHarness::new(editor, today);
    harness.categories = vec![
        "Auto".into(),
        "Books".into(),
        "Childcare".into(),
        "Dining".into(),
        "Education".into(),
        "Fitness".into(),
        "Gifts".into(),
        "Groceries".into(),
        "Transport".into(),
        "Travel".into(),
    ];
    let output = harness.settle();
    let initial = crate::test_support::collect_texts(&output);
    assert!(!initial.iter().any(|t| t == "Transport"));

    harness.editor.form.finance_category = "tra".into();
    let (output, _, _) = harness.frame(vec![]);
    let filtered = crate::test_support::collect_texts(&output);
    assert!(filtered.iter().any(|t| t == "Transport"));
    assert!(filtered.iter().any(|t| t == "Travel"));
    assert!(!filtered.iter().any(|t| t == "Auto"));
}

#[test]
fn parse_time_accepts_24h_and_12h_formats() {
    assert_eq!(parse_time("09:30").unwrap(), Time::from_hms_opt(9, 30, 0).unwrap());
    assert_eq!(parse_time("9:30").unwrap(), Time::from_hms_opt(9, 30, 0).unwrap());
    assert_eq!(parse_time("14:00").unwrap(), Time::from_hms_opt(14, 0, 0).unwrap());
    assert_eq!(parse_time("2:30pm").unwrap(), Time::from_hms_opt(14, 30, 0).unwrap());
    assert_eq!(parse_time("2:30 PM").unwrap(), Time::from_hms_opt(14, 30, 0).unwrap());
    assert_eq!(parse_time("2pm").unwrap(), Time::from_hms_opt(14, 0, 0).unwrap());
    assert_eq!(parse_time("12am").unwrap(), Time::from_hms_opt(0, 0, 0).unwrap());
    assert_eq!(parse_time("12pm").unwrap(), Time::from_hms_opt(12, 0, 0).unwrap());
    assert!(parse_time("25:00").is_err());
    assert!(parse_time("13pm").is_err());
    assert!(parse_time("0am").is_err());
}

#[test]
fn task_editor_saves_time_location_timezone_and_omits_time_when_undated() {
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
    let mut editor = Editor::new(Some(today), today);
    editor.form.title = "Dentist".into();
    editor.form.start_time = "2:30pm".into();
    editor.form.timezone = "Australia/Sydney".into();
    editor.form.location = "123 Main St".into();
    editor.form.url = "https://example.com".into();
    let draft = editor.form.draft(true).unwrap();
    assert_eq!(draft.due_time, Some(Time::from_hms_opt(14, 30, 0).unwrap()));
    assert_eq!(draft.timezone.as_deref(), Some("Australia/Sydney"));
    assert_eq!(draft.location.as_deref(), Some("123 Main St"));
    assert_eq!(draft.url.as_deref(), Some("https://example.com"));

    editor.form.choose_date(DateChoice::None, today);
    let undated = editor.form.draft(true).unwrap();
    assert_eq!(undated.due, None);
    assert_eq!(undated.due_time, None);
}

#[test]
fn event_draft_validates_time_range_rules() {
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
    let mut editor = Editor::new(Some(today), today);
    editor.form.kind = EditorKind::Event;
    editor.form.title = "Standup".into();
    editor.form.end_time = "10:00".into();
    assert!(editor.form.event_draft(true).is_err());

    editor.form.start_time = "11:00".into();
    assert!(editor.form.event_draft(true).is_err());

    editor.form.end_time = "11:30".into();
    let ok = editor.form.event_draft(true).unwrap();
    assert_eq!(ok.start_time, Some(Time::from_hms_opt(11, 0, 0).unwrap()));
    assert_eq!(ok.end_time, Some(Time::from_hms_opt(11, 30, 0).unwrap()));

    editor.form.multi_day = true;
    editor.form.event_end = (today + Duration::days(1)).to_string();
    editor.form.start_time = "22:00".into();
    editor.form.end_time = "06:00".into();
    assert!(editor.form.event_draft(true).is_ok());
}

#[test]
fn details_toggle_auto_expands_only_when_populated_and_filters_timezones() {
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
    assert!(filtered_timezone_suggestions("").is_empty());
    let sydney = filtered_timezone_suggestions("sydney");
    assert!(sydney.contains(&"Australia/Sydney"));

    let mut store = Store::default();
    let plain_id = store
        .add(&Draft {
            title: "Plain".into(),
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
    assert!(!Editor::edit(plain_id, &store, today).details_expanded);

    let loc_id = store
        .add(&Draft {
            title: "With location".into(),
            notes: String::new(),
            due: Some(today),
            due_time: None,
            timezone: None,
            location: Some("Room 4B".into()),
            url: None,
            ics_uid: None,
            priority: 5,
            rule: None,
            finance: None,
        })
        .unwrap();
    assert!(Editor::edit(loc_id, &store, today).details_expanded);
}

#[test]
fn escape_blurs_focused_field_before_closing_repeat_popup_or_editor() {
    let today = Date::from_ymd_opt(2026, 11, 18).unwrap();
    let mut editor = Editor::new(Some(today), today);
    editor.form.title = "Budget".into();
    let mut harness = EditorHarness::new(editor, today);
    let output = harness.settle();
    assert!(harness.ctx.memory(|m| m.focused()).is_some());

    let (_, close, _) = harness.frame(vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(!close);
    assert!(harness.ctx.memory(|m| m.focused()).is_none());

    let amount_rect = row_text_input_rect(&output, control_rect(&output, "Expense").center().y);
    harness.click(amount_rect.center());
    harness.frame(vec![Event::Text("12.5".into())]);
    assert!(harness.ctx.memory(|m| m.focused()).is_some());

    let (_, close, _) = harness.frame(vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(!close);
    assert!(harness.ctx.memory(|m| m.focused()).is_none());
    assert_eq!(harness.editor.form.finance_amount, "12.50");

    let (output, _, _) = harness.frame(vec![]);
    harness.click(label_center(&output, "Off"));
    assert!(harness.editor.repeat_panel_open);
    let (output, _, _) = harness.frame(vec![]);
    let every_pos = label_center(&output, "1");
    harness.click(every_pos);
    assert!(harness.ctx.memory(|m| m.focused()).is_some());

    let (_, close, _) = harness.frame(vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(!close);
    assert!(harness.editor.repeat_panel_open);
    assert!(harness.ctx.memory(|m| m.focused()).is_none());

    let (_, close, _) = harness.frame(vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(!close);
    assert!(!harness.editor.repeat_panel_open);

    let (_, close, _) = harness.frame(vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(close);
}

#[test]
fn reminder_editor_requires_date_hides_priority_and_finance_and_disallows_conversion_when_editing() {
    let today = date("2026-12-05");
    let mut harness = EditorHarness::new(Editor::new(None, today), today);
    let output = harness.settle();
    harness.click(label_center(&output, "Reminder"));
    let output = harness.settle();
    assert_eq!(harness.editor.form.kind, EditorKind::Reminder);
    assert!(harness.editor.form.date_choice == DateChoice::Today);
    assert!(find_label_center(&output, "New Reminder").is_some());
    assert!(find_label_center(&output, "Add Reminder").is_some());
    assert!(find_label_center(&output, "Time").is_some());
    assert!(find_label_center(&output, "Priority").is_none());
    assert!(find_label_center(&output, "Amount").is_none());
    assert!(find_label_center(&output, "No Date").is_none());

    harness.editor.form.title = "Water Plants".into();
    harness.editor.form.start_time = "18:00".into();
    let _ = harness.settle();
    let (_, _, command) = harness.frame(vec![key(Key::Enter, Modifiers::CTRL)]);
    assert!(matches!(command, Some(Command::AddReminder(d)) if d.title == "Water Plants"));

    let mut store = Store::default();
    let id = store
        .add_reminder(&crate::test_support::reminder_draft("Water Plants", today))
        .unwrap();
    let mut edit_harness = EditorHarness::new(Editor::edit_reminder(id, &store, today), today);
    let output = edit_harness.settle();
    assert!(find_label_center(&output, "Edit Reminder").is_some());
    assert!(find_label_center(&output, "Task").is_none());
    assert!(find_label_center(&output, "Event").is_none());
}
