use crate::model::{
    Date, Draft, Ending, EventColor, EventDraft, Frequency, Id, Result, Rule, Store, Time,
    local_date_time,
};
use chrono::{Duration, Local, NaiveDate, NaiveDateTime};
use icalendar::{Calendar, CalendarComponent, CalendarDateTime, Component, DatePerhapsTime, EventLike};
use std::collections::{HashMap, HashSet};
use std::str::FromStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DuplicateMode {
    Skip,
    Update,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedEvent {
    pub draft: EventDraft,
    pub recurrence_id: Option<Date>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedTask {
    pub draft: Draft,
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IcsPreview {
    pub file_name: String,
    pub events: Vec<ParsedEvent>,
    pub tasks: Vec<ParsedTask>,
    pub cancelled_skipped: usize,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IcsImportSummary {
    pub added_events: usize,
    pub updated_events: usize,
    pub added_tasks: usize,
    pub updated_tasks: usize,
    pub skipped_duplicates: usize,
}

fn resolve_dpt(dpt: &DatePerhapsTime) -> (Date, Option<Time>, Option<String>, bool) {
    match dpt {
        DatePerhapsTime::Date(d) => (*d, None, None, true),
        DatePerhapsTime::DateTime(CalendarDateTime::Floating(dt)) => {
            (dt.date(), Some(dt.time()), None, false)
        }
        DatePerhapsTime::DateTime(CalendarDateTime::Utc(dt)) => {
            let local = dt.with_timezone(&Local);
            (
                local.date_naive(),
                Some(local.time()),
                Some("UTC".into()),
                false,
            )
        }
        DatePerhapsTime::DateTime(CalendarDateTime::WithTimezone { date_time, tzid }) => {
            let (d, t) = local_date_time(date_time.date(), date_time.time(), Some(tzid));
            (d, Some(t), Some(tzid.clone()), false)
        }
    }
}

fn parse_exdate_value(raw: &str) -> Vec<Date> {
    let mut out = Vec::new();
    for part in raw.split(',') {
        let s = part.trim();
        if s.len() == 8
            && let Ok(d) = NaiveDate::parse_from_str(s, "%Y%m%d")
        {
            out.push(d);
        } else if s.len() >= 15 {
            let clean = s.trim_end_matches('Z');
            if let Ok(dt) = NaiveDateTime::parse_from_str(clean, "%Y%m%dT%H%M%S") {
                if s.ends_with('Z') {
                    let local = dt.and_utc().with_timezone(&Local);
                    out.push(local.date_naive());
                } else {
                    out.push(dt.date());
                }
            }
        }
    }
    out
}

fn extract_exdates<C: Component>(comp: &C) -> Vec<Date> {
    let mut dates = Vec::new();
    if let Some(props) = comp.multi_properties().get("EXDATE") {
        for prop in props {
            dates.extend(parse_exdate_value(prop.value()));
        }
    }
    if let Some(raw) = comp.property_value("EXDATE") {
        dates.extend(parse_exdate_value(raw));
    }
    dates.sort();
    dates.dedup();
    dates
}

fn build_rrule(
    start: Date,
    rrule_raw: Option<&str>,
    exdates: Vec<Date>,
    title: &str,
    warnings: &mut Vec<String>,
) -> Option<Rule> {
    let raw = rrule_raw?.trim();
    if raw.is_empty() {
        return None;
    }
    let rule = Rule {
        frequency: Frequency::RRule {
            rrule: raw.to_owned(),
            exdates,
        },
        interval: 1,
        ending: Ending::Never,
    };
    match rule.validate(start) {
        Ok(()) => Some(rule),
        Err(_) => {
            warnings.push(format!(
                "\"{title}\": unsupported or invalid RRULE ({raw}); imported as non-recurring."
            ));
            None
        }
    }
}

fn clean_opt(s: Option<&str>) -> Option<String> {
    s.map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

pub fn parse_ics(content: &str, file_name: String, default_color: EventColor) -> Result<IcsPreview> {
    let unfolded = icalendar::parser::unfold(content);
    let calendar = Calendar::from_str(&unfolded)
        .map_err(|e| format!("Could not parse .ics file: {e}"))?;

    let mut events = Vec::new();
    let mut tasks = Vec::new();
    let mut cancelled_skipped = 0usize;
    let mut warnings = Vec::new();

    for component in &calendar.components {
        match component {
            CalendarComponent::Event(ev) => {
                if ev
                    .property_value("STATUS")
                    .is_some_and(|s| s.eq_ignore_ascii_case("CANCELLED"))
                {
                    cancelled_skipped += 1;
                    continue;
                }
                let title = match clean_opt(ev.get_summary()) {
                    Some(t) => t,
                    None => {
                        warnings.push("An event had no SUMMARY; imported as \"Untitled Event\".".into());
                        "Untitled Event".into()
                    }
                };
                let Some(dtstart) = ev.get_start() else {
                    warnings.push(format!("\"{title}\": skipped event without DTSTART."));
                    continue;
                };
                let (start, start_time, timezone, is_all_day) = resolve_dpt(&dtstart);
                let (end, end_time) = if let Some(dtend) = ev.get_end() {
                    let (raw_end, raw_end_time, _, end_all_day) = resolve_dpt(&dtend);
                    if is_all_day || end_all_day {
                        let inclusive = raw_end
                            .checked_sub_signed(Duration::days(1))
                            .unwrap_or(raw_end);
                        ((inclusive > start).then_some(inclusive), None)
                    } else {
                        ((raw_end > start).then_some(raw_end), raw_end_time)
                    }
                } else {
                    (None, None)
                };
                let exdates = extract_exdates(ev);
                let rule = build_rrule(
                    start,
                    ev.property_value("RRULE"),
                    exdates,
                    &title,
                    &mut warnings,
                );
                let recurrence_id = ev
                    .property_value("RECURRENCE-ID")
                    .and_then(|raw| parse_exdate_value(raw).into_iter().next());
                let draft = EventDraft {
                    title,
                    notes: clean_opt(ev.get_description()).unwrap_or_default(),
                    start,
                    end,
                    start_time,
                    end_time,
                    timezone,
                    location: clean_opt(ev.get_location()),
                    url: clean_opt(ev.get_url()),
                    ics_uid: clean_opt(ev.get_uid()),
                    color: default_color,
                    rule,
                };
                if let Err(err) = draft.validate() {
                    warnings.push(format!("\"{}\": skipped ({err})", draft.title));
                    continue;
                }
                events.push(ParsedEvent {
                    draft,
                    recurrence_id,
                });
            }
            CalendarComponent::Todo(todo) => {
                if todo
                    .property_value("STATUS")
                    .is_some_and(|s| s.eq_ignore_ascii_case("CANCELLED"))
                {
                    cancelled_skipped += 1;
                    continue;
                }
                let title = match clean_opt(todo.get_summary()) {
                    Some(t) => t,
                    None => {
                        warnings.push("A task had no SUMMARY; imported as \"Untitled Task\".".into());
                        "Untitled Task".into()
                    }
                };
                let (due, due_time, timezone) = if let Some(dpt) = todo.get_due().or_else(|| todo.get_start()) {
                    let (d, t, tz, _) = resolve_dpt(&dpt);
                    (Some(d), t, tz)
                } else {
                    (None, None, None)
                };
                let priority = todo
                    .get_priority()
                    .filter(|&p| (1..=9).contains(&p))
                    .unwrap_or(5);
                let done = todo
                    .property_value("STATUS")
                    .is_some_and(|s| s.eq_ignore_ascii_case("COMPLETED"))
                    || todo.get_percent_complete() == Some(100);
                let exdates = extract_exdates(todo);
                let rule = if let Some(start) = due {
                    build_rrule(
                        start,
                        todo.property_value("RRULE"),
                        exdates,
                        &title,
                        &mut warnings,
                    )
                } else {
                    None
                };
                let draft = Draft {
                    title,
                    notes: clean_opt(todo.get_description()).unwrap_or_default(),
                    due,
                    due_time,
                    timezone,
                    location: clean_opt(todo.get_location()),
                    url: clean_opt(todo.get_url()),
                    ics_uid: clean_opt(todo.get_uid()),
                    priority,
                    rule,
                    finance: None,
                };
                if let Err(err) = draft.validate() {
                    warnings.push(format!("\"{}\": skipped ({err})", draft.title));
                    continue;
                }
                tasks.push(ParsedTask { draft, done });
            }
            _ => {}
        }
    }

    Ok(IcsPreview {
        file_name,
        events,
        tasks,
        cancelled_skipped,
        warnings,
    })
}

pub fn count_duplicates(store: &Store, preview: &IcsPreview) -> usize {
    let mut ev_uids: HashSet<&str> =
        HashSet::with_capacity(store.events.len() + store.event_series.len());
    ev_uids.extend(store.events.values().filter_map(|e| e.ics_uid.as_deref()));
    ev_uids.extend(
        store
            .event_series
            .values()
            .filter_map(|s| s.ics_uid.as_deref()),
    );
    let mut task_uids: HashSet<&str> =
        HashSet::with_capacity(store.tasks.len() + store.series.len());
    task_uids.extend(store.tasks.values().filter_map(|t| t.ics_uid.as_deref()));
    task_uids.extend(store.series.values().filter_map(|s| s.ics_uid.as_deref()));
    let ev_dups = preview
        .events
        .iter()
        .filter(|e| {
            e.recurrence_id.is_none()
                && e.draft
                    .ics_uid
                    .as_deref()
                    .is_some_and(|u| ev_uids.contains(u))
        })
        .count();
    let task_dups = preview
        .tasks
        .iter()
        .filter(|t| {
            t.draft
                .ics_uid
                .as_deref()
                .is_some_and(|u| task_uids.contains(u))
        })
        .count();
    ev_dups + task_dups
}

pub fn apply_import(
    store: &mut Store,
    preview: &IcsPreview,
    mode: DuplicateMode,
    event_color: EventColor,
    through: Date,
) -> Result<IcsImportSummary> {
    let mut summary = IcsImportSummary::default();
    let mut overrides = Vec::new();
    let mut event_uids: HashMap<String, (Id, bool)> =
        HashMap::with_capacity(store.event_series.len() + store.events.len());
    for (&id, s) in &store.event_series {
        if let Some(uid) = s.ics_uid.as_deref() {
            event_uids.entry(uid.to_owned()).or_insert((id, true));
        }
    }
    for (&id, e) in &store.events {
        if e.occurrence.is_none()
            && let Some(uid) = e.ics_uid.as_deref()
        {
            event_uids.entry(uid.to_owned()).or_insert((id, false));
        }
    }

    for parsed in &preview.events {
        if parsed.recurrence_id.is_some() {
            overrides.push(parsed);
            continue;
        }
        let mut draft = parsed.draft.clone();
        draft.color = event_color;
        if let Some(uid) = draft.ics_uid.as_deref()
            && let Some((existing_id, is_series)) = event_uids.get(uid).copied()
        {
            match mode {
                DuplicateMode::Skip => {
                    summary.skipped_duplicates += 1;
                    continue;
                }
                DuplicateMode::Update => {
                    if is_series {
                        if let Some(first_occ) = store
                            .events
                            .values()
                            .find(|e| {
                                e.occurrence
                                    .as_ref()
                                    .is_some_and(|o| o.series == existing_id)
                            })
                            .map(|e| e.id)
                        {
                            let _ = store.remove_event(first_occ, true);
                        }
                        store.event_series.remove(&existing_id);
                        let new_id = store.add_event(&draft)?;
                        event_uids.insert(uid.to_owned(), (new_id, draft.rule.is_some()));
                    } else {
                        store.edit_event(existing_id, &draft, false, through)?;
                        if draft.rule.is_some()
                            && let Some(&new_series_id) = store.event_series.keys().next_back()
                        {
                            event_uids.insert(uid.to_owned(), (new_series_id, true));
                        }
                    }
                    summary.updated_events += 1;
                    continue;
                }
            }
        }
        let new_id = store.add_event(&draft)?;
        if let Some(uid) = draft.ics_uid.as_deref() {
            event_uids.insert(uid.to_owned(), (new_id, draft.rule.is_some()));
        }
        summary.added_events += 1;
    }

    store.ensure(through)?;

    if !overrides.is_empty() {
        let mut override_targets: HashMap<(String, Date), Id> = HashMap::new();
        for e in store.events.values() {
            if let Some(uid) = e.ics_uid.as_deref()
                && let Some(o) = e.occurrence.as_ref()
            {
                override_targets
                    .entry((uid.to_owned(), o.original))
                    .or_insert(e.id);
            }
        }
        for ov in overrides {
            let Some(rec_date) = ov.recurrence_id else {
                continue;
            };
            let Some(uid) = ov.draft.ics_uid.as_deref() else {
                continue;
            };
            if let Some(occ_id) = override_targets.get(&(uid.to_owned(), rec_date)).copied() {
                let mut draft = ov.draft.clone();
                draft.color = event_color;
                draft.rule = None;
                let _ = store.edit_event(occ_id, &draft, false, through);
            }
        }
    }

    let mut task_uids: HashMap<String, (Id, bool)> =
        HashMap::with_capacity(store.series.len() + store.tasks.len());
    for (&id, s) in &store.series {
        if let Some(uid) = s.ics_uid.as_deref() {
            task_uids.entry(uid.to_owned()).or_insert((id, true));
        }
    }
    for (&id, t) in &store.tasks {
        if t.occurrence.is_none()
            && let Some(uid) = t.ics_uid.as_deref()
        {
            task_uids.entry(uid.to_owned()).or_insert((id, false));
        }
    }

    for parsed in &preview.tasks {
        let draft = &parsed.draft;
        if let Some(uid) = draft.ics_uid.as_deref()
            && let Some((existing_id, is_series)) = task_uids.get(uid).copied()
        {
            match mode {
                DuplicateMode::Skip => {
                    summary.skipped_duplicates += 1;
                    continue;
                }
                DuplicateMode::Update => {
                    if is_series {
                        if let Some(first_occ) = store
                            .tasks
                            .values()
                            .find(|t| {
                                t.occurrence
                                    .as_ref()
                                    .is_some_and(|o| o.series == existing_id)
                            })
                            .map(|t| t.id)
                        {
                            let _ = store.remove(first_occ, true);
                        }
                        store.series.remove(&existing_id);
                        let new_id = store.add(draft)?;
                        if parsed.done && draft.rule.is_none() {
                            let _ = store.toggle(new_id);
                        }
                        task_uids.insert(uid.to_owned(), (new_id, draft.rule.is_some()));
                    } else {
                        store.edit(existing_id, draft, false, through)?;
                        if let Some(t) = store.tasks.get_mut(&existing_id) {
                            t.done = parsed.done;
                        }
                        if draft.rule.is_some()
                            && let Some(&new_series_id) = store.series.keys().next_back()
                        {
                            task_uids.insert(uid.to_owned(), (new_series_id, true));
                        }
                    }
                    summary.updated_tasks += 1;
                    continue;
                }
            }
        }
        let new_id = store.add(draft)?;
        if parsed.done && draft.rule.is_none() {
            let _ = store.toggle(new_id);
        }
        if let Some(uid) = draft.ics_uid.as_deref() {
            task_uids.insert(uid.to_owned(), (new_id, draft.rule.is_some()));
        }
        summary.added_tasks += 1;
    }

    store.ensure(through)?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_events_tasks_cancelled_and_rrule() {
        let ics = "\
BEGIN:VCALENDAR
VERSION:2.0
PRODID:-//Test//Test//EN
BEGIN:VEVENT
UID:ev-allday-1
SUMMARY:Conference
DESCRIPTION:Annual summit
LOCATION:Convention Center
URL:https://example.com/conf
DTSTART;VALUE=DATE:20260510
DTEND;VALUE=DATE:20260513
END:VEVENT
BEGIN:VEVENT
UID:ev-cancelled-1
SUMMARY:Cancelled Meeting
STATUS:CANCELLED
DTSTART;VALUE=DATE:20260515
END:VEVENT
BEGIN:VEVENT
UID:ev-rrule-1
SUMMARY:Second Monday Sync
DTSTART;VALUE=DATE:20260112
RRULE:FREQ=MONTHLY;BYDAY=2MO;COUNT=3
EXDATE;VALUE=DATE:20260209
END:VEVENT
BEGIN:VTODO
UID:todo-1
SUMMARY:Submit Report
DUE;VALUE=DATE:20260520
PRIORITY:2
STATUS:COMPLETED
URL:https://example.com/report
END:VTODO
END:VCALENDAR
";
        let preview = parse_ics(ics, "sample.ics".into(), EventColor::Sky).unwrap();
        assert_eq!(preview.events.len(), 2);
        assert_eq!(preview.tasks.len(), 1);
        assert_eq!(preview.cancelled_skipped, 1);

        let conf = &preview.events[0].draft;
        assert_eq!(conf.title, "Conference");
        assert_eq!(conf.start, NaiveDate::from_ymd_opt(2026, 5, 10).unwrap());
        assert_eq!(conf.end, Some(NaiveDate::from_ymd_opt(2026, 5, 12).unwrap()));
        assert_eq!(conf.location.as_deref(), Some("Convention Center"));
        assert_eq!(conf.url.as_deref(), Some("https://example.com/conf"));

        let todo = &preview.tasks[0];
        assert_eq!(todo.draft.title, "Submit Report");
        assert_eq!(todo.draft.priority, 2);
        assert!(todo.done);

        let mut store = Store::default();
        let through = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let summary =
            apply_import(&mut store, &preview, DuplicateMode::Skip, EventColor::Sage, through)
                .unwrap();
        assert_eq!(summary.added_events, 2);
        assert_eq!(summary.added_tasks, 1);
        assert_eq!(summary.skipped_duplicates, 0);

        let rrule_dates: Vec<Date> = store
            .events
            .values()
            .filter(|e| e.ics_uid.as_deref() == Some("ev-rrule-1"))
            .map(|e| e.start)
            .collect();
        assert_eq!(
            rrule_dates,
            vec![
                NaiveDate::from_ymd_opt(2026, 1, 12).unwrap(),
                NaiveDate::from_ymd_opt(2026, 3, 9).unwrap(),
            ]
        );

        assert_eq!(count_duplicates(&store, &preview), 3);
        let skip_summary =
            apply_import(&mut store, &preview, DuplicateMode::Skip, EventColor::Sage, through)
                .unwrap();
        assert_eq!(skip_summary.skipped_duplicates, 3);

        let update_summary = apply_import(
            &mut store,
            &preview,
            DuplicateMode::Update,
            EventColor::Coral,
            through,
        )
        .unwrap();
        assert_eq!(update_summary.updated_events, 2);
        assert_eq!(update_summary.updated_tasks, 1);
    }
}
