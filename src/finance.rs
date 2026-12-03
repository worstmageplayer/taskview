use crate::model::{Date, FinanceEntry, FlowKind, Id, Store, month, shift_month};
use chrono::Duration;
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

#[derive(Clone, Debug, PartialEq)]
pub struct MonthlyCashflow {
    pub month_start: Date,
    pub label: String,
    pub is_future: bool,
    pub in_cents: u64,
    pub out_cents: u64,
    pub net_cents: i64,
    pub savings_rate_pct: Option<f32>,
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
    pub today_balance_cents: i64,
    pub window_in_cents: u64,
    pub window_out_cents: u64,
    pub window_net_cents: i64,
    pub unpaid_due_count: usize,
    pub unpaid_due_cents: u64,
    pub points: Vec<BalancePoint>,
    pub months: Vec<MonthlyCashflow>,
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

    let collect_start =
        earliest_priced_date(store).map_or(start.min(today), |e| e.min(start).min(today));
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
    let mut m_cursor = month(start);
    let m_end = month(end);
    while m_cursor <= m_end {
        month_totals.insert(m_cursor, (0, 0));
        let Some(next) = shift_month(m_cursor, 1) else {
            break;
        };
        m_cursor = next;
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
            }
            FlowKind::Expense => {
                window_out_cents = window_out_cents.saturating_add(item.finance.cents);
                let m = month_totals.entry(month(item.date)).or_insert((0, 0));
                m.1 = m.1.saturating_add(item.finance.cents);
            }
        }

        let key = item.finance.category.as_deref().map(str::to_lowercase);
        let display = item
            .finance
            .category
            .clone()
            .unwrap_or_else(|| "Uncategorized".to_owned());
        let entry = cat_map.entry(key).or_insert((display, 0, 0, 0));
        match item.finance.kind {
            FlowKind::Income => entry.1 = entry.1.saturating_add(item.finance.cents),
            FlowKind::Expense => entry.2 = entry.2.saturating_add(item.finance.cents),
        }
        entry.3 = entry.3.saturating_add(1);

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
            let savings_rate_pct = if in_cents > 0 {
                Some(((net_cents as f64 / in_cents as f64) * 100.0) as f32)
            } else {
                None
            };
            MonthlyCashflow {
                month_start,
                label: month_start.format("%b %Y").to_string(),
                is_future: month_start > today_month,
                in_cents,
                out_cents,
                net_cents,
                savings_rate_pct,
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
    } else {
        months.clear();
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
        today_balance_cents,
        window_in_cents,
        window_out_cents,
        window_net_cents,
        unpaid_due_count,
        unpaid_due_cents,
        points,
        months,
        categories,
        ledger,
        undated_ids,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        Draft, Ending, Frequency, Rule, format_balance_cents, format_cents, format_signed_cents,
        parse_amount_cents,
    };
    use crate::persistence::TaskFile;

    fn d(s: &str) -> Date {
        s.parse().expect("valid test date")
    }

    fn priced_draft(
        title: &str,
        due: Option<Date>,
        kind: FlowKind,
        cents: u64,
        category: Option<&str>,
        rule: Option<Rule>,
    ) -> Draft {
        Draft {
            title: title.into(),
            notes: String::new(),
            due,
                due_time: None,
                timezone: None,
                url: None,
                ics_uid: None,
            priority: 5,
            rule,
            finance: Some(FinanceEntry {
                kind,
                cents,
                category: category.map(str::to_owned),
            }),
        }
    }

    #[test]
    fn amount_and_balance_parsing_and_formatting_handle_cents_and_errors() {
        assert_eq!(parse_amount_cents("1800").unwrap(), 180_000);
        assert_eq!(parse_amount_cents("$1,800.5").unwrap(), 180_050);
        assert_eq!(parse_amount_cents("12.50").unwrap(), 1_250);
        assert_eq!(parse_amount_cents("0.99").unwrap(), 99);
        assert!(parse_amount_cents("").is_err());
        assert!(parse_amount_cents("0").is_err());
        assert!(parse_amount_cents("0.00").is_err());
        assert!(parse_amount_cents("-50").is_err());
        assert!(parse_amount_cents("12.345").is_err());

        assert_eq!(format_cents(180_000), "$1,800");
        assert_eq!(format_cents(1_250), "$12.50");
        assert_eq!(format_signed_cents(240_000), "+$2,400");
        assert_eq!(format_signed_cents(-180_000), "-$1,800");
        assert_eq!(format_signed_cents(0), "$0");
        assert_eq!(format_balance_cents(420_000), "$4,200");
        assert_eq!(format_balance_cents(-15_050), "-$150.50");
        assert_eq!(format_balance_cents(0), "$0");
    }

    #[test]
    fn v3_storage_roundtrips_finance_and_rejects_v2() {
        let dir = tempfile::tempdir().unwrap();
        let v2_path = dir.path().join("legacy.json");
        let v2_raw = r#"{"version":2,"next_id":1,"tasks":{},"series":{}}"#;
        std::fs::write(&v2_path, v2_raw).unwrap();
        assert!(TaskFile::open(&v2_path).is_err());
        assert_eq!(std::fs::read_to_string(&v2_path).unwrap(), v2_raw);

        let v3_path = dir.path().join("tasks.json");
        let (file, mut store) = TaskFile::open(&v3_path).unwrap();
        let id = store
            .add(&priced_draft(
                "Rent",
                Some(d("2026-12-01")),
                FlowKind::Expense,
                180_000,
                Some(" Housing "),
                None,
            ))
            .unwrap();
        file.save(&store).unwrap();
        drop(file);

        let (_file, loaded) = TaskFile::open(&v3_path).unwrap();
        assert_eq!(loaded.version, 3);
        let finance = loaded.tasks[&id].finance.as_ref().unwrap();
        assert_eq!(finance.kind, FlowKind::Expense);
        assert_eq!(finance.cents, 180_000);
        assert_eq!(finance.category.as_deref(), Some("Housing"));
    }

    #[test]
    fn balance_starts_at_zero_before_earliest_task_and_accumulates_running_balance() {
        let today = d("2026-12-10");
        let mut store = Store::default();

        let past_bill = store
            .add(&priced_draft(
                "Electric Bill",
                Some(d("2026-12-08")),
                FlowKind::Expense,
                20_000,
                Some("Utilities"),
                None,
            ))
            .unwrap();

        store
            .add(&priced_draft(
                "Rent",
                Some(d("2026-12-12")),
                FlowKind::Expense,
                120_000,
                Some("Housing"),
                None,
            ))
            .unwrap();

        store
            .add(&priced_draft(
                "Salary",
                Some(d("2026-12-15")),
                FlowKind::Income,
                250_000,
                Some("Salary"),
                None,
            ))
            .unwrap();

        let viewport = FinanceViewport::new(d("2026-12-07"), 10);
        let report = build_report(&store, today, viewport, &CategoryFilter::All);

        assert_eq!(report.today_balance_cents, -20_000);
        assert_eq!(report.unpaid_due_count, 1);
        assert_eq!(report.unpaid_due_cents, 20_000);

        let bal = |date_str: &str| {
            report
                .points
                .iter()
                .find(|p| p.date == d(date_str))
                .map(|p| p.balance_cents)
                .unwrap()
        };
        assert_eq!(bal("2026-12-07"), 0);
        assert_eq!(bal("2026-12-08"), -20_000);
        assert_eq!(bal("2026-12-10"), -20_000);
        assert_eq!(bal("2026-12-12"), -140_000);
        assert_eq!(bal("2026-12-15"), 110_000);

        assert_eq!(report.ledger.len(), 3);
        assert_eq!(report.ledger[0].status, LedgerStatus::Pending);
        assert_eq!(report.ledger[0].running_balance_cents, -20_000);
        assert_eq!(report.ledger[1].status, LedgerStatus::Scheduled);
        assert_eq!(report.ledger[1].running_balance_cents, -140_000);
        assert_eq!(report.ledger[2].running_balance_cents, 110_000);

        let later_vp = FinanceViewport::new(d("2026-12-11"), 6);
        let later_report = build_report(&store, today, later_vp, &CategoryFilter::All);
        assert_eq!(
            later_report
                .points
                .iter()
                .find(|p| p.date == d("2026-12-12"))
                .unwrap()
                .balance_cents,
            -140_000
        );

        store.toggle(past_bill).unwrap();
        let paid_report = build_report(&store, today, viewport, &CategoryFilter::All);
        assert_eq!(paid_report.unpaid_due_count, 0);
        assert_eq!(paid_report.unpaid_due_cents, 0);
        assert_eq!(paid_report.ledger[0].status, LedgerStatus::Paid);
        assert_eq!(paid_report.today_balance_cents, -20_000);
    }

    #[test]
    fn monthly_pnl_projects_recurring_without_double_counting_and_computes_savings_rate() {
        let today = d("2026-12-01");
        let mut store = Store::default();
        store
            .add(&priced_draft(
                "Rent",
                Some(today),
                FlowKind::Expense,
                180_000,
                Some("Housing"),
                Some(Rule {
                    frequency: Frequency::Months,
                    interval: 1,
                    ending: Ending::Never,
                }),
            ))
            .unwrap();
        store.ensure(d("2027-01-31")).unwrap();
        store
            .add(&priced_draft(
                "Salary",
                Some(d("2026-12-15")),
                FlowKind::Income,
                300_000,
                Some("Salary"),
                Some(Rule {
                    frequency: Frequency::Months,
                    interval: 1,
                    ending: Ending::Never,
                }),
            ))
            .unwrap();
        let undated_id = store
            .add(&priced_draft(
                "New Laptop",
                None,
                FlowKind::Expense,
                150_000,
                Some("Tech"),
                None,
            ))
            .unwrap();

        let viewport = FinanceViewport::new(d("2026-12-01"), 90);
        let report = build_report(&store, today, viewport, &CategoryFilter::All);
        assert_eq!(report.months.len(), 3);
        assert_eq!(report.months[0].in_cents, 300_000);
        assert_eq!(report.months[0].out_cents, 180_000);
        assert_eq!(report.months[0].net_cents, 120_000);
        assert!((report.months[0].savings_rate_pct.unwrap() - 40.0).abs() < 0.01);
        assert_eq!(report.undated_ids, vec![undated_id]);

        let housing = build_report(
            &store,
            today,
            viewport,
            &CategoryFilter::Named("housing".into()),
        );
        assert_eq!(housing.ledger.len(), 3);
        assert_eq!(housing.categories.len(), 2);
    }

    #[test]
    fn viewport_pan_and_zoom_clamp_safely() {
        let today = d("2026-12-01");
        let mut vp = FinanceTimeframe::M1.default_viewport(today);
        assert_eq!(vp.span_days, 30);
        assert_eq!(vp.start, d("2026-11-21"));
        assert_eq!(vp.end(), d("2026-12-20"));

        vp.zoom_around(0.5, 0.1);
        assert_eq!(vp.span_days, MIN_SPAN_DAYS);
        vp.zoom_around(0.5, 1000.0);
        assert_eq!(vp.span_days, MAX_SPAN_DAYS);
        vp.zoom_around(f64::NAN, -1.0);
        assert_eq!(vp.span_days, MAX_SPAN_DAYS);
        vp.pan_days(15);
        assert_eq!(vp.span_days, MAX_SPAN_DAYS);
    }

    #[test]
    fn completed_income_is_received_and_completed_expense_is_paid() {
        let today = d("2026-12-10");
        let mut store = Store::default();
        let income_id = store
            .add(&priced_draft(
                "Salary",
                Some(d("2026-12-08")),
                FlowKind::Income,
                250_000,
                Some("Salary"),
                None,
            ))
            .unwrap();
        let expense_id = store
            .add(&priced_draft(
                "Electric Bill",
                Some(d("2026-12-09")),
                FlowKind::Expense,
                20_000,
                Some("Utilities"),
                None,
            ))
            .unwrap();

        let viewport = FinanceViewport::new(d("2026-12-01"), 30);
        let before = build_report(&store, today, viewport, &CategoryFilter::All);
        assert_eq!(before.ledger[0].status, LedgerStatus::Pending);
        assert_eq!(before.ledger[1].status, LedgerStatus::Pending);

        store.toggle(income_id).unwrap();
        store.toggle(expense_id).unwrap();

        let after = build_report(&store, today, viewport, &CategoryFilter::All);
        assert_eq!(after.ledger[0].status, LedgerStatus::Received);
        assert_eq!(after.ledger[0].status.label(), "Received");
        assert_eq!(after.ledger[1].status, LedgerStatus::Paid);
        assert_eq!(after.ledger[1].status.label(), "Paid");
    }

    #[test]
    fn monthly_cashflow_trims_leading_and_trailing_zero_months_preserving_interior_zeros() {
        let today = d("2026-12-01");
        let mut store = Store::default();
        let viewport = FinanceViewport::new(d("2026-10-01"), 180);

        let empty_report = build_report(&store, today, viewport, &CategoryFilter::All);
        assert!(empty_report.months.is_empty());

        store
            .add(&priced_draft(
                "November Freelance",
                Some(d("2026-11-15")),
                FlowKind::Income,
                100_000,
                None,
                None,
            ))
            .unwrap();
        store
            .add(&priced_draft(
                "February Rent",
                Some(d("2027-02-01")),
                FlowKind::Expense,
                80_000,
                None,
                None,
            ))
            .unwrap();

        let report = build_report(&store, today, viewport, &CategoryFilter::All);
        let labels: Vec<&str> = report.months.iter().map(|m| m.label.as_str()).collect();
        assert_eq!(labels, vec!["Nov 2026", "Dec 2026", "Jan 2027", "Feb 2027"]);
        assert_eq!(report.months[1].in_cents, 0);
        assert_eq!(report.months[1].out_cents, 0);
        assert_eq!(report.months[2].in_cents, 0);
        assert_eq!(report.months[2].out_cents, 0);
    }

    #[test]
    fn transactions_stay_out_of_task_index_and_auto_settle_in_finance() {
        use crate::model::{Index, TransactionDraft};

        let today = d("2026-12-10");
        let mut store = Store::default();

        let tx_groceries = store
            .add_transaction(&TransactionDraft {
                title: "Groceries".into(),
                notes: String::new(),
                date: d("2026-12-08"),
                rule: None,
                finance: FinanceEntry {
                    kind: FlowKind::Expense,
                    cents: 8_500,
                    category: Some("Groceries".into()),
                },
            })
            .unwrap();
        let tx_salary = store
            .add_transaction(&TransactionDraft {
                title: "Salary".into(),
                notes: String::new(),
                date: d("2026-12-10"),
                rule: None,
                finance: FinanceEntry {
                    kind: FlowKind::Income,
                    cents: 300_000,
                    category: Some("Salary".into()),
                },
            })
            .unwrap();
        let tx_future = store
            .add_transaction(&TransactionDraft {
                title: "Netflix".into(),
                notes: String::new(),
                date: d("2026-12-20"),
                rule: None,
                finance: FinanceEntry {
                    kind: FlowKind::Expense,
                    cents: 1_500,
                    category: Some("Subscriptions".into()),
                },
            })
            .unwrap();
        let bill_task = store
            .add(&priced_draft(
                "Electric Bill",
                Some(d("2026-12-09")),
                FlowKind::Expense,
                14_000,
                Some("Utilities"),
                None,
            ))
            .unwrap();

        let index = Index::new(&store, today);
        assert_eq!(index.unfinished, 1);
        assert_eq!(index.overdue, vec![bill_task]);
        assert!(index.on(d("2026-12-08")).is_empty());
        assert!(index.on(d("2026-12-10")).is_empty());
        assert!(index.on(d("2026-12-20")).is_empty());

        let viewport = FinanceViewport::new(d("2026-12-01"), 30);
        let report = build_report(&store, today, viewport, &CategoryFilter::All);
        assert_eq!(report.ledger.len(), 4);

        assert_eq!(report.unpaid_due_count, 1);
        assert_eq!(report.unpaid_due_cents, 14_000);

        assert_eq!(report.window_in_cents, 300_000);
        assert_eq!(report.window_out_cents, 8_500 + 14_000 + 1_500);

        let status_for = |source: PricedSource| {
            report
                .ledger
                .iter()
                .find(|r| r.item.source == source)
                .unwrap()
                .status
        };
        assert_eq!(
            status_for(PricedSource::Transaction(tx_groceries)),
            LedgerStatus::Paid
        );
        assert_eq!(
            status_for(PricedSource::Task(bill_task)),
            LedgerStatus::Pending
        );
        assert_eq!(
            status_for(PricedSource::Transaction(tx_salary)),
            LedgerStatus::Received
        );
        assert_eq!(
            status_for(PricedSource::Transaction(tx_future)),
            LedgerStatus::Scheduled
        );
        assert!(
            known_categories(&store)
                .iter()
                .any(|c| c == "Subscriptions")
        );
    }

    #[test]
    fn convert_between_task_and_transaction_and_v3_backwards_compat() {
        use crate::model::{Index, TransactionDraft};

        let today = d("2026-12-10");
        let mut store = Store::default();
        let bill_id = store
            .add(&priced_draft(
                "Internet Bill",
                Some(d("2026-12-09")),
                FlowKind::Expense,
                7_000,
                Some("Utilities"),
                None,
            ))
            .unwrap();
        assert_eq!(Index::new(&store, today).overdue, vec![bill_id]);

        let tx_id = store
            .convert_task_to_transaction(
                bill_id,
                &TransactionDraft {
                    title: "Internet Auto-Pay".into(),
                    notes: String::new(),
                    date: d("2026-12-09"),
                    rule: None,
                    finance: FinanceEntry {
                        kind: FlowKind::Expense,
                        cents: 7_000,
                        category: Some("Utilities".into()),
                    },
                },
                false,
                d("2027-12-31"),
            )
            .unwrap();
        assert!(!store.tasks.contains_key(&bill_id));
        assert!(store.transactions.contains_key(&tx_id));
        assert!(Index::new(&store, today).overdue.is_empty());

        let json = serde_json::to_string(&store).unwrap();
        let reloaded: Store = serde_json::from_str(&json).unwrap();
        reloaded.validate().unwrap();
        assert_eq!(reloaded, store);

        let legacy_v3 = r#"{"version":3,"next_id":1,"tasks":{},"series":{}}"#;
        let legacy: Store = serde_json::from_str(legacy_v3).unwrap();
        legacy.validate().unwrap();
        assert!(legacy.transactions.is_empty());
        assert!(legacy.transaction_series.is_empty());

        let new_task_id = store
            .convert_transaction_to_task(
                tx_id,
                &priced_draft(
                    "Internet Bill",
                    Some(d("2026-12-09")),
                    FlowKind::Expense,
                    7_000,
                    Some("Utilities"),
                    None,
                ),
                false,
                d("2027-12-31"),
            )
            .unwrap();
        assert!(!store.transactions.contains_key(&tx_id));
        assert!(store.tasks.contains_key(&new_task_id));
        assert_eq!(Index::new(&store, today).overdue, vec![new_task_id]);
    }

    #[test]
    fn recurring_transaction_projects_auto_settles_and_supports_edits() {
        use crate::model::{Index, TransactionDraft};

        let today = d("2026-12-10");
        let mut store = Store::default();
        let series_id = store
            .add_transaction(&TransactionDraft {
                title: "Gym".into(),
                notes: String::new(),
                date: d("2026-12-01"),
                rule: Some(Rule {
                    frequency: Frequency::Months,
                    interval: 1,
                    ending: Ending::Count(3),
                }),
                finance: FinanceEntry {
                    kind: FlowKind::Expense,
                    cents: 5_000,
                    category: Some("Fitness".into()),
                },
            })
            .unwrap();
        store.ensure(d("2026-12-31")).unwrap();
        assert_eq!(store.transactions.len(), 1);
        assert!(Index::new(&store, today).dates.is_empty());

        let viewport = FinanceViewport::new(d("2026-12-01"), 90);
        let report = build_report(&store, today, viewport, &CategoryFilter::All);
        assert_eq!(report.ledger.len(), 3);
        assert_eq!(report.ledger[0].status, LedgerStatus::Paid);
        assert_eq!(report.ledger[1].status, LedgerStatus::Scheduled);
        assert_eq!(report.ledger[2].status, LedgerStatus::Scheduled);
        assert!(matches!(
            report.ledger[1].item.source,
            PricedSource::ProjectedTransaction { series, index: 1 } if series == series_id
        ));

        store.ensure(d("2027-02-28")).unwrap();
        let jan_id = store
            .transactions
            .values()
            .find(|t| t.date == d("2027-01-01"))
            .unwrap()
            .id;
        store
            .edit_transaction(
                jan_id,
                &TransactionDraft {
                    title: "Gym (Holiday Discount)".into(),
                    notes: String::new(),
                    date: d("2027-01-02"),
                    rule: None,
                    finance: FinanceEntry {
                        kind: FlowKind::Expense,
                        cents: 2_500,
                        category: Some("Fitness".into()),
                    },
                },
                false,
                d("2027-02-28"),
            )
            .unwrap();
        assert_eq!(store.transactions[&jan_id].finance.cents, 2_500);
        assert!(
            store.transactions[&jan_id]
                .occurrence
                .as_ref()
                .unwrap()
                .modified
        );
    }
}
