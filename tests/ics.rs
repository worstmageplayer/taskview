mod common;

use common::date;
use taskview::{
    ics::{DuplicateMode, apply_import, count_duplicates, parse_ics},
    model::{EventColor, Store},
};

#[test]
fn ics_recurrence_id_override_updates_matching_occurrence_without_counting_as_duplicate() {
    let ics = "\
BEGIN:VCALENDAR
VERSION:2.0
PRODID:-//Test//Test//EN
BEGIN:VEVENT
UID:ev-standup-1
SUMMARY:Daily Standup
DTSTART;VALUE=DATE:20260510
RRULE:FREQ=DAILY;COUNT=3
END:VEVENT
BEGIN:VEVENT
UID:ev-standup-1
RECURRENCE-ID;VALUE=DATE:20260511
SUMMARY:Standup Moved to Lunch
DTSTART;VALUE=DATE:20260511
LOCATION:Room B
END:VEVENT
END:VCALENDAR
";

    let preview = parse_ics(ics, "standup.ics".into(), EventColor::Lavender).unwrap();
    assert_eq!(preview.events.len(), 2);
    assert_eq!(preview.events[1].recurrence_id, Some(date("2026-05-11")));

    let mut store = Store::default();
    let through = date("2026-05-31");
    let summary = apply_import(
        &mut store,
        &preview,
        DuplicateMode::Skip,
        EventColor::Sky,
        through,
    )
    .unwrap();
    assert_eq!(summary.added_events, 1);
    assert_eq!(store.events.len(), 3);

    let overridden = store
        .events
        .values()
        .find(|e| e.start == date("2026-05-11"))
        .unwrap();
    assert_eq!(overridden.title, "Standup Moved to Lunch");
    assert_eq!(overridden.location.as_deref(), Some("Room B"));
    assert_eq!(overridden.color, EventColor::Sky);

    assert_eq!(count_duplicates(&store, &preview), 1);
}

#[test]
fn ics_partial_or_invalid_components_emit_warnings_and_apply_safe_defaults() {
    let ics = "\
BEGIN:VCALENDAR
VERSION:2.0
PRODID:-//Test//Test//EN
BEGIN:VEVENT
UID:ev-no-summary
DTSTART;VALUE=DATE:20260601
END:VEVENT
BEGIN:VEVENT
UID:ev-no-start
SUMMARY:Missing Start
END:VEVENT
BEGIN:VEVENT
UID:ev-bad-rrule
SUMMARY:Broken Recurrence
DTSTART;VALUE=DATE:20260602
RRULE:FREQ=INVALID
END:VEVENT
BEGIN:VTODO
UID:todo-percent-done
SUMMARY:Finish Spec
DUE;VALUE=DATE:20260603
PRIORITY:0
PERCENT-COMPLETE:100
END:VTODO
END:VCALENDAR
";

    let preview = parse_ics(ics, "warnings.ics".into(), EventColor::Amber).unwrap();
    assert_eq!(preview.events.len(), 2);
    assert_eq!(preview.tasks.len(), 1);
    assert_eq!(preview.warnings.len(), 3);

    assert_eq!(preview.events[0].draft.title, "Untitled Event");
    assert_eq!(preview.events[1].draft.title, "Broken Recurrence");
    assert!(preview.events[1].draft.rule.is_none());

    assert_eq!(preview.tasks[0].draft.priority, 5);
    assert!(preview.tasks[0].done);
}
