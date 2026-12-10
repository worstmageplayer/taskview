use super::*;
use crate::test_support::{AppHarness, collect_texts, draft, event_draft};

#[test]
fn events_pin_above_tasks_across_day_sidebar_and_list_and_open_editor_on_click() {
    let today = Local::now().date_naive();
    let tomorrow = today + Duration::days(1);
    let day_after = today + Duration::days(2);
    let mut store = Store::default();
    let task_id = store
        .add(&Draft {
            priority: 1,
            ..draft("Wrap Presents", Some(today))
        })
        .unwrap();
    let festival_id = store
        .add_event(&EventDraft {
            notes: "3-day celebration".into(),
            end: Some(day_after),
            color: EventColor::Amber,
            ..event_draft("Winter Festival", today)
        })
        .unwrap();
    let holiday_id = store
        .add_event(&EventDraft {
            color: EventColor::Sky,
            ..event_draft("Public Holiday", tomorrow)
        })
        .unwrap();

    let mut harness = AppHarness::sample(store, today);

    assert_eq!(
        harness.app.calendar_sidebar.values,
        vec![
            Row::Today,
            Row::Event(festival_id, today),
            Row::Task(task_id),
            Row::Later,
            Row::Event(holiday_id, tomorrow),
        ]
    );
    assert_eq!(
        harness.app.day_rows.values,
        vec![Row::Event(festival_id, today), Row::Task(task_id)]
    );

    let out = harness.frame(vec![], Modifiers::NONE);
    let event_pos = label_center(&out, "Winter Festival");
    harness.click(event_pos);
    harness.frame(vec![], Modifiers::NONE);
    let editor = harness
        .app
        .editor
        .as_ref()
        .expect("clicking event card opens editor");
    assert_eq!(editor.id, Some(festival_id));
    assert_eq!(editor.original_kind, EditorKind::Event);
    harness.app.editor = None;

    harness.app.list = true;
    harness.app.rebuild_list();
    assert_eq!(
        harness.app.list_state.groups,
        vec![
            DateGroup {
                date: today,
                items: vec![DayItem::Event(festival_id), DayItem::Task(task_id)],
            },
            DateGroup {
                date: tomorrow,
                items: vec![DayItem::Event(festival_id), DayItem::Event(holiday_id)],
            },
            DateGroup {
                date: day_after,
                items: vec![DayItem::Event(festival_id)],
            },
        ]
    );

    harness.app.list_view = ListView::Completed;
    harness.app.rebuild_list();
    assert!(harness.app.list_state.groups.is_empty());
}

#[test]
fn ics_import_modal_closes_on_escape_without_zooming_calendar() {
    let today = Local::now().date_naive();
    let mut harness = AppHarness::sample(Store::default(), today);
    harness.app.stage = Stage::Day;
    harness.app.reset_calendar();
    harness.app.ics_import = Some(IcsImportDialog {
        preview: crate::ics::IcsPreview {
            file_name: "sample.ics".into(),
            events: Vec::new(),
            tasks: Vec::new(),
            cancelled_skipped: 0,
            warnings: Vec::new(),
        },
        duplicate_mode: crate::ics::DuplicateMode::Skip,
        event_color: EventColor::default(),
    });

    harness.frame(vec![], Modifiers::NONE);
    assert!(harness.app.ics_import.is_some());
    assert!(harness.app.stage == Stage::Day);

    harness.frame(vec![key(Key::Escape, Modifiers::NONE)], Modifiers::NONE);
    assert!(harness.app.ics_import.is_none());
    assert!(harness.app.stage == Stage::Day);
    assert!(harness.app.stage_zoom.is_none());

    harness.frame(vec![key(Key::Escape, Modifiers::NONE)], Modifiers::NONE);
    assert!(harness.app.target_stage.unwrap_or(harness.app.stage) == Stage::Month);
}

#[test]
fn day_items_pin_untimed_first_then_interleave_timed_events_reminders_and_tasks() {
    let today = Local::now().date_naive();
    let day2 = today + Duration::days(1);
    let day3 = today + Duration::days(2);
    let mut store = Store::default();
    let untimed_event = store
        .add_event(&event_draft("All-day Summit", today))
        .unwrap();
    let untimed_reminder = store
        .add_reminder(&crate::test_support::reminder_draft("Water Plants", today))
        .unwrap();
    let untimed_task = store
        .add(&Draft {
            priority: 2,
            ..draft("Untimed Task", Some(today))
        })
        .unwrap();
    let event_1100 = store
        .add_event(&EventDraft {
            start_time: Some(Time::from_hms_opt(11, 0, 0).unwrap()),
            end_time: Some(Time::from_hms_opt(12, 0, 0).unwrap()),
            ..event_draft("Late Sync", today)
        })
        .unwrap();
    let reminder_0930 = store
        .add_reminder(&ReminderDraft {
            time: Some(Time::from_hms_opt(9, 30, 0).unwrap()),
            ..crate::test_support::reminder_draft("Take Pills", today)
        })
        .unwrap();
    let task_1000 = store
        .add(&Draft {
            due_time: Some(Time::from_hms_opt(10, 0, 0).unwrap()),
            priority: 1,
            ..draft("Submit Form", Some(today))
        })
        .unwrap();
    let event_0830 = store
        .add_event(&EventDraft {
            start_time: Some(Time::from_hms_opt(8, 30, 0).unwrap()),
            end_time: Some(Time::from_hms_opt(9, 0, 0).unwrap()),
            ..event_draft("Morning Standup", today)
        })
        .unwrap();
    let multi_day = store
        .add_event(&EventDraft {
            end: Some(day3),
            start_time: Some(Time::from_hms_opt(18, 0, 0).unwrap()),
            end_time: Some(Time::from_hms_opt(9, 0, 0).unwrap()),
            ..event_draft("Offsite Trip", today)
        })
        .unwrap();
    let day3_event = store
        .add_event(&EventDraft {
            start_time: Some(Time::from_hms_opt(8, 0, 0).unwrap()),
            ..event_draft("Day Three Breakfast", day3)
        })
        .unwrap();

    let index = Index::new(&store, today);
    assert_eq!(
        index.day_items_on(today),
        &[
            DayItem::Event(untimed_event),
            DayItem::Reminder(untimed_reminder),
            DayItem::Task(untimed_task),
            DayItem::Event(event_0830),
            DayItem::Reminder(reminder_0930),
            DayItem::Task(task_1000),
            DayItem::Event(event_1100),
            DayItem::Event(multi_day),
        ]
    );
    assert_eq!(index.day_items_on(day2), &[DayItem::Event(multi_day)]);
    assert_eq!(store.events[&multi_day].day_time_span(day2), None);
    assert_eq!(
        index.day_items_on(day3),
        &[DayItem::Event(multi_day), DayItem::Event(day3_event)]
    );

    let mut harness = AppHarness::sample(store, today);
    harness.app.fixed_now_time = Some(Time::from_hms_opt(8, 0, 0).unwrap());
    let out = harness.frame(vec![], Modifiers::NONE);
    let month_y = |label: &str| {
        out.shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == label && text.pos.x < 700.0 => {
                    Some(text.pos.y)
                }
                _ => None,
            })
            .expect(label)
    };
    let y_untimed = month_y("All-day Summit");
    let y_0830 = month_y("Morning Standup");
    let y_0930 = month_y("Take Pills");
    let y_1000 = month_y("Submit Form");
    let y_1100 = month_y("Late Sync");
    assert!(y_untimed < y_0830);
    assert!(y_0830 < y_0930);
    assert!(y_0930 < y_1000);
    assert!(y_1000 < y_1100);

    harness.app.list = true;
    harness.app.rebuild_list();
    assert_eq!(
        harness.app.list_state.groups[0].items,
        vec![
            DayItem::Event(untimed_event),
            DayItem::Reminder(untimed_reminder),
            DayItem::Task(untimed_task),
            DayItem::Event(event_0830),
            DayItem::Reminder(reminder_0930),
            DayItem::Task(task_1000),
            DayItem::Event(event_1100),
            DayItem::Event(multi_day),
        ]
    );
}

#[test]
fn day_timeline_packs_overlaps_and_stretches_hour_only_for_overflowing_cards() {
    let today = Local::now().date_naive();
    let mut store = Store::default();
    let long_event = store
        .add_event(&EventDraft {
            notes: "Short note".into(),
            start_time: Some(Time::from_hms_opt(9, 0, 0).unwrap()),
            end_time: Some(Time::from_hms_opt(12, 0, 0).unwrap()),
            ..event_draft("Design Workshop", today)
        })
        .unwrap();
    let dense_event = store
        .add_event(&EventDraft {
            notes: "Line one\nLine two\nLine three\nLine four\nLine five\nLine six".into(),
            start_time: Some(Time::from_hms_opt(9, 0, 0).unwrap()),
            end_time: Some(Time::from_hms_opt(10, 0, 0).unwrap()),
            ..event_draft("Quick Sync", today)
        })
        .unwrap();
    let timed_task = store
        .add(&Draft {
            due_time: Some(Time::from_hms_opt(10, 30, 0).unwrap()),
            ..draft("Ship Patch", Some(today))
        })
        .unwrap();
    store
        .add_event(&EventDraft {
            start_time: Some(Time::from_hms_opt(12, 0, 0).unwrap()),
            end_time: Some(Time::from_hms_opt(13, 0, 0).unwrap()),
            ..event_draft("Lunch Break", today)
        })
        .unwrap();

    let mut harness = AppHarness::sample(store, today);
    harness.app.fixed_now_time = Some(Time::from_hms_opt(9, 0, 0).unwrap());
    harness.app.stage = Stage::Day;
    harness.app.selected = today;
    harness.app.reset_calendar();
    harness.app.refresh_rows(true);

    let placements = &harness.app.day_timeline.placements;
    assert_eq!(placements.len(), 4);
    assert_eq!(
        (placements[0].item, placements[0].col, placements[0].total_cols),
        (DayItem::Event(dense_event), 0, 2)
    );
    assert_eq!(
        (placements[1].item, placements[1].col, placements[1].total_cols),
        (DayItem::Event(long_event), 1, 2)
    );
    assert_eq!(
        (placements[2].item, placements[2].col, placements[2].total_cols),
        (DayItem::Task(timed_task), 0, 2)
    );

    harness.timed_frame(0.02, vec![], Modifiers::NONE);
    harness.timed_frame(0.25, vec![], Modifiers::NONE);
    let out = harness.timed_frame(0.02, vec![], Modifiers::NONE);
    assert!(
        !collect_texts(&out).iter().any(|t| {
            t.contains("Short note") || t.contains("Line one") || t.contains("09:00–10:00")
        })
    );
    let day_pane = Rect::from_min_max(Pos2::ZERO, pos2(680.0, 650.0));
    let sync_pos = crate::test_support::label_center_in(&out, "Quick Sync", day_pane);
    let workshop_pos = crate::test_support::label_center_in(&out, "Design Workshop", day_pane);
    let lunch_y_rest = crate::test_support::label_center_in(&out, "Lunch Break", day_pane).y;
    let hour_12_y_rest = label_center(&out, "12:00").y;
    assert!(sync_pos.x < workshop_pos.x);

    let workshop_hovered =
        harness.timed_frame(0.02, vec![Event::PointerMoved(workshop_pos)], Modifiers::NONE);
    assert!(
        collect_texts(&workshop_hovered)
            .iter()
            .any(|t| t.contains("Short note"))
    );
    harness.timed_frame(0.20, vec![Event::PointerMoved(workshop_pos)], Modifiers::NONE);
    harness.timed_frame(0.20, vec![Event::PointerMoved(workshop_pos)], Modifiers::NONE);
    assert!(harness.app.day_timeline.active_expansion.is_none());

    harness.timed_frame(0.02, vec![Event::PointerMoved(sync_pos)], Modifiers::NONE);
    harness.timed_frame(0.05, vec![Event::PointerMoved(sync_pos)], Modifiers::NONE);
    assert!(harness.app.day_timeline.active_expansion.is_none());

    harness.timed_frame(0.15, vec![Event::PointerMoved(sync_pos)], Modifiers::NONE);
    let expanded = harness.timed_frame(0.25, vec![Event::PointerMoved(sync_pos)], Modifiers::NONE);
    assert!(
        collect_texts(&expanded)
            .iter()
            .any(|t| t.contains("Line one") && t.contains("09:00–10:00"))
    );
    let exp = harness
        .app
        .day_timeline
        .active_expansion
        .expect("overflowing hovered card expands");
    assert_eq!(exp.item, DayItem::Event(dense_event));
    assert!(exp.extra > 10.0);
    assert!(
        (crate::test_support::label_center_in(&expanded, "Design Workshop", day_pane).y
            - workshop_pos.y)
            .abs()
            < 1.0
    );
    assert!(
        crate::test_support::label_center_in(&expanded, "Lunch Break", day_pane).y
            > lunch_y_rest + 10.0
    );
    assert!(label_center(&expanded, "12:00").y > hour_12_y_rest + 10.0);

    harness.timed_frame(0.02, vec![Event::PointerMoved(pos2(10.0, 10.0))], Modifiers::NONE);
    let collapsed =
        harness.timed_frame(0.25, vec![Event::PointerMoved(pos2(10.0, 10.0))], Modifiers::NONE);
    assert!(
        !collect_texts(&collapsed)
            .iter()
            .any(|t| t.contains("Line one"))
    );
    assert!(harness.app.day_timeline.active_expansion.is_none());
    assert!(
        (crate::test_support::label_center_in(&collapsed, "Lunch Break", day_pane).y
            - lunch_y_rest)
            .abs()
            < 1.0
    );
}

#[test]
fn day_pinned_untimed_strip_collapses_overflow_and_toggles_open() {
    let today = Local::now().date_naive();
    let mut store = Store::default();
    for n in 1..=5 {
        store
            .add(&draft(&format!("Untimed Item {n}"), Some(today)))
            .unwrap();
    }

    let mut harness = AppHarness::sample(store, today);
    harness.app.stage = Stage::Day;
    harness.app.selected = today;
    harness.app.reset_calendar();

    let out = harness.frame(vec![], Modifiers::NONE);
    let toggle_pos = label_center(&out, "+2 more untimed");
    assert!(!harness.app.day_timeline.pinned_expanded);

    harness.click(toggle_pos);
    let expanded = harness.frame(vec![], Modifiers::NONE);
    assert!(harness.app.day_timeline.pinned_expanded);
    label_center(&expanded, "Show fewer untimed");
}

#[test]
fn day_pinned_untimed_strip_does_not_scroll_when_entries_fit() {
    let today = Local::now().date_naive();
    let mut store = Store::default();
    for n in 1..=2 {
        store
            .add(&draft(&format!("Untimed Item {n}"), Some(today)))
            .unwrap();
    }

    let mut harness = AppHarness::sample(store, today);
    harness.screen_size = [1000.0, 900.0];
    harness.app.stage = Stage::Day;
    harness.app.selected = today;
    harness.app.reset_calendar();

    let day_pane = Rect::from_min_max(Pos2::ZERO, pos2(680.0, 900.0));
    let first = harness.frame(vec![], Modifiers::NONE);
    let item_pos = crate::test_support::label_center_in(&first, "Untimed Item 1", day_pane);

    let after_wheel = harness.frame(
        vec![
            egui::Event::PointerMoved(item_pos),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                source: egui::MouseWheelSource::Unknown,
                phase: egui::TouchPhase::Move,
                delta: vec2(0.0, -120.0),
                modifiers: Modifiers::NONE,
            },
        ],
        Modifiers::NONE,
    );
    let settled = harness.frame(vec![], Modifiers::NONE);

    assert_eq!(harness.app.day_rows.scroll_top, 0.0);
    assert!(
        (crate::test_support::label_center_in(&after_wheel, "Untimed Item 1", day_pane).y
            - item_pos.y)
            .abs()
            < 0.5
    );
    assert!(
        (crate::test_support::label_center_in(&settled, "Untimed Item 1", day_pane).y
            - item_pos.y)
            .abs()
            < 0.5
    );
}

#[test]
fn day_pinned_untimed_strip_scrolls_when_expanded_entries_exceed_height_cap() {
    let today = Local::now().date_naive();
    let mut store = Store::default();
    for n in 1..=12 {
        store
            .add(&draft(&format!("Untimed Item {n}"), Some(today)))
            .unwrap();
    }

    let mut harness = AppHarness::sample(store, today);
    harness.screen_size = [1000.0, 900.0];
    harness.app.stage = Stage::Day;
    harness.app.selected = today;
    harness.app.reset_calendar();

    let day_pane = Rect::from_min_max(Pos2::ZERO, pos2(680.0, 900.0));
    let collapsed = harness.frame(vec![], Modifiers::NONE);
    let toggle_pos = label_center(&collapsed, "+9 more untimed");
    harness.click(toggle_pos);
    let expanded = harness.frame(vec![], Modifiers::NONE);
    let collapse_pos = label_center(&expanded, "Show fewer untimed");
    assert!(collapse_pos.y > toggle_pos.y + 80.0);
    let item_pos = crate::test_support::label_center_in(&expanded, "Untimed Item 1", day_pane);

    harness.frame(
        vec![
            egui::Event::PointerMoved(item_pos),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                source: egui::MouseWheelSource::Unknown,
                phase: egui::TouchPhase::Move,
                delta: vec2(0.0, -240.0),
                modifiers: Modifiers::NONE,
            },
        ],
        Modifiers::NONE,
    );
    harness.frame(vec![], Modifiers::NONE);
    assert!(harness.app.day_rows.scroll_top > 0.0);

    let collapse_pos = label_center(
        &harness.frame(vec![], Modifiers::NONE),
        "Show fewer untimed",
    );
    harness.click(collapse_pos);
    harness.frame(vec![], Modifiers::NONE);
    assert!(!harness.app.day_timeline.pinned_expanded);
    assert_eq!(harness.app.day_rows.scroll_top, 0.0);
}

#[test]
fn day_timeline_clicking_empty_slot_opens_event_editor_with_prefilled_time() {
    let today = Local::now().date_naive();
    let mut harness = AppHarness::sample(Store::default(), today);
    harness.app.fixed_now_time = Some(Time::from_hms_opt(10, 0, 0).unwrap());
    harness.app.stage = Stage::Day;
    harness.app.selected = today;
    harness.app.reset_calendar();

    let out = harness.frame(vec![], Modifiers::NONE);
    let hour_pos = label_center(&out, "10:00");
    let slot_pos = pos2(hour_pos.x + 120.0, hour_pos.y + 10.0);
    harness.click(slot_pos);
    harness.frame(vec![], Modifiers::NONE);

    let editor = harness
        .app
        .editor
        .as_ref()
        .expect("clicking empty timeline slot opens editor");
    assert_eq!(editor.original_kind, EditorKind::Event);
    assert_eq!(editor.form.start_time, "10:00");
    assert_eq!(editor.form.end_time, "11:00");
}
