mod common;

use common::{date, draft, event_draft, repeating, sorted_occurrence_ids};
use std::collections::BTreeSet;
use taskview::{model::*, persistence::TaskFile};

#[test]
fn monthly_dates_recover_after_short_months() {
    let rule = Rule {
        frequency: Frequency::Months,
        interval: 1,
        ending: Ending::Never,
    };
    assert_eq!(
        rule.preview(date("2028-01-31")),
        ["2028-01-31", "2028-02-29", "2028-03-31", "2028-04-30"].map(date)
    );
    assert_eq!(rule.at(date("2026-01-31"), 1), Some(date("2026-02-28")));
}

#[test]
fn yearly_recurrence_clamps_leap_days() {
    let leap = date("2024-02-29");
    let rule = Rule {
        frequency: Frequency::Years,
        interval: 1,
        ending: Ending::Count(5),
    };
    let dates: Vec<Date> = (0..6).filter_map(|i| rule.at(leap, i)).collect();
    assert_eq!(
        dates,
        ["2024-02-29", "2025-02-28", "2026-02-28", "2027-02-28", "2028-02-29"].map(date)
    );
}

#[test]
fn weekly_anchor_and_inclusive_limits() {
    let mut rule = Rule {
        frequency: Frequency::Weeks {
            weekdays: BTreeSet::from([0, 4]),
        },
        interval: 2,
        ending: Ending::Count(4),
    };
    assert_eq!(
        rule.preview(date("2026-11-18")),
        ["2026-11-20", "2026-11-30", "2026-12-04", "2026-12-14"].map(date)
    );
    assert_eq!(rule.at(date("2026-11-18"), 4), None);
    rule.ending = Ending::Until(date("2026-12-04"));
    assert_eq!(rule.preview(date("2026-11-18")).len(), 3);
    rule.ending = Ending::Until(date("2026-11-19"));
    assert!(rule.validate(date("2026-11-18")).is_err());
}

#[test]
fn invalid_rules_fail_before_mutation() {
    let mut store = Store::default();
    let before = store.clone();
    assert!(store.add(&draft("  ", None)).is_err());
    let d = repeating(
        Frequency::Weeks {
            weekdays: BTreeSet::new(),
        },
        Ending::Never,
    );
    assert!(store.add(&d).is_err());
    assert_eq!(store, before);
}

#[test]
fn counts_order_and_completion_are_independent() {
    let mut store = Store::default();
    let b = store.add(&draft("Beta", Some("2026-11-16"))).unwrap();
    let a = store.add(&draft("alpha", Some("2026-11-16"))).unwrap();
    let high = store
        .add(&Draft {
            priority: 1,
            ..draft("Urgent", Some("2026-11-16"))
        })
        .unwrap();
    store.toggle(a).unwrap();
    let index = Index::new(&store, date("2026-11-17"));
    assert_eq!(index.on(date("2026-11-16")), &[high, a, b]);
    assert_eq!(index.counts[&date("2026-11-16")], 2);
    assert_eq!(index.overdue, vec![high, b]);
    store.toggle(a).unwrap();
    assert_eq!(
        Index::new(&store, date("2026-11-17")).on(date("2026-11-16")),
        &[high, a, b]
    );
}

#[test]
fn individual_moved_or_deleted_occurrences_never_regenerate() {
    let mut store = Store::default();
    store
        .add(&repeating(Frequency::Months, Ending::Count(5)))
        .unwrap();
    store.ensure(date("2026-12-31")).unwrap();
    let ids = sorted_occurrence_ids(&store);
    store
        .edit(
            ids[1],
            &draft("Moved", Some("2026-06-10")),
            false,
            date("2026-12-31"),
        )
        .unwrap();
    store.remove(ids[2], false).unwrap();
    store.ensure(date("2028-12-31")).unwrap();
    assert_eq!(store.tasks.len(), 4);
    assert_eq!(store.tasks[&ids[1]].due, Some(date("2026-06-10")));
    assert_eq!(store.tasks[&ids[3]].due, Some(date("2026-04-30")));
}

#[test]
fn future_edits_preserve_completed_and_customized_slots_without_duplicates() {
    let mut store = Store::default();
    store
        .add(&repeating(Frequency::Months, Ending::Count(5)))
        .unwrap();
    store.ensure(date("2026-12-31")).unwrap();
    let ids = sorted_occurrence_ids(&store);
    store.toggle(ids[1]).unwrap();
    store.toggle(ids[2]).unwrap();
    store
        .edit(
            ids[3],
            &draft("Custom", Some("2026-08-01")),
            false,
            date("2026-12-31"),
        )
        .unwrap();
    let mut replacement = repeating(Frequency::Months, Ending::Count(4));
    replacement.due = Some(date("2026-02-28"));
    replacement.title = "New schedule".into();
    store
        .edit(ids[1], &replacement, true, date("2026-12-31"))
        .unwrap();
    assert_eq!(store.tasks.len(), 5);
    assert!(store.tasks[&ids[2]].done);
    assert_eq!(store.tasks[&ids[3]].title, "Custom");
    assert_eq!(store.tasks[&ids[3]].due, Some(date("2026-08-01")));
    assert!(
        store
            .tasks
            .values()
            .find(|t| t.title == "New schedule" && t.due == Some(date("2026-02-28")))
            .unwrap()
            .done
    );
    store.validate().unwrap();
    let before = store.clone();
    store.ensure(date("2030-01-01")).unwrap();
    assert_eq!(before, store);
}

#[test]
fn future_delete_preserves_history_and_exceptions_but_removes_selected() {
    let mut store = Store::default();
    store
        .add(&repeating(Frequency::Months, Ending::Count(5)))
        .unwrap();
    store.ensure(date("2026-12-31")).unwrap();
    let ids = sorted_occurrence_ids(&store);
    store.toggle(ids[1]).unwrap();
    store.toggle(ids[2]).unwrap();
    store
        .edit(ids[3], &draft("Custom", None), false, date("2026-12-31"))
        .unwrap();
    store.remove(ids[1], true).unwrap();
    store.ensure(date("2027-12-31")).unwrap();
    assert_eq!(
        store.tasks.keys().copied().collect::<Vec<_>>(),
        vec![ids[0], ids[2], ids[3]]
    );
}

#[test]
fn later_only_shows_next_unfinished_upcoming_per_series() {
    let today = date("2026-01-31");
    let mut store = Store::default();
    store
        .add(&repeating(Frequency::Months, Ending::Count(5)))
        .unwrap();
    store.ensure(date("2026-12-31")).unwrap();
    let list = sorted_occurrence_ids(&store);
    assert!(Index::new(&store, today).later(&store, today).is_empty());
    store.toggle(list[0]).unwrap();
    assert_eq!(
        Index::new(&store, today).later(&store, today),
        vec![list[1]]
    );
    store.toggle(list[1]).unwrap();
    assert_eq!(
        Index::new(&store, today).later(&store, today),
        vec![list[2]]
    );
}

#[test]
fn later_includes_tomorrow_and_completed_one_offs_but_not_today_or_undated() {
    let today = date("2026-11-16");
    let mut store = Store::default();
    for (title, due) in [
        ("Overdue", Some("2026-11-15")),
        ("Today", Some("2026-11-16")),
        ("Undated", None),
    ] {
        store.add(&draft(title, due)).unwrap();
    }
    let tomorrow = store.add(&draft("s", Some("2026-11-17"))).unwrap();
    let december = store.add(&draft("December", Some("2026-12-01"))).unwrap();
    let january = store.add(&draft("January", Some("2027-01-01"))).unwrap();
    store.toggle(december).unwrap();
    assert_eq!(
        Index::new(&store, today).later(&store, today),
        vec![tomorrow, december, january]
    );
}

#[test]
fn multi_day_events_index_and_roundtrip_json() {
    let today = date("2026-12-03");
    let mut store = Store::default();
    let cny_start = date("2027-02-06");
    let cny_end = date("2027-02-10");
    let cny_id = store
        .add_event(&EventDraft {
            notes: "Family celebrations".into(),
            end: Some(cny_end),
            color: EventColor::Coral,
            ..event_draft("Chinese New Year", cny_start)
        })
        .unwrap();
    let xmas_start = date("2026-12-25");
    let xmas_series = store
        .add_event(&EventDraft {
            color: EventColor::Sage,
            rule: Some(Rule {
                frequency: Frequency::Years,
                interval: 1,
                ending: Ending::Never,
            }),
            ..event_draft("Christmas", xmas_start)
        })
        .unwrap();
    store.ensure(date("2028-12-31")).unwrap();
    assert_eq!(store.events.len(), 4);
    assert!(store.event_series.contains_key(&xmas_series));
    assert_eq!(store.events[&cny_id].color, EventColor::Coral);
    assert!(
        store
            .events
            .values()
            .filter(|e| e.title == "Christmas")
            .all(|e| e.color == EventColor::Sage)
    );

    let invalid_order = EventDraft {
        end: Some(cny_start),
        ..event_draft("Bad", cny_end)
    };
    assert!(invalid_order.validate().is_err());

    let index = Index::new(&store, today);
    assert_eq!(index.unfinished, 0);
    assert!(index.overdue.is_empty());
    assert!(index.counts.is_empty());
    assert_eq!(index.events_on(cny_start), &[cny_id]);
    assert_eq!(index.events_on(date("2027-02-08")), &[cny_id]);
    assert_eq!(index.events_on(cny_end), &[cny_id]);
    assert_eq!(
        index.event_colors_on(&store, cny_start),
        vec![EventColor::Coral]
    );
    assert_eq!(
        store.events[&cny_id].day_index(date("2027-02-08")),
        Some((3, 5))
    );
    let later = index.later_events(&store, today);
    assert_eq!(later.len(), 2);
    assert_eq!(store.events[&later[0]].title, "Christmas");
    assert_eq!(store.events[&later[0]].start, xmas_start);
    assert_eq!(later[1], cny_id);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let (file, _) = TaskFile::open(&path).unwrap();
    file.save(&store).unwrap();
    drop(file);
    let (_, loaded) = TaskFile::open(&path).unwrap();
    assert_eq!(loaded, store);
}

#[test]
fn json_roundtrip_and_exclusive_writer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let (file, mut store) = TaskFile::open(&path).unwrap();
    assert!(TaskFile::open(&path).is_err());
    store.add(&draft("Keep me", None)).unwrap();
    file.save(&store).unwrap();
    drop(file);
    let (_, loaded) = TaskFile::open(&path).unwrap();
    assert_eq!(store, loaded);
}

#[test]
fn invalid_or_old_json_is_not_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    for content in [
        "broken",
        r#"{"version":1,"tasks":[],"series":[]}"#,
        r#"{"version":2,"next_id":1,"tasks":{},"series":{}}"#,
        r#"{"version":2,"next_id":1,"tasks":{},"series":null}"#,
    ] {
        std::fs::write(&path, content).unwrap();
        assert!(TaskFile::open(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
    }
}

#[test]
fn huge_intervals_and_calendar_bounds_do_not_panic() {
    for frequency in [
        Frequency::Days,
        Frequency::Months,
        Frequency::Weeks {
            weekdays: BTreeSet::from([0]),
        },
    ] {
        let rule = Rule {
            frequency,
            interval: u32::MAX,
            ending: Ending::Never,
        };
        assert_eq!(rule.at(date("2026-11-16"), u32::MAX), None);
    }
    assert_eq!(shift_month(date("9999-12-31"), 1), None);
}

#[test]
fn sparse_series_keeps_next_upcoming_occurrence_available() {
    let today = date("2026-01-31");
    let mut store = Store::default();
    let mut d = repeating(Frequency::Months, Ending::Count(3));
    d.rule.as_mut().unwrap().interval = 120;
    store.add(&d).unwrap();
    store.ensure(horizon(today)).unwrap();
    store.toggle(sorted_occurrence_ids(&store)[0]).unwrap();
    assert!(store.ensure_next(today).unwrap());
    let next = Index::new(&store, today).later(&store, today);
    assert_eq!(next.len(), 1);
    assert_eq!(store.tasks[&next[0]].due, Some(date("2036-01-31")));
    assert!(!store.ensure_next(today).unwrap());
    store.toggle(next[0]).unwrap();
    store.ensure_next(today).unwrap();
    assert_eq!(store.tasks.len(), 3);
    store.validate().unwrap();
}

#[test]
fn failed_validation_leaves_saved_file_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tasks.json");
    let (file, mut store) = TaskFile::open(&path).unwrap();
    let id = store.add(&draft("Original", None)).unwrap();
    file.save(&store).unwrap();
    let original = std::fs::read(&path).unwrap();
    store.tasks.get_mut(&id).unwrap().priority = 0;
    assert!(file.save(&store).is_err());
    assert_eq!(std::fs::read(path).unwrap(), original);
}

#[test]
fn exhausted_or_zero_next_id_is_rejected_without_mutation() {
    let zero = Store {
        next_id: 0,
        ..Store::default()
    };
    assert!(zero.validate().is_err());

    let mut store = Store::default();
    store
        .add(&repeating(Frequency::Days, Ending::Count(3)))
        .unwrap();
    store.next_id = u64::MAX;
    let snapshot = store.clone();
    assert!(store.add(&draft("Overflow", None)).is_err());
    assert_eq!(store, snapshot);
    assert!(store.ensure(date("2026-12-31")).is_err());
    assert_eq!(store, snapshot);
    assert!(store.ensure_next(date("2026-01-31")).is_err());
    assert_eq!(store, snapshot);
}

#[test]
fn weekly_validation_requires_start_weekday_and_valid_week_endings() {
    let wed = date("2026-11-18");
    let missing_start = Rule {
        frequency: Frequency::Weeks {
            weekdays: BTreeSet::from([0, 4]),
        },
        interval: 1,
        ending: Ending::Never,
    };
    assert!(missing_start.validate(wed).is_err());

    let includes_start = Rule {
        frequency: Frequency::Weeks {
            weekdays: BTreeSet::from([0, 2, 4]),
        },
        interval: 1,
        ending: Ending::Weeks(0),
    };
    assert!(includes_start.validate(wed).is_err());

    let daily_with_weeks = Rule {
        frequency: Frequency::Days,
        interval: 1,
        ending: Ending::Weeks(2),
    };
    assert!(daily_with_weeks.validate(wed).is_err());

    let monthly_with_weeks = Rule {
        frequency: Frequency::Months,
        interval: 1,
        ending: Ending::Weeks(2),
    };
    assert!(monthly_with_weeks.validate(wed).is_err());
}

#[test]
fn weekly_ending_in_weeks_uses_monday_sunday_blocks() {
    let thu = date("2026-11-26");
    let every_week = Rule {
        frequency: Frequency::Weeks {
            weekdays: BTreeSet::from([0, 3]),
        },
        interval: 1,
        ending: Ending::Weeks(2),
    };
    every_week.validate(thu).unwrap();

    assert_eq!(
        every_week.preview(thu),
        ["2026-11-26", "2026-11-30", "2026-12-03"].map(date)
    );
    assert_eq!(every_week.at(thu, 3), None);

    let biweekly = Rule {
        interval: 2,
        ..every_week
    };
    biweekly.validate(thu).unwrap();
    assert_eq!(
        biweekly.preview(thu),
        ["2026-11-26", "2026-12-07", "2026-12-10"].map(date)
    );
    assert_eq!(biweekly.at(thu, 3), None);
}

#[test]
fn test_run_fixture_loads_and_covers_finance_and_recurrence_scenarios() {
    use taskview::finance::{CategoryFilter, FinanceTimeframe, build_report};

    let raw = std::fs::read_to_string("tests/fixtures/test-run.json").unwrap();
    let store: Store = serde_json::from_str(&raw).unwrap();
    store.validate().unwrap();

    let today = date("2026-12-01");
    let report = build_report(
        &store,
        today,
        FinanceTimeframe::M3.default_viewport(today),
        &CategoryFilter::All,
    );

    assert!(report.points.iter().any(|p| p.balance_cents != 0));
    assert!(report.unpaid_due_count >= 2);
    assert!(!report.undated_ids.is_empty());
    assert!(
        report
            .categories
            .iter()
            .any(|c| c.filter == CategoryFilter::Uncategorized)
    );
    assert!(store.series.len() >= 10);
}

#[test]
fn reminders_auto_complete_by_time_or_day_end_and_roundtrip_json() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reminders.json");
    let today = date("2026-12-05");
    let mut store = Store::default();
    let untimed_past = store
        .add_reminder(&common::reminder_draft("Past Day", date("2026-12-04")))
        .unwrap();
    let untimed_today = store
        .add_reminder(&common::reminder_draft("All Day Today", today))
        .unwrap();
    let timed_today = store
        .add_reminder(&ReminderDraft {
            time: Some(Time::from_hms_opt(14, 30, 0).unwrap()),
            notes: "Bring charger".into(),
            ..common::reminder_draft("Call Clinic", today)
        })
        .unwrap();
    let recurring_series = store
        .add_reminder(&ReminderDraft {
            time: Some(Time::from_hms_opt(9, 0, 0).unwrap()),
            rule: Some(Rule {
                frequency: Frequency::Days,
                interval: 1,
                ending: Ending::Count(3),
            }),
            ..common::reminder_draft("Daily Vitamins", today)
        })
        .unwrap();
    store.ensure(date("2026-12-10")).unwrap();
    assert_eq!(store.reminders.len(), 6);
    assert_eq!(store.reminder_series.len(), 1);
    assert!(store.reminder_series.contains_key(&recurring_series));

    let before = Time::from_hms_opt(14, 29, 0).unwrap();
    let at_time = Time::from_hms_opt(14, 30, 0).unwrap();
    assert!(store.reminders[&untimed_past].is_auto_completed(today, before));
    assert!(!store.reminders[&untimed_today].is_auto_completed(today, before));
    assert!(!store.reminders[&timed_today].is_auto_completed(today, before));
    assert!(store.reminders[&timed_today].is_auto_completed(today, at_time));

    let index = Index::new(&store, today);
    assert_eq!(index.unfinished, 0);
    assert!(index.overdue.is_empty());
    assert!(index.has_active_reminders_on(&store, today, today, before));
    assert!(!index.has_active_reminders_on(&store, date("2026-12-04"), today, before));
    assert_eq!(
        index.later_reminders(&store, today, Time::from_hms_opt(8, 0, 0).unwrap()).len(),
        0
    );
    assert_eq!(
        index.later_reminders(&store, today, Time::from_hms_opt(9, 0, 0).unwrap()).len(),
        1
    );

    let (file, _) = TaskFile::open(&path).unwrap();
    file.save(&store).unwrap();
    drop(file);
    let (_, loaded) = TaskFile::open(&path).unwrap();
    assert_eq!(loaded, store);
}

#[test]
fn recurring_reminders_support_single_and_future_edits_and_deletions() {
    let mut store = Store::default();
    let start = date("2026-06-01");
    store
        .add_reminder(&ReminderDraft {
            rule: Some(Rule {
                frequency: Frequency::Days,
                interval: 1,
                ending: Ending::Count(4),
            }),
            ..common::reminder_draft("Standup Ping", start)
        })
        .unwrap();
    store.ensure(date("2026-06-10")).unwrap();
    let mut ids: Vec<_> = store.reminders.values().collect();
    ids.sort_by_key(|r| r.date);
    let ids: Vec<_> = ids.into_iter().map(|r| r.id).collect();
    assert_eq!(ids.len(), 4);

    store
        .edit_reminder(
            ids[2],
            &common::reminder_draft("Custom Day 3", date("2026-06-03")),
            false,
            date("2026-06-10"),
        )
        .unwrap();
    assert_eq!(store.reminders[&ids[2]].title, "Custom Day 3");
    assert!(store.reminders[&ids[2]].occurrence.as_ref().unwrap().modified);

    store
        .remove_reminder(ids[1], true)
        .unwrap();
    assert!(store.reminders.contains_key(&ids[0]));
    assert!(!store.reminders.contains_key(&ids[1]));
    assert!(store.reminders.contains_key(&ids[2]));
    assert!(!store.reminders.contains_key(&ids[3]));
}
