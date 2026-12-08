use super::*;
use crate::test_support::{AppHarness, draft, event_draft, reminder_draft};

#[test]
fn reminders_auto_complete_live_in_sidebar_and_list_while_staying_on_calendar() {
    let today = Local::now().date_naive();
    let tomorrow = today + Duration::days(1);
    let yesterday = today - Duration::days(1);
    let mut store = Store::default();
    let event_id = store
        .add_event(&event_draft("Team Offsite", today))
        .unwrap();
    let timed_reminder_id = store
        .add_reminder(&ReminderDraft {
            time: Some(Time::from_hms_opt(14, 0, 0).unwrap()),
            ..reminder_draft("Take Medication", today)
        })
        .unwrap();
    let untimed_past_id = store
        .add_reminder(&reminder_draft("Yesterday Bin Night", yesterday))
        .unwrap();
    let future_reminder_id = store
        .add_reminder(&ReminderDraft {
            time: Some(Time::from_hms_opt(9, 30, 0).unwrap()),
            ..reminder_draft("Check Flight", tomorrow)
        })
        .unwrap();
    let task_id = store.add(&draft("Finish Report", Some(today))).unwrap();

    let mut harness = AppHarness::sample(store, today);
    harness.app.fixed_now_time = Some(Time::from_hms_opt(13, 30, 0).unwrap());
    harness.frame(vec![], Modifiers::NONE);
    harness.app.refresh_rows(true);

    assert_eq!(
        harness.app.day_rows.values,
        vec![Row::Event(event_id, today), Row::Task(task_id)]
    );
    assert_eq!(
        harness
            .app
            .day_timeline
            .placements
            .iter()
            .map(|p| p.item)
            .collect::<Vec<_>>(),
        vec![DayItem::Reminder(timed_reminder_id)]
    );
    assert!(
        harness
            .app
            .calendar_sidebar
            .values
            .contains(&Row::Reminder(timed_reminder_id))
    );
    assert!(
        !harness
            .app
            .calendar_sidebar
            .values
            .contains(&Row::Reminder(untimed_past_id))
    );

    harness.app.list = true;
    harness.app.rebuild_list();
    assert_eq!(
        harness.app.list_state.groups,
        vec![
            DateGroup {
                date: today,
                items: vec![
                    DayItem::Event(event_id),
                    DayItem::Task(task_id),
                    DayItem::Reminder(timed_reminder_id),
                ],
            },
            DateGroup {
                date: tomorrow,
                items: vec![DayItem::Reminder(future_reminder_id)],
            },
        ]
    );

    harness.app.list = false;
    harness.app.refresh_rows(true);
    harness.app.fixed_now_time = Some(Time::from_hms_opt(14, 0, 0).unwrap());
    harness.frame(vec![], Modifiers::NONE);

    assert!(
        !harness
            .app
            .calendar_sidebar
            .values
            .contains(&Row::Reminder(timed_reminder_id))
    );
    assert_eq!(
        harness.app.day_rows.values,
        vec![Row::Event(event_id, today), Row::Task(task_id)]
    );
    assert_eq!(
        harness
            .app
            .day_timeline
            .placements
            .iter()
            .map(|p| p.item)
            .collect::<Vec<_>>(),
        vec![DayItem::Reminder(timed_reminder_id)]
    );

    harness.app.list = true;
    harness.app.rebuild_list();
    assert_eq!(
        harness.app.list_state.groups,
        vec![
            DateGroup {
                date: today,
                items: vec![DayItem::Event(event_id), DayItem::Task(task_id)],
            },
            DateGroup {
                date: tomorrow,
                items: vec![DayItem::Reminder(future_reminder_id)],
            },
        ]
    );

    harness.app.list_view = ListView::Completed;
    harness.app.rebuild_list();
    assert!(harness.app.list_state.groups.is_empty());

    harness.app.list = false;
    harness.app.stage = Stage::Day;
    harness.app.selected = today;
    harness.app.refresh_rows(true);
    let out = harness.timed_frame(0.25, vec![], Modifiers::NONE);
    let pos = label_center(&out, "Take Medication");
    harness.click(pos);
    harness.frame(vec![], Modifiers::NONE);
    let editor = harness
        .app
        .editor
        .as_ref()
        .expect("clicking reminder card opens editor");
    assert_eq!(editor.id, Some(timed_reminder_id));
    assert_eq!(editor.original_kind, EditorKind::Reminder);
}

#[test]
fn sidebar_sorts_events_reminders_and_tasks_chronologically() {
    let today = Local::now().date_naive();
    let tomorrow = today + Duration::days(1);
    let next_day = today + Duration::days(2);
    let mut store = Store::default();

    let today_untimed_task = store
        .add(&Draft {
            priority: 2,
            ..draft("Untimed Task", Some(today))
        })
        .unwrap();
    let today_early_reminder = store
        .add_reminder(&ReminderDraft {
            time: Some(Time::from_hms_opt(10, 0, 0).unwrap()),
            ..reminder_draft("Morning Reminder", today)
        })
        .unwrap();
    let today_noon_event = store
        .add_event(&EventDraft {
            start_time: Some(Time::from_hms_opt(12, 0, 0).unwrap()),
            ..event_draft("Noon Event", today)
        })
        .unwrap();
    let today_noon_reminder = store
        .add_reminder(&ReminderDraft {
            time: Some(Time::from_hms_opt(12, 0, 0).unwrap()),
            ..reminder_draft("Noon Reminder", today)
        })
        .unwrap();
    let today_noon_task = store
        .add(&Draft {
            due_time: Some(Time::from_hms_opt(12, 0, 0).unwrap()),
            priority: 1,
            ..draft("Noon Task", Some(today))
        })
        .unwrap();

    let later_task_tomorrow = store
        .add(&Draft {
            priority: 5,
            ..draft("Tomorrow Task", Some(tomorrow))
        })
        .unwrap();
    let later_reminder_tomorrow = store
        .add_reminder(&ReminderDraft {
            time: Some(Time::from_hms_opt(15, 0, 0).unwrap()),
            ..reminder_draft("Tomorrow Afternoon", tomorrow)
        })
        .unwrap();
    let later_event_day2 = store
        .add_event(&event_draft("Day Two Event", next_day))
        .unwrap();

    let mut harness = AppHarness::sample(store, today);
    harness.app.fixed_now_time = Some(Time::from_hms_opt(8, 0, 0).unwrap());
    harness.frame(vec![], Modifiers::NONE);
    harness.app.refresh_rows(true);

    assert_eq!(
        harness.app.calendar_sidebar.values,
        vec![
            Row::Today,
            Row::Task(today_untimed_task),
            Row::Reminder(today_early_reminder),
            Row::Event(today_noon_event, today),
            Row::Reminder(today_noon_reminder),
            Row::Task(today_noon_task),
            Row::Later,
            Row::Task(later_task_tomorrow),
            Row::Reminder(later_reminder_tomorrow),
            Row::Event(later_event_day2, next_day),
        ]
    );
}
