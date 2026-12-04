use super::*;
use crate::finance::{
    BalancePoint, CashflowCategory, CashflowItem, CategoryFilter, FinanceReport, FinanceTimeframe,
    FinanceViewport, LedgerRow, LedgerStatus, PricedSource, build_report,
};
use std::collections::BTreeSet;

const MAX_FINANCE_WIDTH: f32 = 900.0;
const CHART_HEIGHT: f32 = 270.0;
const WEEKLY_COLLAPSED_LIMIT: usize = 8;

pub(super) enum FinanceAction {
    EditTask(Id),
    EditTransaction(Id),
    EditProjectedTask { series: Id, index: u32, date: Date },
    EditProjectedTransaction { series: Id, index: u32, date: Date },
    ToggleTask(Id),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PendingProjected {
    Task { series: Id, index: u32 },
    Transaction { series: Id, index: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CashflowPeriod {
    Monthly,
    Weekly,
}

pub(super) struct FinanceState {
    pub(super) timeframe: FinanceTimeframe,
    pub(super) viewport: Option<FinanceViewport>,
    pub(super) category: CategoryFilter,
    pub(super) pending_projected: Option<PendingProjected>,
    pub(super) pan_remainder_days: f32,
    pub(super) hovered_date: Option<Date>,
    pub(super) cashflow_period: CashflowPeriod,
    pub(super) show_forecast: bool,
    pub(super) weekly_expanded: bool,
    pub(super) expanded_months: BTreeSet<Date>,
    pub(super) expanded_weeks: BTreeSet<Date>,
}

impl Default for FinanceState {
    fn default() -> Self {
        Self {
            timeframe: FinanceTimeframe::M1,
            viewport: None,
            category: CategoryFilter::All,
            pending_projected: None,
            pan_remainder_days: 0.0,
            hovered_date: None,
            cashflow_period: CashflowPeriod::Monthly,
            show_forecast: false,
            weekly_expanded: false,
            expanded_months: BTreeSet::new(),
            expanded_weeks: BTreeSet::new(),
        }
    }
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
    }

    pub(super) fn reset_to_today(&mut self, today: Date) {
        self.viewport = Some(self.timeframe.default_viewport(today));
        self.pan_remainder_days = 0.0;
        self.hovered_date = None;
    }

    pub(super) fn report(&self, store: &Store, today: Date) -> FinanceReport {
        build_report(store, today, self.active_viewport(today), &self.category)
    }

    pub(super) fn render_toolbar_controls(&mut self, ui: &mut Ui, today: Date) {
        let active_vp = self.active_viewport(today);
        ui.spacing_mut().item_spacing.x = 6.0;
        for tf in FinanceTimeframe::ALL.into_iter().rev() {
            let is_selected = self.timeframe == tf && active_vp.span_days == tf.span_days();
            if components::selectable(ui, is_selected, tf.label()).clicked() {
                self.select_timeframe(tf, today);
            }
        }
        ui.add_space(12.0);
        if components::action(ui, "Today", components::ButtonKind::Secondary).clicked() {
            self.reset_to_today(today);
        }
    }

    pub(super) fn render_main(
        &mut self,
        ui: &mut Ui,
        report: &FinanceReport,
        today: Date,
        out_actions: &mut Vec<FinanceAction>,
    ) {
        let viewport = ui.available_rect_before_wrap();
        let scroll = ScrollArea::vertical()
            .id_salt("finance_main_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let avail = ui.available_width();
                let content_width = avail.min(MAX_FINANCE_WIDTH);
                let side = ((avail - content_width) * 0.5).max(0.0);
                ui.horizontal(|ui| {
                    if side > 0.0 {
                        ui.add_space(side);
                    }
                    Frame::new()
                        .inner_margin(Margin {
                            left: 16,
                            right: 16,
                            top: 16,
                            bottom: 84,
                        })
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width((content_width - 32.0).max(200.0));
                                render_summary_strip(ui, report);
                                ui.add_space(14.0);
                                self.render_balance_chart_panel(ui, report, today);
                                ui.add_space(16.0);
                                self.render_cashflow_section(ui, report);
                                ui.add_space(18.0);
                                self.render_ledger_section(ui, report, out_actions);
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

    pub(super) fn render_sidebar(
        &self,
        ui: &mut Ui,
        store: &Store,
        report: &FinanceReport,
        out_actions: &mut Vec<FinanceAction>,
    ) {
        let viewport = ui.available_rect_before_wrap();
        let scroll = ScrollArea::vertical()
            .id_salt("finance_sidebar_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.label(strong_text("Undated", 15.0).color(SIDEBAR_UNDATED));
                ui.add_space(8.0);
                for &id in &report.undated_ids {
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

    fn render_balance_chart_panel(&mut self, ui: &mut Ui, report: &FinanceReport, today: Date) {
        Frame::new()
            .fill(BASE)
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(CornerRadius::same(PANEL_RADIUS))
            .inner_margin(Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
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
                    ui.label(strong_text(range_text, 13.0).color(INK));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("Drag to pan  ·  Scroll to zoom")
                                .size(11.5)
                                .color(MUTED),
                        );
                    });
                });
                ui.add_space(6.0);
                let avail_w = ui.available_width().max(200.0);
                let (rect, response) =
                    ui.allocate_exact_size(vec2(avail_w, CHART_HEIGHT), Sense::click_and_drag());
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
        let left_pad = 74.0;
        let right_pad = 16.0;
        let top_pad = 20.0;
        let bottom_pad = 26.0;
        let plot = Rect::from_min_max(
            pos2(rect.left() + left_pad, rect.top() + top_pad),
            pos2(rect.right() - right_pad, rect.bottom() - bottom_pad),
        );
        if plot.width() <= 10.0 || plot.height() <= 10.0 || report.points.is_empty() {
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
            let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll_y.is_finite() && scroll_y.abs() > 0.5 {
                let frac =
                    ((pointer.x - plot.left()) / plot.width().max(1.0)).clamp(0.0, 1.0) as f64;
                let scale = if scroll_y > 0.0 { 0.85 } else { 1.18 };
                let mut vp = self.active_viewport(today);
                vp.zoom_around(frac, scale);
                self.viewport = Some(vp);
                ui.input_mut(|i| {
                    i.smooth_scroll_delta.y = 0.0;
                });
            }
        }

        let mut min_val = i64::MAX;
        let mut max_val = i64::MIN;
        for pt in &report.points {
            min_val = min_val.min(pt.balance_cents);
            max_val = max_val.max(pt.balance_cents);
        }
        if min_val > max_val {
            min_val = 0;
            max_val = 0;
        }
        if min_val == max_val {
            let pad = (min_val.unsigned_abs() / 10).max(10_000) as i64;
            min_val = min_val.saturating_sub(pad);
            max_val = max_val.saturating_add(pad);
        } else {
            let span = max_val.saturating_sub(min_val).max(100);
            let pad = ((span as f64) * 0.12).ceil() as i64;
            min_val = min_val.saturating_sub(pad);
            max_val = max_val.saturating_add(pad);
        }
        let range = max_val.saturating_sub(min_val).max(1);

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

        let mid_val = min_val.saturating_add(range / 2);
        let mut ticks = vec![
            (max_val, y_of(max_val)),
            (mid_val, y_of(mid_val)),
            (min_val, y_of(min_val)),
        ];
        if min_val <= 0 && max_val >= 0 {
            ticks.push((0, y_of(0)));
        }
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
            let mut pill_bg = Shape::rect_filled(pill_rect, CornerRadius::same(4), RAIL);
            continuous_corners(&mut pill_bg);
            painter.add(pill_bg);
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
            if b1.is_future {
                draw_zero_split_segment(
                    &painter,
                    p0,
                    b0.balance_cents,
                    p1,
                    b1.balance_cents,
                    y_zero,
                    FINANCE_POSITIVE_FORECAST,
                    FINANCE_NEGATIVE_FORECAST,
                    FINANCE_NEUTRAL_FORECAST,
                    true,
                );
            } else {
                draw_zero_split_segment(
                    &painter,
                    p0,
                    b0.balance_cents,
                    p1,
                    b1.balance_cents,
                    y_zero,
                    FINANCE_POSITIVE,
                    RED,
                    MUTED,
                    false,
                );
            }
        }

        if n <= 14 {
            for &(pos, pt) in &screen_pts {
                painter.circle_filled(pos, 2.8, point_color(&pt));
            }
        }

        let step = (n / 6).max(1);
        let spans_years = report.start.year() != report.end.year();
        for (i, &(pos, pt)) in screen_pts.iter().enumerate() {
            if i == 0 || i == n - 1 || i % step == 0 {
                if i != n - 1 && n.saturating_sub(1).saturating_sub(i) < step / 2 {
                    continue;
                }
                let fmt = if spans_years && (i == 0 || pt.date.month() == 1) {
                    "%-d %b '%y"
                } else {
                    "%-d %b"
                };
                painter.text(
                    pos2(pos.x, plot.bottom() + 13.0),
                    Align2::CENTER_CENTER,
                    pt.date.format(fmt).to_string(),
                    FontId::proportional(11.0),
                    MUTED,
                );
            }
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
        ui.horizontal(|ui| {
            ui.label(strong_text("Cashflow", 15.0).color(INK));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let font = FontId::proportional(13.0);
                let pad_x = ui.spacing().button_padding.x * 2.0 + 4.0;
                let max_text_w = ui.fonts_mut(|f| {
                    let show_w = f.layout_no_wrap("Show forecast".to_owned(), font.clone(), INK).size().x;
                    let hide_w = f.layout_no_wrap("Hide forecast".to_owned(), font, INK).size().x;
                    show_w.max(hide_w)
                });
                let label = if self.show_forecast {
                    "Hide forecast"
                } else {
                    "Show forecast"
                };
                if components::selectable_with_min_width(
                    ui,
                    self.show_forecast,
                    label,
                    max_text_w + pad_x,
                )
                .clicked()
                {
                    self.show_forecast = !self.show_forecast;
                }
            });
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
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
                self.cashflow_period == CashflowPeriod::Weekly,
                "Weekly",
            )
            .clicked()
            {
                self.cashflow_period = CashflowPeriod::Weekly;
            }
        });
        ui.add_space(10.0);

        match self.cashflow_period {
            CashflowPeriod::Monthly => {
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
                render_cashflow_table(ui, "Month", &rows, &mut self.expanded_months, None);
            }
            CashflowPeriod::Weekly => {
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
                render_cashflow_table(ui, "Week", &rows, &mut self.expanded_weeks, toggle);
            }
        }
    }

    fn render_ledger_section(
        &mut self,
        ui: &mut Ui,
        report: &FinanceReport,
        out_actions: &mut Vec<FinanceAction>,
    ) {
        ui.horizontal(|ui| {
            ui.label(strong_text("Ledger", 15.0).color(INK));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let count = report.ledger.len();
                let label = if count == 1 {
                    "1 transaction".to_owned()
                } else {
                    format!("{count} transactions")
                };
                ui.label(RichText::new(label).size(12.0).color(MUTED));
            });
        });

        if !report.categories.is_empty() {
            ui.add_space(8.0);
            self.render_category_chips(ui, report);
        }

        ui.add_space(10.0);
        if report.ledger.is_empty() {
            Frame::new()
                .fill(BASE)
                .stroke(Stroke::new(1.0, LINE))
                .corner_radius(CornerRadius::same(PANEL_RADIUS))
                .inner_margin(Margin::symmetric(18, 20))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width().max(120.0));
                    ui.label(
                        RichText::new(
                            "No priced tasks in this window. Add an amount to any task to track it in your ledger.",
                        )
                        .size(13.5)
                        .color(MUTED),
                    );
                });
            return;
        }

        Frame::new()
            .fill(BASE)
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(CornerRadius::same(PANEL_RADIUS))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                let width = ui.available_width().max(240.0);
                ui.set_width(width);
                render_ledger_header(ui, width);
                ui.add_space(4.0);
                let sep_rect = ui.allocate_space(vec2(width, 1.0)).1;
                ui.painter().line_segment(
                    [sep_rect.left_center(), sep_rect.right_center()],
                    Stroke::new(1.0, LINE),
                );
                ui.add_space(4.0);
                for (idx, row) in report.ledger.iter().enumerate() {
                    if idx > 0 {
                        ui.add_space(2.0);
                    }
                    render_ledger_row(ui, width, row, out_actions);
                }
            });
    }

    fn render_category_chips(&mut self, ui: &mut Ui, report: &FinanceReport) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let all_selected = self.category == CategoryFilter::All;
            if components::selectable(ui, all_selected, "All Categories").clicked() {
                self.category = CategoryFilter::All;
            }
            for cat in &report.categories {
                let selected = self.category == cat.filter;
                let label = format!("{} · {}", cat.label, format_signed_cents(cat.net_cents));
                if components::selectable(ui, selected, label).clicked() {
                    self.category = if selected {
                        CategoryFilter::All
                    } else {
                        cat.filter.clone()
                    };
                }
            }
        });
    }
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

#[allow(clippy::too_many_arguments)]
fn draw_zero_split_segment(
    painter: &Painter,
    p0: Pos2,
    v0: i64,
    p1: Pos2,
    v1: i64,
    y_zero: f32,
    pos_color: Color32,
    neg_color: Color32,
    neutral_color: Color32,
    dashed: bool,
) {
    let draw = |start: Pos2, end: Pos2, color: Color32| {
        let stroke = Stroke::new(BALANCE_CURVE_STROKE_WIDTH, color);
        if dashed {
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
    let mut bg = Shape::rect_filled(tip_rect, CornerRadius::same(CONTROL_RADIUS), BASE);
    continuous_corners(&mut bg);
    painter.add(bg);
    let mut border = Shape::rect_stroke(
        tip_rect,
        CornerRadius::same(CONTROL_RADIUS),
        Stroke::new(1.0, LINE),
        StrokeKind::Inside,
    );
    continuous_corners(&mut border);
    painter.add(border);
    painter.galley(
        pos2(tip_rect.left() + pad.x, tip_rect.top() + pad.y),
        galley,
        INK,
    );
}

fn render_summary_strip(ui: &mut Ui, report: &FinanceReport) {
    let gap = 10.0;
    let width = ((ui.available_width() - gap * 3.0) / 4.0).max(110.0);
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
    let net_color = if report.window_net_cents > 0 {
        FINANCE_POSITIVE
    } else if report.window_net_cents < 0 {
        RED
    } else {
        MUTED
    };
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

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        summary_card(
            ui,
            width,
            "Money In",
            &format_cents(report.window_in_cents),
            in_color,
        );
        summary_card(
            ui,
            width,
            "Money Out",
            &format_cents(report.window_out_cents),
            out_color,
        );
        summary_card(
            ui,
            width,
            "Window Net",
            &format_signed_cents(report.window_net_cents),
            net_color,
        );
        summary_card(
            ui,
            width,
            &unpaid_title,
            &format_cents(report.unpaid_due_cents),
            unpaid_color,
        );
    });
}

fn summary_card(ui: &mut Ui, width: f32, title: &str, value: &str, value_color: Color32) {
    Frame::new()
        .fill(BASE)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(PANEL_RADIUS))
        .inner_margin(Margin::symmetric(14, 11))
        .show(ui, |ui| {
            ui.set_width((width - 30.0).max(70.0));
            ui.vertical(|ui| {
                ui.label(RichText::new(title).size(12.0).color(MUTED));
                ui.add_space(3.0);
                ui.label(strong_text(value, 19.0).color(value_color));
            });
        });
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

fn render_cashflow_table(
    ui: &mut Ui,
    period_header: &str,
    rows: &[CashflowRow<'_>],
    expanded_periods: &mut BTreeSet<Date>,
    collapse_toggle: Option<(usize, &mut bool)>,
) {
    if rows.is_empty() {
        Frame::new()
            .fill(BASE)
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(CornerRadius::same(PANEL_RADIUS))
            .inner_margin(Margin::symmetric(18, 16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width().max(120.0));
                ui.label(
                    RichText::new("No cashflow activity in this window.")
                        .size(13.5)
                        .color(MUTED),
                );
            });
        return;
    }
    Frame::new()
        .fill(BASE)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(PANEL_RADIUS))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            let width = ui.available_width().max(240.0);
            ui.set_width(width);
            let cols = pnl_columns(width);

            let (h_rect, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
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
                let expandable =
                    !m.income_categories.is_empty() || !m.expense_categories.is_empty();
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
                let (r_rect, resp) = ui.allocate_exact_size(vec2(width, 30.0), sense);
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
                        let mut bg =
                            Shape::rect_filled(r_rect, CornerRadius::same(CARD_RADIUS), fill);
                        continuous_corners(&mut bg);
                        ui.painter().add(bg);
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
                p.text(
                    pos2(r_rect.left() + cols.month_x + 16.0, y),
                    Align2::LEFT_CENTER,
                    period_text,
                    FontId::proportional(13.0),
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
                let net_color = if m.net_cents > 0 {
                    FINANCE_POSITIVE
                } else if m.net_cents < 0 {
                    RED
                } else {
                    MUTED
                };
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
                let label = if *expanded {
                    "Show Fewer".to_owned()
                } else {
                    format!("Show All {total} Weeks")
                };
                if components::action(ui, &label, components::ButtonKind::Secondary).clicked() {
                    *expanded = !*expanded;
                }
            }
        });
}

fn breakdown_height(
    income_categories: &[CashflowCategory],
    expense_categories: &[CashflowCategory],
) -> f32 {
    let row_count = income_categories
        .len()
        .max(1)
        .max(expense_categories.len().max(1));
    let pad_y = 4.0;
    let header_h = 15.0;
    let row_h = 18.0;
    pad_y * 2.0 + header_h + 1.0 + (row_count as f32) * row_h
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
    let row_count = income_categories
        .len()
        .max(1)
        .max(expense_categories.len().max(1));
    let pad_y = 4.0;
    let header_h = 15.0;
    let row_h = 18.0;

    let (outer, _) = ui.allocate_exact_size(vec2(width, box_h), Sense::hover());
    let p = ui.painter();
    p.line_segment(
        [
            pos2(outer.left() + left_indent, outer.top()),
            pos2(outer.right() - 12.0, outer.top()),
        ],
        Stroke::new(1.0, LINE),
    );

    let mid_gap = 24.0;
    let left_x = outer.left() + left_indent;
    let right_edge = (outer.right() - 12.0).max(left_x + 120.0);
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
    for idx in 0..row_count {
        let row_top = rows_top + (idx as f32) * row_h;
        let cy = row_top + row_h * 0.5;
        if income_categories.is_empty() {
            if idx == 0 {
                ui.painter().text(
                    pos2(left_x, cy),
                    Align2::LEFT_CENTER,
                    "No income",
                    FontId::proportional(12.0),
                    MUTED,
                );
            }
        } else if let Some(cat) = income_categories.get(idx) {
            paint_breakdown_item(
                ui,
                ui.make_persistent_id(("cashflow_in_cat", period_key, idx)),
                left_x,
                row_top,
                col_w,
                row_h,
                cat,
                FINANCE_POSITIVE,
            );
        }

        if expense_categories.is_empty() {
            if idx == 0 {
                ui.painter().text(
                    pos2(right_x, cy),
                    Align2::LEFT_CENTER,
                    "No expenses",
                    FontId::proportional(12.0),
                    MUTED,
                );
            }
        } else if let Some(cat) = expense_categories.get(idx) {
            paint_breakdown_item(
                ui,
                ui.make_persistent_id(("cashflow_out_cat", period_key, idx)),
                right_x,
                row_top,
                col_w,
                row_h,
                cat,
                RED,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_breakdown_item(
    ui: &mut Ui,
    id: egui::Id,
    x: f32,
    row_top: f32,
    col_w: f32,
    row_h: f32,
    cat: &CashflowCategory,
    amount_color: Color32,
) {
    let item_rect = Rect::from_min_size(pos2(x, row_top), vec2(col_w, row_h));
    let resp = ui.interact(item_rect, id, Sense::hover());
    let cy = item_rect.center().y;
    let painter = ui.painter();
    let amount_galley = painter.layout_no_wrap(
        format_cents(cat.amount_cents),
        FontId::proportional(12.0),
        amount_color,
    );
    let amount_w = amount_galley.size().x;
    let label_max_w = (col_w - amount_w - 10.0).max(24.0);
    let mut job = text::LayoutJob::single_section(
        cat.label.clone(),
        TextFormat::simple(FontId::proportional(12.0), INK),
    );
    job.wrap = text::TextWrapping {
        max_width: label_max_w,
        max_rows: 1,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let label_galley = painter.layout_job(job);
    painter.galley(
        pos2(x, cy - label_galley.size().y * 0.5),
        label_galley,
        INK,
    );
    painter.galley(
        pos2(x + col_w - amount_w, cy - amount_galley.size().y * 0.5),
        amount_galley,
        amount_color,
    );
    if !cat.items.is_empty() {
        resp.on_hover_ui_at_pointer(|ui| {
            render_category_tooltip(ui, &cat.items, amount_color);
        });
    }
}

fn render_category_tooltip(ui: &mut Ui, items: &[CashflowItem], amount_color: Color32) {
    ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
    for item in items {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                RichText::new(item.date.format("%-d %b").to_string())
                    .size(11.5)
                    .color(MUTED),
            );
            ui.label(RichText::new(&item.title).size(12.0).color(INK));
            ui.label(
                RichText::new(format_cents(item.amount_cents))
                    .size(12.0)
                    .color(amount_color),
            );
        });
    }
}

struct PnlColumns {
    month_x: f32,
    in_right: f32,
    out_right: f32,
    net_right: f32,
}

fn pnl_columns(width: f32) -> PnlColumns {
    PnlColumns {
        month_x: 4.0,
        in_right: width * 0.56,
        out_right: width * 0.78,
        net_right: width - 4.0,
    }
}

struct LedgerColumns {
    date_x: f32,
    title_x: f32,
    title_max_w: f32,
    cat_right: f32,
    status_center: f32,
    amount_right: f32,
    balance_right: f32,
}

fn ledger_columns(width: f32) -> LedgerColumns {
    let date_x = 8.0;
    let title_x = 92.0;
    let balance_right = width - 8.0;
    let amount_right = (balance_right - 104.0).max(title_x + 120.0);
    let status_center = (amount_right - 118.0).max(title_x + 80.0);
    let cat_right = (status_center - 52.0).max(title_x + 40.0);
    let show_cat = width >= 620.0;
    let title_end = if show_cat {
        (cat_right - 92.0).max(title_x + 60.0)
    } else {
        (status_center - 48.0).max(title_x + 60.0)
    };
    LedgerColumns {
        date_x,
        title_x,
        title_max_w: (title_end - title_x).max(40.0),
        cat_right,
        status_center,
        amount_right,
        balance_right,
    }
}

fn render_ledger_header(ui: &mut Ui, width: f32) {
    let cols = ledger_columns(width);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    let p = ui.painter();
    let cy = rect.center().y;
    p.text(
        pos2(rect.left() + cols.date_x, cy),
        Align2::LEFT_CENTER,
        "Date",
        strong_font(11.5),
        MUTED,
    );
    p.text(
        pos2(rect.left() + cols.title_x, cy),
        Align2::LEFT_CENTER,
        "Item",
        strong_font(11.5),
        MUTED,
    );
    if width >= 620.0 {
        p.text(
            pos2(rect.left() + cols.cat_right, cy),
            Align2::RIGHT_CENTER,
            "Category",
            strong_font(11.5),
            MUTED,
        );
    }
    p.text(
        pos2(rect.left() + cols.status_center, cy),
        Align2::CENTER_CENTER,
        "Status",
        strong_font(11.5),
        MUTED,
    );
    p.text(
        pos2(rect.left() + cols.amount_right, cy),
        Align2::RIGHT_CENTER,
        "Amount",
        strong_font(11.5),
        MUTED,
    );
    p.text(
        pos2(rect.left() + cols.balance_right, cy),
        Align2::RIGHT_CENTER,
        "Balance",
        strong_font(11.5),
        MUTED,
    );
}

fn render_ledger_row(
    ui: &mut Ui,
    width: f32,
    row: &LedgerRow,
    out_actions: &mut Vec<FinanceAction>,
) {
    let cols = ledger_columns(width);
    let height = 38.0;
    let (rect, row_resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    components::focus_radius(ui.ctx(), row_resp.id, CARD_RADIUS);

    let status_w = 76.0;
    let status_h = 22.0;
    let status_rect = Rect::from_center_size(
        pos2(rect.left() + cols.status_center, rect.center().y),
        vec2(status_w, status_h),
    );
    let status_interactive = matches!(row.item.source, PricedSource::Task(_))
        && matches!(
            row.status,
            LedgerStatus::Paid | LedgerStatus::Received | LedgerStatus::Pending
        );
    let status_id = row_resp.id.with("status");
    let status_resp = if status_interactive {
        Some(ui.interact(status_rect, status_id, Sense::click()))
    } else {
        None
    };

    let status_clicked = status_resp.as_ref().is_some_and(Response::clicked);
    let status_hovered = status_resp.as_ref().is_some_and(Response::hovered);

    let amount_text = row.item.finance.format_signed();
    let balance_text = format_balance_cents(row.running_balance_cents);
    row_resp.widget_info(|| {
        WidgetInfo::labeled(
            Role::Button,
            true,
            format!(
                "{}, {}, {}, {}, balance {}",
                row.item.date.format("%-d %b"),
                row.item.title,
                row.status.label(),
                amount_text,
                balance_text
            ),
        )
    });

    let fill = if row_resp.is_pointer_button_down_on() && !status_hovered {
        PRESSED
    } else if row_resp.hovered() && !status_hovered {
        HOVER
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        let mut bg = Shape::rect_filled(rect, CornerRadius::same(CARD_RADIUS), fill);
        continuous_corners(&mut bg);
        ui.painter().add(bg);
    }

    let p = ui.painter();
    let cy = rect.center().y;

    p.text(
        pos2(rect.left() + cols.date_x, cy),
        Align2::LEFT_CENTER,
        row.item.date.format("%-d %b").to_string(),
        FontId::proportional(12.5),
        MUTED,
    );

    let icon_space = if row.item.recurring { 18.0 } else { 0.0 };
    let mut job = text::LayoutJob::single_section(
        row.item.title.clone(),
        TextFormat::simple(FontId::proportional(13.0), INK),
    );
    job.wrap = text::TextWrapping {
        max_width: (cols.title_max_w - icon_space).max(40.0),
        max_rows: 1,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let title_galley = p.layout_job(job);
    let title_w = title_galley.size().x;
    p.galley(
        pos2(rect.left() + cols.title_x, cy - title_galley.size().y * 0.5),
        title_galley,
        INK,
    );
    if row.item.recurring {
        components::paint_repeat_icon(
            p,
            pos2(rect.left() + cols.title_x + title_w + 10.0, cy),
            MUTED,
        );
    }

    if width >= 620.0
        && let Some(cat) = row.item.finance.category.as_deref()
    {
        p.text(
            pos2(rect.left() + cols.cat_right, cy),
            Align2::RIGHT_CENTER,
            cat,
            FontId::proportional(11.5),
            MUTED,
        );
    }

    let status_color = match row.status {
        LedgerStatus::Paid | LedgerStatus::Received => FINANCE_POSITIVE,
        LedgerStatus::Pending => RED,
        LedgerStatus::Scheduled => MUTED,
    };
    let pill_fill = if status_hovered {
        HOVER
    } else if status_interactive {
        PAPER
    } else {
        Color32::TRANSPARENT
    };
    if pill_fill != Color32::TRANSPARENT {
        let mut pill =
            Shape::rect_filled(status_rect, CornerRadius::same(CONTROL_RADIUS), pill_fill);
        continuous_corners(&mut pill);
        p.add(pill);
        let mut border = Shape::rect_stroke(
            status_rect,
            CornerRadius::same(CONTROL_RADIUS),
            Stroke::new(1.0, LINE),
            StrokeKind::Inside,
        );
        continuous_corners(&mut border);
        p.add(border);
    }
    p.text(
        status_rect.center(),
        Align2::CENTER_CENTER,
        row.status.label(),
        strong_font(11.0),
        status_color,
    );

    let amount_color = match row.item.finance.kind {
        FlowKind::Income => FINANCE_POSITIVE,
        FlowKind::Expense => RED,
    };
    p.text(
        pos2(rect.left() + cols.amount_right, cy),
        Align2::RIGHT_CENTER,
        amount_text,
        strong_font(13.0),
        amount_color,
    );

    let bal_color = if row.running_balance_cents < 0 {
        RED
    } else {
        INK
    };
    p.text(
        pos2(rect.left() + cols.balance_right, cy),
        Align2::RIGHT_CENTER,
        balance_text,
        FontId::proportional(13.0),
        bal_color,
    );

    if status_hovered || row_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    if status_clicked {
        if let PricedSource::Task(id) = row.item.source {
            out_actions.push(FinanceAction::ToggleTask(id));
        }
    } else if row_resp.clicked() {
        match row.item.source {
            PricedSource::Task(id) => {
                out_actions.push(FinanceAction::EditTask(id));
            }
            PricedSource::Transaction(id) => {
                out_actions.push(FinanceAction::EditTransaction(id));
            }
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

fn render_sidebar_priced_card(ui: &mut Ui, task: &Task, finance: &FinanceEntry) -> Response {
    let amount_text = finance.format_signed();
    let amount_color = match finance.kind {
        FlowKind::Income => FINANCE_POSITIVE,
        FlowKind::Expense => RED,
    };
    let width = ui.available_width().max(100.0);
    let height = if finance.category.is_some() {
        54.0
    } else {
        42.0
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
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
    let mut bg = Shape::rect_filled(rect, CornerRadius::same(CARD_RADIUS), fill);
    continuous_corners(&mut bg);
    ui.painter().add(bg);

    let pad = 10.0;
    let amount_galley = ui
        .painter()
        .layout_no_wrap(amount_text, strong_font(12.5), amount_color);
    let amount_x = rect.right() - pad - amount_galley.size().x;
    let top_y = rect.top() + 10.0;
    ui.painter()
        .galley(pos2(amount_x, top_y), amount_galley, amount_color);

    let max_title_w = (amount_x - 8.0 - (rect.left() + pad)).max(30.0);
    let mut job = text::LayoutJob::single_section(
        task.title.clone(),
        TextFormat::simple(FontId::proportional(13.0), INK),
    );
    job.wrap = text::TextWrapping {
        max_width: max_title_w,
        max_rows: 1,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let title_galley = ui.painter().layout_job(job);
    ui.painter()
        .galley(pos2(rect.left() + pad, top_y), title_galley, INK);

    if let Some(cat) = finance.category.as_deref() {
        let cat_galley =
            ui.painter()
                .layout_no_wrap(cat.to_owned(), FontId::proportional(11.0), MUTED);
        ui.painter().galley(
            pos2(rect.left() + pad, rect.top() + 31.0),
            cat_galley,
            MUTED,
        );
    }

    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}
