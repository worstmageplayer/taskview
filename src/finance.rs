use crate::model::{Date, FinanceEntry, FlowKind, Id, Store, month, shift_month};
use chrono::{Datelike, Duration};
use std::collections::{BTreeMap, BTreeSet};

pub const STARTER_CATEGORIES: &[&str] =
    &["Housing", "Utilities", "Groceries", "Transport", "Salary"];

pub const MIN_SPAN_DAYS: i64 = 7;
pub const MAX_SPAN_DAYS: i64 = 730;

pub fn shift_days(date: Date, days: i64) -> Date {
    let min_date = Date::from_ymd_opt(1, 1, 1).unwrap_or(Date::MIN);
    let max_date = Date::from_ymd_opt(9999, 12, 31).unwrap_or(Date::MAX);
    Duration::try_days(days)
        .and_then(|delta| date.checked_add_signed(delta))
        .map(|d| d.clamp(min_date, max_date))
        .unwrap_or(if days >= 0 { max_date } else { min_date })
}

pub fn week_start(date: Date) -> Date {
    shift_days(date, -(date.weekday().num_days_from_monday() as i64))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FinanceTimeframe {
    W1,
    M1,
    M3,
    M6,
    M12,
}

impl FinanceTimeframe {
    pub const ALL: [Self; 5] = [Self::W1, Self::M1, Self::M3, Self::M6, Self::M12];

    pub fn label(self) -> &'static str {
        match self {
            Self::W1 => "1W",
            Self::M1 => "1M",
            Self::M3 => "3M",
            Self::M6 => "6M",
            Self::M12 => "12M",
        }
    }

    pub fn span_days(self) -> i64 {
        match self {
            Self::W1 => 7,
            Self::M1 => 30,
            Self::M3 => 90,
            Self::M6 => 180,
            Self::M12 => 365,
        }
    }

    pub fn past_days(self) -> i64 {
        match self {
            Self::W1 => 2,
            Self::M1 => 10,
            Self::M3 => 30,
            Self::M6 => 60,
            Self::M12 => 120,
        }
    }

    pub fn default_viewport(self, today: Date) -> FinanceViewport {
        FinanceViewport::new(shift_days(today, -self.past_days()), self.span_days())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FinanceViewport {
    pub start: Date,
    pub span_days: i64,
}

impl FinanceViewport {
    pub fn new(start: Date, span_days: i64) -> Self {
        Self {
            start,
            span_days: span_days.clamp(MIN_SPAN_DAYS, MAX_SPAN_DAYS),
        }
    }

    pub fn end(self) -> Date {
        shift_days(self.start, self.span_days.saturating_sub(1))
    }

    pub fn pan_days(&mut self, delta_days: i64) {
        if delta_days != 0 {
            self.start = shift_days(self.start, delta_days);
        }
    }

    pub fn zoom_around(&mut self, anchor_fraction: f64, scale: f64) {
        if !anchor_fraction.is_finite() || !scale.is_finite() || scale <= 0.0 {
            return;
        }
        let frac = anchor_fraction.clamp(0.0, 1.0);
        let old_span = self.span_days.clamp(MIN_SPAN_DAYS, MAX_SPAN_DAYS);
        let new_span = ((old_span as f64) * scale)
            .round()
            .clamp(MIN_SPAN_DAYS as f64, MAX_SPAN_DAYS as f64) as i64;
        if new_span == old_span {
            return;
        }
        let anchor_offset = ((old_span.saturating_sub(1)) as f64 * frac).round() as i64;
        let new_anchor_offset = ((new_span.saturating_sub(1)) as f64 * frac).round() as i64;
        self.start = shift_days(self.start, anchor_offset.saturating_sub(new_anchor_offset));
        self.span_days = new_span;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CategoryFilter {
    All,
    Named(String),
    Uncategorized,
}

impl CategoryFilter {
    pub fn matches(&self, category: Option<&str>) -> bool {
        match self {
            Self::All => true,
            Self::Named(target) => category.is_some_and(|c| c.eq_ignore_ascii_case(target)),
            Self::Uncategorized => category.is_none(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PricedSource {
    Task(Id),
    ProjectedTask { series: Id, index: u32 },
    Transaction(Id),
    ProjectedTransaction { series: Id, index: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PricedItem {
    pub source: PricedSource,
    pub title: String,
    pub date: Date,
    pub priority: u32,
    pub done: bool,
    pub recurring: bool,
    pub finance: FinanceEntry,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BalancePoint {
    pub date: Date,
    pub is_future: bool,
    pub balance_cents: i64,
    pub in_cents: u64,
    pub out_cents: u64,
    pub net_cents: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CashflowItem {
    pub date: Date,
    pub title: String,
    pub amount_cents: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CashflowCategory {
    pub label: String,
    pub amount_cents: u64,
    pub items: Vec<CashflowItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonthlyCashflow {
    pub month_start: Date,
    pub label: String,
    pub is_future: bool,
    pub in_cents: u64,
    pub out_cents: u64,
    pub net_cents: i64,
    pub income_categories: Vec<CashflowCategory>,
    pub expense_categories: Vec<CashflowCategory>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeeklyCashflow {
    pub week_start: Date,
    pub week_end: Date,
    pub label: String,
    pub is_future: bool,
    pub in_cents: u64,
    pub out_cents: u64,
    pub net_cents: i64,
    pub income_categories: Vec<CashflowCategory>,
    pub expense_categories: Vec<CashflowCategory>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LedgerStatus {
    Paid,
    Received,
    Pending,
    Scheduled,
}

impl LedgerStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Paid => "Paid",
            Self::Received => "Received",
            Self::Pending => "Pending",
            Self::Scheduled => "Scheduled",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedgerRow {
    pub item: PricedItem,
    pub status: LedgerStatus,
    pub running_balance_cents: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CategorySummary {
    pub filter: CategoryFilter,
    pub label: String,
    pub in_cents: u64,
    pub out_cents: u64,
    pub net_cents: i64,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FinanceReport {
    pub start: Date,
    pub end: Date,
    pub has_any_activity: bool,
    pub today_balance_cents: i64,
    pub window_in_cents: u64,
    pub window_out_cents: u64,
    pub window_net_cents: i64,
    pub unpaid_due_count: usize,
    pub unpaid_due_cents: u64,
    pub points: Vec<BalancePoint>,
    pub months: Vec<MonthlyCashflow>,
    pub weeks: Vec<WeeklyCashflow>,
    pub categories: Vec<CategorySummary>,
    pub ledger: Vec<LedgerRow>,
    pub undated_ids: Vec<Id>,
}

pub fn known_categories(store: &Store) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut used = Vec::new();
    for task in store.tasks.values() {
        if let Some(cat) = task.finance.as_ref().and_then(|f| f.category.as_deref()) {
            let key = cat.to_lowercase();
            if seen.insert(key) {
                used.push(cat.to_owned());
            }
        }
    }
    for series in store.series.values() {
        if let Some(cat) = series.finance.as_ref().and_then(|f| f.category.as_deref()) {
            let key = cat.to_lowercase();
            if seen.insert(key) {
                used.push(cat.to_owned());
            }
        }
    }
    for tx in store.transactions.values() {
        if let Some(cat) = tx.finance.category.as_deref() {
            let key = cat.to_lowercase();
            if seen.insert(key) {
                used.push(cat.to_owned());
            }
        }
    }
    for series in store.transaction_series.values() {
        if let Some(cat) = series.finance.category.as_deref() {
            let key = cat.to_lowercase();
            if seen.insert(key) {
                used.push(cat.to_owned());
            }
        }
    }
    used.sort_by_key(|c| c.to_lowercase());
    for &starter in STARTER_CATEGORIES {
        if seen.insert(starter.to_lowercase()) {
            used.push(starter.to_owned());
        }
    }
    used
}

pub fn collect_priced_items(store: &Store, start: Date, end: Date) -> Vec<PricedItem> {
    if start > end {
        return Vec::new();
    }
    let mut items = Vec::new();
    for task in store.tasks.values() {
        let (Some(date), Some(finance)) = (task.due, task.finance.as_ref()) else {
            continue;
        };
        if date < start || date > end {
            continue;
        }
        items.push(PricedItem {
            source: PricedSource::Task(task.id),
            title: task.title.clone(),
            date,
            priority: task.priority,
            done: task.done,
            recurring: task.occurrence.is_some(),
            finance: finance.clone(),
        });
    }

    for series in store.series.values() {
        let Some(finance) = series.finance.as_ref() else {
            continue;
        };
        let mut index = series.next_index;
        while series.stopped_before.is_none_or(|stop| index < stop) {
            let Some(date) = series.rule.at(series.start, index) else {
                break;
            };
            if date > end {
                break;
            }
            if date >= start && !series.excluded.contains(&index) {
                items.push(PricedItem {
                    source: PricedSource::ProjectedTask {
                        series: series.id,
                        index,
                    },
                    title: series.title.clone(),
                    date,
                    priority: series.priority,
                    done: false,
                    recurring: true,
                    finance: finance.clone(),
                });
            }
            let Some(next) = index.checked_add(1) else {
                break;
            };
            index = next;
        }
    }

    for tx in store.transactions.values() {
        if tx.date < start || tx.date > end {
            continue;
        }
        items.push(PricedItem {
            source: PricedSource::Transaction(tx.id),
            title: tx.title.clone(),
            date: tx.date,
            priority: u32::MAX,
            done: false,
            recurring: tx.occurrence.is_some(),
            finance: tx.finance.clone(),
        });
    }

    for series in store.transaction_series.values() {
        let mut index = series.next_index;
        while series.stopped_before.is_none_or(|stop| index < stop) {
            let Some(date) = series.rule.at(series.start, index) else {
                break;
            };
            if date > end {
                break;
            }
            if date >= start && !series.excluded.contains(&index) {
                items.push(PricedItem {
                    source: PricedSource::ProjectedTransaction {
                        series: series.id,
                        index,
                    },
                    title: series.title.clone(),
                    date,
                    priority: u32::MAX,
                    done: false,
                    recurring: true,
                    finance: series.finance.clone(),
                });
            }
            let Some(next) = index.checked_add(1) else {
                break;
            };
            index = next;
        }
    }

    items.sort_by(|a, b| {
        a.date
            .cmp(&b.date)
            .then_with(|| a.priority.cmp(&b.priority))
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then_with(|| a.source.cmp(&b.source))
    });
    items
}

fn net_i64(in_cents: u64, out_cents: u64) -> i64 {
    let i = i64::try_from(in_cents).unwrap_or(i64::MAX);
    let o = i64::try_from(out_cents).unwrap_or(i64::MAX);
    i.saturating_sub(o)
}

struct PeriodCategoryAcc {
    label: String,
    in_cents: u64,
    out_cents: u64,
    in_items: Vec<CashflowItem>,
    out_items: Vec<CashflowItem>,
}

type PeriodCategoryMap = BTreeMap<Option<String>, PeriodCategoryAcc>;

fn build_period_categories(
    map: PeriodCategoryMap,
) -> (Vec<CashflowCategory>, Vec<CashflowCategory>) {
    let mut income = Vec::new();
    let mut expenses = Vec::new();
    for acc in map.into_values() {
        if acc.in_cents > 0 {
            income.push(CashflowCategory {
                label: acc.label.clone(),
                amount_cents: acc.in_cents,
                items: acc.in_items,
            });
        }
        if acc.out_cents > 0 {
            expenses.push(CashflowCategory {
                label: acc.label,
                amount_cents: acc.out_cents,
                items: acc.out_items,
            });
        }
    }
    let sort_cats = |cats: &mut Vec<CashflowCategory>| {
        cats.sort_by(|a, b| {
            b.amount_cents
                .cmp(&a.amount_cents)
                .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
        });
    };
    sort_cats(&mut income);
    sort_cats(&mut expenses);
    (income, expenses)
}

fn earliest_priced_date(store: &Store) -> Option<Date> {
    let mut earliest: Option<Date> = None;
    for task in store.tasks.values() {
        if let (Some(date), Some(_)) = (task.due, task.finance.as_ref()) {
            earliest = Some(earliest.map_or(date, |e| e.min(date)));
        }
    }
    for series in store.series.values() {
        if series.finance.is_some()
            && series
                .stopped_before
                .is_none_or(|stop| series.next_index < stop)
            && let Some(date) = series.rule.at(series.start, series.next_index)
        {
            earliest = Some(earliest.map_or(date, |e| e.min(date)));
        }
    }
    for tx in store.transactions.values() {
        earliest = Some(earliest.map_or(tx.date, |e| e.min(tx.date)));
    }
    for series in store.transaction_series.values() {
        if series
            .stopped_before
            .is_none_or(|stop| series.next_index < stop)
            && let Some(date) = series.rule.at(series.start, series.next_index)
        {
            earliest = Some(earliest.map_or(date, |e| e.min(date)));
        }
    }
    earliest
}

fn balance_at_date(daily_net: &BTreeMap<Date, i64>, target: Date) -> i64 {
    let mut bal: i64 = 0;
    for (&_date, &net) in daily_net.range(..=target) {
        bal = bal.saturating_add(net);
    }
    bal
}

pub fn build_report(
    store: &Store,
    today: Date,
    viewport: FinanceViewport,
    filter: &CategoryFilter,
) -> FinanceReport {
    let start = viewport.start;
    let end = viewport.end();

    let earliest = earliest_priced_date(store);
    let has_any_activity = earliest.is_some();
    let collect_start = earliest.map_or(start.min(today), |e| e.min(start).min(today));
    let collect_end = end.max(today);
    let all_span_items = collect_priced_items(store, collect_start, collect_end);

    let mut daily_in: BTreeMap<Date, u64> = BTreeMap::new();
    let mut daily_out: BTreeMap<Date, u64> = BTreeMap::new();
    let mut daily_net: BTreeMap<Date, i64> = BTreeMap::new();
    for item in &all_span_items {
        match item.finance.kind {
            FlowKind::Income => {
                let entry = daily_in.entry(item.date).or_insert(0);
                *entry = entry.saturating_add(item.finance.cents);
            }
            FlowKind::Expense => {
                let entry = daily_out.entry(item.date).or_insert(0);
                *entry = entry.saturating_add(item.finance.cents);
            }
        }
        let net_entry = daily_net.entry(item.date).or_insert(0);
        *net_entry = net_entry.saturating_add(item.finance.signed_cents());
    }

    let today_balance_cents = balance_at_date(&daily_net, today);
    let start_prev = shift_days(start, -1);
    let start_prev_balance = if start_prev < start {
        balance_at_date(&daily_net, start_prev)
    } else {
        0
    };

    let capacity = viewport.span_days.clamp(0, MAX_SPAN_DAYS) as usize;
    let mut points = Vec::with_capacity(capacity);
    let mut running_day_balance = start_prev_balance;
    let mut cursor = start;
    while cursor <= end {
        let in_c = daily_in.get(&cursor).copied().unwrap_or(0);
        let out_c = daily_out.get(&cursor).copied().unwrap_or(0);
        let net_c = daily_net.get(&cursor).copied().unwrap_or(0);
        running_day_balance = running_day_balance.saturating_add(net_c);
        points.push(BalancePoint {
            date: cursor,
            is_future: cursor > today,
            balance_cents: running_day_balance,
            in_cents: in_c,
            out_cents: out_c,
            net_cents: net_c,
        });
        let Some(next) = cursor.succ_opt() else {
            break;
        };
        cursor = next;
    }

    let mut window_in_cents = 0u64;
    let mut window_out_cents = 0u64;
    let mut cat_map: BTreeMap<Option<String>, (String, u64, u64, usize)> = BTreeMap::new();
    let mut month_totals: BTreeMap<Date, (u64, u64)> = BTreeMap::new();
    let mut month_cats: BTreeMap<Date, PeriodCategoryMap> = BTreeMap::new();
    let mut m_cursor = month(start);
    let m_end = month(end);
    while m_cursor <= m_end {
        month_totals.insert(m_cursor, (0, 0));
        let Some(next) = shift_month(m_cursor, 1) else {
            break;
        };
        m_cursor = next;
    }

    let mut week_totals: BTreeMap<Date, (u64, u64)> = BTreeMap::new();
    let mut week_cats: BTreeMap<Date, PeriodCategoryMap> = BTreeMap::new();
    let mut w_cursor = week_start(start);
    let w_end = week_start(end);
    while w_cursor <= w_end {
        week_totals.insert(w_cursor, (0, 0));
        let next = shift_days(w_cursor, 7);
        if next <= w_cursor {
            break;
        }
        w_cursor = next;
    }

    let mut ledger = Vec::new();
    let mut running_ledger_balance = start_prev_balance;
    for item in all_span_items {
        if item.date < start || item.date > end {
            continue;
        }
        running_ledger_balance = running_ledger_balance.saturating_add(item.finance.signed_cents());

        match item.finance.kind {
            FlowKind::Income => {
                window_in_cents = window_in_cents.saturating_add(item.finance.cents);
                let m = month_totals.entry(month(item.date)).or_insert((0, 0));
                m.0 = m.0.saturating_add(item.finance.cents);
                let w = week_totals.entry(week_start(item.date)).or_insert((0, 0));
                w.0 = w.0.saturating_add(item.finance.cents);
            }
            FlowKind::Expense => {
                window_out_cents = window_out_cents.saturating_add(item.finance.cents);
                let m = month_totals.entry(month(item.date)).or_insert((0, 0));
                m.1 = m.1.saturating_add(item.finance.cents);
                let w = week_totals.entry(week_start(item.date)).or_insert((0, 0));
                w.1 = w.1.saturating_add(item.finance.cents);
            }
        }

        let key = item.finance.category.as_deref().map(str::to_lowercase);
        let display = item
            .finance
            .category
            .clone()
            .unwrap_or_else(|| "Uncategorized".to_owned());
        let entry = cat_map
            .entry(key.clone())
            .or_insert((display.clone(), 0, 0, 0));
        match item.finance.kind {
            FlowKind::Income => entry.1 = entry.1.saturating_add(item.finance.cents),
            FlowKind::Expense => entry.2 = entry.2.saturating_add(item.finance.cents),
        }
        entry.3 = entry.3.saturating_add(1);

        let cf_item = CashflowItem {
            date: item.date,
            title: item.title.clone(),
            amount_cents: item.finance.cents,
        };
        let m_cat = month_cats
            .entry(month(item.date))
            .or_default()
            .entry(key.clone())
            .or_insert_with(|| PeriodCategoryAcc {
                label: display.clone(),
                in_cents: 0,
                out_cents: 0,
                in_items: Vec::new(),
                out_items: Vec::new(),
            });
        match item.finance.kind {
            FlowKind::Income => {
                m_cat.in_cents = m_cat.in_cents.saturating_add(item.finance.cents);
                m_cat.in_items.push(cf_item.clone());
            }
            FlowKind::Expense => {
                m_cat.out_cents = m_cat.out_cents.saturating_add(item.finance.cents);
                m_cat.out_items.push(cf_item.clone());
            }
        }

        let w_cat = week_cats
            .entry(week_start(item.date))
            .or_default()
            .entry(key)
            .or_insert_with(|| PeriodCategoryAcc {
                label: display,
                in_cents: 0,
                out_cents: 0,
                in_items: Vec::new(),
                out_items: Vec::new(),
            });
        match item.finance.kind {
            FlowKind::Income => {
                w_cat.in_cents = w_cat.in_cents.saturating_add(item.finance.cents);
                w_cat.in_items.push(cf_item);
            }
            FlowKind::Expense => {
                w_cat.out_cents = w_cat.out_cents.saturating_add(item.finance.cents);
                w_cat.out_items.push(cf_item);
            }
        }

        if filter.matches(item.finance.category.as_deref()) {
            let status = match item.source {
                PricedSource::Task(_) if item.done => match item.finance.kind {
                    FlowKind::Income => LedgerStatus::Received,
                    FlowKind::Expense => LedgerStatus::Paid,
                },
                PricedSource::Task(_) if item.date <= today => LedgerStatus::Pending,
                PricedSource::Task(_) | PricedSource::ProjectedTask { .. } => {
                    LedgerStatus::Scheduled
                }
                PricedSource::Transaction(_) | PricedSource::ProjectedTransaction { .. } => {
                    if item.date <= today {
                        match item.finance.kind {
                            FlowKind::Income => LedgerStatus::Received,
                            FlowKind::Expense => LedgerStatus::Paid,
                        }
                    } else {
                        LedgerStatus::Scheduled
                    }
                }
            };
            ledger.push(LedgerRow {
                item,
                status,
                running_balance_cents: running_ledger_balance,
            });
        }
    }

    let window_net_cents = net_i64(window_in_cents, window_out_cents);

    let today_month = month(today);
    let mut months: Vec<MonthlyCashflow> = month_totals
        .into_iter()
        .map(|(month_start, (in_cents, out_cents))| {
            let net_cents = net_i64(in_cents, out_cents);
            let (income_categories, expense_categories) = month_cats
                .remove(&month_start)
                .map(build_period_categories)
                .unwrap_or_default();
            MonthlyCashflow {
                month_start,
                label: month_start.format("%b %Y").to_string(),
                is_future: month_start > today_month,
                in_cents,
                out_cents,
                net_cents,
                income_categories,
                expense_categories,
            }
        })
        .collect();
    if let (Some(first), Some(last)) = (
        months
            .iter()
            .position(|m| m.in_cents > 0 || m.out_cents > 0),
        months
            .iter()
            .rposition(|m| m.in_cents > 0 || m.out_cents > 0),
    ) {
        months = months.drain(first..=last).collect();
        months.reverse();
    } else {
        months.clear();
    }

    let today_week = week_start(today);
    let spans_years = start.year() != end.year();
    let mut weeks: Vec<WeeklyCashflow> = week_totals
        .into_iter()
        .map(|(ws, (in_cents, out_cents))| {
            let we = shift_days(ws, 6);
            let net_cents = net_i64(in_cents, out_cents);
            let label = if ws.year() != we.year() {
                format!("{} – {}", ws.format("%-d %b '%y"), we.format("%-d %b '%y"))
            } else if spans_years {
                format!("{} – {}", ws.format("%-d %b"), we.format("%-d %b '%y"))
            } else {
                format!("{} – {}", ws.format("%-d %b"), we.format("%-d %b"))
            };
            let (income_categories, expense_categories) = week_cats
                .remove(&ws)
                .map(build_period_categories)
                .unwrap_or_default();
            WeeklyCashflow {
                week_start: ws,
                week_end: we,
                label,
                is_future: ws > today_week,
                in_cents,
                out_cents,
                net_cents,
                income_categories,
                expense_categories,
            }
        })
        .collect();
    if let (Some(first), Some(last)) = (
        weeks.iter().position(|w| w.in_cents > 0 || w.out_cents > 0),
        weeks
            .iter()
            .rposition(|w| w.in_cents > 0 || w.out_cents > 0),
    ) {
        weeks = weeks.drain(first..=last).collect();
        weeks.reverse();
    } else {
        weeks.clear();
    }

    let mut categories: Vec<CategorySummary> = cat_map
        .into_iter()
        .map(|(key, (label, in_cents, out_cents, count))| {
            let filter = match key {
                Some(_) => CategoryFilter::Named(label.clone()),
                None => CategoryFilter::Uncategorized,
            };
            CategorySummary {
                filter,
                label,
                in_cents,
                out_cents,
                net_cents: net_i64(in_cents, out_cents),
                count,
            }
        })
        .collect();
    categories.sort_by(|a, b| {
        matches!(a.filter, CategoryFilter::Uncategorized)
            .cmp(&matches!(b.filter, CategoryFilter::Uncategorized))
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });

    let mut unpaid_due_count = 0usize;
    let mut unpaid_due_cents = 0u64;
    for task in store.tasks.values() {
        if task.done {
            continue;
        }
        let (Some(due), Some(finance)) = (task.due, task.finance.as_ref()) else {
            continue;
        };
        if due <= today && finance.kind == FlowKind::Expense {
            unpaid_due_count = unpaid_due_count.saturating_add(1);
            unpaid_due_cents = unpaid_due_cents.saturating_add(finance.cents);
        }
    }

    let mut undated: Vec<_> = store
        .tasks
        .values()
        .filter(|t| {
            t.due.is_none()
                && t.finance
                    .as_ref()
                    .is_some_and(|f| filter.matches(f.category.as_deref()))
        })
        .collect();
    undated.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    let undated_ids = undated.into_iter().map(|t| t.id).collect();

    FinanceReport {
        start,
        end,
        has_any_activity,
        today_balance_cents,
        window_in_cents,
        window_out_cents,
        window_net_cents,
        unpaid_due_count,
        unpaid_due_cents,
        points,
        months,
        weeks,
        categories,
        ledger,
        undated_ids,
    }
}

#[cfg(test)]
mod tests;
