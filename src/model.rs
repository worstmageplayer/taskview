use chrono::{Datelike, Duration, Local, NaiveDate, NaiveTime, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

pub(crate) fn cmp_lowercase(a: &str, b: &str) -> std::cmp::Ordering {
    if a.is_ascii() && b.is_ascii() {
        a.bytes()
            .map(|c| c.to_ascii_lowercase())
            .cmp(b.bytes().map(|c| c.to_ascii_lowercase()))
    } else {
        a.to_lowercase().cmp(&b.to_lowercase())
    }
}

pub type Date = NaiveDate;
pub type Time = NaiveTime;
pub type Id = u64;
pub type Result<T> = std::result::Result<T, String>;

pub fn parse_time(raw: &str) -> Result<Time> {
    const INVALID_TIME: &str = "Enter a valid time (for example 09:30, 17:00, or 2:30pm).";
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
        return Err(INVALID_TIME.into());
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
        return Err(INVALID_TIME.into());
    }
    let hour12: u32 = hour_str.parse().map_err(|_| INVALID_TIME.to_owned())?;
    let minute: u32 = minute_str.parse().map_err(|_| INVALID_TIME.to_owned())?;
    if !(1..=12).contains(&hour12) || minute >= 60 {
        return Err(INVALID_TIME.into());
    }
    let hour24 = match (hour12, is_pm) {
        (12, false) => 0,
        (12, true) => 12,
        (h, false) => h,
        (h, true) => h + 12,
    };
    NaiveTime::from_hms_opt(hour24, minute, 0).ok_or_else(|| INVALID_TIME.into())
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
    format_event_time_label(due_time, None, tzid)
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

    pub(crate) fn for_each_occurrence_from(
        &self,
        start: Date,
        from_index: u32,
        stopped_before: Option<u32>,
        through: Date,
        mut on_occurrence: impl FnMut(u32, Date) -> Result<bool>,
    ) -> Result<()> {
        if self.interval == 0
            || matches!(self.ending, Ending::Weeks(0))
            || (matches!(self.ending, Ending::Weeks(_))
                && !matches!(self.frequency, Frequency::Weeks { .. }))
        {
            return Ok(());
        }
        let max_index = match (self.ending.clone(), stopped_before) {
            (Ending::Count(c), Some(s)) => c.min(s),
            (Ending::Count(c), None) => c,
            (_, Some(s)) => s,
            (_, None) => u32::MAX,
        };
        if from_index >= max_index {
            return Ok(());
        }
        if let Frequency::RRule { rrule, exdates } = &self.frequency {
            let Some(set) = parse_rrule_set(start, rrule, exdates) else {
                return Ok(());
            };
            let max_count = max_index.min(u16::MAX as u32) as usize;
            for (idx, dt) in set.into_iter().take(max_count).enumerate().skip(from_index as usize) {
                let date = dt.with_timezone(&Utc).date_naive();
                if !(1..=9999).contains(&date.year())
                    || matches!(self.ending, Ending::Until(end) if date > end)
                    || date > through
                {
                    break;
                }
                if !on_occurrence(idx as u32, date)? {
                    break;
                }
            }
            return Ok(());
        }
        let mut index = from_index;
        while index < max_index {
            let Some(date) = self.at(start, index) else {
                break;
            };
            if date > through {
                break;
            }
            if !on_occurrence(index, date)? {
                break;
            }
            let Some(next) = index.checked_add(1) else {
                break;
            };
            index = next;
        }
        Ok(())
    }
}

fn parse_rrule_set(start: Date, rrule_str: &str, exdates: &[Date]) -> Option<rrule::RRuleSet> {
    let dtstart = start.format("%Y%m%dT000000Z");
    let cleaned = rrule_str.trim().trim_start_matches("RRULE:");
    let mut spec = format!("DTSTART:{dtstart}\nRRULE:{cleaned}");
    for ex in exdates {
        spec.push_str(&format!("\nEXDATE:{}", ex.format("%Y%m%dT000000Z")));
    }
    spec.parse().ok()
}

pub fn rrule_occurrence_at(
    start: Date,
    rrule_str: &str,
    exdates: &[Date],
    index: u32,
) -> Option<Date> {
    let set = parse_rrule_set(start, rrule_str, exdates)?;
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
    const INVALID_AMOUNT: &str = "Enter a valid dollar amount (for example 1800 or 12.50).";
    const AMOUNT_TOO_LARGE: &str = "Amount is too large.";
    let mut parts = raw.split('.');
    let whole_str = parts.next().unwrap_or("");
    let frac_str = parts.next();
    if parts.next().is_some() {
        return Err(INVALID_AMOUNT.into());
    }
    if (whole_str.is_empty() && frac_str.is_none_or(str::is_empty))
        || !whole_str.chars().all(|c| c.is_ascii_digit())
    {
        return Err(INVALID_AMOUNT.into());
    }
    let dollars: u64 = if whole_str.is_empty() {
        0
    } else {
        whole_str
            .parse()
            .map_err(|_| AMOUNT_TOO_LARGE.to_owned())?
    };
    let frac: u64 = match frac_str {
        None | Some("") => 0,
        Some(f) if f.len() > 2 || !f.chars().all(|c| c.is_ascii_digit()) => {
            return Err("Enter at most 2 decimal places.".into());
        }
        Some(f) if f.len() == 1 => f
            .parse::<u64>()
            .map_err(|_| INVALID_AMOUNT.to_owned())?
            .saturating_mul(10),
        Some(f) => f.parse::<u64>().map_err(|_| INVALID_AMOUNT.to_owned())?,
    };
    let cents = dollars
        .checked_mul(100)
        .and_then(|v| v.checked_add(frac))
        .ok_or_else(|| AMOUNT_TOO_LARGE.to_owned())?;
    if cents > MAX_FINANCE_CENTS {
        return Err(AMOUNT_TOO_LARGE.into());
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

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum BudgetCadence {
    Weekly,
    Fortnightly,
    Monthly,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum BudgetTarget {
    Overall,
    Category(String),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Budget {
    pub id: Id,
    pub target: BudgetTarget,
    pub cents: u64,
    pub cadence: BudgetCadence,
    #[serde(default)]
    pub rollover: bool,
    pub start_date: Date,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BudgetDraft {
    pub target: BudgetTarget,
    pub cents: u64,
    pub cadence: BudgetCadence,
    pub rollover: bool,
    pub start_date: Date,
}

impl BudgetDraft {
    pub fn normalized(&self) -> Self {
        let target = match &self.target {
            BudgetTarget::Overall => BudgetTarget::Overall,
            BudgetTarget::Category(s) => BudgetTarget::Category(s.trim().to_owned()),
        };
        Self {
            target,
            cents: self.cents,
            cadence: self.cadence,
            rollover: self.rollover,
            start_date: self.start_date,
        }
    }

    pub fn validate(&self) -> Result<()> {
        validate_budget_fields(&self.target, self.cents, self.start_date, false)
    }
}

fn validate_budget_fields(
    target: &BudgetTarget,
    cents: u64,
    start_date: Date,
    require_trimmed: bool,
) -> Result<()> {
    if cents == 0 {
        return Err("Amount must be greater than $0.".into());
    }
    if cents > MAX_FINANCE_CENTS {
        return Err("Amount is too large.".into());
    }
    if !(1..=9999).contains(&start_date.year()) {
        return Err("Choose a date between years 1 and 9999.".into());
    }
    if let BudgetTarget::Category(cat) = target {
        if cat.trim().is_empty() {
            return Err("Category cannot be blank.".into());
        }
        if require_trimmed && cat.trim() != cat {
            return Err("Budget category must be trimmed.".into());
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum PayCycleSource {
    TransactionSeries(Id),
    TaskSeries(Id),
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum OverviewPeriodKind {
    #[default]
    Week,
    Fortnight,
    Month,
    PayCycle,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FinancePrefs {
    #[serde(default)]
    pub overview_period: OverviewPeriodKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pay_cycle_source: Option<PayCycleSource>,
}

impl FinancePrefs {
    pub fn is_default(&self) -> bool {
        self.overview_period == OverviewPeriodKind::default() && self.pay_cycle_source.is_none()
    }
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
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub budgets: BTreeMap<Id, Budget>,
    #[serde(default, skip_serializing_if = "FinancePrefs::is_default")]
    pub finance_prefs: FinancePrefs,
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
            budgets: BTreeMap::new(),
            finance_prefs: FinancePrefs::default(),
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
impl Default for Draft {
    fn default() -> Self {
        Self {
            title: String::new(),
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
        }
    }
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
fn alloc_id(next_id: &mut Id) -> Result<Id> {
    let id = *next_id;
    *next_id = next_id.checked_add(1).ok_or("Task IDs are exhausted.")?;
    Ok(id)
}

trait RecurringItem {
    fn id(&self) -> Id;
    fn occurrence(&self) -> Option<&Occurrence>;
    fn occurrence_mut(&mut self) -> Option<&mut Occurrence>;
    fn is_done(&self) -> bool {
        false
    }
    fn set_done(&mut self, _done: bool) {}
    fn is_protected(&self) -> bool {
        self.occurrence().is_some_and(|o| o.modified)
    }
}

trait RecurringSeries: Sized {
    type Item: RecurringItem;
    type Draft;

    const MISSING_ERR: &'static str;

    fn id(&self) -> Id;
    fn start(&self) -> Date;
    fn rule(&self) -> &Rule;
    fn next_index(&self) -> u32;
    fn next_index_mut(&mut self) -> &mut u32;
    fn stopped_before(&self) -> Option<u32>;
    fn stopped_before_mut(&mut self) -> &mut Option<u32>;
    fn excluded(&self) -> &BTreeSet<u32>;
    fn excluded_mut(&mut self) -> &mut BTreeSet<u32>;

    fn materialize(&self, id: Id, date: Date, occurrence: Occurrence) -> Self::Item;
    fn validate_draft(draft: &Self::Draft) -> Result<()>;
    fn draft_has_rule(draft: &Self::Draft) -> bool;
    fn apply_draft(item: &mut Self::Item, draft: &Self::Draft);
    fn insert_draft(
        items: &mut BTreeMap<Id, Self::Item>,
        series_map: &mut BTreeMap<Id, Self>,
        next_id: &mut Id,
        draft: &Self::Draft,
    ) -> Result<Id>;

    fn needs_ensure(&self, through: Date) -> bool {
        self.stopped_before()
            .is_none_or(|n| self.next_index() < n)
            && self
                .rule()
                .at(self.start(), self.next_index())
                .is_some_and(|d| d <= through)
    }

    fn next_item(&mut self, through: Date, next_id: &mut Id) -> Result<Option<Self::Item>> {
        while self
            .stopped_before()
            .is_none_or(|stop| self.next_index() < stop)
        {
            let index = self.next_index();
            let Some(date) = self.rule().at(self.start(), index) else {
                return Ok(None);
            };
            if date > through {
                break;
            }
            if !self.excluded().contains(&index) {
                let id = alloc_id(next_id)?;
                *self.next_index_mut() += 1;
                let occurrence = Occurrence {
                    series: self.id(),
                    index,
                    original: date,
                    modified: false,
                };
                return Ok(Some(self.materialize(id, date, occurrence)));
            }
            *self.next_index_mut() += 1;
        }
        Ok(None)
    }
}

macro_rules! impl_recurring_item {
    ($ty:ty) => {
        impl RecurringItem for $ty {
            fn id(&self) -> Id {
                self.id
            }
            fn occurrence(&self) -> Option<&Occurrence> {
                self.occurrence.as_ref()
            }
            fn occurrence_mut(&mut self) -> Option<&mut Occurrence> {
                self.occurrence.as_mut()
            }
        }
    };
}

macro_rules! impl_series_fields {
    () => {
        fn id(&self) -> Id {
            self.id
        }
        fn start(&self) -> Date {
            self.start
        }
        fn rule(&self) -> &Rule {
            &self.rule
        }
        fn next_index(&self) -> u32 {
            self.next_index
        }
        fn next_index_mut(&mut self) -> &mut u32 {
            &mut self.next_index
        }
        fn stopped_before(&self) -> Option<u32> {
            self.stopped_before
        }
        fn stopped_before_mut(&mut self) -> &mut Option<u32> {
            &mut self.stopped_before
        }
        fn excluded(&self) -> &BTreeSet<u32> {
            &self.excluded
        }
        fn excluded_mut(&mut self) -> &mut BTreeSet<u32> {
            &mut self.excluded
        }
    };
}

impl RecurringItem for Task {
    fn id(&self) -> Id {
        self.id
    }
    fn occurrence(&self) -> Option<&Occurrence> {
        self.occurrence.as_ref()
    }
    fn occurrence_mut(&mut self) -> Option<&mut Occurrence> {
        self.occurrence.as_mut()
    }
    fn is_done(&self) -> bool {
        self.done
    }
    fn set_done(&mut self, done: bool) {
        self.done = done;
    }
    fn is_protected(&self) -> bool {
        self.done || self.occurrence.as_ref().is_some_and(|o| o.modified)
    }
}

impl_recurring_item!(Event);
impl_recurring_item!(Reminder);
impl_recurring_item!(Transaction);

impl RecurringSeries for Series {
    type Item = Task;
    type Draft = Draft;
    const MISSING_ERR: &'static str = "Task no longer exists.";
    impl_series_fields!();
    fn materialize(&self, id: Id, date: Date, occurrence: Occurrence) -> Task {
        Task {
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
            occurrence: Some(occurrence),
            finance: self.finance.clone(),
        }
    }
    fn validate_draft(draft: &Draft) -> Result<()> {
        draft.validate()
    }
    fn draft_has_rule(draft: &Draft) -> bool {
        draft.rule.is_some()
    }
    fn apply_draft(t: &mut Task, draft: &Draft) {
        t.title = draft.title.trim().into();
        t.notes = draft.notes.clone();
        t.due = draft.due;
        t.due_time = draft.due_time;
        t.timezone = draft.timezone.clone();
        t.location = draft.location.clone();
        t.url = draft.url.clone();
        t.priority = draft.priority;
        t.finance = draft.finance.as_ref().map(FinanceEntry::normalized);
    }
    fn insert_draft(
        items: &mut BTreeMap<Id, Task>,
        series_map: &mut BTreeMap<Id, Self>,
        next_id: &mut Id,
        draft: &Draft,
    ) -> Result<Id> {
        draft.validate()?;
        let id = alloc_id(next_id)?;
        let finance = draft.finance.as_ref().map(FinanceEntry::normalized);
        if let Some(rule) = &draft.rule {
            let start = draft.due.ok_or("Recurring tasks need a start date.")?;
            series_map.insert(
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
            items.insert(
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
}

impl RecurringSeries for EventSeries {
    type Item = Event;
    type Draft = EventDraft;
    const MISSING_ERR: &'static str = "Event no longer exists.";
    impl_series_fields!();
    fn materialize(&self, id: Id, date: Date, occurrence: Occurrence) -> Event {
        let end = (self.span_days_extra > 0)
            .then(|| {
                date.checked_add_signed(Duration::days(i64::from(self.span_days_extra)))
                    .filter(|d| (1..=9999).contains(&d.year()))
            })
            .flatten();
        Event {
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
            occurrence: Some(occurrence),
        }
    }
    fn validate_draft(draft: &EventDraft) -> Result<()> {
        draft.validate()
    }
    fn draft_has_rule(draft: &EventDraft) -> bool {
        draft.rule.is_some()
    }
    fn apply_draft(e: &mut Event, draft: &EventDraft) {
        e.title = draft.title.trim().into();
        e.notes = draft.notes.clone();
        e.start = draft.start;
        e.end = draft.normalized_end();
        e.start_time = draft.start_time;
        e.end_time = draft.end_time;
        e.timezone = draft.timezone.clone();
        e.location = draft.location.clone();
        e.url = draft.url.clone();
        e.color = draft.color;
    }
    fn insert_draft(
        items: &mut BTreeMap<Id, Event>,
        series_map: &mut BTreeMap<Id, Self>,
        next_id: &mut Id,
        draft: &EventDraft,
    ) -> Result<Id> {
        draft.validate()?;
        let id = alloc_id(next_id)?;
        let end = draft.normalized_end();
        if let Some(rule) = &draft.rule {
            series_map.insert(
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
            items.insert(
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
}

impl RecurringSeries for ReminderSeries {
    type Item = Reminder;
    type Draft = ReminderDraft;
    const MISSING_ERR: &'static str = "Reminder no longer exists.";
    impl_series_fields!();
    fn materialize(&self, id: Id, date: Date, occurrence: Occurrence) -> Reminder {
        Reminder {
            id,
            title: self.title.clone(),
            notes: self.notes.clone(),
            date,
            time: self.time,
            timezone: self.timezone.clone(),
            location: self.location.clone(),
            url: self.url.clone(),
            occurrence: Some(occurrence),
        }
    }
    fn validate_draft(draft: &ReminderDraft) -> Result<()> {
        draft.validate()
    }
    fn draft_has_rule(draft: &ReminderDraft) -> bool {
        draft.rule.is_some()
    }
    fn apply_draft(r: &mut Reminder, draft: &ReminderDraft) {
        r.title = draft.title.trim().into();
        r.notes = draft.notes.clone();
        r.date = draft.date;
        r.time = draft.time;
        r.timezone = draft.timezone.clone();
        r.location = draft.location.clone();
        r.url = draft.url.clone();
    }
    fn insert_draft(
        items: &mut BTreeMap<Id, Reminder>,
        series_map: &mut BTreeMap<Id, Self>,
        next_id: &mut Id,
        draft: &ReminderDraft,
    ) -> Result<Id> {
        draft.validate()?;
        let id = alloc_id(next_id)?;
        if let Some(rule) = &draft.rule {
            series_map.insert(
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
            items.insert(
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
}

impl RecurringSeries for TransactionSeries {
    type Item = Transaction;
    type Draft = TransactionDraft;
    const MISSING_ERR: &'static str = "Transaction no longer exists.";
    impl_series_fields!();
    fn materialize(&self, id: Id, date: Date, occurrence: Occurrence) -> Transaction {
        Transaction {
            id,
            title: self.title.clone(),
            notes: self.notes.clone(),
            date,
            finance: self.finance.clone(),
            occurrence: Some(occurrence),
        }
    }
    fn validate_draft(draft: &TransactionDraft) -> Result<()> {
        draft.validate()
    }
    fn draft_has_rule(draft: &TransactionDraft) -> bool {
        draft.rule.is_some()
    }
    fn apply_draft(t: &mut Transaction, draft: &TransactionDraft) {
        t.title = draft.title.trim().into();
        t.notes = draft.notes.clone();
        t.date = draft.date;
        t.finance = draft.finance.normalized();
    }
    fn insert_draft(
        items: &mut BTreeMap<Id, Transaction>,
        series_map: &mut BTreeMap<Id, Self>,
        next_id: &mut Id,
        draft: &TransactionDraft,
    ) -> Result<Id> {
        draft.validate()?;
        let id = alloc_id(next_id)?;
        let finance = draft.finance.normalized();
        if let Some(rule) = &draft.rule {
            series_map.insert(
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
            items.insert(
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
}

fn validate_collection<S: RecurringSeries>(
    items: &BTreeMap<Id, S::Item>,
    series_map: &BTreeMap<Id, S>,
    next_id: Id,
    seen_ids: &mut HashSet<Id>,
    errs: (&str, &str, &str),
    validate_item: impl Fn(&S::Item) -> Result<()>,
    validate_series: impl Fn(&S) -> Result<()>,
) -> Result<()> {
    let mut check_id = |key: Id, item_id: Id, err: &str| -> Result<()> {
        if key != item_id || key >= next_id || !seen_ids.insert(key) {
            return Err(err.into());
        }
        Ok(())
    };
    let mut slots = HashSet::with_capacity(items.len().min(64));
    for (&id, item) in items {
        check_id(id, item.id(), errs.0)?;
        validate_item(item)?;
        if let Some(o) = item.occurrence()
            && (!series_map.contains_key(&o.series) || !slots.insert((o.series, o.index)))
        {
            return Err(errs.2.into());
        }
    }
    for (&id, series) in series_map {
        check_id(id, series.id(), errs.1)?;
        validate_series(series)?;
    }
    Ok(())
}

fn ensure_collection<S: RecurringSeries>(
    items: &mut BTreeMap<Id, S::Item>,
    series_map: &mut BTreeMap<Id, S>,
    next_id: &mut Id,
    through: Date,
) -> Result<bool> {
    let mut changed = false;
    for series in series_map.values_mut() {
        let start = series.start();
        let from_index = series.next_index();
        let stopped_before = series.stopped_before();
        let rule = series.rule().clone();
        let mut new_next_index = from_index;
        rule.for_each_occurrence_from(start, from_index, stopped_before, through, |index, date| {
            if !series.excluded().contains(&index) {
                let id = alloc_id(next_id)?;
                new_next_index = index + 1;
                let occurrence = Occurrence {
                    series: series.id(),
                    index,
                    original: date,
                    modified: false,
                };
                items.insert(id, series.materialize(id, date, occurrence));
            } else {
                new_next_index = index + 1;
            }
            Ok(true)
        })?;
        *series.next_index_mut() = new_next_index;
        changed |= from_index != new_next_index;
    }
    Ok(changed)
}

fn generate_series<S: RecurringSeries>(
    items: &mut BTreeMap<Id, S::Item>,
    series_map: &mut BTreeMap<Id, S>,
    next_id: &mut Id,
    id: Id,
    through: Date,
    first_done: bool,
) -> Result<()> {
    let Some(series) = series_map.get_mut(&id) else {
        return Ok(());
    };
    let start = series.start();
    let rule = series.rule().clone();
    let through = rule
        .at(start, 0)
        .map_or(through, |first| through.max(first));
    let from_index = series.next_index();
    let stopped_before = series.stopped_before();
    let mut new_next_index = from_index;
    rule.for_each_occurrence_from(start, from_index, stopped_before, through, |index, date| {
        if !series.excluded().contains(&index) {
            let item_id = alloc_id(next_id)?;
            new_next_index = index + 1;
            let occurrence = Occurrence {
                series: series.id(),
                index,
                original: date,
                modified: false,
            };
            let mut item = series.materialize(item_id, date, occurrence);
            if first_done && new_next_index == 1 {
                item.set_done(true);
            }
            items.insert(item_id, item);
        } else {
            new_next_index = index + 1;
        }
        Ok(true)
    })?;
    *series.next_index_mut() = new_next_index;
    Ok(())
}

fn ensure_next_collection<S: RecurringSeries>(
    items: &mut BTreeMap<Id, S::Item>,
    series_map: &mut BTreeMap<Id, S>,
    next_id: &mut Id,
    is_upcoming: impl Fn(&S::Item) -> bool,
) -> Result<bool> {
    if series_map.is_empty() {
        return Ok(false);
    }
    let available: BTreeSet<_> = items
        .values()
        .filter(|item| is_upcoming(item))
        .filter_map(|item| item.occurrence().map(|o| o.series))
        .collect();
    let mut changed = false;
    for series in series_map.values_mut().filter(|s| !available.contains(&s.id())) {
        let cursor = series.next_index();
        while let Some(item) = series.next_item(Date::MAX, next_id)? {
            let upcoming = is_upcoming(&item);
            items.insert(item.id(), item);
            if upcoming {
                break;
            }
        }
        changed |= cursor != series.next_index();
    }
    Ok(changed)
}

fn remove_from<S: RecurringSeries>(
    items: &mut BTreeMap<Id, S::Item>,
    series_map: &mut BTreeMap<Id, S>,
    id: Id,
    future: bool,
) -> Result<()> {
    let occurrence = items.get(&id).ok_or(S::MISSING_ERR)?.occurrence().cloned();
    if future && let Some(o) = occurrence {
        let s = series_map
            .get_mut(&o.series)
            .ok_or("Missing recurring schedule.")?;
        let stop = s.stopped_before_mut();
        *stop = Some(stop.unwrap_or(u32::MAX).min(o.index));
        items.retain(|iid, item| {
            *iid != id
                && (!item
                    .occurrence()
                    .is_some_and(|x| x.series == o.series && x.index >= o.index)
                    || item.is_protected())
        });
    } else {
        items.remove(&id);
    }
    Ok(())
}

fn edit_in<S: RecurringSeries>(
    items: &mut BTreeMap<Id, S::Item>,
    series_map: &mut BTreeMap<Id, S>,
    next_id: &mut Id,
    id: Id,
    draft: &S::Draft,
    future: bool,
    through: Date,
) -> Result<Option<Id>> {
    S::validate_draft(draft)?;
    let has_rule = S::draft_has_rule(draft);
    let (was_done, occurrence) = {
        let item = items.get_mut(&id).ok_or(S::MISSING_ERR)?;
        if matches!((item.occurrence(), future, has_rule), (Some(_), false, _) | (None, _, false)) {
            S::apply_draft(item, draft);
            if let Some(o) = item.occurrence_mut() {
                o.modified = true;
            }
            return Ok(None);
        }
        (item.is_done(), item.occurrence().cloned())
    };
    if let Some(o) = occurrence {
        let protected: Vec<_> = items
            .values()
            .filter(|item| {
                item.occurrence()
                    .is_some_and(|x| x.series == o.series && x.index > o.index)
                    && item.is_protected()
            })
            .map(RecurringItem::id)
            .collect();
        remove_from::<S>(items, series_map, id, true)?;
        let replacement = S::insert_draft(items, series_map, next_id, draft)?;
        if has_rule {
            for pid in protected {
                if let Some(item) = items.get_mut(&pid)
                    && let Some(previous) = item.occurrence_mut()
                {
                    previous.series = replacement;
                    previous.index -= o.index;
                    previous.modified = true;
                    if let Some(series) = series_map.get_mut(&replacement) {
                        series.excluded_mut().insert(previous.index);
                    }
                }
            }
            generate_series(items, series_map, next_id, replacement, through, was_done)?;
        } else if was_done && let Some(replaced) = items.get_mut(&replacement) {
            replaced.set_done(true);
        }
        return Ok(Some(replacement));
    }
    items.remove(&id);
    let series = S::insert_draft(items, series_map, next_id, draft)?;
    generate_series(items, series_map, next_id, series, through, was_done)?;
    Ok(Some(series))
}

impl Store {
    pub fn validate(&self) -> Result<()> {
        if self.version != 3 {
            return Err("Unsupported task file; choose a new JSON path.".into());
        }
        if self.next_id == 0 {
            return Err("Invalid next task ID.".into());
        }
        let total_ids = self.tasks.len()
            + self.series.len()
            + self.events.len()
            + self.event_series.len()
            + self.reminders.len()
            + self.reminder_series.len()
            + self.transactions.len()
            + self.transaction_series.len()
            + self.budgets.len();
        let mut seen_ids = HashSet::with_capacity(total_ids);
        validate_collection(
            &self.tasks,
            &self.series,
            self.next_id,
            &mut seen_ids,
            (
                "Invalid task ID.",
                "Invalid series ID.",
                "Invalid or duplicate recurring occurrence.",
            ),
            |t| validate_fields(&t.title, t.priority, t.due, None, t.finance.as_ref()),
            |s| {
                validate_fields(
                    &s.title,
                    s.priority,
                    Some(s.start),
                    Some(&s.rule),
                    s.finance.as_ref(),
                )
            },
        )?;
        validate_collection(
            &self.events,
            &self.event_series,
            self.next_id,
            &mut seen_ids,
            (
                "Invalid event ID.",
                "Invalid event series ID.",
                "Invalid or duplicate recurring event occurrence.",
            ),
            |e| validate_event_fields(&e.title, e.start, e.end, None),
            |s| {
                let end = (s.span_days_extra > 0)
                    .then(|| s.start.checked_add_signed(Duration::days(i64::from(s.span_days_extra))))
                    .flatten();
                if s.span_days_extra >= MAX_EVENT_SPAN_DAYS {
                    return Err(format!(
                        "Events can span at most {MAX_EVENT_SPAN_DAYS} days."
                    ));
                }
                validate_event_fields(&s.title, s.start, end, Some(&s.rule))
            },
        )?;
        validate_collection(
            &self.reminders,
            &self.reminder_series,
            self.next_id,
            &mut seen_ids,
            (
                "Invalid reminder ID.",
                "Invalid reminder series ID.",
                "Invalid or duplicate recurring reminder occurrence.",
            ),
            |r| validate_reminder_fields(&r.title, r.date, None),
            |s| validate_reminder_fields(&s.title, s.start, Some(&s.rule)),
        )?;
        validate_collection(
            &self.transactions,
            &self.transaction_series,
            self.next_id,
            &mut seen_ids,
            (
                "Invalid transaction ID.",
                "Invalid transaction series ID.",
                "Invalid or duplicate recurring transaction occurrence.",
            ),
            |t| validate_transaction_fields(&t.title, t.date, None, &t.finance),
            |s| validate_transaction_fields(&s.title, s.start, Some(&s.rule), &s.finance),
        )?;
        let mut seen_overall_budget = false;
        let mut seen_budget_categories = HashSet::with_capacity(self.budgets.len());
        for (&id, budget) in &self.budgets {
            if id != budget.id || id >= self.next_id || !seen_ids.insert(id) {
                return Err("Invalid budget ID.".into());
            }
            validate_budget_fields(&budget.target, budget.cents, budget.start_date, true)?;
            match &budget.target {
                BudgetTarget::Overall => {
                    if seen_overall_budget {
                        return Err("An overall budget already exists.".into());
                    }
                    seen_overall_budget = true;
                }
                BudgetTarget::Category(cat) => {
                    if !seen_budget_categories.insert(cat.to_lowercase()) {
                        return Err(format!("A budget for \"{cat}\" already exists."));
                    }
                }
            }
        }
        Ok(())
    }

    pub fn add(&mut self, draft: &Draft) -> Result<Id> {
        Series::insert_draft(&mut self.tasks, &mut self.series, &mut self.next_id, draft)
    }

    pub(crate) fn needs_ensure(&self, through: Date) -> bool {
        self.series.values().any(|s| s.needs_ensure(through))
            || self.event_series.values().any(|s| s.needs_ensure(through))
            || self.reminder_series.values().any(|s| s.needs_ensure(through))
            || self.transaction_series.values().any(|s| s.needs_ensure(through))
    }

    pub fn ensure(&mut self, through: Date) -> Result<bool> {
        let mut changed = ensure_collection(&mut self.tasks, &mut self.series, &mut self.next_id, through)?;
        changed |= ensure_collection(&mut self.events, &mut self.event_series, &mut self.next_id, through)?;
        changed |= ensure_collection(&mut self.reminders, &mut self.reminder_series, &mut self.next_id, through)?;
        changed |= ensure_collection(&mut self.transactions, &mut self.transaction_series, &mut self.next_id, through)?;
        Ok(changed)
    }

    pub(crate) fn generate_new_series(
        &mut self,
        id: Id,
        through: Date,
        first_done: bool,
    ) -> Result<()> {
        generate_series(&mut self.tasks, &mut self.series, &mut self.next_id, id, through, first_done)
    }

    pub fn ensure_next(&mut self, today: Date) -> Result<bool> {
        let mut changed = ensure_next_collection(
            &mut self.tasks,
            &mut self.series,
            &mut self.next_id,
            |t| !t.done && t.due.is_some_and(|d| d >= today),
        )?;
        changed |= ensure_next_collection(
            &mut self.events,
            &mut self.event_series,
            &mut self.next_id,
            |e| e.end_date() >= today,
        )?;
        changed |= ensure_next_collection(
            &mut self.reminders,
            &mut self.reminder_series,
            &mut self.next_id,
            |r| r.effective_date() > today,
        )?;
        Ok(changed)
    }

    pub fn toggle(&mut self, id: Id) -> Result<()> {
        let t = self.tasks.get_mut(&id).ok_or("Task no longer exists.")?;
        t.done = !t.done;
        Ok(())
    }

    pub fn edit(&mut self, id: Id, draft: &Draft, future: bool, through: Date) -> Result<()> {
        self.edit_with_replacement(id, draft, future, through).map(|_| ())
    }

    pub(crate) fn edit_with_replacement(
        &mut self,
        id: Id,
        draft: &Draft,
        future: bool,
        through: Date,
    ) -> Result<Option<Id>> {
        edit_in(&mut self.tasks, &mut self.series, &mut self.next_id, id, draft, future, through)
    }

    pub fn remove(&mut self, id: Id, future: bool) -> Result<()> {
        remove_from(&mut self.tasks, &mut self.series, id, future)
    }

    pub fn add_transaction(&mut self, draft: &TransactionDraft) -> Result<Id> {
        TransactionSeries::insert_draft(
            &mut self.transactions,
            &mut self.transaction_series,
            &mut self.next_id,
            draft,
        )
    }

    pub(crate) fn generate_new_transaction_series(&mut self, id: Id, through: Date) -> Result<()> {
        generate_series(
            &mut self.transactions,
            &mut self.transaction_series,
            &mut self.next_id,
            id,
            through,
            false,
        )
    }

    pub fn edit_transaction(
        &mut self,
        id: Id,
        draft: &TransactionDraft,
        future: bool,
        through: Date,
    ) -> Result<()> {
        edit_in(
            &mut self.transactions,
            &mut self.transaction_series,
            &mut self.next_id,
            id,
            draft,
            future,
            through,
        )
        .map(|_| ())
    }

    pub fn remove_transaction(&mut self, id: Id, future: bool) -> Result<()> {
        remove_from(&mut self.transactions, &mut self.transaction_series, id, future)
    }

    fn ensure_unique_budget_target(
        &self,
        target: &BudgetTarget,
        exclude_id: Option<Id>,
    ) -> Result<()> {
        for budget in self.budgets.values() {
            if exclude_id == Some(budget.id) {
                continue;
            }
            match (target, &budget.target) {
                (BudgetTarget::Overall, BudgetTarget::Overall) => {
                    return Err("An overall budget already exists.".into());
                }
                (BudgetTarget::Category(a), BudgetTarget::Category(b))
                    if a.to_lowercase() == b.to_lowercase() =>
                {
                    return Err(format!("A budget for \"{a}\" already exists."));
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn add_budget(&mut self, draft: &BudgetDraft) -> Result<Id> {
        let normalized = draft.normalized();
        validate_budget_fields(&normalized.target, normalized.cents, normalized.start_date, true)?;
        self.ensure_unique_budget_target(&normalized.target, None)?;
        let id = alloc_id(&mut self.next_id)?;
        self.budgets.insert(
            id,
            Budget {
                id,
                target: normalized.target,
                cents: normalized.cents,
                cadence: normalized.cadence,
                rollover: normalized.rollover,
                start_date: normalized.start_date,
            },
        );
        Ok(id)
    }

    pub fn edit_budget(&mut self, id: Id, draft: &BudgetDraft) -> Result<()> {
        if !self.budgets.contains_key(&id) {
            return Err("Missing budget.".into());
        }
        let normalized = draft.normalized();
        validate_budget_fields(&normalized.target, normalized.cents, normalized.start_date, true)?;
        self.ensure_unique_budget_target(&normalized.target, Some(id))?;
        if let Some(budget) = self.budgets.get_mut(&id) {
            budget.target = normalized.target;
            budget.cents = normalized.cents;
            budget.cadence = normalized.cadence;
            budget.rollover = normalized.rollover;
            budget.start_date = normalized.start_date;
        }
        Ok(())
    }

    pub fn remove_budget(&mut self, id: Id) -> Result<Budget> {
        self.budgets
            .remove(&id)
            .ok_or_else(|| "Missing budget.".into())
    }

    pub fn set_finance_prefs(&mut self, prefs: FinancePrefs) {
        self.finance_prefs = prefs;
    }

    pub fn convert_task_to_transaction(
        &mut self,
        id: Id,
        draft: &TransactionDraft,
        future: bool,
        through: Date,
    ) -> Result<Id> {
        draft.validate()?;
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
        self.remove_transaction(id, future)?;
        let new_id = self.add(draft)?;
        if draft.rule.is_some() {
            self.generate_new_series(new_id, through, false)?;
        }
        Ok(new_id)
    }

    pub fn add_event(&mut self, draft: &EventDraft) -> Result<Id> {
        EventSeries::insert_draft(&mut self.events, &mut self.event_series, &mut self.next_id, draft)
    }

    pub(crate) fn generate_new_event_series(&mut self, id: Id, through: Date) -> Result<()> {
        generate_series(&mut self.events, &mut self.event_series, &mut self.next_id, id, through, false)
    }

    pub fn edit_event(
        &mut self,
        id: Id,
        draft: &EventDraft,
        future: bool,
        through: Date,
    ) -> Result<()> {
        edit_in(&mut self.events, &mut self.event_series, &mut self.next_id, id, draft, future, through)
            .map(|_| ())
    }

    pub fn remove_event(&mut self, id: Id, future: bool) -> Result<()> {
        remove_from(&mut self.events, &mut self.event_series, id, future)
    }

    pub fn add_reminder(&mut self, draft: &ReminderDraft) -> Result<Id> {
        ReminderSeries::insert_draft(
            &mut self.reminders,
            &mut self.reminder_series,
            &mut self.next_id,
            draft,
        )
    }

    pub(crate) fn generate_new_reminder_series(&mut self, id: Id, through: Date) -> Result<()> {
        generate_series(
            &mut self.reminders,
            &mut self.reminder_series,
            &mut self.next_id,
            id,
            through,
            false,
        )
    }

    pub fn edit_reminder(
        &mut self,
        id: Id,
        draft: &ReminderDraft,
        future: bool,
        through: Date,
    ) -> Result<()> {
        edit_in(
            &mut self.reminders,
            &mut self.reminder_series,
            &mut self.next_id,
            id,
            draft,
            future,
            through,
        )
        .map(|_| ())
    }

    pub fn remove_reminder(&mut self, id: Id, future: bool) -> Result<()> {
        remove_from(&mut self.reminders, &mut self.reminder_series, id, future)
    }

    pub fn convert_task_to_event(
        &mut self,
        id: Id,
        draft: &EventDraft,
        future: bool,
        through: Date,
    ) -> Result<Id> {
        draft.validate()?;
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
            .then_with(|| cmp_lowercase(&other.title, &task.title))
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
    if items.len() <= 1 {
        return;
    }
    let mut keyed: Vec<_> = items
        .iter()
        .map(|&item| match item {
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
                    e.title.as_str(),
                    e.id,
                    item,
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
                    r.title.as_str(),
                    r.id,
                    item,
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
                    t.title.as_str(),
                    t.id,
                    item,
                )
            }
        })
        .collect();
    keyed.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
            .then_with(|| a.4.cmp(&b.4))
            .then_with(|| a.5.cmp(&b.5))
            .then_with(|| cmp_lowercase(a.6, b.6))
            .then_with(|| a.7.cmp(&b.7))
    });
    for (dst, entry) in items.iter_mut().zip(keyed) {
        *dst = entry.8;
    }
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
        let mut sorted: Vec<&Task> = Vec::with_capacity(store.tasks.len());
        sorted.extend(store.tasks.values());
        sorted.sort_by(|a, b| {
            a.priority
                .cmp(&b.priority)
                .then_with(|| a.due.unwrap_or(Date::MAX).cmp(&b.due.unwrap_or(Date::MAX)))
                .then_with(|| cmp_lowercase(&a.title, &b.title))
                .then_with(|| a.id.cmp(&b.id))
        });
        let mut timed_task_dates = HashSet::new();
        for t in sorted {
            if !t.done {
                out.unfinished += 1;
            }
            if let Some(d) = t.due {
                out.dates.entry(d).or_default().push(t.id);
                if t.due_time.is_some() {
                    timed_task_dates.insert(d);
                }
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
        for e in store.events.values() {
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
                (r, d, t)
            })
            .collect();
        sorted_reminders.sort_by(|(a, ad, at), (b, bd, bt)| {
            ad.cmp(bd)
                .then_with(|| at.cmp(bt))
                .then_with(|| cmp_lowercase(&a.title, &b.title))
                .then_with(|| a.id.cmp(&b.id))
        });
        for (r, d, _) in sorted_reminders {
            out.reminder_dates.entry(d).or_default().push(r.id);
        }
        for (&date, ids) in &mut out.event_dates {
            if ids.len() <= 1 {
                continue;
            }
            let mut keyed: Vec<_> = ids
                .iter()
                .map(|&id| {
                    let e = &store.events[&id];
                    let span = e.day_time_span(date);
                    let start_min = span.map(|(s, _)| s);
                    let end_min = span.and_then(|(_, end)| end).unwrap_or(u16::MAX);
                    (start_min, end_min, e.start, e.end_date(), e.title.as_str(), e.id)
                })
                .collect();
            keyed.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| a.1.cmp(&b.1))
                    .then_with(|| a.2.cmp(&b.2))
                    .then_with(|| a.3.cmp(&b.3))
                    .then_with(|| cmp_lowercase(a.4, b.4))
                    .then_with(|| a.5.cmp(&b.5))
            });
            for (dst, entry) in ids.iter_mut().zip(keyed) {
                *dst = entry.5;
            }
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
            let items = if events.is_empty() && reminders.is_empty() && !timed_task_dates.contains(&date) {
                tasks.iter().copied().map(DayItem::Task).collect()
            } else if tasks.is_empty() && reminders.is_empty() {
                events.iter().copied().map(DayItem::Event).collect()
            } else {
                let mut items = Vec::with_capacity(events.len() + reminders.len() + tasks.len());
                items.extend(events.iter().copied().map(DayItem::Event));
                items.extend(reminders.iter().copied().map(DayItem::Reminder));
                items.extend(tasks.iter().copied().map(DayItem::Task));
                sort_day_items(&mut items, store, date);
                items
            };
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
