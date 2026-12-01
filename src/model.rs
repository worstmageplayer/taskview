use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type Date = NaiveDate;
pub type Id = u64;
pub type Result<T> = std::result::Result<T, String>;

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
pub fn relative_label(date: Date, today: Date) -> String {
    match (date - today).num_days() {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        -1 => "1 Day Overdue".into(),
        n if n < 0 => format!("{} Days Overdue", -n),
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
    format!(
        "{} · {}",
        date.format(if long_month {
            "%A, %-d %B %Y"
        } else {
            "%A, %-d %b %Y"
        }),
        relative_label(date, today)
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

    // Calculate an ordinal directly: no scan across intervening calendar days.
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
                i32::try_from(u64::from(index) * u64::from(self.interval)).ok()?,
            )?,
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

pub const MAX_FINANCE_CENTS: u64 = 999_999_999_999;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FinanceBalance {
    pub cents: i64,
    pub as_of: Date,
}

impl FinanceBalance {
    pub fn validate(&self) -> Result<()> {
        if self.cents.unsigned_abs() > MAX_FINANCE_CENTS {
            return Err("Balance amount is too large.".into());
        }
        if !(1..=9999).contains(&self.as_of.year()) {
            return Err("Choose a balance date between years 1 and 9999.".into());
        }
        Ok(())
    }
}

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

pub fn format_balance_input(cents: i64) -> String {
    let magnitude = format_amount_input(cents.unsigned_abs());
    if cents < 0 {
        format!("-{magnitude}")
    } else {
        magnitude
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

pub fn parse_signed_balance_cents(raw: &str) -> Result<i64> {
    let mut s = raw.trim();
    if s.is_empty() {
        return Err("Enter a balance amount (for example 2500 or -150.50).".into());
    }
    let mut negative = false;
    if let Some(rest) = s.strip_prefix('-') {
        negative = true;
        s = rest.trim();
    } else if let Some(rest) = s.strip_prefix('+') {
        s = rest.trim();
    }
    if let Some(rest) = s.strip_prefix('$') {
        s = rest.trim();
    }
    if let Some(rest) = s.strip_prefix('-') {
        if negative {
            return Err("Enter a valid dollar amount (for example 2500 or -150.50).".into());
        }
        negative = true;
        s = rest.trim();
    }
    let cleaned: String = s.chars().filter(|&c| c != ',').collect();
    let cents = parse_unsigned_dollars_to_cents(&cleaned)?;
    let signed = i64::try_from(cents).map_err(|_| "Balance amount is too large.".to_owned())?;
    Ok(if negative {
        signed.saturating_neg()
    } else {
        signed
    })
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
    pub priority: u32,
    pub done: bool,
    pub occurrence: Option<Occurrence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finance: Option<FinanceEntry>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Series {
    pub id: Id,
    pub title: String,
    pub notes: String,
    pub priority: u32,
    pub start: Date,
    pub rule: Rule,
    pub next_index: u32,
    pub stopped_before: Option<u32>,
    pub excluded: BTreeSet<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finance: Option<FinanceEntry>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Store {
    pub version: u32,
    pub next_id: Id,
    pub tasks: BTreeMap<Id, Task>,
    pub series: BTreeMap<Id, Series>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balance: Option<FinanceBalance>,
}
impl Default for Store {
    fn default() -> Self {
        Self {
            version: 3,
            next_id: 1,
            tasks: BTreeMap::new(),
            series: BTreeMap::new(),
            balance: None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub title: String,
    pub notes: String,
    pub due: Option<Date>,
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

// Validation only reads these fields; do not allocate copies of task text or notes.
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

impl Store {
    fn id(&mut self) -> Result<Id> {
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or("Task IDs are exhausted.")?;
        Ok(id)
    }
    pub fn set_balance(&mut self, balance: FinanceBalance) -> Result<()> {
        balance.validate()?;
        self.balance = Some(balance);
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        if self.version != 3 {
            return Err("Unsupported task file; choose a new JSON path.".into());
        }
        if self.next_id == 0 {
            return Err("Invalid next task ID.".into());
        }
        if let Some(balance) = self.balance {
            balance.validate()?;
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
                    done: false,
                    occurrence: None,
                    finance,
                },
            );
        }
        Ok(id)
    }
    /// Whether ensure would advance any series, including excluded slots.
    pub(crate) fn needs_ensure(&self, through: Date) -> bool {
        self.series.values().any(|s| {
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
        Ok(changed)
    }

    // A new series owns slot zero, even when its first weekday is beyond the
    // browsed horizon. Later, protected slots may already be excluded.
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
        if self.series.is_empty() {
            return Ok(false);
        }
        let available: BTreeSet<_> = self
            .tasks
            .values()
            .filter(|t| !t.done && t.due.is_some_and(|d| d >= today))
            .filter_map(|t| t.occurrence.as_ref().map(|o| o.series))
            .collect();
        let mut changed = false;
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
                    t.priority = draft.priority;
                    t.finance = finance;
                    o.modified = true;
                    return Ok(None);
                }
                (None, _, None) => {
                    t.title = draft.title.trim().into();
                    t.notes = draft.notes.clone();
                    t.due = draft.due;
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

#[derive(Clone, Debug, Default)]
pub struct Index {
    pub dates: BTreeMap<Date, Vec<Id>>,
    pub counts: BTreeMap<Date, usize>,
    pub undated: Vec<Id>,
    pub unfinished_undated: usize,
    pub overdue: Vec<Id>,
    pub unfinished: usize,
}
impl Index {
    /// Completion preserves all sort keys. Only counts and overdue membership change.
    /// Use a full rebuild instead if recurrence generated additional tasks.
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
        out
    }
    pub fn on(&self, date: Date) -> &[Id] {
        self.dates.get(&date).map(Vec::as_slice).unwrap_or_default()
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
