use super::*;
use crate::test_support::{AppHarness, draft, event_draft};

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
