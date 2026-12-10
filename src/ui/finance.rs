use super::*;
use crate::finance::{
    BalancePoint, CashflowCategory, CashflowItem, CategoryFilter, FinanceReport, FinanceTimeframe,
    FinanceViewport, LedgerPeriod, LedgerQuery, LedgerViewReport, MAX_SPAN_DAYS, MIN_SPAN_DAYS,
    OverviewFilter, OverviewReport, build_ledger_view, build_overview_report, build_report,
};
use crate::model::{BudgetDraft, FinancePrefs, OverviewPeriodKind, PayCycleSource};
use std::collections::BTreeSet;

const CHART_HEIGHT: f32 = 270.0;
const WEEKLY_COLLAPSED_LIMIT: usize = 8;
pub(super) const FINANCE_MAX_WIDTH: f32 = 1240.0;

pub(super) fn finance_column_layout(available_w: f32) -> (f32, f32) {
    let min_pad = 8.0;
    let max_inner = (available_w - min_pad * 2.0).max(200.0);
    let content_w = max_inner.min(FINANCE_MAX_WIDTH);
    let left_pad = ((available_w - content_w) * 0.5).floor().max(min_pad);
    (left_pad, content_w)
}

pub(super) fn finance_content_rect(viewport: Rect) -> Rect {
    let (left_pad, content_w) = finance_column_layout(viewport.width());
    Rect::from_min_max(
        pos2(viewport.left() + left_pad, viewport.top() + 4.0),
        pos2(viewport.left() + left_pad + content_w, viewport.bottom()),
    )
}

pub(super) fn finance_section_gaps(viewport_h: f32) -> (f32, f32) {
    if viewport_h < 520.0 {
        (10.0, 10.0)
    } else {
        (16.0, 12.0)
    }
}

pub(super) fn finance_panel_margin(width: f32) -> Margin {
    if width >= 760.0 {
        Margin::symmetric(18, 16)
    } else {
        Margin::symmetric(14, 12)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FinanceTab {
    Overview,
    Ledger,
    Trends,
}

pub(super) enum FinanceAction {
    EditTask(Id),
    EditTransaction(Id),
    EditProjectedTask {
        series: Id,
        index: u32,
        date: Date,
    },
    EditProjectedTransaction {
        series: Id,
        index: u32,
        date: Date,
    },
    ToggleTask(Id),
    QuickAddTransaction {
        title: String,
        date: Date,
        finance: FinanceEntry,
    },
    InlineUpdateTransaction {
        id: Id,
        title: String,
        date: Date,
        finance: FinanceEntry,
        future: bool,
    },
    InlineUpdateTask {
        id: Id,
        title: String,
        date: Date,
        finance: FinanceEntry,
        future: bool,
    },
    InlineUpdateProjectedTransaction {
        series: Id,
        index: u32,
        orig_date: Date,
        title: String,
        date: Date,
        finance: FinanceEntry,
        future: bool,
    },
    InlineUpdateProjectedTask {
        series: Id,
        index: u32,
        orig_date: Date,
        title: String,
        date: Date,
        finance: FinanceEntry,
        future: bool,
    },
    DeleteTransaction {
        id: Id,
        future: bool,
    },
    DeleteTask {
        id: Id,
        future: bool,
    },
    DeleteProjectedTransaction {
        series: Id,
        index: u32,
        orig_date: Date,
        future: bool,
    },
    DeleteProjectedTask {
        series: Id,
        index: u32,
        orig_date: Date,
        future: bool,
    },
    AddBudget(BudgetDraft),
    EditBudget(Id, BudgetDraft),
    RemoveBudget(Id),
    SetFinancePrefs(FinancePrefs),
    OpenLedgerFiltered {
        period: LedgerPeriod,
        category: CategoryFilter,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ProjectedOp {
    OpenEditor,
    InlineUpdate {
        title: String,
        date: Date,
        finance: FinanceEntry,
        future: bool,
    },
    Delete {
        future: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PendingProjected {
    Task {
        series: Id,
        index: u32,
        op: ProjectedOp,
    },
    Transaction {
        series: Id,
        index: u32,
        op: ProjectedOp,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CashflowPeriod {
    Monthly,
    Fortnightly,
    Weekly,
}

type OverviewCacheKey = (
    Date,
    OverviewPeriodKind,
    Option<PayCycleSource>,
    i32,
    OverviewFilter,
);
type TrendsCacheKey = (Date, FinanceViewport, CategoryFilter);
type LedgerCacheKey = (Date, LedgerQuery);

#[derive(Default)]
pub(super) struct FinanceReportCache {
    snapshot: Option<Arc<Snapshot>>,
    overview: Option<(OverviewCacheKey, Arc<OverviewReport>)>,
    trends: Option<(TrendsCacheKey, Arc<FinanceReport>)>,
    ledger: Option<(LedgerCacheKey, Arc<LedgerViewReport>)>,
}

impl FinanceReportCache {
    fn sync_snapshot(&mut self, snapshot: &Arc<Snapshot>) {
        if self
            .snapshot
            .as_ref()
            .is_none_or(|cached| !Arc::ptr_eq(cached, snapshot))
        {
            self.snapshot = Some(snapshot.clone());
            self.overview = None;
            self.trends = None;
            self.ledger = None;
        }
    }
}

pub(super) struct FinanceState {
    pub(super) tab: FinanceTab,
    pub(super) prev_tab: FinanceTab,
    pub(super) tab_switch_started: Option<f64>,
    pub(super) overview: finance_overview::OverviewState,
    pub(super) sheet: finance_sheet::LedgerSheetState,
    pub(super) timeframe: FinanceTimeframe,
    pub(super) viewport: Option<FinanceViewport>,
    pub(super) category: CategoryFilter,
    pub(super) pending_projected: Option<PendingProjected>,
    pub(super) pan_remainder_days: f32,
    pub(super) hovered_date: Option<Date>,
    pub(super) cashflow_period: CashflowPeriod,
    pub(super) show_forecast: bool,
    pub(super) weekly_expanded: bool,
    pub(super) fortnightly_expanded: bool,
    pub(super) expanded_months: BTreeSet<Date>,
    pub(super) expanded_fortnights: BTreeSet<Date>,
    pub(super) expanded_weeks: BTreeSet<Date>,
    report_cache: FinanceReportCache,
}

impl Default for FinanceState {
    fn default() -> Self {
        Self {
            tab: FinanceTab::Overview,
            prev_tab: FinanceTab::Overview,
            tab_switch_started: None,
            overview: finance_overview::OverviewState::default(),
            sheet: finance_sheet::LedgerSheetState::default(),
            timeframe: FinanceTimeframe::M1,
            viewport: None,
            category: CategoryFilter::All,
            pending_projected: None,
            pan_remainder_days: 0.0,
            hovered_date: None,
            cashflow_period: CashflowPeriod::Monthly,
            show_forecast: false,
            weekly_expanded: false,
            fortnightly_expanded: false,
            expanded_months: BTreeSet::new(),
            expanded_fortnights: BTreeSet::new(),
            expanded_weeks: BTreeSet::new(),
            report_cache: FinanceReportCache::default(),
        }
    }
}

pub(super) enum FinanceReportRef<'a> {
    Overview(&'a OverviewReport),
    Ledger(&'a LedgerViewReport),
    Trends(&'a FinanceReport),
}

impl FinanceState {
    pub(super) fn active_viewport(&self, today: Date) -> FinanceViewport {
        self.viewport
            .unwrap_or_else(|| self.timeframe.default_viewport(today))
    }

    pub(super) fn select_timeframe(&mut self, timeframe: FinanceTimeframe, today: Date) {
        self.timeframe = timeframe;
        self.viewport = Some(timeframe.default_viewport(today));
        self.pan_remainder_days = 0.0;
        self.hovered_date = None;
        self.weekly_expanded = false;
        self.fortnightly_expanded = false;
    }

    pub(super) fn reset_to_today(&mut self, today: Date) {
        self.viewport = Some(self.timeframe.default_viewport(today));
        self.pan_remainder_days = 0.0;
        self.hovered_date = None;
    }

    pub(super) fn overview_report(
        &mut self,
        snapshot: &Arc<Snapshot>,
        today: Date,
    ) -> Arc<OverviewReport> {
        self.report_cache.sync_snapshot(snapshot);
        if let Some((key, report)) = &self.report_cache.overview
            && key.0 == today
            && key.1 == self.overview.period
            && key.2 == self.overview.pay_cycle_source
            && key.3 == self.overview.period_offset
            && key.4 == self.overview.filter
        {
            return report.clone();
        }
        let report = Arc::new(build_overview_report(
            &snapshot.store,
            today,
            self.overview.period,
            self.overview.pay_cycle_source,
            self.overview.period_offset,
            &self.overview.filter,
        ));
        let key = (
            today,
            self.overview.period,
            self.overview.pay_cycle_source,
            self.overview.period_offset,
            self.overview.filter.clone(),
        );
        self.report_cache.overview = Some((key, report.clone()));
        report
    }

    pub(super) fn report(&mut self, snapshot: &Arc<Snapshot>, today: Date) -> Arc<FinanceReport> {
        self.report_cache.sync_snapshot(snapshot);
        let viewport = self.active_viewport(today);
        if let Some((key, report)) = &self.report_cache.trends
            && key.0 == today
            && key.1 == viewport
            && key.2 == self.category
        {
            return report.clone();
        }
        let report = Arc::new(build_report(&snapshot.store, today, viewport, &self.category));
        let key = (today, viewport, self.category.clone());
        self.report_cache.trends = Some((key, report.clone()));
        report
    }

    pub(super) fn ledger_report(
        &mut self,
        snapshot: &Arc<Snapshot>,
        today: Date,
    ) -> Arc<LedgerViewReport> {
        self.report_cache.sync_snapshot(snapshot);
        if let Some((key, report)) = &self.report_cache.ledger
            && key.0 == today
            && key.1 == self.sheet.query
        {
            return report.clone();
        }
        let report = Arc::new(build_ledger_view(
            &snapshot.store,
            today,
            &self.sheet.query,
        ));
        let key = (today, self.sheet.query.clone());
        self.report_cache.ledger = Some((key, report.clone()));
        report
    }

    pub(super) fn focus_quick_entry(&mut self, today: Date) {
        match self.tab {
            FinanceTab::Overview => self.overview.focus_quick_add(today),
            FinanceTab::Ledger => self.sheet.focus_entry_row(today),
            FinanceTab::Trends => {
                self.tab = FinanceTab::Overview;
                self.overview.focus_quick_add(today);
            }
        }
    }

    pub(super) fn has_modal(&self) -> bool {
        self.sheet.has_modal() || self.overview.has_modal()
    }

    pub(super) fn switch_tab(&mut self, next: FinanceTab, now: f64) {
        if self.tab != next {
            self.prev_tab = self.tab;
            self.tab = next;
            self.tab_switch_started = Some(now);
        }
    }

    pub(super) fn render_toolbar_controls(
        &mut self,
        ui: &mut Ui,
        frame_time: f64,
        saving: bool,
    ) {
        const TABS_RTL: [FinanceTab; 3] = [
            FinanceTab::Trends,
            FinanceTab::Ledger,
            FinanceTab::Overview,
        ];
        let idx_of = |t: FinanceTab| match t {
            FinanceTab::Trends => 0,
            FinanceTab::Ledger => 1,
            FinanceTab::Overview => 2,
        };
        let to_idx = idx_of(self.tab);
        let progress = self.tab_switch_started.map_or(1.0, |started| {
            motion::progress(ui.ctx(), started, motion::MOVEMENT)
        });
        if progress >= 1.0 {
            self.tab_switch_started = None;
        }
        let from_idx = if self.tab_switch_started.is_some() {
            idx_of(self.prev_tab)
        } else {
            to_idx
        };
        let buttons = components::animated_selection(
            ui,
            &["Trends", "Ledger", "Overview"],
            from_idx,
            to_idx,
            progress,
        );
        for (tab, button) in TABS_RTL.into_iter().zip(buttons) {
            if button.clicked() {
                self.switch_tab(tab, frame_time);
                ui.ctx().request_repaint();
            }
        }
        if saving {
            ui.add_space(10.0);
            ui.label(RichText::new("Saving…").size(12.0).color(MUTED));
            ui.add_space(4.0);
            ui.add(Spinner::new().size(13.0).color(MUTED));
        }
    }

    pub(super) fn render_main(
        &mut self,
        ui: &mut Ui,
        report_ref: Option<FinanceReportRef<'_>>,
        today: Date,
        can_submit: bool,
        out_actions: &mut Vec<FinanceAction>,
    ) {
        match (self.tab, report_ref) {
            (FinanceTab::Overview, Some(FinanceReportRef::Overview(overview))) => {
                self.overview
                    .render(ui, overview, today, can_submit, out_actions);
            }
            (FinanceTab::Ledger, Some(FinanceReportRef::Ledger(ledger))) => {
                self.sheet
                    .render(ui, ledger, today, can_submit, out_actions);
            }
            (FinanceTab::Trends, Some(FinanceReportRef::Trends(report))) => {
                let viewport = ui.available_rect_before_wrap();
                let (kpi_gap, bar_gap) = finance_section_gaps(viewport.height());
                let section_gap = if viewport.height() < 520.0 { 16.0 } else { 22.0 };
                let bottom_margin = if viewport.height() < 520.0 { 16 } else { 24 };
                let chart_height = if viewport.height() < 460.0 {
                    210.0
                } else if viewport.width() >= 1100.0 && viewport.height() >= 680.0 {
                    300.0
                } else {
                    CHART_HEIGHT
                };
                let scroll = ScrollArea::vertical()
                    .id_salt("finance_main_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let (left_pad, inner_w) = finance_column_layout(ui.available_width());
                        let chart_h = if viewport.height() < 460.0 {
                            210.0
                        } else if inner_w >= 1100.0 && viewport.height() >= 680.0 {
                            300.0
                        } else {
                            chart_height
                        };
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            if left_pad > 0.0 {
                                ui.add_space(left_pad);
                            }
                            Frame::new()
                                .inner_margin(Margin {
                                    left: 0,
                                    right: 0,
                                    top: 4,
                                    bottom: bottom_margin,
                                })
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(inner_w);
                                        render_summary_strip(ui, inner_w, report, today);
                                        ui.add_space(kpi_gap);
                                        self.render_chart_controls(ui, inner_w, today);
                                        ui.add_space(bar_gap);
                                        self.render_balance_chart_panel(
                                            ui, inner_w, chart_h, report, today,
                                        );
                                        ui.add_space(section_gap);
                                        self.render_cashflow_section(ui, report);
                                    });
                                });
                        });
                    });
                components::paint_scroll_edge_fades(
                    ui.painter(),
                    viewport,
                    PAPER,
                    false,
                    true,
                    scroll.state.clamped_offset().y,
                    scroll.content_size.y,
                );
            }
            _ => {}
        }
    }

    pub(super) fn render_sidebar(
        &self,
        ui: &mut Ui,
        store: &Store,
        undated_ids: &[Id],
        out_actions: &mut Vec<FinanceAction>,
    ) {
        let viewport = ui.available_rect_before_wrap();
        let scroll = ScrollArea::vertical()
            .id_salt("finance_sidebar_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.label(strong_text("Undated", 15.0).color(SIDEBAR_UNDATED));
                ui.add_space(8.0);
                for &id in undated_ids {
                    let Some(task) = store.tasks.get(&id) else {
                        continue;
                    };
                    let Some(finance) = task.finance.as_ref() else {
                        continue;
                    };
                    let resp = render_sidebar_priced_card(ui, task, finance);
                    if resp.clicked() {
                        out_actions.push(FinanceAction::EditTask(id));
                    }
                    ui.add_space(TASK_GAP);
                }
            });
        components::paint_scroll_edge_fades(
            ui.painter(),
            viewport,
            RAIL,
            true,
            true,
            scroll.state.clamped_offset().y,
            scroll.content_size.y,
        );
    }
}

pub(super) fn finance_panel_frame(margin: Margin) -> Frame {
    Frame::new()
        .fill(BASE)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(PANEL_RADIUS))
        .inner_margin(margin)
}

pub(super) fn format_currency_cents(cents: u64) -> String {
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
    format!("${grouped}.{rem:02}")
}

pub(super) fn format_signed_currency_cents(cents: i64) -> String {
    if cents == 0 {
        "$0.00".into()
    } else if cents > 0 {
        format!("+{}", format_currency_cents(cents as u64))
    } else {
        format!("-{}", format_currency_cents(cents.unsigned_abs()))
    }
}

pub(super) fn format_balance_currency_cents(cents: i64) -> String {
    if cents < 0 {
        format!("-{}", format_currency_cents(cents.unsigned_abs()))
    } else {
        format_currency_cents(cents as u64)
    }
}

pub(super) fn signed_color(cents: i64) -> Color32 {
    if cents > 0 {
        FINANCE_POSITIVE
    } else if cents < 0 {
        RED
    } else {
        MUTED
    }
}

pub(super) fn flow_color(kind: FlowKind) -> Color32 {
    match kind {
        FlowKind::Income => FINANCE_POSITIVE,
        FlowKind::Expense => RED,
    }
}

pub(super) fn paint_rounded_rect(
    painter: &Painter,
    rect: Rect,
    radius: u8,
    fill: Color32,
    stroke: Option<Stroke>,
) {
    let mut bg = Shape::rect_filled(rect, CornerRadius::same(radius), fill);
    continuous_corners(&mut bg);
    painter.add(bg);
    if let Some(stroke) = stroke {
        let mut border =
            Shape::rect_stroke(rect, CornerRadius::same(radius), stroke, StrokeKind::Inside);
        continuous_corners(&mut border);
        painter.add(border);
    }
}

pub(super) fn ellipsized_galley(
    painter: &Painter,
    text: String,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<Galley> {
    let mut job = text::LayoutJob::single_section(text, TextFormat::simple(font, color));
    job.wrap = text::TextWrapping {
        max_width,
        max_rows: 1,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    painter.layout_job(job)
}

pub(super) fn paint_item_title_with_badges(
    painter: &Painter,
    x: f32,
    cy: f32,
    max_total_w: f32,
    title: &str,
    recurring: bool,
    is_task: bool,
) -> bool {
    let badge_w = if is_task { 42.0 } else { 0.0 };
    let repeat_w = if recurring { 18.0 } else { 0.0 };
    let max_w = (max_total_w - badge_w - repeat_w).max(24.0);
    let galley = ellipsized_galley(
        painter,
        title.to_owned(),
        FontId::proportional(13.0),
        INK,
        max_w,
    );
    let elided = galley.elided;
    let title_w = galley.size().x;
    painter.galley(pos2(x, cy - galley.size().y * 0.5), galley, INK);
    let mut cursor_x = x + title_w + 8.0;
    let right_limit = x + max_total_w;
    if recurring && cursor_x + 12.0 <= right_limit {
        components::paint_repeat_icon(painter, pos2(cursor_x + 4.0, cy), MUTED);
        cursor_x += 16.0;
    }
    if is_task && cursor_x + 34.0 <= right_limit {
        let badge = Rect::from_center_size(pos2(cursor_x + 17.0, cy), vec2(34.0, 18.0));
        paint_rounded_rect(
            painter,
            badge,
            CONTROL_RADIUS,
            PAPER,
            Some(Stroke::new(1.0, LINE)),
        );
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            "Task",
            strong_font(10.0),
            MUTED,
        );
    }
    elided
}

pub(super) fn render_empty_state(
    ui: &mut Ui,
    message: &str,
    action_label: Option<&str>,
) -> bool {
    let mut clicked = false;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        components::balanced_label(ui, RichText::new(message).size(13.5).color(MUTED));
        if let Some(label) = action_label
            && components::action(ui, label, components::ButtonKind::Secondary).clicked()
        {
            clicked = true;
        }
    });
    clicked
}

pub(super) fn render_category_suggestions_popup(
    ctx: &Context,
    id_salt: &str,
    anchor: Rect,
    query: &str,
    categories: &[String],
) -> (Option<String>, Option<Rect>) {
    let needle = query.trim().to_lowercase();
    let matches: Vec<&String> = categories
        .iter()
        .filter(|c| needle.is_empty() || c.to_lowercase().contains(&needle))
        .filter(|c| !c.eq_ignore_ascii_case(query.trim()))
        .take(6)
        .collect();
    if matches.is_empty() {
        return (None, None);
    }
    let popup_w = anchor.width().max(150.0);
    let est_h = (matches.len() as f32) * 28.0 + 12.0;
    let viewport = ctx.content_rect();
    let pos_y = if anchor.bottom() + 4.0 + est_h <= viewport.bottom() - 8.0
        || anchor.top() - 4.0 - est_h < viewport.top() + 8.0
    {
        anchor.bottom() + 4.0
    } else {
        (anchor.top() - 4.0 - est_h).max(viewport.top() + 8.0)
    };
    let pos_x = anchor.left().clamp(
        viewport.left() + 8.0,
        (viewport.right() - popup_w - 10.0).max(viewport.left() + 8.0),
    );
    let mut chosen = None;
    let area_resp = Area::new(egui::Id::unique(id_salt))
        .order(Order::Foreground)
        .fixed_pos(pos2(pos_x, pos_y))
        .show(ctx, |ui| {
            Frame::popup(ui.style())
                .fill(BASE)
                .stroke(Stroke::new(1.0, LINE))
                .corner_radius(CornerRadius::same(CARD_RADIUS))
                .shadow(popup_shadow())
                .inner_margin(Margin::same(5))
                .show(ui, |ui| {
                    ui.set_width(popup_w);
                    ui.set_max_width(popup_w);
                    let row_radius = concentric_radius(CARD_RADIUS, 5);
                    for cat in matches {
                        let (r, btn) = ui.allocate_exact_size(vec2(popup_w, 28.0), Sense::click());
                        if btn.hovered() {
                            paint_rounded_rect(ui.painter(), r, row_radius, HOVER, None);
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        let galley = ellipsized_galley(
                            ui.painter(),
                            cat.clone(),
                            FontId::proportional(12.5),
                            INK,
                            (popup_w - 16.0).max(24.0),
                        );
                        let elided = galley.elided;
                        ui.painter().galley(
                            pos2(r.left() + 8.0, r.center().y - galley.size().y * 0.5),
                            galley,
                            INK,
                        );
                        let clicked = btn.clicked()
                            || (btn.hovered() && ui.input(|i| i.pointer.primary_pressed()));
                        if elided {
                            btn.on_hover_text(cat);
                        }
                        if clicked {
                            chosen = Some(cat.clone());
                        }
                    }
                });
        });
    (chosen, Some(area_resp.response.rect))
}

impl FinanceState {
    fn render_chart_controls(&mut self, ui: &mut Ui, width: f32, today: Date) {
        let active_vp = self.active_viewport(today);
        ui.allocate_ui_with_layout(
            vec2(width, components::ACTION_HEIGHT),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for tf in FinanceTimeframe::ALL {
                    let is_selected = self.timeframe == tf && active_vp.span_days == tf.span_days();
                    if components::selectable(ui, is_selected, tf.label()).clicked() {
                        self.select_timeframe(tf, today);
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if components::action(ui, "Today", components::ButtonKind::Secondary).clicked()
                    {
                        self.reset_to_today(today);
                    }
                });
            },
        );
    }

    fn render_balance_chart_panel(
        &mut self,
        ui: &mut Ui,
        panel_width: f32,
        chart_height: f32,
        report: &FinanceReport,
        today: Date,
    ) {
        finance_panel_frame(finance_panel_margin(panel_width)).show(ui, |ui| {
            let range_text = if report.start.year() == report.end.year() {
                format!(
                    "{} – {}",
                    report.start.format("%-d %b"),
                    report.end.format("%-d %b %Y")
                )
            } else {
                format!(
                    "{} – {}",
                    report.start.format("%-d %b %Y"),
                    report.end.format("%-d %b %Y")
                )
            };
            let balance_color = signed_color(report.today_balance_cents);
            let active_vp = self.active_viewport(today);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(RichText::new("Balance Today").size(12.0).color(MUTED));
                        ui.label(RichText::new("·").size(12.0).color(MUTED));
                        ui.label(strong_text(range_text, 12.5).color(INK));
                    });
                    ui.label(
                        strong_text(
                            format_balance_currency_cents(report.today_balance_cents),
                            22.0,
                        )
                        .color(balance_color),
                    );
                });
                let show_hint = ui.available_width() >= 420.0;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let can_zoom_in = active_vp.span_days > MIN_SPAN_DAYS;
                    let can_zoom_out = active_vp.span_days < MAX_SPAN_DAYS;
                    if ui
                        .add_enabled_ui(can_zoom_in, |ui| {
                            components::icon_action(
                                ui,
                                components::Icon::Plus,
                                components::ButtonKind::Secondary,
                                "Zoom In",
                            )
                            .on_hover_text("Zoom In · Drag chart to pan · Ctrl+Scroll to zoom")
                        })
                        .inner
                        .clicked()
                    {
                        let mut vp = self.active_viewport(today);
                        vp.zoom_around(0.5, 0.74);
                        self.viewport = Some(vp);
                    }
                    if ui
                        .add_enabled_ui(can_zoom_out, |ui| {
                            components::icon_action(
                                ui,
                                components::Icon::Minus,
                                components::ButtonKind::Secondary,
                                "Zoom Out",
                            )
                            .on_hover_text("Zoom Out · Drag chart to pan · Ctrl+Scroll to zoom")
                        })
                        .inner
                        .clicked()
                    {
                        let mut vp = self.active_viewport(today);
                        vp.zoom_around(0.5, 1.35);
                        self.viewport = Some(vp);
                    }
                    if show_hint {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Drag to pan  ·  Ctrl+Scroll to zoom")
                                .size(11.5)
                                .color(MUTED),
                        );
                    }
                });
            });
            ui.add_space(10.0);
            let avail_w = ui.available_width().max(200.0);
            let (rect, response) =
                ui.allocate_exact_size(vec2(avail_w, chart_height), Sense::click_and_drag());
            let prev_hover = self.hovered_date;
            self.paint_unified_balance_chart(ui, rect, &response, report, today);
            if self.hovered_date != prev_hover {
                ui.ctx().request_repaint();
            }
        });
    }

    fn paint_unified_balance_chart(
        &mut self,
        ui: &Ui,
        rect: Rect,
        response: &Response,
        report: &FinanceReport,
        today: Date,
    ) {
        let painter = ui.painter_at(rect);
        if report.points.is_empty() {
            self.hovered_date = None;
            return;
        }

        let mut raw_min = i64::MAX;
        let mut raw_max = i64::MIN;
        for pt in &report.points {
            raw_min = raw_min.min(pt.balance_cents);
            raw_max = raw_max.max(pt.balance_cents);
        }
        let (min_val, max_val, tick_vals) = nice_currency_bounds(raw_min, raw_max);
        let range = max_val.saturating_sub(min_val).max(1);
        let max_tick_w = tick_vals
            .iter()
            .map(|&v| {
                painter
                    .layout_no_wrap(format_balance_cents(v), FontId::proportional(11.0), MUTED)
                    .size()
                    .x
            })
            .fold(0.0_f32, f32::max);
        let left_pad = (max_tick_w + 16.0).clamp(58.0, (rect.width() * 0.34).max(58.0));
        let right_pad = 12.0;
        let top_pad = 20.0;
        let bottom_pad = 26.0;
        let plot = Rect::from_min_max(
            pos2(rect.left() + left_pad, rect.top() + top_pad),
            pos2(rect.right() - right_pad, rect.bottom() - bottom_pad),
        );
        if plot.width() <= 10.0 || plot.height() <= 10.0 {
            self.hovered_date = None;
            return;
        }

        if response.dragged() {
            let dx = response.drag_delta().x;
            if dx.is_finite() && dx.abs() > 0.01 {
                let mut vp = self.active_viewport(today);
                let days_per_px = (vp.span_days.saturating_sub(1).max(1) as f32) / plot.width();
                let delta_f = -dx * days_per_px + self.pan_remainder_days;
                let whole = delta_f.trunc();
                self.pan_remainder_days = delta_f - whole;
                if whole.is_finite() && whole != 0.0 {
                    vp.pan_days(whole as i64);
                    self.viewport = Some(vp);
                }
            }
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }

        if response.hovered()
            && let Some(pointer) = response.hover_pos()
            && plot.expand2(vec2(8.0, 8.0)).contains(pointer)
        {
            let (ctrl, scroll_y, zoom_delta) = ui.input(|i| {
                let ctrl = i.modifiers.ctrl || i.modifiers.command;
                let wheel_y: f32 = i
                    .raw
                    .events
                    .iter()
                    .filter_map(|e| match e {
                        Event::MouseWheel { delta, .. } => Some(delta.y),
                        _ => None,
                    })
                    .sum();
                let sy = if i.smooth_scroll_delta.y.abs() > 0.5 {
                    i.smooth_scroll_delta.y
                } else {
                    wheel_y
                };
                (ctrl, sy, i.zoom_delta())
            });
            let scale = if ctrl && scroll_y.is_finite() && scroll_y.abs() > 0.5 {
                Some(if scroll_y > 0.0 { 0.85 } else { 1.18 })
            } else if zoom_delta.is_finite() && (zoom_delta - 1.0).abs() > 0.01 {
                Some((1.0 / f64::from(zoom_delta)).clamp(0.5, 2.0))
            } else {
                None
            };
            if let Some(scale) = scale {
                let frac =
                    ((pointer.x - plot.left()) / plot.width().max(1.0)).clamp(0.0, 1.0) as f64;
                let mut vp = self.active_viewport(today);
                vp.zoom_around(frac, scale);
                self.viewport = Some(vp);
                ui.input_mut(|i| {
                    i.smooth_scroll_delta.y = 0.0;
                });
            }
        }

        let y_of = |cents: i64| -> f32 {
            let t = (cents.saturating_sub(min_val) as f64 / range as f64).clamp(0.0, 1.0);
            plot.bottom() - (t as f32) * plot.height()
        };
        let n = report.points.len();
        let x_of = |i: usize| -> f32 {
            if n <= 1 {
                plot.center().x
            } else {
                plot.left() + (i as f32 / (n - 1) as f32) * plot.width()
            }
        };

        let mut ticks: Vec<(i64, f32)> = tick_vals.into_iter().map(|v| (v, y_of(v))).collect();
        ticks.sort_by(|a, b| a.1.total_cmp(&b.1));
        ticks.dedup_by(|a, b| (a.1 - b.1).abs() < 20.0 && a.0 != 0 && b.0 != 0);
        for (val, y) in ticks {
            let stroke = if val == 0 {
                Stroke::new(1.25, LINE)
            } else {
                Stroke::new(0.75, LINE)
            };
            painter.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], stroke);
            painter.text(
                pos2(plot.left() - 8.0, y),
                Align2::RIGHT_CENTER,
                format_balance_cents(val),
                FontId::proportional(11.0),
                MUTED,
            );
        }

        if let Some(today_idx) = report.points.iter().position(|p| p.date == today) {
            let tx = x_of(today_idx);
            draw_dashed_line(
                &painter,
                pos2(tx, plot.top()),
                pos2(tx, plot.bottom()),
                Stroke::new(1.0, LINE),
                4.0,
                3.0,
            );
            let pill_galley = painter.layout_no_wrap("Today".to_owned(), strong_font(10.5), ACCENT);
            let pill_size = pill_galley.size() + vec2(10.0, 4.0);
            let pill_x = (tx - pill_size.x * 0.5)
                .clamp(plot.left(), (plot.right() - pill_size.x).max(plot.left()));
            let pill_rect = Rect::from_min_size(
                pos2(pill_x, (plot.top() - pill_size.y - 2.0).max(rect.top())),
                pill_size,
            );
            paint_rounded_rect(&painter, pill_rect, 4, RAIL, None);
            painter.galley(
                pos2(pill_rect.left() + 5.0, pill_rect.top() + 2.0),
                pill_galley,
                ACCENT,
            );
        }

        let y_zero = y_of(0);
        let screen_pts: Vec<(Pos2, BalancePoint)> = report
            .points
            .iter()
            .enumerate()
            .map(|(i, &pt)| (pos2(x_of(i), y_of(pt.balance_cents)), pt))
            .collect();

        for pair in screen_pts.windows(2) {
            let [(p0, b0), (p1, b1)] = *pair else {
                continue;
            };
            draw_zero_split_segment(
                &painter,
                (p0, b0.balance_cents),
                (p1, b1.balance_cents),
                y_zero,
                b1.is_future,
            );
        }

        if n <= 14 {
            for &(pos, pt) in &screen_pts {
                painter.circle_filled(pos, 2.8, point_color(&pt));
            }
        }

        let step = (n / 6).max(1);
        let spans_years = report.start.year() != report.end.year();
        let x_label_text = |i: usize, date: Date| -> String {
            let fmt = if spans_years && (i == 0 || i == n - 1 || date.month() == 1) {
                "%-d %b '%y"
            } else {
                "%-d %b"
            };
            date.format(fmt).to_string()
        };
        let first_w = screen_pts
            .first()
            .map(|(_, pt)| {
                painter
                    .layout_no_wrap(x_label_text(0, pt.date), FontId::proportional(11.0), MUTED)
                    .size()
                    .x
            })
            .unwrap_or(0.0);
        let last_w = screen_pts
            .last()
            .map(|(_, pt)| {
                painter
                    .layout_no_wrap(
                        x_label_text(n.saturating_sub(1), pt.date),
                        FontId::proportional(11.0),
                        MUTED,
                    )
                    .size()
                    .x
            })
            .unwrap_or(0.0);
        let mut last_drawn_right = f32::NEG_INFINITY;
        for (i, &(pos, pt)) in screen_pts.iter().enumerate() {
            if i == 0 || i == n - 1 || i % step == 0 {
                let text = x_label_text(i, pt.date);
                let label_w = painter
                    .layout_no_wrap(text.clone(), FontId::proportional(11.0), MUTED)
                    .size()
                    .x;
                let (align, x, left_edge, right_edge) = if i == 0 {
                    (
                        Align2::LEFT_CENTER,
                        plot.left(),
                        plot.left(),
                        plot.left() + label_w,
                    )
                } else if i == n - 1 {
                    (
                        Align2::RIGHT_CENTER,
                        plot.right(),
                        plot.right() - label_w,
                        plot.right(),
                    )
                } else {
                    let l = pos.x - label_w * 0.5;
                    let r = pos.x + label_w * 0.5;
                    if l < plot.left() + first_w + 10.0 || r > plot.right() - last_w - 10.0 {
                        continue;
                    }
                    (Align2::CENTER_CENTER, pos.x, l, r)
                };
                if i != 0 && left_edge < last_drawn_right + 8.0 {
                    continue;
                }
                painter.text(
                    pos2(x, plot.bottom() + 13.0),
                    align,
                    text,
                    FontId::proportional(11.0),
                    MUTED,
                );
                last_drawn_right = right_edge;
            }
        }

        if !report.has_any_activity {
            let caption = ellipsized_galley(
                &painter,
                "No transactions yet — add entries in Overview or Ledger to chart your balance."
                    .to_owned(),
                FontId::proportional(12.5),
                MUTED,
                (plot.width() - 24.0).max(80.0),
            );
            painter.galley(
                pos2(
                    plot.center().x - caption.size().x * 0.5,
                    plot.top() + plot.height() * 0.22,
                ),
                caption,
                MUTED,
            );
        }

        if let Some(pointer) = response.hover_pos()
            && !response.dragged()
            && plot.expand2(vec2(8.0, 8.0)).contains(pointer)
        {
            let idx = if n <= 1 {
                0
            } else {
                let frac = ((pointer.x - plot.left()) / plot.width()).clamp(0.0, 1.0);
                ((frac * (n - 1) as f32).round() as usize).min(n - 1)
            };
            if let Some(&(pos, pt)) = screen_pts.get(idx) {
                self.hovered_date = Some(pt.date);
                painter.line_segment(
                    [pos2(pos.x, plot.top()), pos2(pos.x, plot.bottom())],
                    Stroke::new(1.0, LINE),
                );
                let dot_color = point_color(&pt);
                painter.circle_filled(pos, 4.5, dot_color);
                painter.circle_stroke(pos, 4.5, Stroke::new(1.5, BASE));
                paint_compact_scrub_pill(&painter, plot, pos, &pt, today);
            }
        } else {
            self.hovered_date = None;
        }
    }

    fn render_cashflow_section(&mut self, ui: &mut Ui, report: &FinanceReport) {
        let avail_w = ui.available_width();
        let mut render_period_tabs = |ui: &mut Ui| {
            ui.label(strong_text("Cashflow", 15.0).color(INK));
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing.x = 6.0;
            if components::selectable(
                ui,
                self.cashflow_period == CashflowPeriod::Monthly,
                "Monthly",
            )
            .clicked()
            {
                self.cashflow_period = CashflowPeriod::Monthly;
            }
            if components::selectable(
                ui,
                self.cashflow_period == CashflowPeriod::Fortnightly,
                &report.pay_cycle_cashflow_label,
            )
            .clicked()
            {
                self.cashflow_period = CashflowPeriod::Fortnightly;
            }
            if components::selectable(ui, self.cashflow_period == CashflowPeriod::Weekly, "Weekly")
                .clicked()
            {
                self.cashflow_period = CashflowPeriod::Weekly;
            }
        };
        if avail_w >= 560.0 {
            ui.horizontal(|ui| {
                render_period_tabs(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    components::toggle_button(
                        ui,
                        &mut self.show_forecast,
                        "Include Forecast",
                        "Hide Forecast",
                    );
                });
            });
        } else {
            ui.horizontal(|ui| {
                render_period_tabs(ui);
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                components::toggle_button(
                    ui,
                    &mut self.show_forecast,
                    "Include Forecast",
                    "Hide Forecast",
                );
            });
        }
        ui.add_space(10.0);

        match self.cashflow_period {
            CashflowPeriod::Monthly => {
                let hidden_forecast = if self.show_forecast {
                    0
                } else {
                    report.months.iter().filter(|m| m.is_future).count()
                };
                let rows: Vec<CashflowRow<'_>> = report
                    .months
                    .iter()
                    .filter(|m| self.show_forecast || !m.is_future)
                    .map(|m| CashflowRow {
                        key: m.month_start,
                        label: &m.label,
                        is_future: m.is_future,
                        in_cents: m.in_cents,
                        out_cents: m.out_cents,
                        net_cents: m.net_cents,
                        income_categories: &m.income_categories,
                        expense_categories: &m.expense_categories,
                    })
                    .collect();
                render_cashflow_table(
                    ui,
                    CashflowTable {
                        period_header: "Month",
                        period_unit: "month",
                        rows: &rows,
                        hidden_forecast,
                    },
                    &mut self.expanded_months,
                    None,
                    &mut self.show_forecast,
                );
            }
            CashflowPeriod::Fortnightly => {
                let hidden_forecast = if self.show_forecast {
                    0
                } else {
                    report.fortnights.iter().filter(|f| f.is_future).count()
                };
                let filtered: Vec<_> = report
                    .fortnights
                    .iter()
                    .filter(|f| self.show_forecast || !f.is_future)
                    .collect();
                let total = filtered.len();
                let visible = if self.fortnightly_expanded || total <= WEEKLY_COLLAPSED_LIMIT {
                    total
                } else {
                    WEEKLY_COLLAPSED_LIMIT
                };
                let rows: Vec<CashflowRow<'_>> = filtered[..visible]
                    .iter()
                    .map(|f| CashflowRow {
                        key: f.week_start,
                        label: &f.label,
                        is_future: f.is_future,
                        in_cents: f.in_cents,
                        out_cents: f.out_cents,
                        net_cents: f.net_cents,
                        income_categories: &f.income_categories,
                        expense_categories: &f.expense_categories,
                    })
                    .collect();
                let toggle = (total > WEEKLY_COLLAPSED_LIMIT)
                    .then_some((total, &mut self.fortnightly_expanded));
                render_cashflow_table(
                    ui,
                    CashflowTable {
                        period_header: &report.pay_cycle_cashflow_label,
                        period_unit: "period",
                        rows: &rows,
                        hidden_forecast,
                    },
                    &mut self.expanded_fortnights,
                    toggle,
                    &mut self.show_forecast,
                );
            }
            CashflowPeriod::Weekly => {
                let hidden_forecast = if self.show_forecast {
                    0
                } else {
                    report.weeks.iter().filter(|w| w.is_future).count()
                };
                let filtered: Vec<_> = report
                    .weeks
                    .iter()
                    .filter(|w| self.show_forecast || !w.is_future)
                    .collect();
                let total = filtered.len();
                let visible = if self.weekly_expanded || total <= WEEKLY_COLLAPSED_LIMIT {
                    total
                } else {
                    WEEKLY_COLLAPSED_LIMIT
                };
                let rows: Vec<CashflowRow<'_>> = filtered[..visible]
                    .iter()
                    .map(|w| CashflowRow {
                        key: w.week_start,
                        label: &w.label,
                        is_future: w.is_future,
                        in_cents: w.in_cents,
                        out_cents: w.out_cents,
                        net_cents: w.net_cents,
                        income_categories: &w.income_categories,
                        expense_categories: &w.expense_categories,
                    })
                    .collect();
                let toggle =
                    (total > WEEKLY_COLLAPSED_LIMIT).then_some((total, &mut self.weekly_expanded));
                render_cashflow_table(
                    ui,
                    CashflowTable {
                        period_header: "Week",
                        period_unit: "week",
                        rows: &rows,
                        hidden_forecast,
                    },
                    &mut self.expanded_weeks,
                    toggle,
                    &mut self.show_forecast,
                );
            }
        }
    }
}

fn nice_currency_bounds(min_val: i64, max_val: i64) -> (i64, i64, Vec<i64>) {
    let pick_step = |raw: f64| -> i64 {
        let base = 10_f64.powf(raw.max(1.0).log10().floor());
        let scaled = raw / base;
        let mult = if scaled <= 1.0 {
            1.0
        } else if scaled <= 2.0 {
            2.0
        } else if scaled <= 2.5 {
            2.5
        } else if scaled <= 5.0 {
            5.0
        } else {
            10.0
        };
        (mult * base).round().max(100.0) as i64
    };

    if min_val == max_val {
        let raw_pad = (min_val.unsigned_abs() / 10).max(10_000) as f64;
        let step = pick_step(raw_pad).max(10_000);
        let lo = min_val.saturating_sub(step);
        let hi = max_val.saturating_add(step);
        let mut ticks = vec![hi, min_val, lo];
        if lo <= 0 && hi >= 0 && min_val != 0 {
            ticks.push(0);
        }
        return (lo, hi, ticks);
    }

    let span = max_val.saturating_sub(min_val).max(100) as f64;
    let step = pick_step(span / 3.0);
    let lo = ((min_val as f64 / step as f64).floor() as i64).saturating_mul(step);
    let mut hi = ((max_val as f64 / step as f64).ceil() as i64).saturating_mul(step);
    if hi <= lo {
        hi = lo.saturating_add(step);
    }
    let mut ticks = Vec::new();
    let mut cur = lo;
    while cur <= hi && ticks.len() < 8 {
        ticks.push(cur);
        cur = cur.saturating_add(step);
    }
    if lo <= 0 && hi >= 0 && !ticks.contains(&0) {
        ticks.push(0);
    }
    (lo, hi, ticks)
}

fn point_color(pt: &BalancePoint) -> Color32 {
    if pt.is_future {
        if pt.balance_cents > 0 {
            FINANCE_POSITIVE_FORECAST
        } else if pt.balance_cents < 0 {
            FINANCE_NEGATIVE_FORECAST
        } else {
            FINANCE_NEUTRAL_FORECAST
        }
    } else if pt.balance_cents > 0 {
        FINANCE_POSITIVE
    } else if pt.balance_cents < 0 {
        RED
    } else {
        MUTED
    }
}

pub(crate) const BALANCE_CURVE_STROKE_WIDTH: f32 = 2.2;

fn draw_zero_split_segment(
    painter: &Painter,
    (p0, v0): (Pos2, i64),
    (p1, v1): (Pos2, i64),
    y_zero: f32,
    is_future: bool,
) {
    let (pos_color, neg_color, neutral_color) = if is_future {
        (
            FINANCE_POSITIVE_FORECAST,
            FINANCE_NEGATIVE_FORECAST,
            FINANCE_NEUTRAL_FORECAST,
        )
    } else {
        (FINANCE_POSITIVE, RED, MUTED)
    };
    let draw = |start: Pos2, end: Pos2, color: Color32| {
        let stroke = Stroke::new(BALANCE_CURVE_STROKE_WIDTH, color);
        if is_future {
            draw_dashed_line(painter, start, end, stroke, 6.0, 4.0);
        } else {
            painter.line_segment([start, end], stroke);
        }
    };
    if v0 == 0 && v1 == 0 {
        draw(p0, p1, neutral_color);
    } else if v0 >= 0 && v1 >= 0 {
        draw(p0, p1, pos_color);
    } else if v0 <= 0 && v1 <= 0 {
        draw(p0, p1, neg_color);
    } else {
        let denom = (v1 as f64) - (v0 as f64);
        if denom.abs() < f64::EPSILON {
            draw(p0, p1, neutral_color);
            return;
        }
        let t = ((0.0 - v0 as f64) / denom).clamp(0.0, 1.0);
        let x_zero = p0.x + (p1.x - p0.x) * (t as f32);
        let mid = pos2(x_zero, y_zero);
        draw(p0, mid, if v0 > 0 { pos_color } else { neg_color });
        draw(mid, p1, if v1 > 0 { pos_color } else { neg_color });
    }
}

fn draw_dashed_line(
    painter: &Painter,
    start: Pos2,
    end: Pos2,
    stroke: Stroke,
    dash: f32,
    gap: f32,
) {
    let delta = end - start;
    let total = delta.length();
    if !total.is_finite() || total <= 0.1 || dash <= 0.0 || gap < 0.0 {
        return;
    }
    let dir = delta / total;
    let step = (dash + gap).max(0.5);
    let mut dist = 0.0;
    while dist < total {
        let seg_end = (dist + dash).min(total);
        painter.line_segment([start + dir * dist, start + dir * seg_end], stroke);
        dist += step;
    }
}

fn paint_compact_scrub_pill(
    painter: &Painter,
    plot: Rect,
    anchor: Pos2,
    pt: &BalancePoint,
    today: Date,
) {
    let date_label = if pt.date == today {
        "Today".to_owned()
    } else {
        pt.date.format("%-d %b %Y").to_string()
    };
    let text = format!(
        "{date_label}  ·  {}",
        format_balance_cents(pt.balance_cents)
    );
    let galley = painter.layout_no_wrap(text, strong_font(11.5), point_color(pt));
    let pad = vec2(9.0, 5.0);
    let box_size = galley.size() + pad * 2.0;

    let place_left = anchor.x + 10.0 + box_size.x > plot.right();
    let x = if place_left {
        (anchor.x - 10.0 - box_size.x).max(plot.left())
    } else {
        (anchor.x + 10.0).min((plot.right() - box_size.x).max(plot.left()))
    };
    let y = (anchor.y - box_size.y - 8.0)
        .clamp(plot.top(), (plot.bottom() - box_size.y).max(plot.top()));
    let tip_rect = Rect::from_min_size(pos2(x, y), box_size);

    painter.add(popup_shadow().as_shape(tip_rect, CornerRadius::same(CONTROL_RADIUS)));
    paint_rounded_rect(
        painter,
        tip_rect,
        CONTROL_RADIUS,
        BASE,
        Some(Stroke::new(1.0, LINE)),
    );
    painter.galley(
        pos2(tip_rect.left() + pad.x, tip_rect.top() + pad.y),
        galley,
        INK,
    );
}

pub(super) struct KpiCardSpec<'a> {
    pub(super) title: &'a str,
    pub(super) value: &'a str,
    pub(super) value_color: Color32,
    pub(super) subtitle: &'a str,
}

pub(super) fn render_kpi_strip(ui: &mut Ui, total_width: f32, cards: &[KpiCardSpec<'_>; 4]) {
    let gap = if total_width >= 760.0 { 12.0 } else { 10.0 };
    let card_w = ((total_width - gap * 3.0) / 4.0).max(110.0);
    let margin = if total_width >= 760.0 {
        Margin::symmetric(16, 13)
    } else {
        Margin::symmetric(12, 10)
    };
    let inner_w = (card_w - f32::from(margin.left + margin.right) - 2.0).max(70.0);
    let value_size = [19.0, 16.5, 14.5]
        .into_iter()
        .find(|&sz| {
            cards.iter().all(|c| {
                ui.painter()
                    .layout_no_wrap(c.value.to_owned(), strong_font(sz), c.value_color)
                    .size()
                    .x
                    <= inner_w
            })
        })
        .unwrap_or(14.5);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for card in cards {
            finance_panel_frame(margin).show(ui, |ui| {
                ui.set_width(inner_w);
                ui.set_max_width(inner_w);
                ui.vertical(|ui| {
                    ui.set_max_width(inner_w);
                    ui.spacing_mut().item_spacing.y = 3.0;
                    let title_galley = ellipsized_galley(
                        ui.painter(),
                        card.title.to_owned(),
                        FontId::proportional(12.0),
                        MUTED,
                        inner_w,
                    );
                    let title_elided = title_galley.elided;
                    let title_resp = ui.label(title_galley);
                    if title_elided {
                        title_resp.on_hover_text(card.title);
                    }

                    let val_galley = ellipsized_galley(
                        ui.painter(),
                        card.value.to_owned(),
                        strong_font(value_size),
                        card.value_color,
                        inner_w,
                    );
                    let val_elided = val_galley.elided;
                    let val_resp = ui
                        .allocate_ui_with_layout(
                            vec2(inner_w, 24.0),
                            Layout::left_to_right(Align::Center),
                            |ui| ui.label(val_galley),
                        )
                        .inner;
                    if val_elided {
                        val_resp.on_hover_text(card.value);
                    }

                    let sub_galley = ellipsized_galley(
                        ui.painter(),
                        card.subtitle.to_owned(),
                        FontId::proportional(10.5),
                        MUTED,
                        inner_w,
                    );
                    let sub_elided = sub_galley.elided;
                    let sub_resp = ui.label(sub_galley);
                    if sub_elided {
                        sub_resp.on_hover_text(card.subtitle);
                    }
                });
            });
        }
    });
}

fn render_summary_strip(ui: &mut Ui, total_width: f32, report: &FinanceReport, today: Date) {
    let in_color = if report.window_in_cents > 0 {
        FINANCE_POSITIVE
    } else {
        MUTED
    };
    let out_color = if report.window_out_cents > 0 {
        RED
    } else {
        MUTED
    };
    let net_color = signed_color(report.window_net_cents);
    let unpaid_color = if report.unpaid_due_count > 0 {
        RED
    } else {
        MUTED
    };
    let unpaid_title = if report.unpaid_due_count > 0 {
        format!("Unpaid Due ({})", report.unpaid_due_count)
    } else {
        "Unpaid Due".to_owned()
    };
    let window_scope = if report.end > today {
        "In window · incl. forecast"
    } else {
        "In window"
    };
    let in_val = format_currency_cents(report.window_in_cents);
    let out_val = format_currency_cents(report.window_out_cents);
    let net_val = format_signed_currency_cents(report.window_net_cents);
    let unpaid_val = format_currency_cents(report.unpaid_due_cents);

    render_kpi_strip(
        ui,
        total_width,
        &[
            KpiCardSpec {
                title: "Money In",
                value: &in_val,
                value_color: in_color,
                subtitle: window_scope,
            },
            KpiCardSpec {
                title: "Money Out",
                value: &out_val,
                value_color: out_color,
                subtitle: window_scope,
            },
            KpiCardSpec {
                title: "Window Net",
                value: &net_val,
                value_color: net_color,
                subtitle: window_scope,
            },
            KpiCardSpec {
                title: &unpaid_title,
                value: &unpaid_val,
                value_color: unpaid_color,
                subtitle: "All time · due ≤ today",
            },
        ],
    );
}

struct CashflowRow<'a> {
    key: Date,
    label: &'a str,
    is_future: bool,
    in_cents: u64,
    out_cents: u64,
    net_cents: i64,
    income_categories: &'a [CashflowCategory],
    expense_categories: &'a [CashflowCategory],
}

struct CashflowTable<'a> {
    period_header: &'a str,
    period_unit: &'a str,
    rows: &'a [CashflowRow<'a>],
    hidden_forecast: usize,
}

fn render_cashflow_table(
    ui: &mut Ui,
    table: CashflowTable<'_>,
    expanded_periods: &mut BTreeSet<Date>,
    collapse_toggle: Option<(usize, &mut bool)>,
    show_forecast: &mut bool,
) {
    let CashflowTable {
        period_header,
        period_unit,
        rows,
        hidden_forecast,
    } = table;
    if rows.is_empty() {
        finance_panel_frame(Margin::symmetric(18, 16)).show(ui, |ui| {
            ui.set_width(ui.available_width().max(120.0));
            if hidden_forecast > 0 {
                let noun = if hidden_forecast == 1 {
                    period_unit.to_owned()
                } else {
                    format!("{period_unit}s")
                };
                let msg = format!(
                    "No past or current cashflow in this window. {hidden_forecast} future {noun} hidden."
                );
                if render_empty_state(ui, &msg, Some("Include Forecast")) {
                    *show_forecast = true;
                }
            } else {
                render_empty_state(ui, "No cashflow activity in this window.", None);
            }
        });
        return;
    }
    let table_margin = if ui.available_width() >= 760.0 {
        Margin::symmetric(16, 12)
    } else {
        Margin::symmetric(12, 10)
    };
    finance_panel_frame(table_margin).show(ui, |ui| {
        let width = ui.available_width().max(240.0);
        ui.set_width(width);
        let cols = pnl_columns(width);

        let (h_rect, _) = ui.allocate_exact_size(vec2(width, 28.0), Sense::hover());
        let painter = ui.painter();
        let cy = h_rect.center().y;
        painter.text(
            pos2(h_rect.left() + cols.month_x + 16.0, cy),
            Align2::LEFT_CENTER,
            period_header,
            strong_font(11.5),
            MUTED,
        );
        painter.text(
            pos2(h_rect.left() + cols.in_right, cy),
            Align2::RIGHT_CENTER,
            "Income",
            strong_font(11.5),
            MUTED,
        );
        painter.text(
            pos2(h_rect.left() + cols.out_right, cy),
            Align2::RIGHT_CENTER,
            "Expenses",
            strong_font(11.5),
            MUTED,
        );
        painter.text(
            pos2(h_rect.left() + cols.net_right, cy),
            Align2::RIGHT_CENTER,
            "Net",
            strong_font(11.5),
            MUTED,
        );

        let sep = ui.allocate_space(vec2(width, 1.0)).1;
        ui.painter().line_segment(
            [sep.left_center(), sep.right_center()],
            Stroke::new(1.0, LINE),
        );
        ui.add_space(2.0);

        for m in rows {
            let expandable = !m.income_categories.is_empty() || !m.expense_categories.is_empty();
            let is_expanded = expandable && expanded_periods.contains(&m.key);
            let breakdown_h = if is_expanded {
                breakdown_height(m.income_categories, m.expense_categories)
            } else {
                0.0
            };
            let sense = if expandable {
                Sense::click()
            } else {
                Sense::hover()
            };
            let (r_rect, resp) = ui.allocate_exact_size(vec2(width, 36.0), sense);
            let period_text = if m.is_future {
                format!("{} · Est.", m.label)
            } else {
                m.label.to_owned()
            };
            if expandable {
                components::focus_radius(ui.ctx(), resp.id, CARD_RADIUS);
                resp.widget_info(|| {
                    WidgetInfo::labeled(
                        Role::Button,
                        true,
                        format!(
                            "{period_text}, {}",
                            if is_expanded { "expanded" } else { "collapsed" }
                        ),
                    )
                });
                let fill = if resp.is_pointer_button_down_on() {
                    PRESSED
                } else if resp.hovered() {
                    HOVER
                } else {
                    Color32::TRANSPARENT
                };
                if fill != Color32::TRANSPARENT {
                    paint_rounded_rect(ui.painter(), r_rect, CARD_RADIUS, fill, None);
                }
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    if is_expanded {
                        expanded_periods.remove(&m.key);
                    } else {
                        expanded_periods.insert(m.key);
                    }
                }
            }

            let p = ui.painter();
            let y = r_rect.center().y;
            if expandable {
                components::icons::paint_scaled(
                    p,
                    if is_expanded {
                        components::Icon::ChevronDown
                    } else {
                        components::Icon::ChevronRight
                    },
                    pos2(r_rect.left() + cols.month_x + 5.0, y),
                    0.78,
                    components::IconWeight::Regular,
                    MUTED,
                );
            }
            let period_color = if m.is_future { MUTED } else { INK };
            let period_max_w = (cols.in_right - cols.month_x - 16.0 - 78.0).max(60.0);
            let period_galley = ellipsized_galley(
                p,
                period_text,
                FontId::proportional(13.0),
                period_color,
                period_max_w,
            );
            p.galley(
                pos2(r_rect.left() + cols.month_x + 16.0, y - period_galley.size().y * 0.5),
                period_galley,
                period_color,
            );
            p.text(
                pos2(r_rect.left() + cols.in_right, y),
                Align2::RIGHT_CENTER,
                format_cents(m.in_cents),
                FontId::proportional(13.0),
                if m.in_cents > 0 {
                    FINANCE_POSITIVE
                } else {
                    MUTED
                },
            );
            p.text(
                pos2(r_rect.left() + cols.out_right, y),
                Align2::RIGHT_CENTER,
                format_cents(m.out_cents),
                FontId::proportional(13.0),
                if m.out_cents > 0 { RED } else { MUTED },
            );
            let net_color = signed_color(m.net_cents);
            p.text(
                pos2(r_rect.left() + cols.net_right, y),
                Align2::RIGHT_CENTER,
                format_signed_cents(m.net_cents),
                strong_font(13.0),
                net_color,
            );

            if is_expanded {
                render_cashflow_breakdown(
                    ui,
                    width,
                    m.key,
                    cols.month_x + 16.0,
                    breakdown_h,
                    m.income_categories,
                    m.expense_categories,
                );
                ui.add_space(2.0);
            }
        }

        if let Some((total, expanded)) = collapse_toggle {
            ui.add_space(6.0);
            let plural_unit = match period_unit {
                "week" => "Weeks",
                "month" => "Months",
                _ => "Periods",
            };
            let show_all_label = format!("Show All {total} {plural_unit}");
            components::toggle_button(ui, expanded, &show_all_label, "Show Fewer");
        }
    });
}

const BREAKDOWN_PAD_Y: f32 = 8.0;
const BREAKDOWN_HEADER_H: f32 = 18.0;
const BREAKDOWN_ROW_H: f32 = 24.0;

fn breakdown_row_count(
    income_categories: &[CashflowCategory],
    expense_categories: &[CashflowCategory],
) -> usize {
    income_categories.len().max(expense_categories.len()).max(1)
}

fn breakdown_height(
    income_categories: &[CashflowCategory],
    expense_categories: &[CashflowCategory],
) -> f32 {
    let row_count = breakdown_row_count(income_categories, expense_categories);
    BREAKDOWN_PAD_Y * 2.0 + BREAKDOWN_HEADER_H + 1.0 + (row_count as f32) * BREAKDOWN_ROW_H
}

fn render_cashflow_breakdown(
    ui: &mut Ui,
    width: f32,
    period_key: Date,
    left_indent: f32,
    box_h: f32,
    income_categories: &[CashflowCategory],
    expense_categories: &[CashflowCategory],
) {
    let pad_y = BREAKDOWN_PAD_Y;
    let header_h = BREAKDOWN_HEADER_H;
    let row_h = BREAKDOWN_ROW_H;

    let (outer, _) = ui.allocate_exact_size(vec2(width, box_h), Sense::hover());
    let p = ui.painter();
    p.line_segment(
        [
            pos2(outer.left() + left_indent, outer.top()),
            pos2(outer.right() - 16.0, outer.top()),
        ],
        Stroke::new(1.0, LINE),
    );

    let mid_gap = 32.0;
    let left_x = outer.left() + left_indent;
    let right_edge = (outer.right() - 16.0).max(left_x + 120.0);
    let inner_w = (right_edge - left_x).max(120.0);
    let col_w = ((inner_w - mid_gap) * 0.5).max(50.0);
    let right_x = left_x + col_w + mid_gap;
    let divider_x = left_x + col_w + mid_gap * 0.5;

    p.line_segment(
        [
            pos2(divider_x, outer.top() + pad_y),
            pos2(divider_x, outer.bottom() - pad_y),
        ],
        Stroke::new(1.0, LINE),
    );

    let header_y = outer.top() + pad_y + header_h * 0.5;
    p.text(
        pos2(left_x, header_y),
        Align2::LEFT_CENTER,
        "Income",
        strong_font(11.0),
        MUTED,
    );
    p.text(
        pos2(right_x, header_y),
        Align2::LEFT_CENTER,
        "Expenses",
        strong_font(11.0),
        MUTED,
    );

    let rows_top = outer.top() + pad_y + header_h + 1.0;
    for (x, cats, empty_label, id_tag, color) in [
        (left_x, income_categories, "No income", "cashflow_in_cat", FINANCE_POSITIVE),
        (right_x, expense_categories, "No expenses", "cashflow_out_cat", RED),
    ] {
        if cats.is_empty() {
            ui.painter().text(
                pos2(x, rows_top + row_h * 0.5),
                Align2::LEFT_CENTER,
                empty_label,
                FontId::proportional(12.0),
                MUTED,
            );
            continue;
        }
        for (idx, cat) in cats.iter().enumerate() {
            let row_top = rows_top + (idx as f32) * row_h;
            paint_breakdown_item(
                ui,
                ui.make_persistent_id((id_tag, period_key, idx)),
                Rect::from_min_size(pos2(x, row_top), vec2(col_w, row_h)),
                cat,
                color,
            );
        }
    }
}

fn paint_breakdown_item(
    ui: &mut Ui,
    id: egui::Id,
    item_rect: Rect,
    cat: &CashflowCategory,
    amount_color: Color32,
) {
    let resp = ui.interact(item_rect, id, Sense::hover());
    if resp.hovered() && !cat.items.is_empty() {
        paint_rounded_rect(
            ui.painter(),
            item_rect.expand2(vec2(4.0, 1.0)),
            6,
            HOVER,
            None,
        );
    }
    let cy = item_rect.center().y;
    let painter = ui.painter();
    let amount_galley = painter.layout_no_wrap(
        format_cents(cat.amount_cents),
        FontId::proportional(12.0),
        amount_color,
    );
    let amount_w = amount_galley.size().x;
    let label_max_w = (item_rect.width() - amount_w - 10.0).max(24.0);
    let label_galley = ellipsized_galley(
        painter,
        cat.label.clone(),
        FontId::proportional(12.0),
        INK,
        label_max_w,
    );
    let elided = label_galley.elided;
    painter.galley(
        pos2(item_rect.left(), cy - label_galley.size().y * 0.5),
        label_galley,
        INK,
    );
    painter.galley(
        pos2(
            item_rect.right() - amount_w,
            cy - amount_galley.size().y * 0.5,
        ),
        amount_galley,
        amount_color,
    );
    if !cat.items.is_empty() {
        let cat_label = elided.then_some(cat.label.as_str());
        resp.on_hover_ui_at_pointer(|ui| {
            render_category_tooltip(ui, cat_label, &cat.items, amount_color);
        });
    }
}

fn render_category_tooltip(
    ui: &mut Ui,
    header_label: Option<&str>,
    items: &[CashflowItem],
    amount_color: Color32,
) {
    ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
    if let Some(label) = header_label {
        ui.label(strong_text(label, 12.0).color(INK));
        ui.add_space(2.0);
    }
    for item in items.iter().take(12) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                RichText::new(item.date.format("%-d %b").to_string())
                    .size(11.5)
                    .color(MUTED),
            );
            ui.scope(|ui| {
                ui.set_max_width(240.0);
                ui.add(Label::new(RichText::new(&item.title).size(12.0).color(INK)).truncate());
            });
            ui.label(
                RichText::new(format_cents(item.amount_cents))
                    .size(12.0)
                    .color(amount_color),
            );
        });
    }
    if items.len() > 12 {
        let extra = items.len() - 12;
        ui.label(
            RichText::new(format!("+{extra} more items"))
                .size(11.5)
                .color(MUTED),
        );
    }
}

struct PnlColumns {
    month_x: f32,
    in_right: f32,
    out_right: f32,
    net_right: f32,
}

fn pnl_columns(width: f32) -> PnlColumns {
    let num_col_w = if width < 560.0 {
        ((width - 140.0) / 3.0).clamp(76.0, 118.0)
    } else {
        (width * 0.16).clamp(112.0, 160.0)
    };
    let net_right = width - 8.0;
    let out_right = (net_right - num_col_w).max(200.0);
    let in_right = (out_right - num_col_w).max(120.0);
    PnlColumns {
        month_x: 6.0,
        in_right,
        out_right,
        net_right,
    }
}

fn render_sidebar_priced_card(ui: &mut Ui, task: &Task, finance: &FinanceEntry) -> Response {
    let amount_text = finance.format_signed();
    let amount_color = flow_color(finance.kind);
    let width = ui.available_width().max(100.0);
    let height = 58.0;
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    components::focus_radius(ui.ctx(), response.id, CARD_RADIUS);
    response.widget_info(|| {
        WidgetInfo::labeled(
            Role::Button,
            true,
            format!("{} {}", task.title, amount_text),
        )
    });
    let fill = if response.is_pointer_button_down_on() {
        PRESSED
    } else if response.hovered() {
        HOVER
    } else {
        BASE
    };
    paint_rounded_rect(ui.painter(), rect, CARD_RADIUS, fill, None);

    let pad = if width >= 180.0 { 12.0 } else { 10.0 };
    let inner_w = (width - pad * 2.0).max(24.0);
    let top_y = rect.top() + 10.0;
    let title_galley = ellipsized_galley(
        ui.painter(),
        task.title.clone(),
        FontId::proportional(13.0),
        INK,
        inner_w,
    );
    let title_elided = title_galley.elided;
    ui.painter()
        .galley(pos2(rect.left() + pad, top_y), title_galley, INK);

    let bottom_y = rect.top() + 33.0;
    let amount_size = [12.5, 11.0]
        .into_iter()
        .find(|&sz| {
            ui.painter()
                .layout_no_wrap(amount_text.clone(), strong_font(sz), amount_color)
                .size()
                .x
                <= inner_w
        })
        .unwrap_or(11.0);
    let amount_galley = ellipsized_galley(
        ui.painter(),
        amount_text,
        strong_font(amount_size),
        amount_color,
        inner_w,
    );
    let amount_w = amount_galley.size().x;
    let amount_x = (rect.right() - pad - amount_w).max(rect.left() + pad);
    ui.painter()
        .galley(pos2(amount_x, bottom_y), amount_galley, amount_color);

    let mut cat_elided = false;
    if let Some(cat) = finance.category.as_deref() {
        let cat_max_w = amount_x - 8.0 - (rect.left() + pad);
        if cat_max_w >= 18.0 {
            let cat_galley = ellipsized_galley(
                ui.painter(),
                cat.to_owned(),
                FontId::proportional(11.0),
                MUTED,
                cat_max_w,
            );
            cat_elided = cat_galley.elided;
            ui.painter()
                .galley(pos2(rect.left() + pad, bottom_y + 1.0), cat_galley, MUTED);
        } else {
            cat_elided = true;
        }
    }

    if title_elided || cat_elided {
        let tip = if let Some(cat) = finance.category.as_deref() {
            format!("{} · {cat}", task.title)
        } else {
            task.title.clone()
        };
        response = response.on_hover_text(tip);
    }

    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}
