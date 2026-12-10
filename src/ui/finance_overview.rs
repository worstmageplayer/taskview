use super::*;
use crate::finance::{
    BudgetProgress, BudgetStatus, CategoryFilter, LedgerPeriod, LedgerRow, LedgerStatus,
    OverviewFilter, OverviewReport, PricedSource, UnbudgetedCategory, format_sheet_amount,
    parse_sheet_amount,
};
use crate::model::{
    Budget, BudgetCadence, BudgetDraft, BudgetTarget, FinancePrefs, OverviewPeriodKind,
    PayCycleSource, format_cents, parse_amount_cents,
};
use finance::{
    KpiCardSpec, ellipsized_galley, finance_column_layout, finance_panel_frame,
    finance_panel_margin, finance_section_gaps, flow_color, format_currency_cents,
    format_signed_currency_cents, paint_item_title_with_badges, paint_rounded_rect,
    render_category_suggestions_popup, render_empty_state, render_kpi_strip, signed_color,
};

const TWO_COL_BREAKPOINT: f32 = 960.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModalTargetKind {
    Category,
    Overall,
}

struct BudgetModalState {
    editing_id: Option<Id>,
    target_kind: ModalTargetKind,
    category: String,
    amount: String,
    cadence: BudgetCadence,
    rollover: bool,
    start_date: components::DateInput,
    category_error: Option<String>,
    amount_error: Option<String>,
    start_date_error: Option<String>,
    focus_amount: bool,
}

impl BudgetModalState {
    fn new_for_category(category: String, today: Date) -> Self {
        Self {
            editing_id: None,
            target_kind: ModalTargetKind::Category,
            category,
            amount: String::new(),
            cadence: BudgetCadence::Weekly,
            rollover: false,
            start_date: components::DateInput::new(today),
            category_error: None,
            amount_error: None,
            start_date_error: None,
            focus_amount: true,
        }
    }

    fn from_budget(budget: &Budget) -> Self {
        let (target_kind, category) = match &budget.target {
            BudgetTarget::Overall => (ModalTargetKind::Overall, String::new()),
            BudgetTarget::Category(c) => (ModalTargetKind::Category, c.clone()),
        };
        Self {
            editing_id: Some(budget.id),
            target_kind,
            category,
            amount: format_plain_cents(budget.cents),
            cadence: budget.cadence,
            rollover: budget.rollover,
            start_date: components::DateInput::new(budget.start_date),
            category_error: None,
            amount_error: None,
            start_date_error: None,
            focus_amount: true,
        }
    }
}

fn format_plain_cents(cents: u64) -> String {
    let dollars = cents / 100;
    let rem = cents % 100;
    if rem == 0 {
        format!("{dollars}")
    } else {
        format!("{dollars}.{rem:02}")
    }
}

fn normalize_budget_amount_input(raw: &mut String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Ok(cents) = parse_amount_cents(trimmed) {
        *raw = format_plain_cents(cents);
    }
}

fn cadence_label(cadence: BudgetCadence) -> &'static str {
    match cadence {
        BudgetCadence::Weekly => "Weekly",
        BudgetCadence::Fortnightly => "Fortnightly",
        BudgetCadence::Monthly => "Monthly",
    }
}

fn period_kind_label(kind: OverviewPeriodKind) -> &'static str {
    match kind {
        OverviewPeriodKind::Week => "Week",
        OverviewPeriodKind::Fortnight => "Fortnight",
        OverviewPeriodKind::Month => "Month",
        OverviewPeriodKind::PayCycle => "Pay Cycle",
    }
}

fn budget_colors(status: BudgetStatus) -> (Color32, Color32) {
    match status {
        BudgetStatus::OnTrack => (FINANCE_POSITIVE, FINANCE_POSITIVE_FORECAST),
        BudgetStatus::Nearing => (FINANCE_WARNING, FINANCE_WARNING_FORECAST),
        BudgetStatus::Over => (RED, FINANCE_NEGATIVE_FORECAST),
    }
}

#[derive(Default)]
struct QuickAddState {
    date: Option<components::DateInput>,
    title: String,
    category: String,
    category_touched: bool,
    amount: String,
    last_date: Option<Date>,
    error: Option<String>,
    invalid_title: bool,
    invalid_amount: bool,
    focus_title: bool,
    focus_amount: bool,
    focus_date: bool,
}

impl QuickAddState {
    fn ensure_init(&mut self, today: Date) {
        if self.date.is_none() {
            self.date = Some(components::DateInput::new(self.last_date.unwrap_or(today)));
        }
    }

    fn reset_after_add(&mut self, date: Date, active_category: Option<&str>) {
        self.last_date = Some(date);
        if let Some(input) = &mut self.date {
            input.set(date);
        } else {
            self.date = Some(components::DateInput::new(date));
        }
        self.title.clear();
        self.amount.clear();
        self.error = None;
        self.invalid_title = false;
        self.invalid_amount = false;
        self.category_touched = false;
        self.category = active_category.unwrap_or_default().to_owned();
        self.focus_title = true;
    }
}

#[derive(Default)]
pub(super) struct OverviewState {
    pub(super) period: OverviewPeriodKind,
    pub(super) period_offset: i32,
    pub(super) pay_cycle_source: Option<PayCycleSource>,
    pub(super) filter: OverviewFilter,
    pub(super) prefs_initialized: bool,
    quick_add: QuickAddState,
    budget_modal: Option<BudgetModalState>,
    last_suggestion_rect: Option<Rect>,
}

impl OverviewState {
    pub(super) fn sync_prefs(&mut self, prefs: &FinancePrefs) {
        if !self.prefs_initialized {
            self.period = prefs.overview_period;
            self.pay_cycle_source = prefs.pay_cycle_source;
            self.prefs_initialized = true;
        }
    }

    pub(super) fn focus_quick_add(&mut self, today: Date) {
        self.quick_add.ensure_init(today);
        self.quick_add.focus_title = true;
    }

    pub(super) fn has_modal(&self) -> bool {
        self.budget_modal.is_some()
    }

    fn active_filter_category(&self) -> Option<&str> {
        match &self.filter {
            OverviewFilter::Category(cat) => Some(cat.as_str()),
            OverviewFilter::All | OverviewFilter::OtherUnbudgeted => None,
        }
    }

    fn toggle_filter(&mut self, next: OverviewFilter) {
        if self.filter == next {
            self.filter = OverviewFilter::All;
            if !self.quick_add.category_touched {
                self.quick_add.category.clear();
            }
        } else {
            if let OverviewFilter::Category(cat) = &next
                && !self.quick_add.category_touched
            {
                self.quick_add.category = cat.clone();
            } else if !self.quick_add.category_touched {
                self.quick_add.category.clear();
            }
            self.filter = next;
        }
    }

    pub(super) fn render(
        &mut self,
        ui: &mut Ui,
        report: &OverviewReport,
        today: Date,
        can_submit: bool,
        out_actions: &mut Vec<FinanceAction>,
    ) {
        self.quick_add.ensure_init(today);
        let viewport = ui.available_rect_before_wrap();
        let (kpi_gap, bar_gap) = finance_section_gaps(viewport.height());
        let bottom_margin = if viewport.height() < 520.0 { 16 } else { 24 };
        let scroll = ScrollArea::vertical()
            .id_salt("finance_overview_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let (left_pad, inner_w) = finance_column_layout(ui.available_width());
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
                                render_overview_kpi_strip(ui, inner_w, report);
                                ui.add_space(kpi_gap);
                                self.render_period_bar(ui, inner_w, report, out_actions);
                                ui.add_space(bar_gap);
                                self.render_workspace(
                                    ui,
                                    inner_w,
                                    report,
                                    today,
                                    can_submit,
                                    out_actions,
                                );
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

        self.show_budget_modal(ui.ctx(), report, today, can_submit, out_actions);
    }

    fn emit_prefs(&self, out_actions: &mut Vec<FinanceAction>) {
        out_actions.push(FinanceAction::SetFinancePrefs(FinancePrefs {
            overview_period: self.period,
            pay_cycle_source: self.pay_cycle_source,
        }));
    }

    fn render_period_bar(
        &mut self,
        ui: &mut Ui,
        width: f32,
        report: &OverviewReport,
        out_actions: &mut Vec<FinanceAction>,
    ) {
        let has_pay_series = self.period == OverviewPeriodKind::PayCycle
            && (report.pay_cycle_options.len() > 1 || report.pay_cycle_options.is_empty());
        let single_row_min = if has_pay_series { 920.0 } else { 720.0 };

        let render_tabs = |state: &mut Self, ui: &mut Ui, out_actions: &mut Vec<FinanceAction>| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for kind in [
                OverviewPeriodKind::Week,
                OverviewPeriodKind::Fortnight,
                OverviewPeriodKind::Month,
                OverviewPeriodKind::PayCycle,
            ] {
                if components::selectable(ui, state.period == kind, period_kind_label(kind))
                    .clicked()
                {
                    state.period = kind;
                    state.period_offset = 0;
                    state.emit_prefs(out_actions);
                }
            }
        };

        let render_pay_extra =
            |state: &mut Self, ui: &mut Ui, out_actions: &mut Vec<FinanceAction>| {
                if state.period != OverviewPeriodKind::PayCycle {
                    return;
                }
                if report.pay_cycle_options.len() > 1 {
                    let mut option_labels: Vec<&str> = Vec::new();
                    option_labels.push("Select Pay Series");
                    for opt in &report.pay_cycle_options {
                        option_labels.push(opt.label.as_str());
                    }
                    let mut selected_idx = report
                        .resolved_pay_cycle
                        .and_then(|src| {
                            report
                                .pay_cycle_options
                                .iter()
                                .position(|o| o.source == src)
                                .map(|i| i + 1)
                        })
                        .unwrap_or(0);
                    let prev = selected_idx;
                    components::menu_with_width(
                        ui,
                        "overview_pay_cycle_source",
                        &mut selected_idx,
                        &option_labels,
                        165.0,
                    );
                    if selected_idx != prev {
                        state.pay_cycle_source = selected_idx
                            .checked_sub(1)
                            .and_then(|i| report.pay_cycle_options.get(i))
                            .map(|o| o.source);
                        state.period_offset = 0;
                        state.emit_prefs(out_actions);
                    }
                } else if report.pay_cycle_options.is_empty() {
                    ui.label(
                        RichText::new("Add recurring income to enable Pay Cycle")
                            .size(12.0)
                            .color(MUTED),
                    );
                }
            };

        let render_stepper = |state: &mut Self, ui: &mut Ui, rtl: bool| {
            let draw = |state: &mut Self, ui: &mut Ui, today_first: bool| {
                ui.spacing_mut().item_spacing.x = 8.0;

                if today_first
                    && components::period_action(
                        ui,
                        components::PeriodAction::Today,
                        components::ButtonKind::Secondary,
                        "Return to Current Period",
                    )
                    .clicked()
                {
                    state.period_offset = 0;
                }

                let label_galley = ui.painter().layout_no_wrap(
                    report.period_label.clone(),
                    strong_font(13.0),
                    INK,
                );
                let label_w = label_galley.size().x.max(118.0) + 18.0;
                let btn_w = 34.0;
                let pill_w = btn_w * 2.0 + label_w + 4.0;
                let (pill_rect, _) = ui.allocate_exact_size(
                    vec2(pill_w, components::ACTION_HEIGHT),
                    Sense::hover(),
                );
                paint_rounded_rect(
                    ui.painter(),
                    pill_rect,
                    CONTROL_RADIUS,
                    BASE,
                    Some(Stroke::new(1.0, LINE)),
                );

                let btn_h = components::ACTION_HEIGHT - 4.0;
                let btn_radius = CONTROL_RADIUS.saturating_sub(2);
                let prev_rect = Rect::from_min_size(
                    pos2(pill_rect.left() + 2.0, pill_rect.top() + 2.0),
                    vec2(btn_w, btn_h),
                );
                let next_rect = Rect::from_min_size(
                    pos2(pill_rect.right() - 2.0 - btn_w, pill_rect.top() + 2.0),
                    vec2(btn_w, btn_h),
                );
                let label_rect = Rect::from_min_max(
                    pos2(prev_rect.right(), pill_rect.top()),
                    pos2(next_rect.left(), pill_rect.bottom()),
                );

                let prev_resp = ui.interact(
                    prev_rect,
                    ui.make_persistent_id("overview_period_prev"),
                    Sense::click(),
                );
                components::focus_radius(ui.ctx(), prev_resp.id, btn_radius);
                prev_resp.widget_info(|| {
                    WidgetInfo::labeled(Role::Button, true, "Previous Period")
                });
                if prev_resp.is_pointer_button_down_on() {
                    paint_rounded_rect(ui.painter(), prev_rect, btn_radius, PRESSED, None);
                } else if prev_resp.hovered() {
                    paint_rounded_rect(ui.painter(), prev_rect, btn_radius, HOVER, None);
                }
                components::icons::paint_scaled(
                    ui.painter(),
                    components::Icon::ChevronLeft,
                    prev_rect.center(),
                    1.05,
                    components::IconWeight::Semibold,
                    INK,
                );
                if prev_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let prev_clicked = prev_resp.on_hover_text("Previous Period").clicked();

                ui.painter().galley(
                    pos2(
                        label_rect.center().x - label_galley.size().x * 0.5,
                        label_rect.center().y - label_galley.size().y * 0.5,
                    ),
                    label_galley,
                    INK,
                );

                let next_resp = ui.interact(
                    next_rect,
                    ui.make_persistent_id("overview_period_next"),
                    Sense::click(),
                );
                components::focus_radius(ui.ctx(), next_resp.id, btn_radius);
                next_resp
                    .widget_info(|| WidgetInfo::labeled(Role::Button, true, "Next Period"));
                if next_resp.is_pointer_button_down_on() {
                    paint_rounded_rect(ui.painter(), next_rect, btn_radius, PRESSED, None);
                } else if next_resp.hovered() {
                    paint_rounded_rect(ui.painter(), next_rect, btn_radius, HOVER, None);
                }
                components::icons::paint_scaled(
                    ui.painter(),
                    components::Icon::ChevronRight,
                    next_rect.center(),
                    1.05,
                    components::IconWeight::Semibold,
                    INK,
                );
                if next_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let next_clicked = next_resp.on_hover_text("Next Period").clicked();

                if prev_clicked {
                    state.period_offset = state.period_offset.saturating_sub(1);
                }
                if next_clicked {
                    state.period_offset = state.period_offset.saturating_add(1);
                }

                if !today_first
                    && components::period_action(
                        ui,
                        components::PeriodAction::Today,
                        components::ButtonKind::Secondary,
                        "Return to Current Period",
                    )
                    .clicked()
                {
                    state.period_offset = 0;
                }
            };
            if rtl {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    draw(state, ui, false)
                });
            } else {
                draw(state, ui, true);
            }
        };

        if width >= single_row_min {
            ui.allocate_ui_with_layout(
                vec2(width, components::ACTION_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    render_tabs(self, ui, out_actions);
                    render_pay_extra(self, ui, out_actions);
                    render_stepper(self, ui, true);
                },
            );
        } else if width >= 600.0 && has_pay_series {
            ui.allocate_ui_with_layout(
                vec2(width, components::ACTION_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    render_tabs(self, ui, out_actions);
                    render_stepper(self, ui, true);
                },
            );
            ui.add_space(8.0);
            ui.allocate_ui_with_layout(
                vec2(width, components::ACTION_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    render_pay_extra(self, ui, out_actions);
                },
            );
        } else {
            ui.allocate_ui_with_layout(
                vec2(width, components::ACTION_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    render_tabs(self, ui, out_actions);
                },
            );
            if has_pay_series {
                ui.add_space(8.0);
                ui.allocate_ui_with_layout(
                    vec2(width, components::ACTION_HEIGHT),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        render_pay_extra(self, ui, out_actions);
                    },
                );
            }
            ui.add_space(8.0);
            ui.allocate_ui_with_layout(
                vec2(width, components::ACTION_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    render_stepper(self, ui, false);
                },
            );
        }
    }

    fn render_workspace(
        &mut self,
        ui: &mut Ui,
        width: f32,
        report: &OverviewReport,
        today: Date,
        can_submit: bool,
        out_actions: &mut Vec<FinanceAction>,
    ) {
        if width >= TWO_COL_BREAKPOINT {
            let gap = 16.0;
            let left_w = ((width - gap) * 0.36).round().clamp(340.0, 440.0);
            let right_w = (width - gap - left_w).max(260.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.vertical(|ui| {
                    ui.set_width(left_w);
                    self.render_budgets_panel(ui, left_w, report, today);
                });
                ui.vertical(|ui| {
                    ui.set_width(right_w);
                    self.render_transactions_panel(
                        ui,
                        right_w,
                        report,
                        today,
                        can_submit,
                        out_actions,
                    );
                });
            });
        } else {
            self.render_budgets_panel(ui, width, report, today);
            ui.add_space(if width >= 760.0 { 16.0 } else { 12.0 });
            self.render_transactions_panel(ui, width, report, today, can_submit, out_actions);
        }
    }

    fn render_budgets_panel(
        &mut self,
        ui: &mut Ui,
        width: f32,
        report: &OverviewReport,
        today: Date,
    ) {
        let panel_margin = finance_panel_margin(width);
        finance_panel_frame(panel_margin).show(ui, |ui| {
            let inner_w =
                (width - f32::from(panel_margin.left + panel_margin.right) - 2.0).max(160.0);
            ui.set_width(inner_w);

            ui.allocate_ui_with_layout(
                vec2(inner_w, components::ACTION_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(strong_text("Budgets", 15.0).color(INK));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if components::action(ui, "+ Budget", components::ButtonKind::Secondary)
                            .clicked()
                        {
                            self.budget_modal = Some(BudgetModalState::new_for_category(
                                self.active_filter_category().unwrap_or_default().to_owned(),
                                today,
                            ));
                        }
                    });
                },
            );
            ui.add_space(12.0);

            if report.overall_budget.is_none() && report.category_budgets.is_empty() {
                ui.add_space(2.0);
                render_empty_state(
                    ui,
                    "No budgets yet. Use + Budget to set limits for Groceries, Food, or Rent.",
                    None,
                );
                ui.add_space(2.0);
            } else {
                if let Some(overall) = &report.overall_budget {
                    self.render_budget_row(ui, inner_w, overall, true);
                    if !report.category_budgets.is_empty() {
                        ui.add_space(10.0);
                    }
                }
                for (idx, progress) in report.category_budgets.iter().enumerate() {
                    self.render_budget_row(ui, inner_w, progress, false);
                    if idx + 1 < report.category_budgets.len() {
                        ui.add_space(10.0);
                    }
                }
            }

            if !report.other_spending.is_empty() {
                ui.add_space(14.0);
                let sep = ui.allocate_space(vec2(inner_w, 1.0)).1;
                ui.painter().line_segment(
                    [sep.left_center(), sep.right_center()],
                    Stroke::new(1.0, LINE),
                );
                ui.add_space(12.0);
                self.render_other_spending(ui, inner_w, report, today);
            }
        });
    }

    fn render_budget_row(
        &mut self,
        ui: &mut Ui,
        width: f32,
        progress: &BudgetProgress,
        is_overall: bool,
    ) {
        let target_label = match &progress.budget.target {
            BudgetTarget::Overall => "Overall Cap".to_owned(),
            BudgetTarget::Category(cat) => cat.clone(),
        };
        let is_selected = match &progress.budget.target {
            BudgetTarget::Overall => false,
            BudgetTarget::Category(cat) => matches!(
                &self.filter,
                OverviewFilter::Category(active) if active.eq_ignore_ascii_case(cat)
            ),
        };
        let (solid_color, forecast_color) = budget_colors(progress.status);
        let row_id = ui.make_persistent_id(("budget_row_filter", progress.budget.id));
        let edit_id = ui.make_persistent_id(("budget_row_edit", progress.budget.id));
        let row_hovered = !is_overall
            && ui.ctx().read_response(row_id).is_some_and(|r| r.hovered())
            && !ui.ctx().read_response(edit_id).is_some_and(|r| r.hovered());
        let fill = if is_selected {
            SELECTION
        } else if row_hovered {
            HOVER
        } else {
            WEEKEND
        };
        let stroke = if is_selected {
            Stroke::new(1.2, ACCENT)
        } else {
            Stroke::new(1.0, LINE)
        };

        let row_margin = if width >= 320.0 {
            Margin::symmetric(14, 12)
        } else {
            Margin::symmetric(12, 10)
        };
        let row_frame = Frame::new()
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(CARD_RADIUS))
            .inner_margin(row_margin);

        let mut edit_rect_slot = Rect::NOTHING;
        let resp = row_frame
            .show(ui, |ui| {
                let row_inner_w =
                    (width - f32::from(row_margin.left + row_margin.right)).max(120.0);
                ui.set_width(row_inner_w);
                ui.horizontal(|ui| {
                    let left_max_w = (row_inner_w - 36.0).max(80.0);
                    ui.vertical(|ui| {
                        ui.set_max_width(left_max_w);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let cadence_text = cadence_label(progress.budget.cadence);
                            let cadence_w = ui
                                .painter()
                                .layout_no_wrap(
                                    cadence_text.to_owned(),
                                    FontId::proportional(11.0),
                                    MUTED,
                                )
                                .size()
                                .x;
                            let carried_info = (progress.carried_cents != 0).then(|| {
                                let text = if progress.carried_cents > 0 {
                                    format!(
                                        "+{} carried",
                                        format_cents(progress.carried_cents as u64)
                                    )
                                } else {
                                    format!(
                                        "-{} carried",
                                        format_cents(progress.carried_cents.unsigned_abs())
                                    )
                                };
                                let color = if progress.carried_cents > 0 {
                                    FINANCE_POSITIVE
                                } else {
                                    RED
                                };
                                let w = ui
                                    .painter()
                                    .layout_no_wrap(text.clone(), FontId::proportional(11.0), color)
                                    .size()
                                    .x;
                                (text, color, w)
                            });
                            let meta_w = cadence_w
                                + 6.0
                                + carried_info
                                    .as_ref()
                                    .map_or(0.0, |(_, _, w)| *w + 6.0);
                            let title_max_w = (left_max_w - meta_w).max(48.0);
                            let title_galley = ellipsized_galley(
                                ui.painter(),
                                target_label.clone(),
                                strong_font(13.5),
                                INK,
                                title_max_w,
                            );
                            let title_elided = title_galley.elided;
                            let title_resp = ui.label(title_galley);
                            if title_elided {
                                title_resp.on_hover_text(&target_label);
                            }
                            ui.label(RichText::new(cadence_text).size(11.0).color(MUTED));
                            if let Some((carried_text, carried_color, _)) = carried_info {
                                ui.label(RichText::new(carried_text).size(11.0).color(carried_color));
                            }
                        });
                        let use_decimals = !progress.total_spent_cents.is_multiple_of(100)
                            || !progress.effective_limit_cents.is_multiple_of(100);
                        let fmt_amt = |c: u64| {
                            if use_decimals {
                                format_currency_cents(c)
                            } else {
                                format_cents(c)
                            }
                        };
                        let ratio_text = format!(
                            "{} / {}",
                            fmt_amt(progress.total_spent_cents),
                            fmt_amt(progress.effective_limit_cents)
                        );
                        let status_text = if progress.remaining_cents < 0 {
                            format!("{} over", fmt_amt(progress.remaining_cents.unsigned_abs()))
                        } else {
                            format!("{} left", fmt_amt(progress.remaining_cents as u64))
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
                            ui.label(RichText::new(ratio_text).size(12.0).color(INK));
                            ui.label(strong_text(status_text, 12.0).color(solid_color));
                            if progress.scheduled_cents > 0 {
                                ui.label(
                                    RichText::new(format!(
                                        "incl. {} scheduled",
                                        format_cents(progress.scheduled_cents)
                                    ))
                                    .size(11.0)
                                    .color(MUTED),
                                );
                            }
                        });
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (edit_rect, _) =
                            ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                        edit_rect_slot = edit_rect;
                        let edit_prev = ui.ctx().read_response(edit_id);
                        let edit_hovered = edit_prev.as_ref().is_some_and(Response::hovered);
                        let edit_active = edit_prev
                            .as_ref()
                            .is_some_and(Response::is_pointer_button_down_on);
                        if edit_active {
                            paint_rounded_rect(
                                ui.painter(),
                                edit_rect,
                                CONTROL_RADIUS,
                                PRESSED,
                                None,
                            );
                        } else if edit_hovered {
                            paint_rounded_rect(
                                ui.painter(),
                                edit_rect,
                                CONTROL_RADIUS,
                                HOVER,
                                None,
                            );
                        }
                        components::icons::paint_scaled(
                            ui.painter(),
                            components::Icon::EditPencil,
                            edit_rect.center(),
                            0.85,
                            components::IconWeight::Regular,
                            if edit_hovered || edit_active {
                                INK
                            } else {
                                MUTED
                            },
                        );
                    });
                });

                ui.add_space(8.0);
                paint_budget_progress_bar(
                    ui,
                    row_inner_w,
                    progress.actual_cents,
                    progress.scheduled_cents,
                    progress.effective_limit_cents,
                    solid_color,
                    forecast_color,
                );
            })
            .response;

        let mut row_clicked = false;
        if !is_overall {
            let click_resp = ui.interact(resp.rect, row_id, Sense::click());
            components::focus_radius(ui.ctx(), click_resp.id, CARD_RADIUS);
            click_resp.widget_info(|| {
                WidgetInfo::labeled(Role::Button, true, format!("Filter {target_label} Budget"))
            });
            if click_resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            row_clicked = click_resp.clicked();
        }
        let edit_resp = ui.interact(edit_rect_slot, edit_id, Sense::click());
        components::focus_radius(ui.ctx(), edit_resp.id, CONTROL_RADIUS);
        edit_resp.widget_info(|| {
            WidgetInfo::labeled(
                Role::Button,
                true,
                format!("Edit {target_label} Budget"),
            )
        });
        if edit_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let edit_clicked = edit_resp
            .on_hover_text(format!("Edit {target_label} budget"))
            .clicked();

        if edit_clicked {
            self.budget_modal = Some(BudgetModalState::from_budget(&progress.budget));
        } else if row_clicked
            && let BudgetTarget::Category(cat) = &progress.budget.target
        {
            self.toggle_filter(OverviewFilter::Category(cat.clone()));
        }
    }

    fn render_other_spending(
        &mut self,
        ui: &mut Ui,
        width: f32,
        report: &OverviewReport,
        today: Date,
    ) {
        let is_selected = self.filter == OverviewFilter::OtherUnbudgeted;
        let header_resp = ui.allocate_exact_size(vec2(width, 38.0), Sense::click());
        components::focus_radius(ui.ctx(), header_resp.1.id, CARD_RADIUS);
        header_resp
            .1
            .widget_info(|| WidgetInfo::labeled(Role::Button, true, "Filter Other Spending"));
        let fill = if is_selected {
            SELECTION
        } else if header_resp.1.hovered() {
            HOVER
        } else {
            WEEKEND
        };
        let stroke = if is_selected {
            Stroke::new(1.2, ACCENT)
        } else {
            Stroke::new(1.0, LINE)
        };
        paint_rounded_rect(ui.painter(), header_resp.0, CARD_RADIUS, fill, Some(stroke));
        if header_resp.1.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let cy = header_resp.0.center().y;
        let title_galley = ui.painter().layout_no_wrap(
            "Other Spending".to_owned(),
            strong_font(13.5),
            INK,
        );
        let title_x = header_resp.0.left() + 12.0;
        let title_w = title_galley.size().x;
        ui.painter().galley(
            pos2(title_x, cy - title_galley.size().y * 0.5),
            title_galley,
            INK,
        );
        let total_galley = ui.painter().layout_no_wrap(
            format_cents(report.other_spending_total_cents),
            strong_font(13.5),
            RED,
        );
        let total_x = header_resp.0.right() - 12.0 - total_galley.size().x;
        let cat_count = report.other_spending.len();
        let count_text = if cat_count == 1 {
            "· 1 category".to_owned()
        } else {
            format!("· {cat_count} categories")
        };
        let count_max_w = total_x - 10.0 - (title_x + title_w + 6.0);
        if count_max_w >= 48.0 {
            let count_galley = ellipsized_galley(
                ui.painter(),
                count_text,
                FontId::proportional(11.5),
                MUTED,
                count_max_w,
            );
            ui.painter().galley(
                pos2(title_x + title_w + 6.0, cy - count_galley.size().y * 0.5),
                count_galley,
                MUTED,
            );
        }
        ui.painter().galley(
            pos2(total_x, cy - total_galley.size().y * 0.5),
            total_galley,
            RED,
        );
        if header_resp.1.clicked() {
            self.toggle_filter(OverviewFilter::OtherUnbudgeted);
        }

        ui.add_space(6.0);
        let guide_top = ui.cursor().top() + 4.0;
        let guide_x = header_resp.0.left() + 8.0;
        let mut guide_bottom = guide_top;
        for item in &report.other_spending {
            let row_bottom = self.render_unbudgeted_row(ui, width, item, today);
            guide_bottom = row_bottom - 4.0;
        }
        if guide_bottom > guide_top {
            ui.painter().line_segment(
                [pos2(guide_x, guide_top), pos2(guide_x, guide_bottom)],
                Stroke::new(1.5, LINE),
            );
        }
    }

    fn render_unbudgeted_row(
        &mut self,
        ui: &mut Ui,
        width: f32,
        item: &UnbudgetedCategory,
        today: Date,
    ) -> f32 {
        let (row_rect, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
        let cy = row_rect.center().y;
        let action_size = 26.0;
        let amt_right = row_rect.right() - action_size - 10.0;
        let amt_galley = ui.painter().layout_no_wrap(
            format_cents(item.total_spent_cents),
            FontId::proportional(12.5),
            MUTED,
        );
        let label_x = row_rect.left() + 18.0;
        let label_max_w = (amt_right - amt_galley.size().x - 10.0 - label_x).max(40.0);
        let label_galley = ellipsized_galley(
            ui.painter(),
            item.label.clone(),
            FontId::proportional(12.5),
            INK,
            label_max_w,
        );
        let label_elided = label_galley.elided;
        let label_rect = Rect::from_min_size(
            pos2(label_x, cy - label_galley.size().y * 0.5),
            label_galley.size(),
        );
        ui.painter().galley(label_rect.min, label_galley, INK);
        if label_elided {
            ui.interact(
                label_rect,
                ui.make_persistent_id(("unbudgeted_label_tip", &item.label)),
                Sense::hover(),
            )
            .on_hover_text(&item.label);
        }
        ui.painter().galley(
            pos2(
                amt_right - amt_galley.size().x,
                cy - amt_galley.size().y * 0.5,
            ),
            amt_galley,
            MUTED,
        );

        if let Some(cat) = &item.category {
            let btn_rect = Rect::from_center_size(
                pos2(row_rect.right() - action_size * 0.5, cy),
                vec2(action_size, action_size),
            );
            let btn_resp = ui.interact(
                btn_rect,
                ui.make_persistent_id(("unbudgeted_set_budget", cat)),
                Sense::click(),
            );
            components::focus_radius(ui.ctx(), btn_resp.id, DATE_MARKER_RADIUS);
            btn_resp.widget_info(|| {
                WidgetInfo::labeled(Role::Button, true, format!("Set Budget for {cat}"))
            });
            let (fill, border, icon_color) = if btn_resp.is_pointer_button_down_on() {
                (PRESSED, ACCENT, ACCENT)
            } else if btn_resp.hovered() {
                (HOVER, ACCENT, ACCENT)
            } else {
                (PAPER, LINE, INK)
            };
            paint_rounded_rect(
                ui.painter(),
                btn_rect,
                DATE_MARKER_RADIUS,
                fill,
                Some(Stroke::new(1.0, border)),
            );
            if btn_resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            components::icons::paint_scaled(
                ui.painter(),
                components::Icon::Plus,
                btn_rect.center(),
                0.85,
                components::IconWeight::Semibold,
                icon_color,
            );
            if btn_resp
                .on_hover_text(format!("Set budget for {cat}"))
                .clicked()
            {
                self.budget_modal = Some(BudgetModalState::new_for_category(cat.clone(), today));
            }
        }
        row_rect.bottom()
    }

    fn render_transactions_panel(
        &mut self,
        ui: &mut Ui,
        width: f32,
        report: &OverviewReport,
        today: Date,
        can_submit: bool,
        out_actions: &mut Vec<FinanceAction>,
    ) {
        let mut suggestion_anchor: Option<(Rect, String)> = None;
        let panel_margin = finance_panel_margin(width);
        finance_panel_frame(panel_margin).show(ui, |ui| {
            let inner_w =
                (width - f32::from(panel_margin.left + panel_margin.right) - 2.0).max(180.0);
            ui.set_width(inner_w);

            let open_ledger_w = 114.0;
            let clear_w = if self.filter != OverviewFilter::All {
                68.0
            } else {
                0.0
            };
            let heading_max_w = (inner_w - open_ledger_w - clear_w - 16.0).max(80.0);
            let heading = match &self.filter {
                OverviewFilter::All => "Transactions".to_owned(),
                OverviewFilter::Category(cat) => format!("Transactions · {cat}"),
                OverviewFilter::OtherUnbudgeted => "Transactions · Other Spending".to_owned(),
            };
            ui.allocate_ui_with_layout(
                vec2(inner_w, components::ACTION_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.scope(|ui| {
                        ui.set_max_width(heading_max_w);
                        let resp = ui.add(
                            Label::new(strong_text(&heading, 15.0).color(INK)).truncate(),
                        );
                        if self.filter != OverviewFilter::All {
                            resp.on_hover_text(&heading);
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if components::action(ui, "Open Ledger", components::ButtonKind::Secondary)
                            .clicked()
                        {
                            let period = match self.period {
                                OverviewPeriodKind::Week => LedgerPeriod::ThisWeek,
                                OverviewPeriodKind::Fortnight | OverviewPeriodKind::PayCycle => {
                                    LedgerPeriod::PayCycle
                                }
                                OverviewPeriodKind::Month => LedgerPeriod::ThisMonth,
                            };
                            let category = match &self.filter {
                                OverviewFilter::Category(c) => CategoryFilter::Named(c.clone()),
                                OverviewFilter::All | OverviewFilter::OtherUnbudgeted => {
                                    CategoryFilter::All
                                }
                            };
                            out_actions.push(FinanceAction::OpenLedgerFiltered { period, category });
                        }
                        if self.filter != OverviewFilter::All
                            && components::action(ui, "Clear", components::ButtonKind::Secondary)
                                .clicked()
                        {
                            self.filter = OverviewFilter::All;
                            if !self.quick_add.category_touched {
                                self.quick_add.category.clear();
                            }
                        }
                    });
                },
            );

            ui.add_space(12.0);
            suggestion_anchor =
                self.render_quick_add_bar(ui, inner_w, report, today, can_submit, out_actions);
            if let Some(err) = &self.quick_add.error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).size(12.0).color(RED));
            }
            ui.add_space(12.0);

            let any_other_year = report
                .transactions
                .iter()
                .any(|r| r.item.date.year() != today.year());
            let cols = OverviewTxColumns::compute(inner_w, any_other_year);
            if !report.transactions.is_empty() {
                render_overview_tx_header(ui, inner_w, &cols);
                let sep = ui.allocate_space(vec2(inner_w, 1.0)).1;
                ui.painter()
                    .line_segment([sep.left_center(), sep.right_center()], Stroke::new(1.0, LINE));
            }

            if report.transactions.is_empty() {
                ui.add_space(2.0);
                let (msg, clear_label) = match &self.filter {
                    OverviewFilter::Category(cat) => (
                        format!("No transactions in {cat} this period."),
                        Some("Clear Filter"),
                    ),
                    OverviewFilter::OtherUnbudgeted => (
                        "No unbudgeted transactions in this period.".to_owned(),
                        Some("Clear Filter"),
                    ),
                    OverviewFilter::All => (
                        "No transactions in this period. Add one above or switch periods."
                            .to_owned(),
                        None,
                    ),
                };
                if render_empty_state(ui, &msg, clear_label) {
                    self.filter = OverviewFilter::All;
                    if !self.quick_add.category_touched {
                        self.quick_add.category.clear();
                    }
                }
                ui.add_space(2.0);
            } else {
                let row_pitch = 38.0 + 1.0;
                let total_h = (report.transactions.len() as f32 * row_pitch - 1.0).max(0.0);
                let (list_rect, _) = ui.allocate_exact_size(vec2(inner_w, total_h), Sense::hover());
                let clip = ui.clip_rect();
                let first = ((clip.min.y - list_rect.top()) / row_pitch)
                    .floor()
                    .max(0.0) as usize;
                let first = first.min(report.transactions.len());
                let last = (((clip.max.y - list_rect.top()) / row_pitch)
                    .ceil()
                    .max(0.0) as usize
                    + 1)
                    .min(report.transactions.len());
                for idx in first..last {
                    let row = &report.transactions[idx];
                    let row_rect = Rect::from_min_size(
                        pos2(list_rect.left(), list_rect.top() + idx as f32 * row_pitch),
                        vec2(inner_w, 38.0),
                    );
                    ui.scope_builder(UiBuilder::new().max_rect(row_rect), |ui| {
                        render_overview_tx_row(ui, inner_w, &cols, row, today, out_actions);
                    });
                    if idx + 1 < report.transactions.len() {
                        let sep_y = row_rect.bottom() + 0.5;
                        ui.painter().line_segment(
                            [pos2(list_rect.left(), sep_y), pos2(list_rect.right(), sep_y)],
                            Stroke::new(1.0, LINE),
                        );
                    }
                }
            }
        });

        if let Some((anchor, query_text)) = suggestion_anchor {
            let (chosen, rect) = render_category_suggestions_popup(
                ui.ctx(),
                "overview_quick_add_cat_suggestions",
                anchor,
                &query_text,
                &report.categories,
            );
            self.last_suggestion_rect = rect;
            if let Some(cat) = chosen {
                self.quick_add.category = cat;
                self.quick_add.category_touched = true;
                self.quick_add.focus_amount = true;
            }
        } else {
            self.last_suggestion_rect = None;
        }
    }

    fn render_quick_add_bar(
        &mut self,
        ui: &mut Ui,
        width: f32,
        report: &OverviewReport,
        today: Date,
        can_submit: bool,
        out_actions: &mut Vec<FinanceAction>,
    ) -> Option<(Rect, String)> {
        let title_id = ui.make_persistent_id("overview_quick_add_title");
        let cat_id = ui.make_persistent_id("overview_quick_add_cat");
        let amount_id = ui.make_persistent_id("overview_quick_add_amount");

        if self.quick_add.focus_title {
            components::focus_input(ui.ctx(), title_id);
            self.quick_add.focus_title = false;
        } else if self.quick_add.focus_amount {
            components::focus_input(ui.ctx(), amount_id);
            self.quick_add.focus_amount = false;
        } else if self.quick_add.focus_date {
            if let Some(date_input) = &self.quick_add.date {
                date_input.focus_day(ui, "overview_quick_add_date");
            }
            self.quick_add.focus_date = false;
        }

        let row_h = components::ACTION_HEIGHT;
        let row_gap = 8.0;
        let pad_x = 10.0;
        let pad_y = 10.0;
        let total_h = pad_y * 2.0 + row_h * 2.0 + row_gap;
        let (bar_rect, _) = ui.allocate_exact_size(vec2(width, total_h), Sense::hover());
        paint_rounded_rect(
            ui.painter(),
            bar_rect,
            CARD_RADIUS,
            WEEKEND,
            Some(Stroke::new(1.0, LINE)),
        );

        let row_w = (width - pad_x * 2.0).max(180.0);
        let col_gap = 8.0;
        let add_w = 76.0_f32.min(row_w * 0.24);
        let date_w = 186.0_f32.min((row_w - add_w - col_gap * 2.0 - 80.0).max(120.0));
        let amount_w = (row_w - date_w - add_w - col_gap * 2.0).clamp(80.0, 136.0);
        let right_group_w = amount_w + col_gap + add_w;
        let desc_w = (row_w - right_group_w - col_gap).max(120.0);
        let right_group_left = bar_rect.right() - pad_x - right_group_w;
        let row1_top = bar_rect.top() + pad_y;
        let row2_top = row1_top + row_h + row_gap;

        let mut submitted = false;
        let mut cat_anchor = None;

        let title_rect =
            Rect::from_min_size(pos2(bar_rect.left() + pad_x, row1_top), vec2(desc_w, row_h));
        let title_resp = ui
            .scope_builder(UiBuilder::new().max_rect(title_rect), |ui| {
                components::sheet_cell_input(
                    ui,
                    &mut self.quick_add.title,
                    components::SheetCellInputSpec {
                        id: title_id,
                        hint: "Description (e.g. Groceries)",
                        size: title_rect.size(),
                        invalid: self.quick_add.invalid_title,
                        align_right: false,
                        font_size: None,
                    },
                )
            })
            .inner;
        if title_resp.changed() {
            self.quick_add.invalid_title = false;
            self.quick_add.error = None;
        }
        if title_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            submitted = true;
        }

        let cat_rect = Rect::from_min_size(
            pos2(right_group_left, row1_top),
            vec2(right_group_w, row_h),
        );
        let cat_resp = ui
            .scope_builder(UiBuilder::new().max_rect(cat_rect), |ui| {
                components::sheet_cell_input(
                    ui,
                    &mut self.quick_add.category,
                    components::SheetCellInputSpec {
                        id: cat_id,
                        hint: "Category (optional)",
                        size: cat_rect.size(),
                        invalid: false,
                        align_right: false,
                        font_size: None,
                    },
                )
            })
            .inner;
        if cat_resp.changed() {
            self.quick_add.category_touched = true;
        }
        let pointer_over_suggestions = self.last_suggestion_rect.is_some_and(|r| {
            ui.input(|i| i.pointer.hover_pos().is_some_and(|p| r.contains(p)))
        });
        if cat_resp.has_focus() || pointer_over_suggestions {
            cat_anchor = Some((cat_resp.rect, self.quick_add.category.clone()));
        }
        if cat_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            submitted = true;
        }

        let date_rect =
            Rect::from_min_size(pos2(bar_rect.left() + pad_x, row2_top), vec2(date_w, row_h));
        let date_resp = ui
            .scope_builder(UiBuilder::new().max_rect(date_rect), |ui| {
                self.quick_add
                    .date
                    .as_mut()
                    .unwrap()
                    .show_inline(ui, "overview_quick_add_date", today)
            })
            .inner;
        if self.quick_add.error.as_deref() == Some("Enter a valid date.")
            && self
                .quick_add
                .date
                .as_ref()
                .and_then(components::DateInput::value)
                .is_some()
        {
            self.quick_add.error = None;
        }
        if date_resp.has_focus && !date_resp.popup_open && ui.input(|i| i.key_pressed(Key::Enter)) {
            submitted = true;
        }

        let amount_rect =
            Rect::from_min_size(pos2(right_group_left, row2_top), vec2(amount_w, row_h));
        let amount_resp = ui
            .scope_builder(UiBuilder::new().max_rect(amount_rect), |ui| {
                components::sheet_cell_input(
                    ui,
                    &mut self.quick_add.amount,
                    components::SheetCellInputSpec {
                        id: amount_id,
                        hint: "0.00",
                        size: amount_rect.size(),
                        invalid: self.quick_add.invalid_amount,
                        align_right: true,
                        font_size: None,
                    },
                )
            })
            .inner
            .on_hover_text("Expense by default · prefix + for income · supports math (e.g. 12+4.5)");
        if amount_resp.changed() {
            self.quick_add.invalid_amount = false;
            self.quick_add.error = None;
        }
        if amount_resp.lost_focus() {
            if let Ok((kind, cents)) = parse_sheet_amount(&self.quick_add.amount) {
                self.quick_add.amount = format_sheet_amount(kind, cents);
                self.quick_add.invalid_amount = false;
            } else if !self.quick_add.amount.trim().is_empty() {
                self.quick_add.invalid_amount = true;
            }
            if ui.input(|i| i.key_pressed(Key::Enter)) {
                submitted = true;
            }
        }

        let add_rect = Rect::from_min_size(
            pos2(bar_rect.right() - pad_x - add_w, row2_top),
            vec2(add_w, row_h),
        );
        let add_resp = ui.interact(
            add_rect,
            ui.make_persistent_id("overview_quick_add_btn"),
            Sense::click(),
        );
        components::focus_radius(ui.ctx(), add_resp.id, CONTROL_RADIUS);
        add_resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Add Transaction"));
        let add_fill = if add_resp.is_pointer_button_down_on() {
            PRIMARY_PRESSED
        } else if add_resp.hovered() {
            PRIMARY_HOVER
        } else {
            ACCENT
        };
        paint_rounded_rect(ui.painter(), add_rect, CONTROL_RADIUS, add_fill, None);
        ui.painter().text(
            add_rect.center(),
            Align2::CENTER_CENTER,
            "Add",
            strong_font(13.0),
            ON_ACCENT,
        );
        if add_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        if submitted || add_resp.clicked() {
            self.submit_quick_add(out_actions, report, can_submit);
        }

        cat_anchor
    }

    fn submit_quick_add(
        &mut self,
        out_actions: &mut Vec<FinanceAction>,
        _report: &OverviewReport,
        can_submit: bool,
    ) {
        if !can_submit {
            return;
        }
        let parsed_date = self
            .quick_add
            .date
            .as_ref()
            .and_then(components::DateInput::value);
        let title_trimmed = self.quick_add.title.trim().to_owned();
        let parsed_amount = parse_sheet_amount(&self.quick_add.amount);

        self.quick_add.invalid_title = title_trimmed.is_empty();
        self.quick_add.invalid_amount = parsed_amount.is_err();

        let Some(date) = parsed_date else {
            self.quick_add.error = Some("Enter a valid date.".to_owned());
            self.quick_add.focus_date = true;
            return;
        };
        if title_trimmed.is_empty() {
            self.quick_add.error = Some("Enter a title.".to_owned());
            self.quick_add.focus_title = true;
            return;
        }
        let (kind, cents) = match parsed_amount {
            Ok(v) => v,
            Err(err) => {
                self.quick_add.error = Some(err.to_owned());
                self.quick_add.focus_amount = true;
                return;
            }
        };
        let category = {
            let trimmed = self.quick_add.category.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        };
        out_actions.push(FinanceAction::QuickAddTransaction {
            title: title_trimmed,
            date,
            finance: FinanceEntry {
                kind,
                cents,
                category,
            },
        });
        let active_cat = self.active_filter_category().map(str::to_owned);
        self.quick_add.reset_after_add(date, active_cat.as_deref());
    }

    fn show_budget_modal(
        &mut self,
        ctx: &Context,
        report: &OverviewReport,
        today: Date,
        can_submit: bool,
        out_actions: &mut Vec<FinanceAction>,
    ) {
        let Some(modal) = &mut self.budget_modal else {
            return;
        };
        let any_popup_open = Popup::is_any_open(ctx);
        if !any_popup_open && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.budget_modal = None;
            return;
        }

        let has_other_overall = report
            .overall_budget
            .as_ref()
            .is_some_and(|b| Some(b.budget.id) != modal.editing_id);

        let mut close_modal = false;
        let mut save_clicked = !any_popup_open
            && (ctx.input(|i| i.key_pressed(Key::Enter))
                || ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Enter)));
        let mut delete_clicked = false;

        components::dialog(ctx, "budget_editor").show(ctx, |ui| {
            ui.set_width(430.0_f32.min(ctx.content_rect().width() - 96.0));
            let title = if modal.editing_id.is_some() {
                "Edit Budget"
            } else {
                "Set Budget"
            };
            ui.heading(title);
            ui.add_space(12.0);

            let (_body, footer) = components::scroll_dialog_body(ui, "budget_modal_scroll", |ui| {
                components::field_label(ui, "Target");
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if components::selectable(
                        ui,
                        modal.target_kind == ModalTargetKind::Category,
                        "Category",
                    )
                    .clicked()
                    {
                        modal.target_kind = ModalTargetKind::Category;
                        modal.category_error = None;
                    }
                    let overall_resp = ui
                        .add_enabled_ui(!has_other_overall, |ui| {
                            components::selectable(
                                ui,
                                modal.target_kind == ModalTargetKind::Overall,
                                "Overall Cap",
                            )
                        })
                        .inner;
                    if has_other_overall {
                        overall_resp.on_hover_text("An Overall Cap budget already exists.");
                    } else if overall_resp.clicked() {
                        modal.target_kind = ModalTargetKind::Overall;
                        modal.category_error = None;
                    }
                });

                if modal.target_kind == ModalTargetKind::Category {
                    ui.add_space(10.0);
                    components::field_label(ui, "Category");
                    if components::inline_text_input(
                        ui,
                        &mut modal.category,
                        components::TextField::SingleLine {
                            hint: "e.g. Groceries, Food, Rent",
                        },
                        ui.available_width(),
                    )
                    .changed()
                    {
                        modal.category_error = None;
                    }
                    if let Some(err) = &modal.category_error {
                        ui.add_space(4.0);
                        ui.label(RichText::new(err).size(12.0).color(RED));
                    }
                    if !report.categories.is_empty() {
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                            for cat in report.categories.iter().take(8) {
                                let selected = modal.category.trim().eq_ignore_ascii_case(cat);
                                if components::selectable(ui, selected, cat).clicked() {
                                    modal.category = cat.clone();
                                    modal.category_error = None;
                                }
                            }
                        });
                    }
                }

                ui.add_space(10.0);
                let amt_label = components::field_label(ui, "Limit Amount");
                let amt_id = egui::Id::unique("budget_modal_amount");
                if modal.focus_amount {
                    components::focus_input(ctx, amt_id);
                    modal.focus_amount = false;
                }
                if components::formatted_text_input_with_prefix_and_id(
                    ui,
                    amt_id,
                    "$",
                    &mut modal.amount,
                    "0.00",
                    160.0,
                    normalize_budget_amount_input,
                )
                .labelled_by(amt_label.id)
                .changed()
                {
                    modal.amount_error = None;
                }
                if let Some(err) = &modal.amount_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(12.0).color(RED));
                }

                ui.add_space(10.0);
                components::field_label(ui, "Cadence");
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for cadence in [
                        BudgetCadence::Weekly,
                        BudgetCadence::Fortnightly,
                        BudgetCadence::Monthly,
                    ] {
                        if components::selectable(
                            ui,
                            modal.cadence == cadence,
                            cadence_label(cadence),
                        )
                        .clicked()
                        {
                            modal.cadence = cadence;
                        }
                    }
                });

                ui.add_space(10.0);
                components::field_label(ui, "Rollover");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    if components::selectable(ui, !modal.rollover, "Fresh Each Period").clicked() {
                        modal.rollover = false;
                        modal.start_date_error = None;
                    }
                    if components::selectable(ui, modal.rollover, "Rollover Surplus & Deficit")
                        .clicked()
                    {
                        modal.rollover = true;
                    }
                });

                if modal.rollover {
                    ui.add_space(8.0);
                    components::field_label(ui, "Rollover Start Date");
                    modal
                        .start_date
                        .show_inline(ui, "budget_modal_start_date", today);
                    if modal.start_date.value().is_some() {
                        modal.start_date_error = None;
                    }
                    if let Some(err) = &modal.start_date_error {
                        ui.add_space(4.0);
                        ui.label(RichText::new(err).size(12.0).color(RED));
                    }
                }
            });

            ui.scope_builder(UiBuilder::new().max_rect(footer), |ui| {
                ui.horizontal(|ui| {
                    if modal.editing_id.is_some()
                        && components::action(ui, "Delete", components::ButtonKind::Danger)
                            .clicked()
                    {
                        delete_clicked = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if components::action(ui, "Save", components::ButtonKind::Primary)
                            .clicked()
                        {
                            save_clicked = true;
                        }
                        if components::action(ui, "Cancel", components::ButtonKind::Secondary)
                            .clicked()
                        {
                            close_modal = true;
                        }
                    });
                });
            });
        });

        if close_modal {
            self.budget_modal = None;
            return;
        }
        if delete_clicked {
            if !can_submit {
                return;
            }
            if let Some(id) = modal.editing_id {
                out_actions.push(FinanceAction::RemoveBudget(id));
            }
            self.budget_modal = None;
            return;
        }
        if save_clicked {
            if !can_submit {
                return;
            }
            let target = match modal.target_kind {
                ModalTargetKind::Overall => BudgetTarget::Overall,
                ModalTargetKind::Category => {
                    let trimmed = modal.category.trim();
                    if trimmed.is_empty() {
                        modal.category_error = Some("Enter a category name.".to_owned());
                        return;
                    }
                    let duplicate = report.category_budgets.iter().any(|b| {
                        Some(b.budget.id) != modal.editing_id
                            && matches!(&b.budget.target, BudgetTarget::Category(c) if c.eq_ignore_ascii_case(trimmed))
                    });
                    if duplicate {
                        modal.category_error =
                            Some(format!("A budget for “{trimmed}” already exists."));
                        return;
                    }
                    BudgetTarget::Category(trimmed.to_owned())
                }
            };
            let cents = match parse_amount_cents(&modal.amount) {
                Ok(c) => c,
                Err(err) => {
                    modal.amount_error = Some(err);
                    return;
                }
            };
            let start_date = if modal.rollover {
                let Some(sd) = modal.start_date.value() else {
                    modal.start_date_error =
                        Some("Enter a valid rollover start date.".to_owned());
                    return;
                };
                sd
            } else {
                modal.start_date.value().unwrap_or(today)
            };
            let draft = BudgetDraft {
                target,
                cents,
                cadence: modal.cadence,
                rollover: modal.rollover,
                start_date,
            };
            if let Err(err) = draft.validate() {
                modal.amount_error = Some(err);
                return;
            }
            if let Some(id) = modal.editing_id {
                out_actions.push(FinanceAction::EditBudget(id, draft));
            } else {
                out_actions.push(FinanceAction::AddBudget(draft));
            }
            self.budget_modal = None;
        }
    }
}

fn paint_budget_progress_bar(
    ui: &mut Ui,
    width: f32,
    actual_cents: u64,
    scheduled_cents: u64,
    limit_cents: u64,
    solid_color: Color32,
    forecast_color: Color32,
) {
    let (track_rect, track_resp) = ui.allocate_exact_size(vec2(width, 8.0), Sense::hover());
    let painter = ui.painter();
    paint_rounded_rect(painter, track_rect, 4, RAIL, None);

    if limit_cents == 0 {
        if actual_cents > 0 {
            paint_rounded_rect(painter, track_rect, 4, solid_color, None);
        } else if scheduled_cents > 0 {
            paint_rounded_rect(painter, track_rect, 4, forecast_color, None);
        }
    } else {
        let min_visible = 6.0_f32.min(track_rect.width());
        let total = actual_cents.saturating_add(scheduled_cents);
        let actual_frac = (actual_cents as f64 / limit_cents as f64).clamp(0.0, 1.0) as f32;
        let total_frac = (total as f64 / limit_cents as f64).clamp(0.0, 1.0) as f32;

        if scheduled_cents > 0 && total_frac > actual_frac {
            let sched_w = (track_rect.width() * total_frac).max(min_visible);
            let sched_rect = Rect::from_min_max(
                track_rect.min,
                pos2((track_rect.left() + sched_w).min(track_rect.right()), track_rect.bottom()),
            );
            paint_rounded_rect(painter, sched_rect, 4, forecast_color, None);
        }
        if actual_cents > 0 {
            let actual_w = (track_rect.width() * actual_frac).max(min_visible);
            let actual_rect = Rect::from_min_max(
                track_rect.min,
                pos2((track_rect.left() + actual_w).min(track_rect.right()), track_rect.bottom()),
            );
            paint_rounded_rect(painter, actual_rect, 4, solid_color, None);
        }
    }

    let total_cents = actual_cents.saturating_add(scheduled_cents);
    let pct = if limit_cents > 0 {
        ((total_cents as f64 / limit_cents as f64) * 100.0).round() as u64
    } else {
        0
    };
    let tip = if scheduled_cents > 0 {
        format!(
            "Spent: {} ({} actual + {} scheduled) · Limit: {} ({pct}%)",
            format_currency_cents(total_cents),
            format_currency_cents(actual_cents),
            format_currency_cents(scheduled_cents),
            format_currency_cents(limit_cents),
        )
    } else {
        format!(
            "Spent: {} · Limit: {} ({pct}%)",
            format_currency_cents(actual_cents),
            format_currency_cents(limit_cents),
        )
    };
    track_resp.on_hover_text(tip);
}

fn render_overview_kpi_strip(ui: &mut Ui, total_width: f32, report: &OverviewReport) {
    let in_color = if report.income_total_cents > 0 {
        FINANCE_POSITIVE
    } else {
        MUTED
    };
    let in_sub = if report.income_scheduled_cents > 0 {
        format!(
            "incl. {} scheduled",
            format_currency_cents(report.income_scheduled_cents)
        )
    } else {
        "In period".to_owned()
    };

    let out_color = if report.spent_total_cents > 0 {
        RED
    } else {
        MUTED
    };
    let out_sub = if report.spent_scheduled_cents > 0 {
        format!(
            "incl. {} scheduled",
            format_currency_cents(report.spent_scheduled_cents)
        )
    } else {
        "In period".to_owned()
    };

    let (budget_val, budget_color, budget_sub) = match (
        report.budget_remaining_cents,
        report.budget_total_limit_cents,
    ) {
        (Some(rem), Some(limit)) => {
            let val = if rem < 0 {
                format!("Over {}", format_currency_cents(rem.unsigned_abs()))
            } else {
                format_currency_cents(rem as u64)
            };
            let color = if rem < 0 {
                RED
            } else if limit > 0
                && u128::from(limit.saturating_sub(rem as u64)) * 100 >= u128::from(limit) * 80
            {
                FINANCE_WARNING
            } else {
                FINANCE_POSITIVE
            };
            let sub = format!(
                "{} · of {}",
                report.budget_summary_subtitle,
                format_currency_cents(limit)
            );
            (val, color, sub)
        }
        _ => ("—".to_owned(), MUTED, report.budget_summary_subtitle.clone()),
    };

    let net_color = signed_color(report.net_cents);
    let net_sub = if report.unpaid_due_count > 0 {
        format!(
            "{} unpaid due ({})",
            report.unpaid_due_count,
            format_currency_cents(report.unpaid_due_cents)
        )
    } else {
        "Income − Spent".to_owned()
    };

    let in_val = format_currency_cents(report.income_total_cents);
    let out_val = format_currency_cents(report.spent_total_cents);
    let net_val = format_signed_currency_cents(report.net_cents);

    render_kpi_strip(
        ui,
        total_width,
        &[
            KpiCardSpec {
                title: "Income",
                value: &in_val,
                value_color: in_color,
                subtitle: &in_sub,
            },
            KpiCardSpec {
                title: "Spent",
                value: &out_val,
                value_color: out_color,
                subtitle: &out_sub,
            },
            KpiCardSpec {
                title: "Budget Left",
                value: &budget_val,
                value_color: budget_color,
                subtitle: &budget_sub,
            },
            KpiCardSpec {
                title: "Net",
                value: &net_val,
                value_color: net_color,
                subtitle: &net_sub,
            },
        ],
    );
}

struct OverviewTxColumns {
    date_x: f32,
    title_x: f32,
    title_w: f32,
    cat_x: f32,
    cat_w: f32,
    amount_w: f32,
    amount_right: f32,
    status_x: f32,
    status_w: f32,
}

impl OverviewTxColumns {
    fn compute(width: f32, include_year: bool) -> Self {
        let pad = 8.0;
        let date_x = pad;
        let date_w = if include_year { 68.0 } else { 56.0 };
        let title_x = date_x + date_w + 10.0;
        let status_w = 76.0;
        let status_x = width - pad - status_w;
        let amount_right = status_x - 16.0;
        let mid_w = (amount_right - title_x).max(200.0);
        let amount_w = (mid_w * 0.24).clamp(84.0, 112.0);
        let amount_left = amount_right - amount_w;
        let title_gap = 12.0;
        let cat_gap = 12.0;
        let available_tc = (amount_left - cat_gap - title_x - title_gap).max(120.0);
        let max_title_w = (available_tc - 76.0).max(60.0);
        let title_w = (mid_w * 0.44).clamp(96.0, 264.0).min(max_title_w);
        let cat_x = title_x + title_w + title_gap;
        let cat_w = (amount_left - cat_gap - cat_x).max(60.0);
        Self {
            date_x,
            title_x,
            title_w,
            cat_x,
            cat_w,
            amount_w,
            amount_right,
            status_x,
            status_w,
        }
    }
}

fn render_overview_tx_header(ui: &mut Ui, width: f32, cols: &OverviewTxColumns) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 28.0), Sense::hover());
    let cy = rect.center().y;
    let painter = ui.painter();
    let font = strong_font(11.5);
    painter.text(
        pos2(rect.left() + cols.date_x, cy),
        Align2::LEFT_CENTER,
        "Date",
        font.clone(),
        MUTED,
    );
    painter.text(
        pos2(rect.left() + cols.title_x, cy),
        Align2::LEFT_CENTER,
        "Title",
        font.clone(),
        MUTED,
    );
    painter.text(
        pos2(rect.left() + cols.cat_x, cy),
        Align2::LEFT_CENTER,
        "Category",
        font.clone(),
        MUTED,
    );
    painter.text(
        pos2(rect.left() + cols.amount_right, cy),
        Align2::RIGHT_CENTER,
        "Amount",
        font.clone(),
        MUTED,
    );
    painter.text(
        pos2(rect.left() + cols.status_x + cols.status_w * 0.5, cy),
        Align2::CENTER_CENTER,
        "Status",
        font,
        MUTED,
    );
}

fn render_overview_tx_row(
    ui: &mut Ui,
    width: f32,
    cols: &OverviewTxColumns,
    row: &LedgerRow,
    today: Date,
    out_actions: &mut Vec<FinanceAction>,
) {
    let amount_text = format_signed_currency_cents(row.item.finance.signed_cents());
    let (row_rect, mut row_resp) = ui.allocate_exact_size(vec2(width, 38.0), Sense::click());
    components::focus_radius(ui.ctx(), row_resp.id, CARD_RADIUS);
    row_resp.widget_info(|| {
        WidgetInfo::labeled(
            Role::Button,
            true,
            format!("{} {}", row.item.title, amount_text),
        )
    });
    if row_resp.hovered() {
        paint_rounded_rect(ui.painter(), row_rect, CARD_RADIUS, HOVER, None);
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let cy = row_rect.center().y;
    let left = row_rect.left();

    let date_text = if row.item.date.year() != today.year() {
        row.item.date.format("%-d %b '%y").to_string()
    } else {
        row.item.date.format("%-d %b").to_string()
    };
    ui.painter().text(
        pos2(left + cols.date_x, cy),
        Align2::LEFT_CENTER,
        date_text,
        FontId::proportional(12.0),
        MUTED,
    );

    let is_task = matches!(
        row.item.source,
        PricedSource::Task(_) | PricedSource::ProjectedTask { .. }
    );
    let title_elided = paint_item_title_with_badges(
        ui.painter(),
        left + cols.title_x,
        cy,
        cols.title_w,
        &row.item.title,
        row.item.recurring,
        is_task,
    );

    let cat_text = row
        .item
        .finance
        .category
        .as_deref()
        .unwrap_or("Uncategorized")
        .to_owned();
    let cat_galley = ellipsized_galley(
        ui.painter(),
        cat_text.clone(),
        FontId::proportional(12.0),
        MUTED,
        cols.cat_w,
    );
    let cat_elided = cat_galley.elided;
    ui.painter().galley(
        pos2(left + cols.cat_x, cy - cat_galley.size().y * 0.5),
        cat_galley,
        MUTED,
    );

    let amt_color = flow_color(row.item.finance.kind);
    let amt_size = [12.5, 11.5, 10.5]
        .into_iter()
        .find(|&sz| {
            ui.painter()
                .layout_no_wrap(amount_text.clone(), strong_font(sz), amt_color)
                .size()
                .x
                <= cols.amount_w
        })
        .unwrap_or(10.5);
    let amt_galley = ellipsized_galley(
        ui.painter(),
        amount_text,
        strong_font(amt_size),
        amt_color,
        cols.amount_w,
    );
    ui.painter().galley(
        pos2(
            left + cols.amount_right - amt_galley.size().x,
            cy - amt_galley.size().y * 0.5,
        ),
        amt_galley,
        amt_color,
    );

    let status_rect = Rect::from_center_size(
        pos2(left + cols.status_x + cols.status_w * 0.5, cy),
        vec2(74.0, 22.0),
    );
    let can_toggle = matches!(row.item.source, PricedSource::Task(_))
        && matches!(
            row.status,
            LedgerStatus::Paid | LedgerStatus::Received | LedgerStatus::Pending
        );
    let status_color = match row.status {
        LedgerStatus::Paid | LedgerStatus::Received => FINANCE_POSITIVE,
        LedgerStatus::Pending => RED,
        LedgerStatus::Scheduled => MUTED,
    };
    let mut status_clicked = false;
    if can_toggle {
        let s_resp = ui.interact(
            status_rect,
            ui.make_persistent_id(("overview_tx_status", row.item.source)),
            Sense::click(),
        );
        components::focus_radius(ui.ctx(), s_resp.id, CONTROL_RADIUS);
        s_resp.widget_info(|| {
            WidgetInfo::labeled(
                Role::Button,
                true,
                format!("{} {}", row.item.title, row.status.label()),
            )
        });
        let pill_fill = if s_resp.hovered() { HOVER } else { PAPER };
        paint_rounded_rect(
            ui.painter(),
            status_rect,
            CONTROL_RADIUS,
            pill_fill,
            Some(Stroke::new(1.0, LINE)),
        );
        if s_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        status_clicked = s_resp.clicked();
    }
    ui.painter().text(
        status_rect.center(),
        Align2::CENTER_CENTER,
        row.status.label(),
        strong_font(11.0),
        status_color,
    );

    if title_elided || cat_elided {
        let tip = if row.item.finance.category.is_some() {
            format!("{} · {}", row.item.title, cat_text)
        } else {
            row.item.title.clone()
        };
        row_resp = row_resp.on_hover_text(tip);
    }

    if status_clicked {
        if let PricedSource::Task(id) = row.item.source {
            out_actions.push(FinanceAction::ToggleTask(id));
        }
    } else if row_resp.clicked() {
        match row.item.source {
            PricedSource::Task(id) => out_actions.push(FinanceAction::EditTask(id)),
            PricedSource::Transaction(id) => out_actions.push(FinanceAction::EditTransaction(id)),
            PricedSource::ProjectedTask { series, index } => {
                out_actions.push(FinanceAction::EditProjectedTask {
                    series,
                    index,
                    date: row.item.date,
                });
            }
            PricedSource::ProjectedTransaction { series, index } => {
                out_actions.push(FinanceAction::EditProjectedTransaction {
                    series,
                    index,
                    date: row.item.date,
                });
            }
        }
    }
}
