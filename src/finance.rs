use crate::model::{
    Budget, BudgetCadence, BudgetTarget, Date, FinanceEntry, FlowKind, Frequency, Id,
    MAX_FINANCE_CENTS, OverviewPeriodKind, PayCycleSource, Rule, Store, cmp_lowercase, month,
    shift_month,
};
use chrono::{Datelike, Duration};
use std::collections::{BTreeMap, BTreeSet};

pub const STARTER_CATEGORIES: &[&str] =
    &["Groceries", "Food", "Rent", "Utilities", "Transport", "Salary"];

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
    pub fortnights: Vec<WeeklyCashflow>,
    pub pay_cycle_cashflow_label: String,
    pub categories: Vec<CategorySummary>,
    pub ledger: Vec<LedgerRow>,
    pub undated_ids: Vec<Id>,
}

pub fn known_categories(store: &Store) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut used = Vec::new();
    let existing = store
        .tasks
        .values()
        .filter_map(|t| t.finance.as_ref().and_then(|f| f.category.as_deref()))
        .chain(
            store
                .series
                .values()
                .filter_map(|s| s.finance.as_ref().and_then(|f| f.category.as_deref())),
        )
        .chain(
            store
                .transactions
                .values()
                .filter_map(|tx| tx.finance.category.as_deref()),
        )
        .chain(
            store
                .transaction_series
                .values()
                .filter_map(|s| s.finance.category.as_deref()),
        );
    for cat in existing {
        if seen.insert(cat.to_lowercase()) {
            used.push(cat.to_owned());
        }
    }
    used.sort_by(|a, b| cmp_lowercase(a, b));
    for &starter in STARTER_CATEGORIES {
        if seen.insert(starter.to_lowercase()) {
            used.push(starter.to_owned());
        }
    }
    used
}

fn for_each_projected_occurrence(
    start_date: Date,
    rule: &crate::model::Rule,
    next_index: u32,
    stopped_before: Option<u32>,
    excluded: &BTreeSet<u32>,
    window: (Date, Date),
    mut on_occurrence: impl FnMut(u32, Date),
) {
    let (window_start, window_end) = window;
    let _ = rule.for_each_occurrence_from(
        start_date,
        next_index,
        stopped_before,
        window_end,
        |index, date| {
            if date >= window_start && !excluded.contains(&index) {
                on_occurrence(index, date);
            }
            Ok(true)
        },
    );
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
        for_each_projected_occurrence(
            series.start,
            &series.rule,
            series.next_index,
            series.stopped_before,
            &series.excluded,
            (start, end),
            |index, date| {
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
            },
        );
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
        for_each_projected_occurrence(
            series.start,
            &series.rule,
            series.next_index,
            series.stopped_before,
            &series.excluded,
            (start, end),
            |index, date| {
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
            },
        );
    }

    items.sort_by(|a, b| {
        a.date
            .cmp(&b.date)
            .then_with(|| a.priority.cmp(&b.priority))
            .then_with(|| cmp_lowercase(&a.title, &b.title))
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
                .then_with(|| cmp_lowercase(&a.label, &b.label))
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

struct BalanceAcc {
    before_date: Option<Date>,
    today: Date,
    has_any: bool,
    before_bal: i64,
    today_bal: i64,
}

impl BalanceAcc {
    fn add(&mut self, date: Date, signed: i64) {
        self.has_any = true;
        if let Some(limit) = self.before_date
            && date <= limit
        {
            self.before_bal = self.before_bal.saturating_add(signed);
        }
        if date <= self.today {
            self.today_bal = self.today_bal.saturating_add(signed);
        }
    }
}

fn balance_summary(store: &Store, before_date: Option<Date>, today: Date) -> (bool, i64, i64) {
    let mut acc = BalanceAcc {
        before_date,
        today,
        has_any: false,
        before_bal: 0,
        today_bal: 0,
    };
    let max_proj = before_date.map_or(today, |b| b.max(today));

    for task in store.tasks.values() {
        if let (Some(date), Some(finance)) = (task.due, task.finance.as_ref()) {
            acc.add(date, finance.signed_cents());
        }
    }
    for series in store.series.values() {
        if let Some(finance) = series.finance.as_ref() {
            let signed = finance.signed_cents();
            let _ = series.rule.for_each_occurrence_from(
                series.start,
                series.next_index,
                series.stopped_before,
                max_proj,
                |index, date| {
                    if !series.excluded.contains(&index) {
                        acc.add(date, signed);
                    }
                    Ok(true)
                },
            );
            if !acc.has_any
                && series
                    .stopped_before
                    .is_none_or(|stop| series.next_index < stop)
                && series.rule.at(series.start, series.next_index).is_some()
            {
                acc.has_any = true;
            }
        }
    }
    for tx in store.transactions.values() {
        acc.add(tx.date, tx.finance.signed_cents());
    }
    for series in store.transaction_series.values() {
        let signed = series.finance.signed_cents();
        let _ = series.rule.for_each_occurrence_from(
            series.start,
            series.next_index,
            series.stopped_before,
            max_proj,
            |index, date| {
                if !series.excluded.contains(&index) {
                    acc.add(date, signed);
                }
                Ok(true)
            },
        );
        if !acc.has_any
            && series
                .stopped_before
                .is_none_or(|stop| series.next_index < stop)
            && series.rule.at(series.start, series.next_index).is_some()
        {
            acc.has_any = true;
        }
    }
    (acc.has_any, acc.before_bal, acc.today_bal)
}

fn record_period_category(
    period_cats: &mut BTreeMap<Date, PeriodCategoryMap>,
    period_key: Date,
    cat_key: Option<String>,
    label: String,
    kind: FlowKind,
    cents: u64,
    cf_item: CashflowItem,
) {
    let acc = period_cats
        .entry(period_key)
        .or_default()
        .entry(cat_key)
        .or_insert_with(|| PeriodCategoryAcc {
            label,
            in_cents: 0,
            out_cents: 0,
            in_items: Vec::new(),
            out_items: Vec::new(),
        });
    match kind {
        FlowKind::Income => {
            acc.in_cents = acc.in_cents.saturating_add(cents);
            acc.in_items.push(cf_item);
        }
        FlowKind::Expense => {
            acc.out_cents = acc.out_cents.saturating_add(cents);
            acc.out_items.push(cf_item);
        }
    }
}

fn trim_and_reverse<T>(rows: &mut Vec<T>, has_activity: impl Fn(&T) -> bool) {
    if let (Some(first), Some(last)) = (
        rows.iter().position(&has_activity),
        rows.iter().rposition(&has_activity),
    ) {
        *rows = rows.drain(first..=last).collect();
        rows.reverse();
    } else {
        rows.clear();
    }
}

pub fn build_report(
    store: &Store,
    today: Date,
    viewport: FinanceViewport,
    filter: &CategoryFilter,
) -> FinanceReport {
    let start = viewport.start;
    let end = viewport.end();

    let start_prev = shift_days(start, -1);
    let before_limit = (start_prev < start).then_some(start_prev);
    let (has_any_activity, start_prev_balance, today_balance_cents) =
        balance_summary(store, before_limit, today);
    let window_items = collect_priced_items(store, start, end);

    let capacity = viewport.span_days.clamp(0, MAX_SPAN_DAYS) as usize;
    let mut daily = vec![(0u64, 0u64, 0i64); capacity];
    for item in &window_items {
        let idx = (item.date - start).num_days();
        if idx >= 0 && (idx as usize) < daily.len() {
            let entry = &mut daily[idx as usize];
            match item.finance.kind {
                FlowKind::Income => entry.0 = entry.0.saturating_add(item.finance.cents),
                FlowKind::Expense => entry.1 = entry.1.saturating_add(item.finance.cents),
            }
            entry.2 = entry.2.saturating_add(item.finance.signed_cents());
        }
    }

    let mut points = Vec::with_capacity(capacity);
    let mut running_day_balance = start_prev_balance;
    let mut cursor = start;
    for &(in_cents, out_cents, net_cents) in &daily {
        if cursor > end {
            break;
        }
        running_day_balance = running_day_balance.saturating_add(net_cents);
        points.push(BalancePoint {
            date: cursor,
            is_future: cursor > today,
            balance_cents: running_day_balance,
            in_cents,
            out_cents,
            net_cents,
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

    let resolved_pay_cycle = resolve_pay_cycle_source(store, store.finance_prefs.pay_cycle_source);
    let (pay_cycle_cashflow_label, fortnight_ranges) = if let Some(src) = resolved_pay_cycle {
        let ranges = pay_cycle_ranges_in_window(store, src, start, end);
        if ranges.is_empty() {
            (
                "Fortnightly".to_owned(),
                default_fortnight_ranges(start, end, today),
            )
        } else {
            ("Pay Cycle".to_owned(), ranges)
        }
    } else {
        (
            "Fortnightly".to_owned(),
            default_fortnight_ranges(start, end, today),
        )
    };
    let mut fortnight_totals: BTreeMap<Date, (Date, u64, u64)> = fortnight_ranges
        .iter()
        .map(|&(fs, fe)| (fs, (fe, 0, 0)))
        .collect();
    let mut fortnight_cats: BTreeMap<Date, PeriodCategoryMap> = BTreeMap::new();

    let mut ledger = Vec::new();
    let mut running_ledger_balance = start_prev_balance;
    for item in window_items {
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
        record_period_category(
            &mut month_cats,
            month(item.date),
            key.clone(),
            display.clone(),
            item.finance.kind,
            item.finance.cents,
            cf_item.clone(),
        );
        record_period_category(
            &mut week_cats,
            week_start(item.date),
            key.clone(),
            display.clone(),
            item.finance.kind,
            item.finance.cents,
            cf_item.clone(),
        );
        if let Some((&fs, (fe, in_c, out_c))) = fortnight_totals
            .range_mut(..=item.date)
            .next_back()
            && item.date <= *fe
        {
            match item.finance.kind {
                FlowKind::Income => *in_c = in_c.saturating_add(item.finance.cents),
                FlowKind::Expense => *out_c = out_c.saturating_add(item.finance.cents),
            }
            record_period_category(
                &mut fortnight_cats,
                fs,
                key,
                display,
                item.finance.kind,
                item.finance.cents,
                cf_item,
            );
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
    trim_and_reverse(&mut months, |m| m.in_cents > 0 || m.out_cents > 0);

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
    trim_and_reverse(&mut weeks, |w| w.in_cents > 0 || w.out_cents > 0);

    let mut fortnights: Vec<WeeklyCashflow> = fortnight_totals
        .into_iter()
        .map(|(fs, (fe, in_cents, out_cents))| {
            let net_cents = net_i64(in_cents, out_cents);
            let label = format_cashflow_range_label(fs, fe, spans_years);
            let (income_categories, expense_categories) = fortnight_cats
                .remove(&fs)
                .map(build_period_categories)
                .unwrap_or_default();
            WeeklyCashflow {
                week_start: fs,
                week_end: fe,
                label,
                is_future: fs > today,
                in_cents,
                out_cents,
                net_cents,
                income_categories,
                expense_categories,
            }
        })
        .collect();
    trim_and_reverse(&mut fortnights, |f| f.in_cents > 0 || f.out_cents > 0);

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
            .then_with(|| cmp_lowercase(&a.label, &b.label))
    });

    let (unpaid_due_count, unpaid_due_cents) = unpaid_due_totals(store, today);
    let undated_ids = undated_priced_ids(store, &CategoryFilter::All);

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
        fortnights,
        pay_cycle_cashflow_label,
        categories,
        ledger,
        undated_ids,
    }
}

pub fn format_sheet_date(date: Date) -> String {
    date.format("%d %b %Y").to_string()
}

pub fn format_sheet_amount(kind: FlowKind, cents: u64) -> String {
    FinanceEntry {
        kind,
        cents,
        category: None,
    }
    .format_signed()
}

struct ExprParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> ExprParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn parse_expr(&mut self) -> Result<f64, &'static str> {
        let mut left = self.parse_term()?;
        while let Some(op) = self.peek() {
            match op {
                b'+' => {
                    self.pos += 1;
                    left += self.parse_term()?;
                }
                b'-' => {
                    self.pos += 1;
                    left -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<f64, &'static str> {
        let mut left = self.parse_unary()?;
        while let Some(op) = self.peek() {
            match op {
                b'*' => {
                    self.pos += 1;
                    left *= self.parse_unary()?;
                }
                b'/' => {
                    self.pos += 1;
                    let right = self.parse_unary()?;
                    if right == 0.0 || !right.is_finite() {
                        return Err("Cannot divide by zero.");
                    }
                    left /= right;
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<f64, &'static str> {
        match self.peek() {
            Some(b'+') => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(b'-') => {
                self.pos += 1;
                Ok(-self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<f64, &'static str> {
        self.skip_ws();
        if self.bytes.get(self.pos) == Some(&b'$') {
            self.pos += 1;
            self.skip_ws();
        }
        if self.bytes.get(self.pos) == Some(&b'(') {
            self.pos += 1;
            let val = self.parse_expr()?;
            if self.peek() != Some(b')') {
                return Err("Invalid amount expression.");
            }
            self.pos += 1;
            return Ok(val);
        }
        let start = self.pos;
        let mut buf = String::new();
        let mut has_digit = false;
        let mut has_dot = false;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_digit() {
                has_digit = true;
                buf.push(b as char);
                self.pos += 1;
            } else if b == b',' {
                self.pos += 1;
            } else if b == b'.' && !has_dot {
                has_dot = true;
                buf.push('.');
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start || !has_digit {
            return Err("Invalid amount.");
        }
        buf.parse::<f64>().map_err(|_| "Invalid amount.")
    }
}

pub fn parse_sheet_amount(input: &str) -> Result<(FlowKind, u64), &'static str> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Enter an amount.");
    }
    let expr_str = trimmed.strip_prefix('=').unwrap_or(trimmed).trim();
    if expr_str.is_empty() {
        return Err("Enter an amount.");
    }
    let explicit_income = expr_str.starts_with('+');
    let mut parser = ExprParser::new(expr_str);
    let value = parser.parse_expr()?;
    if parser.peek().is_some() || !value.is_finite() {
        return Err("Invalid amount.");
    }
    let cents_f = (value.abs() * 100.0).round();
    if cents_f < 1.0 {
        return Err("Amount must be greater than $0.");
    }
    if cents_f > MAX_FINANCE_CENTS as f64 {
        return Err("Amount is too large.");
    }
    let cents = cents_f as u64;
    let kind = if explicit_income && value > 0.0 {
        FlowKind::Income
    } else {
        FlowKind::Expense
    };
    Ok((kind, cents))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LedgerPeriod {
    ThisWeek,
    PayCycle,
    ThisMonth,
    LastMonth,
    Months3,
    Year,
    All,
}

impl LedgerPeriod {
    pub const ALL: [Self; 7] = [
        Self::ThisWeek,
        Self::PayCycle,
        Self::ThisMonth,
        Self::LastMonth,
        Self::Months3,
        Self::Year,
        Self::All,
    ];

    pub fn label_for(self, pay_cycle_active: bool) -> &'static str {
        match self {
            Self::ThisWeek => "This Week",
            Self::PayCycle => {
                if pay_cycle_active {
                    "Pay Cycle"
                } else {
                    "Fortnight"
                }
            }
            Self::ThisMonth => "This Month",
            Self::LastMonth => "Last Month",
            Self::Months3 => "3M",
            Self::Year => "Year",
            Self::All => "All",
        }
    }

    pub fn label(self) -> &'static str {
        self.label_for(false)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LedgerSortColumn {
    Date,
    Title,
    Category,
    Amount,
    Status,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SortDirection {
    Desc,
    Asc,
}

impl SortDirection {
    pub fn toggle(self) -> Self {
        match self {
            Self::Desc => Self::Asc,
            Self::Asc => Self::Desc,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedgerQuery {
    pub period: LedgerPeriod,
    pub category: CategoryFilter,
    pub search: String,
    pub include_forecast: bool,
    pub sort_column: LedgerSortColumn,
    pub sort_direction: SortDirection,
}

impl Default for LedgerQuery {
    fn default() -> Self {
        Self {
            period: LedgerPeriod::ThisMonth,
            category: CategoryFilter::All,
            search: String::new(),
            include_forecast: false,
            sort_column: LedgerSortColumn::Date,
            sort_direction: SortDirection::Desc,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedgerViewReport {
    pub period_start: Date,
    pub period_end: Date,
    pub pay_cycle_active: bool,
    pub today_balance_cents: i64,
    pub filtered_in_cents: u64,
    pub filtered_out_cents: u64,
    pub filtered_net_cents: i64,
    pub unpaid_due_count: usize,
    pub unpaid_due_cents: u64,
    pub show_running_balance: bool,
    pub hidden_forecast_count: usize,
    pub rows: Vec<LedgerRow>,
    pub categories: Vec<String>,
    pub undated_ids: Vec<Id>,
}

fn month_end(date: Date) -> Date {
    shift_month(month(date), 1)
        .map(|next| shift_days(next, -1))
        .unwrap_or(date)
}

fn latest_materialized_priced_date(store: &Store) -> Option<Date> {
    let mut latest: Option<Date> = None;
    for task in store.tasks.values() {
        if let (Some(date), Some(_)) = (task.due, task.finance.as_ref()) {
            latest = Some(latest.map_or(date, |l| l.max(date)));
        }
    }
    for tx in store.transactions.values() {
        latest = Some(latest.map_or(tx.date, |l| l.max(tx.date)));
    }
    latest
}

fn ledger_status_for(item: &PricedItem, today: Date) -> LedgerStatus {
    match item.source {
        PricedSource::Task(_) if item.done => match item.finance.kind {
            FlowKind::Income => LedgerStatus::Received,
            FlowKind::Expense => LedgerStatus::Paid,
        },
        PricedSource::Task(_) if item.date <= today => LedgerStatus::Pending,
        PricedSource::Task(_) | PricedSource::ProjectedTask { .. } => LedgerStatus::Scheduled,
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
    }
}

fn status_sort_rank(status: LedgerStatus) -> u8 {
    match status {
        LedgerStatus::Pending => 0,
        LedgerStatus::Scheduled => 1,
        LedgerStatus::Paid => 2,
        LedgerStatus::Received => 3,
    }
}

pub fn build_ledger_view(store: &Store, today: Date, query: &LedgerQuery) -> LedgerViewReport {
    let resolved_pay_cycle = if query.period == LedgerPeriod::PayCycle {
        resolve_pay_cycle_source(store, store.finance_prefs.pay_cycle_source)
    } else {
        None
    };
    let pay_cycle_active = resolved_pay_cycle.is_some()
        || (query.period != LedgerPeriod::PayCycle
            && resolve_pay_cycle_source(store, store.finance_prefs.pay_cycle_source).is_some());
    let (period_start, forecast_end) = match query.period {
        LedgerPeriod::ThisWeek => {
            let ws = week_start(today);
            (ws, shift_days(ws, 6))
        }
        LedgerPeriod::PayCycle => resolved_pay_cycle
            .and_then(|src| pay_cycle_window(store, src, today, 0))
            .unwrap_or_else(|| {
                let ws = week_start(today);
                (ws, shift_days(ws, 13))
            }),
        LedgerPeriod::ThisMonth => (month(today), month_end(today)),
        LedgerPeriod::LastMonth => {
            let start = shift_month(month(today), -1).unwrap_or_else(|| month(today));
            (start, month_end(start))
        }
        LedgerPeriod::Months3 => (shift_days(today, -89), shift_days(today, 90)),
        LedgerPeriod::Year => (
            Date::from_ymd_opt(today.year(), 1, 1).unwrap_or(today),
            Date::from_ymd_opt(today.year(), 12, 31).unwrap_or(today),
        ),
        LedgerPeriod::All => {
            let earliest = earliest_priced_date(store);
            let latest_mat = latest_materialized_priced_date(store);
            let start = earliest.map_or(today, |e| e.min(today));
            let future_cap = shift_days(today, 365);
            let end = latest_mat.map_or(future_cap, |l| l.max(future_cap));
            (start, end)
        }
    };
    let period_end = if query.include_forecast {
        forecast_end
    } else {
        forecast_end.min(today)
    };

    let start_prev = shift_days(period_start, -1);
    let before_limit = (start_prev < period_start).then_some(start_prev);
    let (_, start_prev_balance, today_balance_cents) = balance_summary(store, before_limit, today);
    let window_items = collect_priced_items(store, period_start, forecast_end);

    let search_lower = query.search.trim().to_lowercase();
    let mut running_balance: i64 = start_prev_balance;
    let mut filtered_in_cents: u64 = 0;
    let mut filtered_out_cents: u64 = 0;
    let mut hidden_forecast_count: usize = 0;
    let mut rows = Vec::new();

    for item in window_items {
        running_balance = running_balance.saturating_add(item.finance.signed_cents());
        if !query.include_forecast && item.date > today {
            if query.category.matches(item.finance.category.as_deref()) {
                hidden_forecast_count = hidden_forecast_count.saturating_add(1);
            }
            continue;
        }
        if !query.category.matches(item.finance.category.as_deref()) {
            continue;
        }
        let status = ledger_status_for(&item, today);
        if !search_lower.is_empty() {
            let date_str = format_sheet_date(item.date).to_lowercase();
            let iso_str = item.date.format("%Y-%m-%d").to_string();
            let matches_search = item.title.to_lowercase().contains(&search_lower)
                || item
                    .finance
                    .category
                    .as_deref()
                    .is_some_and(|c| c.to_lowercase().contains(&search_lower))
                || date_str.contains(&search_lower)
                || iso_str.contains(&search_lower)
                || status.label().to_lowercase().contains(&search_lower);
            if !matches_search {
                continue;
            }
        }
        match item.finance.kind {
            FlowKind::Income => {
                filtered_in_cents = filtered_in_cents.saturating_add(item.finance.cents);
            }
            FlowKind::Expense => {
                filtered_out_cents = filtered_out_cents.saturating_add(item.finance.cents);
            }
        }
        rows.push(LedgerRow {
            item,
            status,
            running_balance_cents: running_balance,
        });
    }

    let show_running_balance = query.sort_column == LedgerSortColumn::Date
        && search_lower.is_empty()
        && query.category == CategoryFilter::All;

    if query.sort_column == LedgerSortColumn::Date {
        if query.sort_direction == SortDirection::Desc {
            rows.reverse();
        }
    } else {
        rows.sort_by(|a, b| {
            let ord = match query.sort_column {
                LedgerSortColumn::Date => unreachable!(),
                LedgerSortColumn::Title => cmp_lowercase(&a.item.title, &b.item.title)
                    .then_with(|| a.item.date.cmp(&b.item.date))
                    .then_with(|| a.item.source.cmp(&b.item.source)),
                LedgerSortColumn::Category => {
                    let ca = a.item.finance.category.as_deref();
                    let cb = b.item.finance.category.as_deref();
                    let cat_ord = match (ca, cb) {
                        (None, None) => std::cmp::Ordering::Equal,
                        (None, Some(_)) => std::cmp::Ordering::Greater,
                        (Some(_), None) => std::cmp::Ordering::Less,
                        (Some(sa), Some(sb)) => cmp_lowercase(sa, sb),
                    };
                    cat_ord
                        .then_with(|| a.item.date.cmp(&b.item.date))
                        .then_with(|| a.item.source.cmp(&b.item.source))
                }
                LedgerSortColumn::Amount => a
                    .item
                    .finance
                    .signed_cents()
                    .cmp(&b.item.finance.signed_cents())
                    .then_with(|| a.item.date.cmp(&b.item.date))
                    .then_with(|| a.item.source.cmp(&b.item.source)),
                LedgerSortColumn::Status => status_sort_rank(a.status)
                    .cmp(&status_sort_rank(b.status))
                    .then_with(|| a.item.date.cmp(&b.item.date))
                    .then_with(|| a.item.source.cmp(&b.item.source)),
            };
            match query.sort_direction {
                SortDirection::Asc => ord,
                SortDirection::Desc => ord.reverse(),
            }
        });
    }

    let (unpaid_due_count, unpaid_due_cents) = unpaid_due_totals(store, today);
    let undated_ids = undated_priced_ids(store, &query.category);

    LedgerViewReport {
        period_start,
        period_end,
        pay_cycle_active,
        today_balance_cents,
        filtered_in_cents,
        filtered_out_cents,
        filtered_net_cents: net_i64(filtered_in_cents, filtered_out_cents),
        unpaid_due_count,
        unpaid_due_cents,
        show_running_balance,
        hidden_forecast_count,
        rows,
        categories: known_categories(store),
        undated_ids,
    }
}

fn unpaid_due_totals(store: &Store, today: Date) -> (usize, u64) {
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
    (unpaid_due_count, unpaid_due_cents)
}

fn undated_priced_ids(store: &Store, filter: &CategoryFilter) -> Vec<Id> {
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
            .then_with(|| cmp_lowercase(&a.title, &b.title))
            .then_with(|| a.id.cmp(&b.id))
    });
    undated.into_iter().map(|t| t.id).collect()
}

fn format_cashflow_range_label(start: Date, end: Date, include_year: bool) -> String {
    if start.year() != end.year() {
        format!("{} – {}", start.format("%-d %b '%y"), end.format("%-d %b '%y"))
    } else if include_year {
        format!("{} – {}", start.format("%-d %b"), end.format("%-d %b '%y"))
    } else {
        format!("{} – {}", start.format("%-d %b"), end.format("%-d %b"))
    }
}

fn default_fortnight_ranges(start: Date, end: Date, today: Date) -> Vec<(Date, Date)> {
    let anchor = week_start(today);
    let ws_start = week_start(start);
    let block_idx = (ws_start - anchor).num_days().div_euclid(14);
    let mut cursor = shift_days(anchor, block_idx * 14);
    let mut ranges = Vec::new();
    while cursor <= end && ranges.len() < 120 {
        let fe = shift_days(cursor, 13);
        if fe >= start {
            ranges.push((cursor, fe));
        }
        let next = shift_days(cursor, 14);
        if next <= cursor {
            break;
        }
        cursor = next;
    }
    ranges
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PayCycleOption {
    pub source: PayCycleSource,
    pub label: String,
}

pub fn recurring_income_sources(store: &Store) -> Vec<PayCycleOption> {
    let mut options: Vec<(String, Id, u8, PayCycleOption)> = Vec::new();
    for series in store.transaction_series.values() {
        if series.finance.kind == FlowKind::Income
            && series
                .stopped_before
                .is_none_or(|stop| series.next_index < stop)
            && series.rule.at(series.start, 0).is_some()
        {
            options.push((
                series.title.to_lowercase(),
                series.id,
                0,
                PayCycleOption {
                    source: PayCycleSource::TransactionSeries(series.id),
                    label: series.title.clone(),
                },
            ));
        }
    }
    for series in store.series.values() {
        if series
            .finance
            .as_ref()
            .is_some_and(|f| f.kind == FlowKind::Income)
            && series
                .stopped_before
                .is_none_or(|stop| series.next_index < stop)
            && series.rule.at(series.start, 0).is_some()
        {
            options.push((
                series.title.to_lowercase(),
                series.id,
                1,
                PayCycleOption {
                    source: PayCycleSource::TaskSeries(series.id),
                    label: series.title.clone(),
                },
            ));
        }
    }
    options.sort_by(|a, b| {
        cmp_lowercase(&a.0, &b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    options.into_iter().map(|(_, _, _, opt)| opt).collect()
}

fn resolve_pay_cycle_source_from(
    sources: &[PayCycleOption],
    preferred: Option<PayCycleSource>,
) -> Option<PayCycleSource> {
    if let Some(pref) = preferred
        && sources.iter().any(|opt| opt.source == pref)
    {
        return Some(pref);
    }
    if sources.len() == 1 {
        Some(sources[0].source)
    } else {
        None
    }
}

pub fn resolve_pay_cycle_source(
    store: &Store,
    preferred: Option<PayCycleSource>,
) -> Option<PayCycleSource> {
    let sources = recurring_income_sources(store);
    resolve_pay_cycle_source_from(&sources, preferred)
}

fn pay_cycle_series_spec(
    store: &Store,
    source: PayCycleSource,
) -> Option<(Date, &Rule, Option<u32>)> {
    match source {
        PayCycleSource::TransactionSeries(id) => {
            let s = store.transaction_series.get(&id)?;
            if s.finance.kind != FlowKind::Income {
                return None;
            }
            Some((s.start, &s.rule, s.stopped_before))
        }
        PayCycleSource::TaskSeries(id) => {
            let s = store.series.get(&id)?;
            if s.finance.as_ref().is_none_or(|f| f.kind != FlowKind::Income) {
                return None;
            }
            Some((s.start, &s.rule, s.stopped_before))
        }
    }
}

fn pay_cycle_anchor_and_step(
    start_date: Date,
    rule: &Rule,
    stopped_before: Option<u32>,
    anchor: Date,
) -> Option<(Date, u32)> {
    let occ_at = |i: u32| -> Option<Date> {
        if stopped_before.is_some_and(|stop| i >= stop) {
            None
        } else {
            rule.at(start_date, i)
        }
    };
    let first = occ_at(0)?;
    let anchor_idx = if anchor < first {
        0
    } else if !matches!(rule.frequency, Frequency::RRule { .. }) {
        let mut lo = 0u32;
        let mut hi = 1u32;
        while hi < 10_000 && occ_at(hi).is_some_and(|d| d <= anchor) {
            lo = hi;
            hi = (hi * 2).min(10_000);
        }
        let mut l = lo;
        let mut r = hi;
        while l + 1 < r {
            let mid = l + (r - l) / 2;
            if occ_at(mid).is_some_and(|d| d <= anchor) {
                l = mid;
            } else {
                r = mid;
            }
        }
        if occ_at(l + 1).is_some_and(|n| n <= anchor) {
            return None;
        }
        l
    } else {
        let mut found = None;
        for i in 0..10_000u32 {
            occ_at(i)?;
            let next = occ_at(i + 1);
            if next.is_none_or(|n| anchor < n) {
                found = Some(i);
                break;
            }
        }
        found?
    };
    Some((first, anchor_idx))
}

fn pay_cycle_window_at_index(
    start_date: Date,
    rule: &Rule,
    stopped_before: Option<u32>,
    first: Date,
    target_i64: i64,
) -> Option<(Date, Date)> {
    let occ_at = |i: u32| -> Option<Date> {
        if stopped_before.is_some_and(|stop| i >= stop) {
            None
        } else {
            rule.at(start_date, i)
        }
    };
    if target_i64 < 0 {
        let step = occ_at(1).map(|d1| (d1 - first).num_days().max(1)).unwrap_or(14);
        let cs = shift_days(first, target_i64.saturating_mul(step));
        let ce = shift_days(cs, step.saturating_sub(1));
        return Some((cs, ce));
    }
    let target = u32::try_from(target_i64).ok()?;
    let cs = occ_at(target)?;
    let ce = if let Some(next) = occ_at(target + 1) {
        shift_days(next, -1).max(cs)
    } else {
        let step = if target > 0 {
            occ_at(target - 1)
                .map(|prev| (cs - prev).num_days().max(1))
                .unwrap_or(14)
        } else {
            14
        };
        shift_days(cs, step.saturating_sub(1))
    };
    Some((cs, ce))
}

fn pay_cycle_ranges_in_window(
    store: &Store,
    source: PayCycleSource,
    start: Date,
    end: Date,
) -> Vec<(Date, Date)> {
    let Some((start_date, rule, stopped_before)) = pay_cycle_series_spec(store, source) else {
        return Vec::new();
    };
    let Some((first, anchor_idx)) = pay_cycle_anchor_and_step(start_date, rule, stopped_before, start)
    else {
        return Vec::new();
    };
    let mut ranges = Vec::new();
    let mut seen_starts = BTreeSet::new();
    let mut offset = 0i32;
    while let Some((cs, ce)) = pay_cycle_window_at_index(
        start_date,
        rule,
        stopped_before,
        first,
        i64::from(anchor_idx).saturating_add(i64::from(offset)),
    ) {
        if cs > end || !seen_starts.insert(cs) {
            break;
        }
        if ce >= start {
            ranges.push((cs, ce));
        }
        if ce >= end || ranges.len() >= 120 {
            break;
        }
        offset = offset.saturating_add(1);
    }
    ranges
}

pub fn pay_cycle_window(
    store: &Store,
    source: PayCycleSource,
    anchor: Date,
    offset: i32,
) -> Option<(Date, Date)> {
    let (start_date, rule, stopped_before) = pay_cycle_series_spec(store, source)?;
    let (first, anchor_idx) = pay_cycle_anchor_and_step(start_date, rule, stopped_before, anchor)?;
    let target_i64 = i64::from(anchor_idx).saturating_add(i64::from(offset));
    pay_cycle_window_at_index(start_date, rule, stopped_before, first, target_i64)
}

fn overview_period_window_resolved(
    store: &Store,
    today: Date,
    kind: OverviewPeriodKind,
    resolved_pay_cycle: Option<PayCycleSource>,
    offset: i32,
) -> (Date, Date, String, bool) {
    match kind {
        OverviewPeriodKind::Week => {
            let ws = shift_days(week_start(today), i64::from(offset).saturating_mul(7));
            let we = shift_days(ws, 6);
            let label = format_cashflow_range_label(
                ws,
                we,
                ws.year() != today.year() || ws.year() != we.year(),
            );
            (ws, we, label, false)
        }
        OverviewPeriodKind::Fortnight => {
            let ws = shift_days(week_start(today), i64::from(offset).saturating_mul(14));
            let we = shift_days(ws, 13);
            let label = format_cashflow_range_label(
                ws,
                we,
                ws.year() != today.year() || ws.year() != we.year(),
            );
            (ws, we, label, false)
        }
        OverviewPeriodKind::Month => {
            let ms = shift_month(month(today), offset).unwrap_or_else(|| month(today));
            let me = month_end(ms);
            let label = ms.format("%B %Y").to_string();
            (ms, me, label, false)
        }
        OverviewPeriodKind::PayCycle => {
            if let Some(src) = resolved_pay_cycle
                && let Some((cs, ce)) = pay_cycle_window(store, src, today, offset)
            {
                let label = format_cashflow_range_label(
                    cs,
                    ce,
                    cs.year() != today.year() || cs.year() != ce.year(),
                );
                return (cs, ce, label, true);
            }
            let ws = shift_days(week_start(today), i64::from(offset).saturating_mul(7));
            let we = shift_days(ws, 6);
            let label = format_cashflow_range_label(
                ws,
                we,
                ws.year() != today.year() || ws.year() != we.year(),
            );
            (ws, we, label, false)
        }
    }
}

pub fn overview_period_window(
    store: &Store,
    today: Date,
    kind: OverviewPeriodKind,
    pay_source: Option<PayCycleSource>,
    offset: i32,
) -> (Date, Date, String, bool) {
    let resolved = if kind == OverviewPeriodKind::PayCycle {
        resolve_pay_cycle_source(store, pay_source)
    } else {
        None
    };
    overview_period_window_resolved(store, today, kind, resolved, offset)
}

pub fn scaled_budget_cents(
    base_cents: u64,
    cadence: BudgetCadence,
    window_start: Date,
    window_end: Date,
) -> u64 {
    let window_days = (window_end - window_start).num_days().saturating_add(1).max(1);
    match (cadence, window_days) {
        (BudgetCadence::Weekly, 7) | (BudgetCadence::Fortnightly, 14) => base_cents,
        (BudgetCadence::Weekly, 14) => base_cents.saturating_mul(2),
        (BudgetCadence::Fortnightly, 7) => ((base_cents as f64) * 0.5).round() as u64,
        (BudgetCadence::Monthly, _)
            if window_start == month(window_start) && window_end == month_end(window_start) =>
        {
            base_cents
        }
        _ => {
            let native_days = match cadence {
                BudgetCadence::Weekly => 7.0,
                BudgetCadence::Fortnightly => 14.0,
                BudgetCadence::Monthly => 365.25 / 12.0,
            };
            ((base_cents as f64) * (window_days as f64 / native_days))
                .round()
                .max(0.0) as u64
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetStatus {
    OnTrack,
    Nearing,
    Over,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BudgetProgress {
    pub budget: Budget,
    pub scaled_limit_cents: u64,
    pub carried_cents: i64,
    pub effective_limit_cents: u64,
    pub actual_cents: u64,
    pub scheduled_cents: u64,
    pub total_spent_cents: u64,
    pub remaining_cents: i64,
    pub status: BudgetStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnbudgetedCategory {
    pub category: Option<String>,
    pub label: String,
    pub actual_cents: u64,
    pub scheduled_cents: u64,
    pub total_spent_cents: u64,
    pub count: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum OverviewFilter {
    #[default]
    All,
    Category(String),
    OtherUnbudgeted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverviewReport {
    pub period_start: Date,
    pub period_end: Date,
    pub period_label: String,
    pub pay_cycle_active: bool,
    pub pay_cycle_options: Vec<PayCycleOption>,
    pub resolved_pay_cycle: Option<PayCycleSource>,
    pub income_actual_cents: u64,
    pub income_scheduled_cents: u64,
    pub income_total_cents: u64,
    pub spent_actual_cents: u64,
    pub spent_scheduled_cents: u64,
    pub spent_total_cents: u64,
    pub net_cents: i64,
    pub today_balance_cents: i64,
    pub unpaid_due_count: usize,
    pub unpaid_due_cents: u64,
    pub budget_total_limit_cents: Option<u64>,
    pub budget_remaining_cents: Option<i64>,
    pub budget_summary_subtitle: String,
    pub overall_budget: Option<BudgetProgress>,
    pub category_budgets: Vec<BudgetProgress>,
    pub other_spending: Vec<UnbudgetedCategory>,
    pub other_spending_total_cents: u64,
    pub transactions: Vec<LedgerRow>,
    pub categories: Vec<String>,
    pub undated_ids: Vec<Id>,
}

const MAX_ROLLOVER_PERIODS: usize = 260;

fn native_period_start(cadence: BudgetCadence, d: Date) -> Date {
    match cadence {
        BudgetCadence::Weekly | BudgetCadence::Fortnightly => week_start(d),
        BudgetCadence::Monthly => month(d),
    }
}

fn native_period_end(cadence: BudgetCadence, start: Date) -> Date {
    match cadence {
        BudgetCadence::Weekly => shift_days(start, 6),
        BudgetCadence::Fortnightly => shift_days(start, 13),
        BudgetCadence::Monthly => month_end(start),
    }
}

fn next_native_period_start(cadence: BudgetCadence, start: Date) -> Option<Date> {
    match cadence {
        BudgetCadence::Weekly => {
            let next = shift_days(start, 7);
            (next > start).then_some(next)
        }
        BudgetCadence::Fortnightly => {
            let next = shift_days(start, 14);
            (next > start).then_some(next)
        }
        BudgetCadence::Monthly => shift_month(start, 1),
    }
}

fn rollover_periods_before(
    cadence: BudgetCadence,
    start_date: Date,
    window_start: Date,
) -> Vec<(Date, Date)> {
    let earliest_allowed = match cadence {
        BudgetCadence::Weekly => shift_days(window_start, -(MAX_ROLLOVER_PERIODS as i64 * 7)),
        BudgetCadence::Fortnightly => shift_days(window_start, -(MAX_ROLLOVER_PERIODS as i64 * 14)),
        BudgetCadence::Monthly => {
            shift_month(month(window_start), -(MAX_ROLLOVER_PERIODS as i32))
                .unwrap_or(Date::MIN)
        }
    };
    let mut p_start = native_period_start(cadence, start_date.max(earliest_allowed));
    let mut periods = Vec::new();
    while periods.len() < MAX_ROLLOVER_PERIODS {
        let p_end = native_period_end(cadence, p_start);
        if p_end >= window_start {
            break;
        }
        periods.push((p_start, p_end));
        let Some(next) = next_native_period_start(cadence, p_start) else {
            break;
        };
        p_start = next;
    }
    periods
}

fn budget_matches_item(target: &BudgetTarget, item: &PricedItem) -> bool {
    if item.finance.kind != FlowKind::Expense {
        return false;
    }
    match target {
        BudgetTarget::Overall => true,
        BudgetTarget::Category(cat) => item
            .finance
            .category
            .as_deref()
            .is_some_and(|c| c.eq_ignore_ascii_case(cat)),
    }
}

fn budget_status_for(total_spent_cents: u64, effective_limit_cents: u64) -> BudgetStatus {
    if total_spent_cents > effective_limit_cents {
        BudgetStatus::Over
    } else if effective_limit_cents == 0
        || u128::from(total_spent_cents) * 100 < u128::from(effective_limit_cents) * 80
    {
        BudgetStatus::OnTrack
    } else {
        BudgetStatus::Nearing
    }
}

fn budget_matches_raw(target: &BudgetTarget, category: Option<&str>) -> bool {
    match target {
        BudgetTarget::Overall => true,
        BudgetTarget::Category(cat) => category.is_some_and(|c| c.eq_ignore_ascii_case(cat)),
    }
}

fn collect_rollover_expenses(store: &Store, start: Date, end: Date) -> Vec<(Date, u64, Option<&str>)> {
    if start > end {
        return Vec::new();
    }
    let mut expenses = Vec::new();
    for task in store.tasks.values() {
        if let (Some(date), Some(finance)) = (task.due, task.finance.as_ref())
            && finance.kind == FlowKind::Expense
            && date >= start
            && date <= end
        {
            expenses.push((date, finance.cents, finance.category.as_deref()));
        }
    }
    for series in store.series.values() {
        if let Some(finance) = series.finance.as_ref()
            && finance.kind == FlowKind::Expense
        {
            let cat = finance.category.as_deref();
            for_each_projected_occurrence(
                series.start,
                &series.rule,
                series.next_index,
                series.stopped_before,
                &series.excluded,
                (start, end),
                |_, date| expenses.push((date, finance.cents, cat)),
            );
        }
    }
    for tx in store.transactions.values() {
        if tx.finance.kind == FlowKind::Expense && tx.date >= start && tx.date <= end {
            expenses.push((tx.date, tx.finance.cents, tx.finance.category.as_deref()));
        }
    }
    for series in store.transaction_series.values() {
        if series.finance.kind == FlowKind::Expense {
            let cat = series.finance.category.as_deref();
            for_each_projected_occurrence(
                series.start,
                &series.rule,
                series.next_index,
                series.stopped_before,
                &series.excluded,
                (start, end),
                |_, date| expenses.push((date, series.finance.cents, cat)),
            );
        }
    }
    expenses.sort_unstable_by_key(|&(date, _, _)| date);
    expenses
}

pub fn build_overview_report(
    store: &Store,
    today: Date,
    kind: OverviewPeriodKind,
    pay_source: Option<PayCycleSource>,
    offset: i32,
    filter: &OverviewFilter,
) -> OverviewReport {
    let pay_cycle_options = recurring_income_sources(store);
    let resolved_pay_cycle = resolve_pay_cycle_source_from(&pay_cycle_options, pay_source);
    let (period_start, period_end, period_label, pay_cycle_active) =
        overview_period_window_resolved(store, today, kind, resolved_pay_cycle, offset);

    let mut rollover_periods_by_budget: BTreeMap<Id, Vec<(Date, Date)>> = BTreeMap::new();
    let mut rollover_earliest: Option<Date> = None;
    for budget in store.budgets.values() {
        if budget.rollover {
            let periods = rollover_periods_before(budget.cadence, budget.start_date, period_start);
            if let Some(&(first_start, _)) = periods.first() {
                rollover_earliest = Some(rollover_earliest.map_or(first_start, |e| e.min(first_start)));
            }
            rollover_periods_by_budget.insert(budget.id, periods);
        }
    }

    let start_prev = shift_days(period_start, -1);
    let before_limit = (start_prev < period_start).then_some(start_prev);
    let (_, start_prev_balance, today_balance_cents) =
        balance_summary(store, before_limit, today);
    let window_items = collect_priced_items(store, period_start, period_end);
    let rollover_expenses = if let Some(r_earliest) = rollover_earliest
        && r_earliest <= start_prev
        && start_prev < period_start
    {
        collect_rollover_expenses(store, r_earliest, start_prev)
    } else {
        Vec::new()
    };

    let mut running_balance: i64 = start_prev_balance;
    let mut income_actual_cents: u64 = 0;
    let mut income_scheduled_cents: u64 = 0;
    let mut spent_actual_cents: u64 = 0;
    let mut spent_scheduled_cents: u64 = 0;
    let mut window_items_with_balance: Vec<(PricedItem, i64)> =
        Vec::with_capacity(window_items.len());

    for item in window_items {
        running_balance = running_balance.saturating_add(item.finance.signed_cents());
        let is_scheduled = item.date > today;
        match item.finance.kind {
            FlowKind::Income => {
                if is_scheduled {
                    income_scheduled_cents = income_scheduled_cents.saturating_add(item.finance.cents);
                } else {
                    income_actual_cents = income_actual_cents.saturating_add(item.finance.cents);
                }
            }
            FlowKind::Expense => {
                if is_scheduled {
                    spent_scheduled_cents = spent_scheduled_cents.saturating_add(item.finance.cents);
                } else {
                    spent_actual_cents = spent_actual_cents.saturating_add(item.finance.cents);
                }
            }
        }
        window_items_with_balance.push((item, running_balance));
    }

    let income_total_cents = income_actual_cents.saturating_add(income_scheduled_cents);
    let spent_total_cents = spent_actual_cents.saturating_add(spent_scheduled_cents);
    let net_cents = net_i64(income_total_cents, spent_total_cents);

    let budgeted_cat_keys: BTreeSet<String> = store
        .budgets
        .values()
        .filter_map(|b| match &b.target {
            BudgetTarget::Category(cat) => Some(cat.to_lowercase()),
            BudgetTarget::Overall => None,
        })
        .collect();

    let mut overall_budget: Option<BudgetProgress> = None;
    let mut category_budgets: Vec<BudgetProgress> = Vec::new();

    for budget in store.budgets.values() {
        let scaled_limit_cents =
            scaled_budget_cents(budget.cents, budget.cadence, period_start, period_end);
        let mut carried_cents: i64 = 0;
        if let Some(periods) = rollover_periods_by_budget.get(&budget.id) {
            let native_limit = budget.cents.min(i64::MAX as u64) as i64;
            for &(p_start, p_end) in periods {
                let mut native_spent: u64 = 0;
                let start_idx = rollover_expenses.partition_point(|&(date, _, _)| date < p_start);
                for &(date, cents, category) in &rollover_expenses[start_idx..] {
                    if date > p_end {
                        break;
                    }
                    if budget_matches_raw(&budget.target, category) {
                        native_spent = native_spent.saturating_add(cents);
                    }
                }
                let delta = native_limit.saturating_sub(native_spent.min(i64::MAX as u64) as i64);
                carried_cents = carried_cents.saturating_add(delta);
            }
        }
        let effective_limit_cents =
            (scaled_limit_cents.min(i64::MAX as u64) as i64)
                .saturating_add(carried_cents)
                .max(0) as u64;

        let mut actual_cents: u64 = 0;
        let mut scheduled_cents: u64 = 0;
        for (item, _) in &window_items_with_balance {
            if budget_matches_item(&budget.target, item) {
                if item.date > today {
                    scheduled_cents = scheduled_cents.saturating_add(item.finance.cents);
                } else {
                    actual_cents = actual_cents.saturating_add(item.finance.cents);
                }
            }
        }
        let total_spent_cents = actual_cents.saturating_add(scheduled_cents);
        let remaining_cents = (effective_limit_cents.min(i64::MAX as u64) as i64)
            .saturating_sub(total_spent_cents.min(i64::MAX as u64) as i64);
        let status = budget_status_for(total_spent_cents, effective_limit_cents);
        let progress = BudgetProgress {
            budget: budget.clone(),
            scaled_limit_cents,
            carried_cents,
            effective_limit_cents,
            actual_cents,
            scheduled_cents,
            total_spent_cents,
            remaining_cents,
            status,
        };
        match &budget.target {
            BudgetTarget::Overall => overall_budget = Some(progress),
            BudgetTarget::Category(_) => category_budgets.push(progress),
        }
    }

    category_budgets.sort_by(|a, b| {
        let la = match &a.budget.target {
            BudgetTarget::Category(s) => s.as_str(),
            BudgetTarget::Overall => "",
        };
        let lb = match &b.budget.target {
            BudgetTarget::Category(s) => s.as_str(),
            BudgetTarget::Overall => "",
        };
        cmp_lowercase(la, lb).then_with(|| a.budget.id.cmp(&b.budget.id))
    });

    let mut other_map: BTreeMap<Option<String>, UnbudgetedCategory> = BTreeMap::new();
    for (item, _) in &window_items_with_balance {
        if item.finance.kind != FlowKind::Expense {
            continue;
        }
        let cat_lower = item.finance.category.as_deref().map(str::to_lowercase);
        if cat_lower
            .as_ref()
            .is_some_and(|key| budgeted_cat_keys.contains(key))
        {
            continue;
        }
        let entry = other_map.entry(cat_lower).or_insert_with(|| UnbudgetedCategory {
            category: item.finance.category.clone(),
            label: item
                .finance
                .category
                .clone()
                .unwrap_or_else(|| "Uncategorized".to_owned()),
            actual_cents: 0,
            scheduled_cents: 0,
            total_spent_cents: 0,
            count: 0,
        });
        if item.date > today {
            entry.scheduled_cents = entry.scheduled_cents.saturating_add(item.finance.cents);
        } else {
            entry.actual_cents = entry.actual_cents.saturating_add(item.finance.cents);
        }
        entry.total_spent_cents = entry.total_spent_cents.saturating_add(item.finance.cents);
        entry.count = entry.count.saturating_add(1);
    }

    let mut other_spending: Vec<UnbudgetedCategory> = other_map.into_values().collect();
    other_spending.sort_by(|a, b| {
        b.total_spent_cents
            .cmp(&a.total_spent_cents)
            .then_with(|| a.category.is_none().cmp(&b.category.is_none()))
            .then_with(|| cmp_lowercase(&a.label, &b.label))
    });
    let other_spending_total_cents: u64 = other_spending
        .iter()
        .map(|u| u.total_spent_cents)
        .fold(0u64, u64::saturating_add);

    let (budget_total_limit_cents, budget_remaining_cents, budget_summary_subtitle) =
        if let Some(overall) = &overall_budget {
            let rem = (overall.effective_limit_cents.min(i64::MAX as u64) as i64)
                .saturating_sub(spent_total_cents.min(i64::MAX as u64) as i64);
            (
                Some(overall.effective_limit_cents),
                Some(rem),
                "Overall cap".to_owned(),
            )
        } else if !category_budgets.is_empty() {
            let total_limit = category_budgets
                .iter()
                .map(|b| b.effective_limit_cents)
                .fold(0u64, u64::saturating_add);
            let total_budgeted_spent = category_budgets
                .iter()
                .map(|b| b.total_spent_cents)
                .fold(0u64, u64::saturating_add);
            let rem = (total_limit.min(i64::MAX as u64) as i64)
                .saturating_sub(total_budgeted_spent.min(i64::MAX as u64) as i64);
            let subtitle = if category_budgets.len() == 1 {
                "Across 1 budget".to_owned()
            } else {
                format!("Across {} budgets", category_budgets.len())
            };
            (Some(total_limit), Some(rem), subtitle)
        } else {
            (None, None, "No budgets set".to_owned())
        };

    let mut transactions: Vec<LedgerRow> = window_items_with_balance
        .into_iter()
        .filter(|(item, _)| match filter {
            OverviewFilter::All => true,
            OverviewFilter::Category(cat) => item
                .finance
                .category
                .as_deref()
                .is_some_and(|c| c.eq_ignore_ascii_case(cat)),
            OverviewFilter::OtherUnbudgeted => {
                item.finance.kind == FlowKind::Expense
                    && item
                        .finance
                        .category
                        .as_deref()
                        .is_none_or(|c| !budgeted_cat_keys.contains(&c.to_lowercase()))
            }
        })
        .map(|(item, bal)| {
            let status = ledger_status_for(&item, today);
            LedgerRow {
                item,
                status,
                running_balance_cents: bal,
            }
        })
        .collect();

    transactions.sort_by(|a, b| {
        b.item
            .date
            .cmp(&a.item.date)
            .then_with(|| a.item.priority.cmp(&b.item.priority))
            .then_with(|| cmp_lowercase(&a.item.title, &b.item.title))
            .then_with(|| a.item.source.cmp(&b.item.source))
    });

    let (unpaid_due_count, unpaid_due_cents) = unpaid_due_totals(store, today);
    let undated_ids = undated_priced_ids(store, &CategoryFilter::All);

    OverviewReport {
        period_start,
        period_end,
        period_label,
        pay_cycle_active,
        pay_cycle_options,
        resolved_pay_cycle,
        income_actual_cents,
        income_scheduled_cents,
        income_total_cents,
        spent_actual_cents,
        spent_scheduled_cents,
        spent_total_cents,
        net_cents,
        today_balance_cents,
        unpaid_due_count,
        unpaid_due_cents,
        budget_total_limit_cents,
        budget_remaining_cents,
        budget_summary_subtitle,
        overall_budget,
        category_budgets,
        other_spending,
        other_spending_total_cents,
        transactions,
        categories: known_categories(store),
        undated_ids,
    }
}

#[cfg(test)]
mod tests;
