use chrono::{Datelike, Duration, Local, NaiveDate, NaiveTime, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type Date = NaiveDate;
pub type Time = NaiveTime;
pub type Id = u64;
pub type Result<T> = std::result::Result<T, String>;

pub fn parse_time(raw: &str) -> Result<Time> {
    let trimmed = raw.trim();
    if let Ok(t) = NaiveTime::parse_from_str(trimmed, "%H:%M") {
        return Ok(t);
    }
    if let Ok(t) = NaiveTime::parse_from_str(trimmed, "%H:%M:%S") {
        return Ok(t);
    }
    let lower = trimmed.to_ascii_lowercase();
    let (time_part, is_pm) = if let Some(rest) = lower.strip_suffix("am") {
        (rest.trim(), false)
    } else if let Some(rest) = lower.strip_suffix("pm") {
        (rest.trim(), true)
    } else {
        return Err("Enter a valid time (for example 09:30, 17:00, or 2:30pm).".into());
    };
    let (hour_str, minute_str) = match time_part.split_once(':') {
        Some((h, m)) => (h.trim(), m.trim()),
        None => (time_part, "00"),
    };
    if hour_str.is_empty()
        || minute_str.len() != 2
        || !hour_str.bytes().all(|b| b.is_ascii_digit())
        || !minute_str.bytes().all(|b| b.is_ascii_digit())
    {
        return Err("Enter a valid time (for example 09:30, 17:00, or 2:30pm).".into());
    }
    let hour12: u32 = hour_str
        .parse()
        .map_err(|_| "Enter a valid time (for example 09:30, 17:00, or 2:30pm).".to_owned())?;
    let minute: u32 = minute_str
        .parse()
        .map_err(|_| "Enter a valid time (for example 09:30, 17:00, or 2:30pm).".to_owned())?;
    if !(1..=12).contains(&hour12) || minute >= 60 {
        return Err("Enter a valid time (for example 09:30, 17:00, or 2:30pm).".into());
    }
    let hour24 = match (hour12, is_pm) {
        (12, false) => 0,
        (12, true) => 12,
        (h, false) => h,
        (h, true) => h + 12,
    };
    NaiveTime::from_hms_opt(hour24, minute, 0)
        .ok_or_else(|| "Enter a valid time (for example 09:30, 17:00, or 2:30pm).".into())
}

pub fn format_time(time: Time) -> String {
    time.format("%H:%M").to_string()
}

pub fn validate_tzid(tzid: &str) -> Result<chrono_tz::Tz> {
    tzid.trim()
        .parse::<chrono_tz::Tz>()
        .map_err(|_| format!("Unknown IANA timezone '{tzid}'."))
}

pub fn local_date_time(date: Date, time: Time, tzid: Option<&str>) -> (Date, Time) {
    let Some(tz_str) = tzid.map(str::trim).filter(|s| !s.is_empty()) else {
        return (date, time);
    };
    let Ok(tz) = tz_str.parse::<chrono_tz::Tz>() else {
        return (date, time);
    };
    let naive = date.and_time(time);
    let Some(dt) = tz.from_local_datetime(&naive).earliest() else {
        return (date, time);
    };
    let local = dt.with_timezone(&Local);
    (local.date_naive(), local.time())
}

pub fn format_event_time_label(
    start_time: Option<Time>,
    end_time: Option<Time>,
    tzid: Option<&str>,
) -> Option<String> {
    let st = start_time?;
    let base = if let Some(et) = end_time {
        format!("{}–{}", format_time(st), format_time(et))
    } else {
        format_time(st)
    };
    if let Some(tz) = tzid.map(str::trim).filter(|s| !s.is_empty()) {
        Some(format!("{base} ({tz})"))
    } else {
        Some(base)
    }
}

pub fn format_task_time_label(due_time: Option<Time>, tzid: Option<&str>) -> Option<String> {
    let st = due_time?;
    let base = format_time(st);
    if let Some(tz) = tzid.map(str::trim).filter(|s| !s.is_empty()) {
        Some(format!("{base} ({tz})"))
    } else {
        Some(base)
    }
}

pub fn month(date: Date) -> Date {
    date.with_day(1).unwrap_or(date)
}
pub fn shift_month(date: Date, amount: i32) -> Option<Date> {
    let n = date
        .year()
        .checked_mul(12)?
        .checked_add(date.month0() as i32)?
        .checked_add(amount)?;
    let year = n.div_euclid(12);
    let mon = n.rem_euclid(12) as u32 + 1;
    if !(1..=9999).contains(&year) {
        return None;
    }
    (1..=date.day())
        .rev()
        .find_map(|d| Date::from_ymd_opt(year, mon, d))
}
pub fn shift_year(date: Date, amount: i32) -> Option<Date> {
    let year = date.year().checked_add(amount)?;
    if !(1..=9999).contains(&year) {
        return None;
    }
    (1..=date.day())
        .rev()
        .find_map(|d| Date::from_ymd_opt(year, date.month(), d))
}
pub fn relative_label(date: Date, today: Date) -> String {
    relative_label_with_overdue(date, today, true)
}
pub(crate) fn relative_label_with_overdue(date: Date, today: Date, overdue_past: bool) -> String {
    match (date - today).num_days() {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        -1 if overdue_past => "1 Day Overdue".into(),
        -1 => "Yesterday".into(),
        n if n < 0 && overdue_past => format!("{} Days Overdue", -n),
        n if n < 0 => format!("{} Days Ago", -n),
        n => format!("In {n} Days"),
    }
}
pub fn label(date: Date, today: Date) -> String {
    date_label(date, today, false)
}

pub(crate) fn compact_date_parts(date: Date, today: Date) -> (String, String) {
    let format = if date.year() == today.year() {
        "%a, %-d %b"
    } else {
        "%a, %-d %b %Y"
    };
    (date.format(format).to_string(), relative_label(date, today))
}

#[allow(dead_code)]
pub(crate) fn compact_date_label(date: Date, today: Date) -> String {
    let (date_part, relative_part) = compact_date_parts(date, today);
    format!("{date_part} · {relative_part}")
}

pub(crate) fn date_label(date: Date, today: Date, long_month: bool) -> String {
    date_label_with_overdue(date, today, long_month, true)
}
pub(crate) fn date_label_with_overdue(
    date: Date,
    today: Date,
    long_month: bool,
    overdue_past: bool,
) -> String {
    format!(
        "{} · {}",
        date.format(if long_month {
            "%A, %-d %B %Y"
        } else {
            "%A, %-d %b %Y"
        }),
        relative_label_with_overdue(date, today, overdue_past)
    )
}
pub fn horizon(date: Date) -> Date {
    Date::from_ymd_opt(date.year().saturating_add(1).clamp(1, 9999), 12, 31).unwrap_or(Date::MAX)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Frequency {
    Days,
    Weeks { weekdays: BTreeSet<u32> },
    Months,
    Years,
    RRule {
        rrule: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        exdates: Vec<Date>,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Ending {
    Never,
    Count(u32),
    Weeks(u32),
    Until(Date),
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Rule {
    pub frequency: Frequency,
    pub interval: u32,
    pub ending: Ending,
}
impl Rule {
    pub fn validate(&self, start: Date) -> Result<()> {
        if self.interval == 0 {
            return Err("Repeat interval must be at least 1.".into());
        }
        if let Frequency::RRule { rrule, .. } = &self.frequency {
            if rrule.trim().is_empty() {
                return Err("RRULE cannot be empty.".into());
            }
            if rrule_occurrence_at(start, rrule, &[], 0).is_none() {
                return Err("This RRULE schedule is invalid or has no occurrences.".into());
            }
        }
        if let Frequency::Weeks { weekdays } = &self.frequency {
            if weekdays.is_empty() || weekdays.iter().any(|d| *d > 6) {
                return Err("Select at least one weekday.".into());
            }
            let dow = start.weekday().num_days_from_monday();
            if !weekdays.contains(&dow) {
                return Err("Weekly schedules must include the start date's weekday.".into());
            }
        }
        match self.ending {
            Ending::Count(0) => return Err("Occurrence count must be at least 1.".into()),
            Ending::Weeks(0) => return Err("Week count must be at least 1.".into()),
            Ending::Weeks(_) if !matches!(self.frequency, Frequency::Weeks { .. }) => {
                return Err("Week-based endings require a weekly schedule.".into());
            }
            Ending::Until(end) if end < start => {
                return Err("The end date must be on or after the start date.".into());
            }
            _ => {}
        }
        if self.at(start, 0).is_none() {
            return Err("This schedule has no occurrences within its dates.".into());
        }
        Ok(())
    }

    pub fn remaining_ending(&self, start: Date, index: u32) -> Ending {
        match (&self.frequency, &self.ending) {
            (_, Ending::Count(n)) => Ending::Count(n.saturating_sub(index).max(1)),
            (Frequency::Weeks { weekdays }, Ending::Weeks(w)) if !weekdays.is_empty() => {
                let dow = start.weekday().num_days_from_monday();
                let first_len = weekdays.range(dow..).count() as u32;
                let elapsed_weeks = if index < first_len {
                    0
                } else {
                    (index - first_len) / weekdays.len() as u32 + 1
                };
                Ending::Weeks(w.saturating_sub(elapsed_weeks).max(1))
            }
            (_, ending) => ending.clone(),
        }
    }

    pub fn at(&self, start: Date, index: u32) -> Option<Date> {
        if self.interval == 0
            || matches!(self.ending, Ending::Count(n) if index >= n)
            || matches!(self.ending, Ending::Weeks(0))
            || (matches!(self.ending, Ending::Weeks(_))
                && !matches!(self.frequency, Frequency::Weeks { .. }))
        {
            return None;
        }
        let date = match &self.frequency {
            Frequency::Days => start.checked_add_signed(Duration::try_days(
                i64::from(index).checked_mul(i64::from(self.interval))?,
            )?)?,
            Frequency::Months => shift_month(
                start,
                i32::try_from(u64::from(index).checked_mul(u64::from(self.interval))?).ok()?,
            )?,
            Frequency::Years => shift_year(
                start,
                i32::try_from(u64::from(index).checked_mul(u64::from(self.interval))?).ok()?,
            )?,
            Frequency::RRule { rrule, exdates } => {
                rrule_occurrence_at(start, rrule, exdates, index)?
            }
            Frequency::Weeks { weekdays } => {
                let mut days = [0u32; 7];
                let mut len = 0usize;
                for &d in weekdays {
                    if d > 6 {
                        return None;
                    }
                    days[len] = d;
                    len += 1;
                }
                if len == 0 {
                    return None;
                }
                let days = &days[..len];
                let dow = start.weekday().num_days_from_monday();
                let first_start = days.partition_point(|&d| d < dow);
                let first = &days[first_start..];
                let (week_block, offset) = if (index as usize) < first.len() {
                    (0u64, i64::from(first[index as usize]) - i64::from(dow))
                } else {
                    let n = u64::from(index) - first.len() as u64;
                    let week = n / days.len() as u64 + 1;
                    let distance = week.checked_mul(u64::from(self.interval))?.checked_mul(7)?;
                    let offset = i64::try_from(distance).ok()?
                        + i64::from(days[n as usize % days.len()])
                        - i64::from(dow);
                    (week, offset)
                };
                if matches!(self.ending, Ending::Weeks(w) if week_block >= u64::from(w)) {
                    return None;
                }
                start.checked_add_signed(Duration::try_days(offset)?)?
            }
        };
        if !(1..=9999).contains(&date.year())
            || matches!(self.ending, Ending::Until(end) if date > end)
        {
            None
        } else {
            Some(date)
        }
    }

    pub fn preview(&self, start: Date) -> Vec<Date> {
        (0..4).map_while(|i| self.at(start, i)).collect()
    }
}

pub fn rrule_occurrence_at(
    start: Date,
    rrule_str: &str,
    exdates: &[Date],
    index: u32,
) -> Option<Date> {
    let dtstart = start.format("%Y%m%dT000000Z");
    let cleaned = rrule_str.trim().trim_start_matches("RRULE:");
    let mut spec = format!("DTSTART:{dtstart}\nRRULE:{cleaned}");
    for ex in exdates {
        spec.push_str(&format!("\nEXDATE:{}", ex.format("%Y%m%dT000000Z")));
    }
    let set: rrule::RRuleSet = spec.parse().ok()?;
    let limit = (index as usize).saturating_add(1).min(u16::MAX as usize) as u16;
    let res = set.all(limit);
    res.dates
        .get(index as usize)
        .map(|dt| dt.with_timezone(&Utc).date_naive())
}

pub const MAX_FINANCE_CENTS: u64 = 999_999_999_999;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum FlowKind {
    Income,
    Expense,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FinanceEntry {
    pub kind: FlowKind,
    pub cents: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
}

impl FinanceEntry {
    pub fn normalized(&self) -> Self {
        let category = self
            .category
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        Self {
            kind: self.kind,
            cents: self.cents,
            category,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.cents == 0 {
            return Err("Amount must be greater than $0.".into());
        }
        if self.cents > MAX_FINANCE_CENTS {
            return Err("Amount is too large.".into());
        }
        if let Some(category) = &self.category
            && category.trim().is_empty()
        {
            return Err("Category cannot be blank.".into());
        }
        Ok(())
    }

    pub fn signed_cents(&self) -> i64 {
        let magnitude = self.cents.min(i64::MAX as u64) as i64;
        match self.kind {
            FlowKind::Income => magnitude,
            FlowKind::Expense => -magnitude,
        }
    }

    pub fn format_signed(&self) -> String {
        format_signed_cents(self.signed_cents())
    }
}

pub fn format_cents(cents: u64) -> String {
    let dollars = cents / 100;
    let rem = cents % 100;
    let digits = dollars.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    if rem == 0 {
        format!("${grouped}")
    } else {
        format!("${grouped}.{rem:02}")
    }
}

pub fn format_signed_cents(cents: i64) -> String {
    if cents == 0 {
        "$0".into()
    } else if cents > 0 {
        format!("+{}", format_cents(cents as u64))
    } else {
        format!("-{}", format_cents(cents.unsigned_abs()))
    }
}

pub fn format_balance_cents(cents: i64) -> String {
    if cents < 0 {
        format!("-{}", format_cents(cents.unsigned_abs()))
    } else {
        format_cents(cents as u64)
    }
}

pub fn format_amount_input(cents: u64) -> String {
    let dollars = cents / 100;
    let rem = cents % 100;
    if rem == 0 {
        dollars.to_string()
    } else {
        format!("{dollars}.{rem:02}")
    }
}

fn parse_unsigned_dollars_to_cents(raw: &str) -> Result<u64> {
    let mut parts = raw.split('.');
    let whole_str = parts.next().unwrap_or("");
    let frac_str = parts.next();
    if parts.next().is_some() {
        return Err("Enter a valid dollar amount (for example 1800 or 12.50).".into());
    }
    if (whole_str.is_empty() && frac_str.is_none_or(str::is_empty))
        || !whole_str.chars().all(|c| c.is_ascii_digit())
    {
        return Err("Enter a valid dollar amount (for example 1800 or 12.50).".into());
    }
    let dollars: u64 = if whole_str.is_empty() {
        0
    } else {
        whole_str
            .parse()
            .map_err(|_| "Amount is too large.".to_owned())?
    };
    let frac: u64 = match frac_str {
        None | Some("") => 0,
        Some(f) if f.len() > 2 || !f.chars().all(|c| c.is_ascii_digit()) => {
            return Err("Enter at most 2 decimal places.".into());
        }
        Some(f) if f.len() == 1 => f
            .parse::<u64>()
            .map_err(|_| "Enter a valid dollar amount (for example 1800 or 12.50).".to_owned())?
            .saturating_mul(10),
        Some(f) => f
            .parse::<u64>()
            .map_err(|_| "Enter a valid dollar amount (for example 1800 or 12.50).".to_owned())?,
    };
    let cents = dollars
        .checked_mul(100)
        .and_then(|v| v.checked_add(frac))
        .ok_or_else(|| "Amount is too large.".to_owned())?;
    if cents > MAX_FINANCE_CENTS {
        return Err("Amount is too large.".into());
    }
    Ok(cents)
}

pub fn parse_amount_cents(raw: &str) -> Result<u64> {
    let trimmed = raw.trim().trim_start_matches('$').trim();
    if trimmed.is_empty() {
        return Err("Enter an amount greater than $0.".into());
    }
    let cleaned: String = trimmed.chars().filter(|&c| c != ',').collect();
    if cleaned.starts_with('-') || cleaned.starts_with('+') {
        return Err("Use the Expense / Income toggle instead of a sign.".into());
    }
    let cents = parse_unsigned_dollars_to_cents(&cleaned)?;
    if cents == 0 {
        return Err("Amount must be greater than $0.".into());
    }
    Ok(cents)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Occurrence {
    pub series: Id,
    pub index: u32,
    pub original: Date,
    pub modified: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Task {
    pub id: Id,
    pub title: String,
    pub notes: String,
    pub due: Option<Date>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_time: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ics_uid: Option<String>,
    pub priority: u32,
    pub done: bool,
    pub occurrence: Option<Occurrence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finance: Option<FinanceEntry>,
}
impl Task {
    pub fn effective_local_time(&self) -> Option<Time> {
        self.due
            .zip(self.due_time)
            .map(|(d, t)| local_date_time(d, t, self.timezone.as_deref()).1)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Series {
    pub id: Id,
    pub title: String,
    pub notes: String,
    pub priority: u32,
    pub start: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_time: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ics_uid: Option<String>,
    pub rule: Rule,
    pub next_index: u32,
    pub stopped_before: Option<u32>,
    pub excluded: BTreeSet<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finance: Option<FinanceEntry>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Transaction {
    pub id: Id,
    pub title: String,
    pub notes: String,
    pub date: Date,
    pub finance: FinanceEntry,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<Occurrence>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TransactionSeries {
    pub id: Id,
    pub title: String,
    pub notes: String,
    pub start: Date,
    pub rule: Rule,
    pub next_index: u32,
    pub stopped_before: Option<u32>,
    pub excluded: BTreeSet<u32>,
    pub finance: FinanceEntry,
}
pub const MAX_EVENT_SPAN_DAYS: u32 = 366;

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum EventColor {
    #[default]
    Lavender,
    Sky,
    Sage,
    Amber,
    Coral,
    Plum,
}

impl EventColor {
    pub const ALL: [Self; 6] = [
        Self::Lavender,
        Self::Sky,
        Self::Sage,
        Self::Amber,
        Self::Coral,
        Self::Plum,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Lavender => "Lavender",
            Self::Sky => "Sky",
            Self::Sage => "Sage",
            Self::Amber => "Amber",
            Self::Coral => "Coral",
            Self::Plum => "Plum",
        }
    }

    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Event {
    pub id: Id,
    pub title: String,
    pub notes: String,
    pub start: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<Date>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_time: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ics_uid: Option<String>,
    #[serde(default, skip_serializing_if = "EventColor::is_default")]
    pub color: EventColor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<Occurrence>,
}

impl Event {
    pub fn end_date(&self) -> Date {
        self.end.unwrap_or(self.start)
    }

    pub fn span_days(&self) -> u32 {
        ((self.end_date() - self.start).num_days().max(0) + 1) as u32
    }

    pub fn is_multi_day(&self) -> bool {
        self.end_date() > self.start
    }

    pub fn day_index(&self, date: Date) -> Option<(u32, u32)> {
        let end = self.end_date();
        if date >= self.start && date <= end {
            Some((((date - self.start).num_days() + 1) as u32, self.span_days()))
        } else {
            None
        }
    }

    pub fn day_time_span(&self, date: Date) -> Option<(u16, Option<u16>)> {
        let start_time = self.start_time?;
        let end = self.end_date();
        if date < self.start || date > end {
            return None;
        }
        let local_start = local_date_time(self.start, start_time, self.timezone.as_deref()).1;
        let local_start_min = (local_start.hour() * 60 + local_start.minute()) as u16;
        let local_end_min = self.end_time.map(|et| {
            let local_end = local_date_time(end, et, self.timezone.as_deref()).1;
            (local_end.hour() * 60 + local_end.minute()) as u16
        });
        if !self.is_multi_day() {
            let clamped_end = local_end_min.map(|em| em.max(local_start_min));
            Some((local_start_min, clamped_end))
        } else if date == self.start {
            Some((local_start_min, Some(24 * 60)))
        } else if date == end {
            local_end_min.map(|em| (0, Some(em)))
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EventSeries {
    pub id: Id,
    pub title: String,
    pub notes: String,
    pub start: Date,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub span_days_extra: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_time: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ics_uid: Option<String>,
    #[serde(default, skip_serializing_if = "EventColor::is_default")]
    pub color: EventColor,
    pub rule: Rule,
    pub next_index: u32,
    pub stopped_before: Option<u32>,
    pub excluded: BTreeSet<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Reminder {
    pub id: Id,
    pub title: String,
    pub notes: String,
    pub date: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<Occurrence>,
}

impl Reminder {
    pub fn effective_local_date_time(&self) -> (Date, Option<Time>) {
        if let Some(time) = self.time {
            let (d, t) = local_date_time(self.date, time, self.timezone.as_deref());
            (d, Some(t))
        } else {
            (self.date, None)
        }
    }

    pub fn effective_date(&self) -> Date {
        self.effective_local_date_time().0
    }

    pub fn is_auto_completed(&self, now_date: Date, now_time: Time) -> bool {
        let (date, time) = self.effective_local_date_time();
        match time {
            Some(rt) => date < now_date || (date == now_date && now_time >= rt),
            None => date < now_date,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReminderSeries {
    pub id: Id,
    pub title: String,
    pub notes: String,
    pub start: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub rule: Rule,
    pub next_index: u32,
    pub stopped_before: Option<u32>,
    pub excluded: BTreeSet<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Store {
    pub version: u32,
    pub next_id: Id,
    pub tasks: BTreeMap<Id, Task>,
    pub series: BTreeMap<Id, Series>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub events: BTreeMap<Id, Event>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub event_series: BTreeMap<Id, EventSeries>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reminders: BTreeMap<Id, Reminder>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reminder_series: BTreeMap<Id, ReminderSeries>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub transactions: BTreeMap<Id, Transaction>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub transaction_series: BTreeMap<Id, TransactionSeries>,
}
impl Default for Store {
    fn default() -> Self {
        Self {
            version: 3,
            next_id: 1,
            tasks: BTreeMap::new(),
            series: BTreeMap::new(),
            events: BTreeMap::new(),
            event_series: BTreeMap::new(),
            reminders: BTreeMap::new(),
            reminder_series: BTreeMap::new(),
            transactions: BTreeMap::new(),
            transaction_series: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReminderDraft {
    pub title: String,
    pub notes: String,
    pub date: Date,
    pub time: Option<Time>,
    pub timezone: Option<String>,
    pub location: Option<String>,
    pub url: Option<String>,
    pub rule: Option<Rule>,
}

impl ReminderDraft {
    pub fn validate(&self) -> Result<()> {
        validate_reminder_fields(&self.title, self.date, self.rule.as_ref())
    }
}

fn validate_reminder_fields(title: &str, date: Date, rule: Option<&Rule>) -> Result<()> {
    if title.trim().is_empty() {
        return Err("Enter a reminder title.".into());
    }
    if !(1..=9999).contains(&date.year()) {
        return Err("Choose a date between years 1 and 9999.".into());
    }
    if let Some(rule) = rule {
        rule.validate(date)?;
    }
    Ok(())
}

impl From<&Reminder> for ReminderDraft {
    fn from(r: &Reminder) -> Self {
        Self {
            title: r.title.clone(),
            notes: r.notes.clone(),
            date: r.date,
            time: r.time,
            timezone: r.timezone.clone(),
            location: r.location.clone(),
            url: r.url.clone(),
            rule: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventDraft {
    pub title: String,
    pub notes: String,
    pub start: Date,
    pub end: Option<Date>,
    pub start_time: Option<Time>,
    pub end_time: Option<Time>,
    pub timezone: Option<String>,
    pub location: Option<String>,
    pub url: Option<String>,
    pub ics_uid: Option<String>,
    pub color: EventColor,
    pub rule: Option<Rule>,
}

impl EventDraft {
    pub fn normalized_end(&self) -> Option<Date> {
        self.end.filter(|&end| end != self.start)
    }

    pub fn span_days_extra(&self) -> u32 {
        self.normalized_end()
            .map_or(0, |end| (end - self.start).num_days().max(0) as u32)
    }

    pub fn validate(&self) -> Result<()> {
        validate_event_fields(&self.title, self.start, self.end, self.rule.as_ref())?;
        if self.end_time.is_some() && self.start_time.is_none() {
            return Err("Enter a start time when an end time is set.".into());
        }
        if let (Some(start_time), Some(end_time)) = (self.start_time, self.end_time)
            && self.normalized_end().is_none()
            && end_time < start_time
        {
            return Err("The end time must be on or after the start time.".into());
        }
        Ok(())
    }
}

fn validate_event_fields(
    title: &str,
    start: Date,
    end: Option<Date>,
    rule: Option<&Rule>,
) -> Result<()> {
    if title.trim().is_empty() {
        return Err("Enter an event title.".into());
    }
    if !(1..=9999).contains(&start.year()) {
        return Err("Choose a date between years 1 and 9999.".into());
    }
    if let Some(end) = end {
        if !(1..=9999).contains(&end.year()) {
            return Err("Choose a date between years 1 and 9999.".into());
        }
        if end < start {
            return Err("The end date must be on or after the start date.".into());
        }
        if (end - start).num_days() >= i64::from(MAX_EVENT_SPAN_DAYS) {
            return Err(format!(
                "Events can span at most {MAX_EVENT_SPAN_DAYS} days."
            ));
        }
    }
    if let Some(rule) = rule {
        rule.validate(start)?;
    }
    Ok(())
}

impl From<&Event> for EventDraft {
    fn from(e: &Event) -> Self {
        Self {
            title: e.title.clone(),
            notes: e.notes.clone(),
            start: e.start,
            end: e.end,
            start_time: e.start_time,
            end_time: e.end_time,
            timezone: e.timezone.clone(),
            location: e.location.clone(),
            url: e.url.clone(),
            ics_uid: e.ics_uid.clone(),
            color: e.color,
            rule: None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransactionDraft {
    pub title: String,
    pub notes: String,
    pub date: Date,
    pub rule: Option<Rule>,
    pub finance: FinanceEntry,
}
impl TransactionDraft {
    pub fn validate(&self) -> Result<()> {
        validate_transaction_fields(&self.title, self.date, self.rule.as_ref(), &self.finance)
    }
}
fn validate_transaction_fields(
    title: &str,
    date: Date,
    rule: Option<&Rule>,
    finance: &FinanceEntry,
) -> Result<()> {
    if title.trim().is_empty() {
        return Err("Enter a transaction title.".into());
    }
    if !(1..=9999).contains(&date.year()) {
        return Err("Choose a date between years 1 and 9999.".into());
    }
    if let Some(rule) = rule {
        rule.validate(date)?;
    }
    finance.validate()?;
    Ok(())
}
impl From<&Transaction> for TransactionDraft {
    fn from(t: &Transaction) -> Self {
        Self {
            title: t.title.clone(),
            notes: t.notes.clone(),
            date: t.date,
            rule: None,
            finance: t.finance.clone(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub title: String,
    pub notes: String,
    pub due: Option<Date>,
    pub due_time: Option<Time>,
    pub timezone: Option<String>,
    pub location: Option<String>,
    pub url: Option<String>,
    pub ics_uid: Option<String>,
    pub priority: u32,
    pub rule: Option<Rule>,
    pub finance: Option<FinanceEntry>,
}
impl Draft {
    pub fn validate(&self) -> Result<()> {
        validate_fields(
            &self.title,
            self.priority,
            self.due,
            self.rule.as_ref(),
            self.finance.as_ref(),
        )
    }
}

fn validate_fields(
    title: &str,
    priority: u32,
    due: Option<Date>,
    rule: Option<&Rule>,
    finance: Option<&FinanceEntry>,
) -> Result<()> {
    if title.trim().is_empty() {
        return Err("Enter a task title.".into());
    }
    if priority == 0 {
        return Err("Priority must be at least 1.".into());
    }
    if due.is_some_and(|d| !(1..=9999).contains(&d.year())) {
        return Err("Choose a date between years 1 and 9999.".into());
    }
    if let Some(rule) = rule {
        rule.validate(due.ok_or("Recurring tasks need a start date.")?)?;
    }
    if let Some(finance) = finance {
        finance.validate()?;
    }
    Ok(())
}
impl From<&Task> for Draft {
    fn from(t: &Task) -> Self {
        Self {
            title: t.title.clone(),
            notes: t.notes.clone(),
            due: t.due,
            due_time: t.due_time,
            timezone: t.timezone.clone(),
            location: t.location.clone(),
            url: t.url.clone(),
            ics_uid: t.ics_uid.clone(),
            priority: t.priority,
            rule: None,
            finance: t.finance.clone(),
        }
    }
}
impl Series {
    fn next_task(&mut self, through: Date, next_id: &mut Id) -> Result<Option<Task>> {
        while self
            .stopped_before
            .is_none_or(|stop| self.next_index < stop)
        {
            let index = self.next_index;
            let Some(date) = self.rule.at(self.start, index) else {
                return Ok(None);
            };
            if date > through {
                break;
            }
            if !self.excluded.contains(&index) {
                let next = next_id.checked_add(1).ok_or("Task IDs are exhausted.")?;
                let id = *next_id;
                *next_id = next;
                self.next_index += 1;
                return Ok(Some(Task {
                    id,
                    title: self.title.clone(),
                    notes: self.notes.clone(),
                    due: Some(date),
                    due_time: self.due_time,
                    timezone: self.timezone.clone(),
                    location: self.location.clone(),
                    url: self.url.clone(),
                    ics_uid: self.ics_uid.clone(),
                    priority: self.priority,
                    done: false,
                    occurrence: Some(Occurrence {
                        series: self.id,
                        index,
                        original: date,
                        modified: false,
                    }),
                    finance: self.finance.clone(),
                }));
            }
            self.next_index += 1;
        }
        Ok(None)
    }
}

impl EventSeries {
    fn next_event(&mut self, through: Date, next_id: &mut Id) -> Result<Option<Event>> {
        while self
            .stopped_before
            .is_none_or(|stop| self.next_index < stop)
        {
            let index = self.next_index;
            let Some(date) = self.rule.at(self.start, index) else {
                return Ok(None);
            };
            if date > through {
                break;
            }
            if !self.excluded.contains(&index) {
                let end = if self.span_days_extra > 0 {
                    date.checked_add_signed(Duration::days(i64::from(self.span_days_extra)))
                        .filter(|d| (1..=9999).contains(&d.year()))
                } else {
                    None
                };
                let next = next_id.checked_add(1).ok_or("Task IDs are exhausted.")?;
                let id = *next_id;
                *next_id = next;
                self.next_index += 1;
                return Ok(Some(Event {
                    id,
                    title: self.title.clone(),
                    notes: self.notes.clone(),
                    start: date,
                    end,
                    start_time: self.start_time,
                    end_time: self.end_time,
                    timezone: self.timezone.clone(),
                    location: self.location.clone(),
                    url: self.url.clone(),
                    ics_uid: self.ics_uid.clone(),
                    color: self.color,
                    occurrence: Some(Occurrence {
                        series: self.id,
                        index,
                        original: date,
                        modified: false,
                    }),
                }));
            }
            self.next_index += 1;
        }
        Ok(None)
    }
}

impl ReminderSeries {
    fn next_reminder(&mut self, through: Date, next_id: &mut Id) -> Result<Option<Reminder>> {
        while self
            .stopped_before
            .is_none_or(|stop| self.next_index < stop)
        {
            let index = self.next_index;
            let Some(date) = self.rule.at(self.start, index) else {
                return Ok(None);
            };
            if date > through {
                break;
            }
            if !self.excluded.contains(&index) {
                let next = next_id.checked_add(1).ok_or("Task IDs are exhausted.")?;
                let id = *next_id;
                *next_id = next;
                self.next_index += 1;
                return Ok(Some(Reminder {
                    id,
                    title: self.title.clone(),
                    notes: self.notes.clone(),
                    date,
                    time: self.time,
                    timezone: self.timezone.clone(),
                    location: self.location.clone(),
                    url: self.url.clone(),
                    occurrence: Some(Occurrence {
                        series: self.id,
                        index,
                        original: date,
                        modified: false,
                    }),
                }));
            }
            self.next_index += 1;
        }
        Ok(None)
    }
}

impl TransactionSeries {
    fn next_transaction(&mut self, through: Date, next_id: &mut Id) -> Result<Option<Transaction>> {
        while self
            .stopped_before
            .is_none_or(|stop| self.next_index < stop)
        {
            let index = self.next_index;
            let Some(date) = self.rule.at(self.start, index) else {
                return Ok(None);
            };
            if date > through {
                break;
            }
            if !self.excluded.contains(&index) {
                let next = next_id.checked_add(1).ok_or("Task IDs are exhausted.")?;
                let id = *next_id;
                *next_id = next;
                self.next_index += 1;
                return Ok(Some(Transaction {
                    id,
                    title: self.title.clone(),
                    notes: self.notes.clone(),
                    date,
                    finance: self.finance.clone(),
                    occurrence: Some(Occurrence {
                        series: self.id,
                        index,
                        original: date,
                        modified: false,
                    }),
                }));
            }
            self.next_index += 1;
        }
        Ok(None)
    }
}

impl Store {
    fn id(&mut self) -> Result<Id> {
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or("Task IDs are exhausted.")?;
        Ok(id)
    }
    pub fn validate(&self) -> Result<()> {
        if self.version != 3 {
            return Err("Unsupported task file; choose a new JSON path.".into());
        }
        if self.next_id == 0 {
            return Err("Invalid next task ID.".into());
        }
        let mut slots = BTreeSet::new();
        for (id, t) in &self.tasks {
            if *id != t.id || *id >= self.next_id {
                return Err("Invalid task ID.".into());
            }
            validate_fields(&t.title, t.priority, t.due, None, t.finance.as_ref())?;
            if let Some(o) = &t.occurrence
                && (!self.series.contains_key(&o.series) || !slots.insert((o.series, o.index)))
            {
                return Err("Invalid or duplicate recurring occurrence.".into());
            }
        }
        for (id, s) in &self.series {
            if *id != s.id || *id >= self.next_id || self.tasks.contains_key(id) {
                return Err("Invalid series ID.".into());
            }
            validate_fields(
                &s.title,
                s.priority,
                Some(s.start),
                Some(&s.rule),
                s.finance.as_ref(),
            )?;
        }
        let mut event_slots = BTreeSet::new();
        for (id, e) in &self.events {
            if *id != e.id
                || *id >= self.next_id
                || self.tasks.contains_key(id)
                || self.series.contains_key(id)
            {
                return Err("Invalid event ID.".into());
            }
            validate_event_fields(&e.title, e.start, e.end, None)?;
            if let Some(o) = &e.occurrence
                && (!self.event_series.contains_key(&o.series)
                    || !event_slots.insert((o.series, o.index)))
            {
                return Err("Invalid or duplicate recurring event occurrence.".into());
            }
        }
        for (id, s) in &self.event_series {
            if *id != s.id
                || *id >= self.next_id
                || self.tasks.contains_key(id)
                || self.series.contains_key(id)
                || self.events.contains_key(id)
            {
                return Err("Invalid event series ID.".into());
            }
            let end = (s.span_days_extra > 0)
                .then(|| s.start.checked_add_signed(Duration::days(i64::from(s.span_days_extra))))
                .flatten();
            if s.span_days_extra >= MAX_EVENT_SPAN_DAYS {
                return Err(format!(
                    "Events can span at most {MAX_EVENT_SPAN_DAYS} days."
                ));
            }
            validate_event_fields(&s.title, s.start, end, Some(&s.rule))?;
        }
        let mut reminder_slots = BTreeSet::new();
        for (id, r) in &self.reminders {
            if *id != r.id
                || *id >= self.next_id
                || self.tasks.contains_key(id)
                || self.series.contains_key(id)
                || self.events.contains_key(id)
                || self.event_series.contains_key(id)
            {
                return Err("Invalid reminder ID.".into());
            }
            validate_reminder_fields(&r.title, r.date, None)?;
            if let Some(o) = &r.occurrence
                && (!self.reminder_series.contains_key(&o.series)
                    || !reminder_slots.insert((o.series, o.index)))
            {
                return Err("Invalid or duplicate recurring reminder occurrence.".into());
            }
        }
        for (id, s) in &self.reminder_series {
            if *id != s.id
                || *id >= self.next_id
                || self.tasks.contains_key(id)
                || self.series.contains_key(id)
                || self.events.contains_key(id)
                || self.event_series.contains_key(id)
                || self.reminders.contains_key(id)
            {
                return Err("Invalid reminder series ID.".into());
            }
            validate_reminder_fields(&s.title, s.start, Some(&s.rule))?;
        }
        let mut tx_slots = BTreeSet::new();
        for (id, t) in &self.transactions {
            if *id != t.id
                || *id >= self.next_id
                || self.tasks.contains_key(id)
                || self.series.contains_key(id)
                || self.events.contains_key(id)
                || self.event_series.contains_key(id)
                || self.reminders.contains_key(id)
                || self.reminder_series.contains_key(id)
            {
                return Err("Invalid transaction ID.".into());
            }
            validate_transaction_fields(&t.title, t.date, None, &t.finance)?;
            if let Some(o) = &t.occurrence
                && (!self.transaction_series.contains_key(&o.series)
                    || !tx_slots.insert((o.series, o.index)))
            {
                return Err("Invalid or duplicate recurring transaction occurrence.".into());
            }
        }
        for (id, s) in &self.transaction_series {
            if *id != s.id
                || *id >= self.next_id
                || self.tasks.contains_key(id)
                || self.series.contains_key(id)
                || self.events.contains_key(id)
                || self.event_series.contains_key(id)
                || self.reminders.contains_key(id)
                || self.reminder_series.contains_key(id)
                || self.transactions.contains_key(id)
            {
                return Err("Invalid transaction series ID.".into());
            }
            validate_transaction_fields(&s.title, s.start, Some(&s.rule), &s.finance)?;
        }
        Ok(())
    }
    pub fn add(&mut self, draft: &Draft) -> Result<Id> {
        draft.validate()?;
        let id = self.id()?;
        let finance = draft.finance.as_ref().map(FinanceEntry::normalized);
        if let Some(rule) = &draft.rule {
            let start = draft.due.ok_or("Recurring tasks need a start date.")?;
            self.series.insert(
                id,
                Series {
                    id,
                    title: draft.title.trim().into(),
                    notes: draft.notes.clone(),
                    priority: draft.priority,
                    start,
                    due_time: draft.due_time,
                    timezone: draft.timezone.clone(),
                    location: draft.location.clone(),
                    url: draft.url.clone(),
                    ics_uid: draft.ics_uid.clone(),
                    rule: rule.clone(),
                    next_index: 0,
                    stopped_before: None,
                    excluded: BTreeSet::new(),
                    finance,
                },
            );
        } else {
            self.tasks.insert(
                id,
                Task {
                    id,
                    title: draft.title.trim().into(),
                    notes: draft.notes.clone(),
                    priority: draft.priority,
                    due: draft.due,
                    due_time: draft.due_time,
                    timezone: draft.timezone.clone(),
                    location: draft.location.clone(),
                    url: draft.url.clone(),
                    ics_uid: draft.ics_uid.clone(),
                    done: false,
                    occurrence: None,
                    finance,
                },
            );
        }
        Ok(id)
    }

    pub(crate) fn needs_ensure(&self, through: Date) -> bool {
        self.series.values().any(|s| {
            !s.stopped_before.is_some_and(|n| s.next_index >= n)
                && s.rule
                    .at(s.start, s.next_index)
                    .is_some_and(|d| d <= through)
        }) || self.event_series.values().any(|s| {
            !s.stopped_before.is_some_and(|n| s.next_index >= n)
                && s.rule
                    .at(s.start, s.next_index)
                    .is_some_and(|d| d <= through)
        }) || self.reminder_series.values().any(|s| {
            !s.stopped_before.is_some_and(|n| s.next_index >= n)
                && s.rule
                    .at(s.start, s.next_index)
                    .is_some_and(|d| d <= through)
        }) || self.transaction_series.values().any(|s| {
            !s.stopped_before.is_some_and(|n| s.next_index >= n)
                && s.rule
                    .at(s.start, s.next_index)
                    .is_some_and(|d| d <= through)
        })
    }
    pub fn ensure(&mut self, through: Date) -> Result<bool> {
        let mut changed = false;
        for series in self.series.values_mut() {
            let cursor = series.next_index;
            while let Some(task) = series.next_task(through, &mut self.next_id)? {
                self.tasks.insert(task.id, task);
            }
            changed |= cursor != series.next_index;
        }
        for series in self.event_series.values_mut() {
            let cursor = series.next_index;
            while let Some(event) = series.next_event(through, &mut self.next_id)? {
                self.events.insert(event.id, event);
            }
            changed |= cursor != series.next_index;
        }
        for series in self.reminder_series.values_mut() {
            let cursor = series.next_index;
            while let Some(reminder) = series.next_reminder(through, &mut self.next_id)? {
                self.reminders.insert(reminder.id, reminder);
            }
            changed |= cursor != series.next_index;
        }
        for series in self.transaction_series.values_mut() {
            let cursor = series.next_index;
            while let Some(tx) = series.next_transaction(through, &mut self.next_id)? {
                self.transactions.insert(tx.id, tx);
            }
            changed |= cursor != series.next_index;
        }
        Ok(changed)
    }

    pub(crate) fn generate_new_series(
        &mut self,
        id: Id,
        through: Date,
        first_done: bool,
    ) -> Result<()> {
        let Some(series) = self.series.get_mut(&id) else {
            return Ok(());
        };
        let through = series
            .rule
            .at(series.start, 0)
            .map_or(through, |first| through.max(first));
        while let Some(mut task) = series.next_task(through, &mut self.next_id)? {
            task.done = first_done && series.next_index == 1;
            self.tasks.insert(task.id, task);
        }
        Ok(())
    }

    pub fn ensure_next(&mut self, today: Date) -> Result<bool> {
        let mut changed = false;
        if !self.series.is_empty() {
            let available: BTreeSet<_> = self
                .tasks
                .values()
                .filter(|t| !t.done && t.due.is_some_and(|d| d >= today))
                .filter_map(|t| t.occurrence.as_ref().map(|o| o.series))
                .collect();
            for series in self
                .series
                .values_mut()
                .filter(|s| !available.contains(&s.id))
            {
                let cursor = series.next_index;
                while let Some(task) = series.next_task(Date::MAX, &mut self.next_id)? {
                    let upcoming = task.due.is_some_and(|date| date >= today);
                    self.tasks.insert(task.id, task);
                    if upcoming {
                        break;
                    }
                }
                changed |= cursor != series.next_index;
            }
        }
        if !self.event_series.is_empty() {
            let available: BTreeSet<_> = self
                .events
                .values()
                .filter(|e| e.end_date() >= today)
                .filter_map(|e| e.occurrence.as_ref().map(|o| o.series))
                .collect();
            for series in self
                .event_series
                .values_mut()
                .filter(|s| !available.contains(&s.id))
            {
                let cursor = series.next_index;
                while let Some(event) = series.next_event(Date::MAX, &mut self.next_id)? {
                    let upcoming = event.end_date() >= today;
                    self.events.insert(event.id, event);
                    if upcoming {
                        break;
                    }
                }
                changed |= cursor != series.next_index;
            }
        }
        if !self.reminder_series.is_empty() {
            let available: BTreeSet<_> = self
                .reminders
                .values()
                .filter(|r| r.effective_date() > today)
                .filter_map(|r| r.occurrence.as_ref().map(|o| o.series))
                .collect();
            for series in self
                .reminder_series
                .values_mut()
                .filter(|s| !available.contains(&s.id))
            {
                let cursor = series.next_index;
                while let Some(reminder) = series.next_reminder(Date::MAX, &mut self.next_id)? {
                    let upcoming = reminder.effective_date() > today;
                    self.reminders.insert(reminder.id, reminder);
                    if upcoming {
                        break;
                    }
                }
                changed |= cursor != series.next_index;
            }
        }
        Ok(changed)
    }
    pub fn toggle(&mut self, id: Id) -> Result<()> {
        let t = self.tasks.get_mut(&id).ok_or("Task no longer exists.")?;
        t.done = !t.done;
        Ok(())
    }
    pub fn edit(&mut self, id: Id, draft: &Draft, future: bool, through: Date) -> Result<()> {
        self.edit_with_replacement(id, draft, future, through)
            .map(|_| ())
    }
    pub(crate) fn edit_with_replacement(
        &mut self,
        id: Id,
        draft: &Draft,
        future: bool,
        through: Date,
    ) -> Result<Option<Id>> {
        draft.validate()?;
        let finance = draft.finance.as_ref().map(FinanceEntry::normalized);
        let (was_done, occurrence) = {
            let t = self.tasks.get_mut(&id).ok_or("Task no longer exists.")?;
            match (&mut t.occurrence, future, &draft.rule) {
                (Some(o), false, _) => {
                    t.title = draft.title.trim().into();
                    t.notes = draft.notes.clone();
                    t.due = draft.due;
                    t.due_time = draft.due_time;
                    t.timezone = draft.timezone.clone();
                    t.location = draft.location.clone();
                    t.url = draft.url.clone();
                    t.priority = draft.priority;
                    t.finance = finance;
                    o.modified = true;
                    return Ok(None);
                }
                (None, _, None) => {
                    t.title = draft.title.trim().into();
                    t.notes = draft.notes.clone();
                    t.due = draft.due;
                    t.due_time = draft.due_time;
                    t.timezone = draft.timezone.clone();
                    t.location = draft.location.clone();
                    t.url = draft.url.clone();
                    t.priority = draft.priority;
                    t.finance = finance;
                    return Ok(None);
                }
                (occ, _, _) => (t.done, occ.clone()),
            }
        };
        if let Some(o) = occurrence {
            let protected: Vec<_> = self
                .tasks
                .values()
                .filter(|t| {
                    t.occurrence.as_ref().is_some_and(|x| {
                        x.series == o.series && x.index > o.index && (t.done || x.modified)
                    })
                })
                .map(|t| t.id)
                .collect();
            self.remove(id, true)?;
            let replacement = self.add(draft)?;
            if draft.rule.is_some() {
                for tid in protected {
                    if let Some(t) = self.tasks.get_mut(&tid)
                        && let Some(previous) = t.occurrence.as_mut()
                    {
                        previous.series = replacement;
                        previous.index -= o.index;
                        previous.modified = true;
                        if let Some(series) = self.series.get_mut(&replacement) {
                            series.excluded.insert(previous.index);
                        }
                    }
                }
                self.generate_new_series(replacement, through, was_done)?;
            } else if let Some(replaced) = self.tasks.get_mut(&replacement) {
                replaced.done = was_done;
            }
            return Ok(Some(replacement));
        }
        self.tasks.remove(&id);
        let series = self.add(draft)?;
        self.generate_new_series(series, through, was_done)?;
        Ok(Some(series))
    }
    pub fn remove(&mut self, id: Id, future: bool) -> Result<()> {
        let occurrence = self
            .tasks
            .get(&id)
            .ok_or("Task no longer exists.")?
            .occurrence
            .clone();
        if future && let Some(o) = occurrence {
            let s = self
                .series
                .get_mut(&o.series)
                .ok_or("Missing recurring schedule.")?;
            s.stopped_before = Some(s.stopped_before.unwrap_or(u32::MAX).min(o.index));
            self.tasks.retain(|tid, t| {
                *tid != id
                    && (!t
                        .occurrence
                        .as_ref()
                        .is_some_and(|x| x.series == o.series && x.index >= o.index)
                        || t.done
                        || t.occurrence.as_ref().is_some_and(|x| x.modified))
            });
        } else {
            self.tasks.remove(&id);
        }
        Ok(())
    }

    pub fn add_transaction(&mut self, draft: &TransactionDraft) -> Result<Id> {
        draft.validate()?;
        let id = self.id()?;
        let finance = draft.finance.normalized();
        if let Some(rule) = &draft.rule {
            self.transaction_series.insert(
                id,
                TransactionSeries {
                    id,
                    title: draft.title.trim().into(),
                    notes: draft.notes.clone(),
                    start: draft.date,
                    rule: rule.clone(),
                    next_index: 0,
                    stopped_before: None,
                    excluded: BTreeSet::new(),
                    finance,
                },
            );
        } else {
            self.transactions.insert(
                id,
                Transaction {
                    id,
                    title: draft.title.trim().into(),
                    notes: draft.notes.clone(),
                    date: draft.date,
                    finance,
                    occurrence: None,
                },
            );
        }
        Ok(id)
    }

    pub(crate) fn generate_new_transaction_series(&mut self, id: Id, through: Date) -> Result<()> {
        let Some(series) = self.transaction_series.get_mut(&id) else {
            return Ok(());
        };
        let through = series
            .rule
            .at(series.start, 0)
            .map_or(through, |first| through.max(first));
        while let Some(tx) = series.next_transaction(through, &mut self.next_id)? {
            self.transactions.insert(tx.id, tx);
        }
        Ok(())
    }

    pub fn edit_transaction(
        &mut self,
        id: Id,
        draft: &TransactionDraft,
        future: bool,
        through: Date,
    ) -> Result<()> {
        self.edit_transaction_with_replacement(id, draft, future, through)
            .map(|_| ())
    }

    pub(crate) fn edit_transaction_with_replacement(
        &mut self,
        id: Id,
        draft: &TransactionDraft,
        future: bool,
        through: Date,
    ) -> Result<Option<Id>> {
        draft.validate()?;
        let finance = draft.finance.normalized();
        let occurrence = {
            let t = self
                .transactions
                .get_mut(&id)
                .ok_or("Transaction no longer exists.")?;
            match (&mut t.occurrence, future, &draft.rule) {
                (Some(o), false, _) => {
                    t.title = draft.title.trim().into();
                    t.notes = draft.notes.clone();
                    t.date = draft.date;
                    t.finance = finance;
                    o.modified = true;
                    return Ok(None);
                }
                (None, _, None) => {
                    t.title = draft.title.trim().into();
                    t.notes = draft.notes.clone();
                    t.date = draft.date;
                    t.finance = finance;
                    return Ok(None);
                }
                (occ, _, _) => occ.clone(),
            }
        };
        if let Some(o) = occurrence {
            let protected: Vec<_> = self
                .transactions
                .values()
                .filter(|t| {
                    t.occurrence
                        .as_ref()
                        .is_some_and(|x| x.series == o.series && x.index > o.index && x.modified)
                })
                .map(|t| t.id)
                .collect();
            self.remove_transaction(id, true)?;
            let replacement = self.add_transaction(draft)?;
            if draft.rule.is_some() {
                for tid in protected {
                    if let Some(t) = self.transactions.get_mut(&tid)
                        && let Some(previous) = t.occurrence.as_mut()
                    {
                        previous.series = replacement;
                        previous.index -= o.index;
                        previous.modified = true;
                        if let Some(series) = self.transaction_series.get_mut(&replacement) {
                            series.excluded.insert(previous.index);
                        }
                    }
                }
                self.generate_new_transaction_series(replacement, through)?;
            }
            return Ok(Some(replacement));
        }
        self.transactions.remove(&id);
        let series = self.add_transaction(draft)?;
        self.generate_new_transaction_series(series, through)?;
        Ok(Some(series))
    }

    pub fn remove_transaction(&mut self, id: Id, future: bool) -> Result<()> {
        let occurrence = self
            .transactions
            .get(&id)
            .ok_or("Transaction no longer exists.")?
            .occurrence
            .clone();
        if future && let Some(o) = occurrence {
            let s = self
                .transaction_series
                .get_mut(&o.series)
                .ok_or("Missing recurring schedule.")?;
            s.stopped_before = Some(s.stopped_before.unwrap_or(u32::MAX).min(o.index));
            self.transactions.retain(|tid, t| {
                *tid != id
                    && (!t
                        .occurrence
                        .as_ref()
                        .is_some_and(|x| x.series == o.series && x.index >= o.index)
                        || t.occurrence.as_ref().is_some_and(|x| x.modified))
            });
        } else {
            self.transactions.remove(&id);
        }
        Ok(())
    }

    pub fn convert_task_to_transaction(
        &mut self,
        id: Id,
        draft: &TransactionDraft,
        future: bool,
        through: Date,
    ) -> Result<Id> {
        draft.validate()?;
        if !self.tasks.contains_key(&id) {
            return Err("Task no longer exists.".into());
        }
        self.remove(id, future)?;
        let new_id = self.add_transaction(draft)?;
        if draft.rule.is_some() {
            self.generate_new_transaction_series(new_id, through)?;
        }
        Ok(new_id)
    }

    pub fn convert_transaction_to_task(
        &mut self,
        id: Id,
        draft: &Draft,
        future: bool,
        through: Date,
    ) -> Result<Id> {
        draft.validate()?;
        if !self.transactions.contains_key(&id) {
            return Err("Transaction no longer exists.".into());
        }
        self.remove_transaction(id, future)?;
        let new_id = self.add(draft)?;
        if draft.rule.is_some() {
            self.generate_new_series(new_id, through, false)?;
        }
        Ok(new_id)
    }

    pub fn add_event(&mut self, draft: &EventDraft) -> Result<Id> {
        draft.validate()?;
        let id = self.id()?;
        let end = draft.normalized_end();
        if let Some(rule) = &draft.rule {
            self.event_series.insert(
                id,
                EventSeries {
                    id,
                    title: draft.title.trim().into(),
                    notes: draft.notes.clone(),
                    start: draft.start,
                    span_days_extra: draft.span_days_extra(),
                    start_time: draft.start_time,
                    end_time: draft.end_time,
                    timezone: draft.timezone.clone(),
                    location: draft.location.clone(),
                    url: draft.url.clone(),
                    ics_uid: draft.ics_uid.clone(),
                    color: draft.color,
                    rule: rule.clone(),
                    next_index: 0,
                    stopped_before: None,
                    excluded: BTreeSet::new(),
                },
            );
        } else {
            self.events.insert(
                id,
                Event {
                    id,
                    title: draft.title.trim().into(),
                    notes: draft.notes.clone(),
                    start: draft.start,
                    end,
                    start_time: draft.start_time,
                    end_time: draft.end_time,
                    timezone: draft.timezone.clone(),
                    location: draft.location.clone(),
                    url: draft.url.clone(),
                    ics_uid: draft.ics_uid.clone(),
                    color: draft.color,
                    occurrence: None,
                },
            );
        }
        Ok(id)
    }

    pub(crate) fn generate_new_event_series(&mut self, id: Id, through: Date) -> Result<()> {
        let Some(series) = self.event_series.get_mut(&id) else {
            return Ok(());
        };
        let through = series
            .rule
            .at(series.start, 0)
            .map_or(through, |first| through.max(first));
        while let Some(event) = series.next_event(through, &mut self.next_id)? {
            self.events.insert(event.id, event);
        }
        Ok(())
    }

    pub fn edit_event(
        &mut self,
        id: Id,
        draft: &EventDraft,
        future: bool,
        through: Date,
    ) -> Result<()> {
        self.edit_event_with_replacement(id, draft, future, through)
            .map(|_| ())
    }

    pub(crate) fn edit_event_with_replacement(
        &mut self,
        id: Id,
        draft: &EventDraft,
        future: bool,
        through: Date,
    ) -> Result<Option<Id>> {
        draft.validate()?;
        let end = draft.normalized_end();
        let occurrence = {
            let e = self
                .events
                .get_mut(&id)
                .ok_or("Event no longer exists.")?;
            match (&mut e.occurrence, future, &draft.rule) {
                (Some(o), false, _) => {
                    e.title = draft.title.trim().into();
                    e.notes = draft.notes.clone();
                    e.start = draft.start;
                    e.end = end;
                    e.start_time = draft.start_time;
                    e.end_time = draft.end_time;
                    e.timezone = draft.timezone.clone();
                    e.location = draft.location.clone();
                    e.url = draft.url.clone();
                    e.color = draft.color;
                    o.modified = true;
                    return Ok(None);
                }
                (None, _, None) => {
                    e.title = draft.title.trim().into();
                    e.notes = draft.notes.clone();
                    e.start = draft.start;
                    e.end = end;
                    e.start_time = draft.start_time;
                    e.end_time = draft.end_time;
                    e.timezone = draft.timezone.clone();
                    e.location = draft.location.clone();
                    e.url = draft.url.clone();
                    e.color = draft.color;
                    return Ok(None);
                }
                (occ, _, _) => occ.clone(),
            }
        };
        if let Some(o) = occurrence {
            let protected: Vec<_> = self
                .events
                .values()
                .filter(|e| {
                    e.occurrence
                        .as_ref()
                        .is_some_and(|x| x.series == o.series && x.index > o.index && x.modified)
                })
                .map(|e| e.id)
                .collect();
            self.remove_event(id, true)?;
            let replacement = self.add_event(draft)?;
            if draft.rule.is_some() {
                for eid in protected {
                    if let Some(e) = self.events.get_mut(&eid)
                        && let Some(previous) = e.occurrence.as_mut()
                    {
                        previous.series = replacement;
                        previous.index -= o.index;
                        previous.modified = true;
                        if let Some(series) = self.event_series.get_mut(&replacement) {
                            series.excluded.insert(previous.index);
                        }
                    }
                }
                self.generate_new_event_series(replacement, through)?;
            }
            return Ok(Some(replacement));
        }
        self.events.remove(&id);
        let series = self.add_event(draft)?;
        self.generate_new_event_series(series, through)?;
        Ok(Some(series))
    }

    pub fn remove_event(&mut self, id: Id, future: bool) -> Result<()> {
        let occurrence = self
            .events
            .get(&id)
            .ok_or("Event no longer exists.")?
            .occurrence
            .clone();
        if future && let Some(o) = occurrence {
            let s = self
                .event_series
                .get_mut(&o.series)
                .ok_or("Missing recurring schedule.")?;
            s.stopped_before = Some(s.stopped_before.unwrap_or(u32::MAX).min(o.index));
            self.events.retain(|eid, e| {
                *eid != id
                    && (!e
                        .occurrence
                        .as_ref()
                        .is_some_and(|x| x.series == o.series && x.index >= o.index)
                        || e.occurrence.as_ref().is_some_and(|x| x.modified))
            });
        } else {
            self.events.remove(&id);
        }
        Ok(())
    }

    pub fn add_reminder(&mut self, draft: &ReminderDraft) -> Result<Id> {
        draft.validate()?;
        let id = self.id()?;
        if let Some(rule) = &draft.rule {
            self.reminder_series.insert(
                id,
                ReminderSeries {
                    id,
                    title: draft.title.trim().into(),
                    notes: draft.notes.clone(),
                    start: draft.date,
                    time: draft.time,
                    timezone: draft.timezone.clone(),
                    location: draft.location.clone(),
                    url: draft.url.clone(),
                    rule: rule.clone(),
                    next_index: 0,
                    stopped_before: None,
                    excluded: BTreeSet::new(),
                },
            );
        } else {
            self.reminders.insert(
                id,
                Reminder {
                    id,
                    title: draft.title.trim().into(),
                    notes: draft.notes.clone(),
                    date: draft.date,
                    time: draft.time,
                    timezone: draft.timezone.clone(),
                    location: draft.location.clone(),
                    url: draft.url.clone(),
                    occurrence: None,
                },
            );
        }
        Ok(id)
    }

    pub(crate) fn generate_new_reminder_series(&mut self, id: Id, through: Date) -> Result<()> {
        let Some(series) = self.reminder_series.get_mut(&id) else {
            return Ok(());
        };
        let through = series
            .rule
            .at(series.start, 0)
            .map_or(through, |first| through.max(first));
        while let Some(reminder) = series.next_reminder(through, &mut self.next_id)? {
            self.reminders.insert(reminder.id, reminder);
        }
        Ok(())
    }

    pub fn edit_reminder(
        &mut self,
        id: Id,
        draft: &ReminderDraft,
        future: bool,
        through: Date,
    ) -> Result<()> {
        self.edit_reminder_with_replacement(id, draft, future, through)
            .map(|_| ())
    }

    pub(crate) fn edit_reminder_with_replacement(
        &mut self,
        id: Id,
        draft: &ReminderDraft,
        future: bool,
        through: Date,
    ) -> Result<Option<Id>> {
        draft.validate()?;
        let occurrence = {
            let r = self
                .reminders
                .get_mut(&id)
                .ok_or("Reminder no longer exists.")?;
            match (&mut r.occurrence, future, &draft.rule) {
                (Some(o), false, _) => {
                    r.title = draft.title.trim().into();
                    r.notes = draft.notes.clone();
                    r.date = draft.date;
                    r.time = draft.time;
                    r.timezone = draft.timezone.clone();
                    r.location = draft.location.clone();
                    r.url = draft.url.clone();
                    o.modified = true;
                    return Ok(None);
                }
                (None, _, None) => {
                    r.title = draft.title.trim().into();
                    r.notes = draft.notes.clone();
                    r.date = draft.date;
                    r.time = draft.time;
                    r.timezone = draft.timezone.clone();
                    r.location = draft.location.clone();
                    r.url = draft.url.clone();
                    return Ok(None);
                }
                (occ, _, _) => occ.clone(),
            }
        };
        if let Some(o) = occurrence {
            let protected: Vec<_> = self
                .reminders
                .values()
                .filter(|r| {
                    r.occurrence
                        .as_ref()
                        .is_some_and(|x| x.series == o.series && x.index > o.index && x.modified)
                })
                .map(|r| r.id)
                .collect();
            self.remove_reminder(id, true)?;
            let replacement = self.add_reminder(draft)?;
            if draft.rule.is_some() {
                for rid in protected {
                    if let Some(r) = self.reminders.get_mut(&rid)
                        && let Some(previous) = r.occurrence.as_mut()
                    {
                        previous.series = replacement;
                        previous.index -= o.index;
                        previous.modified = true;
                        if let Some(series) = self.reminder_series.get_mut(&replacement) {
                            series.excluded.insert(previous.index);
                        }
                    }
                }
                self.generate_new_reminder_series(replacement, through)?;
            }
            return Ok(Some(replacement));
        }
        self.reminders.remove(&id);
        let series = self.add_reminder(draft)?;
        self.generate_new_reminder_series(series, through)?;
        Ok(Some(series))
    }

    pub fn remove_reminder(&mut self, id: Id, future: bool) -> Result<()> {
        let occurrence = self
            .reminders
            .get(&id)
            .ok_or("Reminder no longer exists.")?
            .occurrence
            .clone();
        if future && let Some(o) = occurrence {
            let s = self
                .reminder_series
                .get_mut(&o.series)
                .ok_or("Missing recurring schedule.")?;
            s.stopped_before = Some(s.stopped_before.unwrap_or(u32::MAX).min(o.index));
            self.reminders.retain(|rid, r| {
                *rid != id
                    && (!r
                        .occurrence
                        .as_ref()
                        .is_some_and(|x| x.series == o.series && x.index >= o.index)
                        || r.occurrence.as_ref().is_some_and(|x| x.modified))
            });
        } else {
            self.reminders.remove(&id);
        }
        Ok(())
    }

    pub fn convert_task_to_event(
        &mut self,
        id: Id,
        draft: &EventDraft,
        future: bool,
        through: Date,
    ) -> Result<Id> {
        draft.validate()?;
        if !self.tasks.contains_key(&id) {
            return Err("Task no longer exists.".into());
        }
        self.remove(id, future)?;
        let new_id = self.add_event(draft)?;
        if draft.rule.is_some() {
            self.generate_new_event_series(new_id, through)?;
        }
        Ok(new_id)
    }

    pub fn convert_event_to_task(
        &mut self,
        id: Id,
        draft: &Draft,
        future: bool,
        through: Date,
    ) -> Result<Id> {
        draft.validate()?;
        if !self.events.contains_key(&id) {
            return Err("Event no longer exists.".into());
        }
        self.remove_event(id, future)?;
        let new_id = self.add(draft)?;
        if draft.rule.is_some() {
            self.generate_new_series(new_id, through, false)?;
        }
        Ok(new_id)
    }
}

pub(crate) fn overdue_position(
    ids: &[Id],
    store: &Store,
    task: &Task,
) -> std::result::Result<usize, usize> {
    ids.binary_search_by(|id| {
        let other = &store.tasks[id];
        other
            .priority
            .cmp(&task.priority)
            .then_with(|| other.due.cmp(&task.due))
            .then_with(|| other.title.to_lowercase().cmp(&task.title.to_lowercase()))
            .then_with(|| other.id.cmp(&task.id))
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DayItem {
    Event(Id),
    Reminder(Id),
    Task(Id),
}

pub fn sort_day_items(items: &mut [DayItem], store: &Store, date: Date) {
    items.sort_by_key(|item| match *item {
        DayItem::Event(id) => {
            let e = &store.events[&id];
            let span = e.day_time_span(date);
            let start_min = span.map(|(s, _)| s);
            let end_min = span.and_then(|(_, end)| end).unwrap_or(u16::MAX);
            (
                start_min,
                0u8,
                end_min,
                0u32,
                e.start,
                e.end_date(),
                e.title.to_lowercase(),
                e.id,
            )
        }
        DayItem::Reminder(id) => {
            let r = &store.reminders[&id];
            let (_, t) = r.effective_local_date_time();
            let start_min = t.map(|tm| (tm.hour() * 60 + tm.minute()) as u16);
            (
                start_min,
                1u8,
                u16::MAX,
                0u32,
                Date::MIN,
                Date::MIN,
                r.title.to_lowercase(),
                r.id,
            )
        }
        DayItem::Task(id) => {
            let t = &store.tasks[&id];
            let start_min = t
                .effective_local_time()
                .map(|tm| (tm.hour() * 60 + tm.minute()) as u16);
            (
                start_min,
                2u8,
                u16::MAX,
                t.priority,
                t.due.unwrap_or(Date::MAX),
                Date::MIN,
                t.title.to_lowercase(),
                t.id,
            )
        }
    });
}

#[derive(Clone, Debug, Default)]
pub struct Index {
    pub dates: BTreeMap<Date, Vec<Id>>,
    pub event_dates: BTreeMap<Date, Vec<Id>>,
    pub reminder_dates: BTreeMap<Date, Vec<Id>>,
    pub day_items: BTreeMap<Date, Vec<DayItem>>,
    pub counts: BTreeMap<Date, usize>,
    pub undated: Vec<Id>,
    pub unfinished_undated: usize,
    pub overdue: Vec<Id>,
    pub unfinished: usize,
}
impl Index {
    pub(crate) fn after_toggle(&self, store: &Store, id: Id, today: Date) -> Self {
        let mut out = self.clone();
        let Some(task) = store.tasks.get(&id) else {
            return out;
        };
        if task.done {
            out.unfinished = out.unfinished.saturating_sub(1);
        } else {
            out.unfinished += 1;
        }
        if let Some(date) = task.due {
            if task.done {
                if let std::collections::btree_map::Entry::Occupied(mut entry) =
                    out.counts.entry(date)
                {
                    if *entry.get() <= 1 {
                        entry.remove();
                    } else {
                        *entry.get_mut() -= 1;
                    }
                }
            } else {
                *out.counts.entry(date).or_default() += 1;
            }
            if date < today {
                match overdue_position(&out.overdue, store, task) {
                    Ok(pos) if task.done => {
                        out.overdue.remove(pos);
                    }
                    Err(pos) if !task.done => {
                        out.overdue.insert(pos, id);
                    }
                    _ => {}
                }
            }
        } else if task.done {
            out.unfinished_undated = out.unfinished_undated.saturating_sub(1);
        } else {
            out.unfinished_undated += 1;
        }
        out
    }
    pub fn new(store: &Store, today: Date) -> Self {
        let mut out = Self::default();
        let mut sorted: Vec<_> = store
            .tasks
            .values()
            .map(|t| (t, t.title.to_lowercase()))
            .collect();
        sorted.sort_by(|(a, at), (b, bt)| {
            (a.priority, a.due.unwrap_or(Date::MAX), at, a.id).cmp(&(
                b.priority,
                b.due.unwrap_or(Date::MAX),
                bt,
                b.id,
            ))
        });
        for (t, _) in sorted {
            if !t.done {
                out.unfinished += 1;
            }
            if let Some(d) = t.due {
                out.dates.entry(d).or_default().push(t.id);
                if !t.done {
                    *out.counts.entry(d).or_default() += 1;
                    if d < today {
                        out.overdue.push(t.id);
                    }
                }
            } else {
                out.undated.push(t.id);
                out.unfinished_undated += usize::from(!t.done);
            }
        }
        let mut sorted_events: Vec<_> = store
            .events
            .values()
            .map(|e| (e, e.title.to_lowercase()))
            .collect();
        sorted_events.sort_by(|(a, at), (b, bt)| {
            (a.start, a.end_date(), at, a.id).cmp(&(b.start, b.end_date(), bt, b.id))
        });
        for (e, _) in sorted_events {
            let mut d = e.start;
            let end = e.end_date();
            while d <= end {
                out.event_dates.entry(d).or_default().push(e.id);
                let Some(next) = d.succ_opt() else {
                    break;
                };
                d = next;
            }
        }
        let mut sorted_reminders: Vec<_> = store
            .reminders
            .values()
            .map(|r| {
                let (d, t) = r.effective_local_date_time();
                (r, d, t, r.title.to_lowercase())
            })
            .collect();
        sorted_reminders.sort_by(|(a, ad, at, atitle), (b, bd, bt, btitle)| {
            (ad, at, atitle, a.id).cmp(&(bd, bt, btitle, b.id))
        });
        for (r, d, _, _) in sorted_reminders {
            out.reminder_dates.entry(d).or_default().push(r.id);
        }
        for (&date, ids) in &mut out.event_dates {
            ids.sort_by_key(|id| {
                let e = &store.events[id];
                let span = e.day_time_span(date);
                let start_min = span.map(|(s, _)| s);
                let end_min = span.and_then(|(_, end)| end).unwrap_or(u16::MAX);
                (
                    start_min,
                    end_min,
                    e.start,
                    e.end_date(),
                    e.title.to_lowercase(),
                    e.id,
                )
            });
        }
        let mut all_dates = BTreeSet::new();
        all_dates.extend(out.dates.keys().copied());
        all_dates.extend(out.event_dates.keys().copied());
        all_dates.extend(out.reminder_dates.keys().copied());
        for date in all_dates {
            let events = out.event_dates.get(&date).map(Vec::as_slice).unwrap_or(&[]);
            let reminders = out
                .reminder_dates
                .get(&date)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let tasks = out.dates.get(&date).map(Vec::as_slice).unwrap_or(&[]);
            let mut items = Vec::with_capacity(events.len() + reminders.len() + tasks.len());
            items.extend(events.iter().copied().map(DayItem::Event));
            items.extend(reminders.iter().copied().map(DayItem::Reminder));
            items.extend(tasks.iter().copied().map(DayItem::Task));
            sort_day_items(&mut items, store, date);
            out.day_items.insert(date, items);
        }
        out
    }
    pub fn day_items_on(&self, date: Date) -> &[DayItem] {
        self.day_items
            .get(&date)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
    pub fn on(&self, date: Date) -> &[Id] {
        self.dates.get(&date).map(Vec::as_slice).unwrap_or_default()
    }
    pub fn events_on(&self, date: Date) -> &[Id] {
        self.event_dates
            .get(&date)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
    pub fn reminders_on(&self, date: Date) -> &[Id] {
        self.reminder_dates
            .get(&date)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
    pub fn has_events_on(&self, date: Date) -> bool {
        !self.events_on(date).is_empty()
    }
    pub fn has_active_reminders_on(
        &self,
        store: &Store,
        date: Date,
        now_date: Date,
        now_time: Time,
    ) -> bool {
        self.reminders_on(date).iter().any(|id| {
            store
                .reminders
                .get(id)
                .is_some_and(|r| !r.is_auto_completed(now_date, now_time))
        })
    }
    pub fn later_reminders(&self, store: &Store, today: Date, now_time: Time) -> Vec<Id> {
        let mut seen_series = BTreeSet::new();
        for id in self.reminders_on(today) {
            if let Some(r) = store.reminders.get(id)
                && !r.is_auto_completed(today, now_time)
                && let Some(o) = &r.occurrence
            {
                seen_series.insert(o.series);
            }
        }
        self.reminder_dates
            .range(today.succ_opt().unwrap_or(Date::MAX)..)
            .flat_map(|(_, ids)| ids.iter().copied())
            .filter(|id| {
                let r = &store.reminders[id];
                if let Some(o) = &r.occurrence
                    && !seen_series.insert(o.series)
                {
                    return false;
                }
                true
            })
            .collect()
    }
    pub fn event_colors_on(&self, store: &Store, date: Date) -> Vec<EventColor> {
        let mut colors = Vec::new();
        for id in self.events_on(date) {
            if let Some(event) = store.events.get(id)
                && !colors.contains(&event.color)
            {
                colors.push(event.color);
                if colors.len() == 3 {
                    break;
                }
            }
        }
        colors
    }
    pub fn later_events(&self, store: &Store, today: Date) -> Vec<Id> {
        let mut seen_series = BTreeSet::new();
        for id in self.events_on(today) {
            if let Some(o) = &store.events[id].occurrence {
                seen_series.insert(o.series);
            }
        }
        let mut seen_events = BTreeSet::new();
        self.event_dates
            .range(today.succ_opt().unwrap_or(Date::MAX)..)
            .flat_map(|(&date, ids)| ids.iter().map(move |&id| (date, id)))
            .filter_map(|(date, id)| {
                let e = &store.events[&id];
                if e.start != date || !seen_events.insert(id) {
                    return None;
                }
                if let Some(o) = &e.occurrence
                    && !seen_series.insert(o.series)
                {
                    return None;
                }
                Some(id)
            })
            .collect()
    }
    pub fn later(&self, store: &Store, today: Date) -> Vec<Id> {
        self.later_with(store, today, |task| task.done)
    }
    pub(crate) fn later_with(
        &self,
        store: &Store,
        today: Date,
        done: impl Fn(&Task) -> bool,
    ) -> Vec<Id> {
        let mut seen = BTreeSet::new();
        self.dates
            .range(today..)
            .flat_map(|(_, ids)| ids)
            .filter(|id| {
                let t = &store.tasks[id];
                if let Some(o) = &t.occurrence
                    && (done(t) || !seen.insert(o.series))
                {
                    return false;
                }
                t.due.is_some_and(|d| d > today)
            })
            .copied()
            .collect()
    }
}
