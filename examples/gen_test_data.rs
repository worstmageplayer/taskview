use chrono::{Datelike, Duration, Local};
use std::collections::BTreeSet;
use std::path::PathBuf;
use taskview::model::{
    Date, Draft, Ending, FinanceBalance, FinanceEntry, FlowKind, Frequency, Rule, Store,
    shift_month,
};

fn shift_days(date: Date, days: i64) -> Date {
    let min_date = Date::from_ymd_opt(1, 1, 1).unwrap_or(Date::MIN);
    let max_date = Date::from_ymd_opt(9999, 12, 31).unwrap_or(Date::MAX);
    Duration::try_days(days)
        .and_then(|d| date.checked_add_signed(d))
        .map(|d| d.clamp(min_date, max_date))
        .unwrap_or(if days >= 0 { max_date } else { min_date })
}

fn weekdays(days: &[u32]) -> BTreeSet<u32> {
    days.iter().copied().collect()
}

fn draft(
    title: &str,
    notes: &str,
    due: Option<Date>,
    priority: u32,
    rule: Option<Rule>,
    finance: Option<FinanceEntry>,
) -> Draft {
    Draft {
        title: title.to_owned(),
        notes: notes.to_owned(),
        due,
        priority,
        rule,
        finance,
    }
}

fn expense(cents: u64, category: Option<&str>) -> Option<FinanceEntry> {
    Some(FinanceEntry {
        kind: FlowKind::Expense,
        cents,
        category: category.map(str::to_owned),
    })
}

fn income(cents: u64, category: Option<&str>) -> Option<FinanceEntry> {
    Some(FinanceEntry {
        kind: FlowKind::Income,
        cents,
        category: category.map(str::to_owned),
    })
}

fn build_test_store(today: Date) -> Result<Store, String> {
    let mut store = Store::default();

    // Anchor current balance at $1,200 as of today so the past car repair before payday
    // produces a clear green -> red zero-crossing dip -> green recovery in both 1M and 3M views.
    store.set_balance(FinanceBalance {
        cents: 120_000,
        as_of: today,
    })?;

    let materialize_through = shift_days(today, 45);

    // -------------------------------------------------------------------------
    // 1. Recurring Priced Series
    // -------------------------------------------------------------------------

    // Monthly Rent starting 4 months ago on the 5th
    let rent_start = shift_month(today.with_day(5).unwrap_or(today), -4).unwrap_or(today);
    let rent_series = store.add(&draft(
        "Rent",
        "Monthly apartment rent via bank transfer.",
        Some(rent_start),
        2,
        Some(Rule {
            frequency: Frequency::Months,
            interval: 1,
            ending: Ending::Never,
        }),
        expense(185_000, Some("Housing")),
    ))?;

    // Bi-weekly Salary starting 12 weeks + 6 days ago (payday lands 6 days ago and in 8 days)
    let salary_start = shift_days(today, -90);
    let salary_dow = salary_start.weekday().num_days_from_monday();
    let salary_series = store.add(&draft(
        "Salary",
        "Net bi-weekly payroll deposit.",
        Some(salary_start),
        3,
        Some(Rule {
            frequency: Frequency::Weeks {
                weekdays: weekdays(&[salary_dow]),
            },
            interval: 2,
            ending: Ending::Never,
        }),
        income(285_000, Some("Salary")),
    ))?;

    // Monthly Streaming Bundle ($14.99 — exercises decimal cents)
    let streaming_start = shift_days(today, -95);
    let streaming_series = store.add(&draft(
        "Streaming Bundle",
        "Music + video subscription.",
        Some(streaming_start),
        5,
        Some(Rule {
            frequency: Frequency::Months,
            interval: 1,
            ending: Ending::Never,
        }),
        expense(1_499, Some("Subscriptions")),
    ))?;

    // Weekly Groceries ($135.50) starting ~8 weeks ago
    let grocery_start = shift_days(today, -58);
    let grocery_dow = grocery_start.weekday().num_days_from_monday();
    let grocery_series = store.add(&draft(
        "Weekly Groceries",
        "Produce, pantry staples, and household supplies.",
        Some(grocery_start),
        4,
        Some(Rule {
            frequency: Frequency::Weeks {
                weekdays: weekdays(&[grocery_dow]),
            },
            interval: 1,
            ending: Ending::Never,
        }),
        expense(13_550, Some("Groceries")),
    ))?;

    // Count-limited Gym Membership (12 months)
    let gym_start = shift_days(today, -65);
    let _gym_series = store.add(&draft(
        "Gym Membership",
        "12-month contract renewal.",
        Some(gym_start),
        5,
        Some(Rule {
            frequency: Frequency::Months,
            interval: 1,
            ending: Ending::Count(12),
        }),
        expense(5_500, Some("Health")),
    ))?;

    // -------------------------------------------------------------------------
    // 2. Recurring Non-Priced Series (covering Daily, Weekdays, Weekends, Until, Monthly)
    // -------------------------------------------------------------------------

    // Daily vitamins starting 5 days ago
    let _vitamins = store.add(&draft(
        "Take Vitamins",
        "Vitamin D + Magnesium after breakfast.",
        Some(shift_days(today, -5)),
        6,
        Some(Rule {
            frequency: Frequency::Days,
            interval: 1,
            ending: Ending::Never,
        }),
        None,
    ))?;

    // Weekday standup (Mon-Fri) starting on nearest weekday <= today - 7d
    let mut standup_start = shift_days(today, -7);
    while standup_start.weekday().num_days_from_monday() >= 5 {
        standup_start = shift_days(standup_start, -1);
    }
    let _standup = store.add(&draft(
        "Morning Standup",
        "15-minute sync with team; review blockers.",
        Some(standup_start),
        3,
        Some(Rule {
            frequency: Frequency::Weeks {
                weekdays: weekdays(&[0, 1, 2, 3, 4]),
            },
            interval: 1,
            ending: Ending::Never,
        }),
        None,
    ))?;

    // Weekend meal prep (Sat & Sun, limited to 12 weeks)
    let mut weekend_start = shift_days(today, -14);
    while weekend_start.weekday().num_days_from_monday() < 5 {
        weekend_start = shift_days(weekend_start, 1);
    }
    let _meal_prep = store.add(&draft(
        "Weekend Meal Prep",
        "Cook lunches for the week and clean fridge.",
        Some(weekend_start),
        4,
        Some(Rule {
            frequency: Frequency::Weeks {
                weekdays: weekdays(&[5, 6]),
            },
            interval: 1,
            ending: Ending::Weeks(12),
        }),
        None,
    ))?;

    // Every 3 days with Until end date
    let _plants = store.add(&draft(
        "Water Plants",
        "Check monstera and balcony herbs.",
        Some(shift_days(today, -6)),
        5,
        Some(Rule {
            frequency: Frequency::Days,
            interval: 3,
            ending: Ending::Until(shift_days(today, 60)),
        }),
        None,
    ))?;

    // Monthly laptop backup
    let _backup = store.add(&draft(
        "Back Up Laptop",
        "Verify encrypted external drive snapshot.",
        Some(shift_days(today, -32)),
        2,
        Some(Rule {
            frequency: Frequency::Months,
            interval: 1,
            ending: Ending::Never,
        }),
        None,
    ))?;

    // Materialize recurring occurrences through +45 days so past & near-future items exist as Tasks
    store.ensure(materialize_through)?;

    // Mark past recurring occurrences before today as completed (so only intentional overdue bills stay Pending)
    let past_recurring_ids: Vec<u64> = store
        .tasks
        .values()
        .filter(|t| t.occurrence.is_some() && t.due.is_some_and(|d| d < today))
        .map(|t| t.id)
        .collect();
    for id in past_recurring_ids {
        store.toggle(id)?;
    }

    // Customize one materialized Rent occurrence (e.g. index 2) to test modified recurring slots
    if let Some(mod_rent_id) = store
        .tasks
        .values()
        .find(|t| {
            t.occurrence
                .as_ref()
                .is_some_and(|o| o.series == rent_series && o.index == 2)
        })
        .map(|t| t.id)
    {
        if let Some(existing) = store.tasks.get(&mod_rent_id).cloned() {
            let mut edited = Draft::from(&existing);
            edited.notes = "Included one-off garage fob replacement ($50).".to_owned();
            edited.finance = expense(190_000, Some("Housing"));
            store.edit(mod_rent_id, &edited, false, materialize_through)?;
        }
    }

    // Exclude one past Weekly Groceries occurrence (index 3) to test excluded recurring slots
    if let Some(skip_grocery_id) = store
        .tasks
        .values()
        .find(|t| {
            t.occurrence
                .as_ref()
                .is_some_and(|o| o.series == grocery_series && o.index == 3)
        })
        .map(|t| t.id)
    {
        store.remove(skip_grocery_id, false)?;
    }

    let _ = (salary_series, streaming_series);

    // -------------------------------------------------------------------------
    // 3. Past Regular Tasks (Completed & Overdue Unpaid Bills)
    // -------------------------------------------------------------------------

    // Large past expense 18 days ago -> drives balance negative before the payday 12 days ago!
    let car_repair = store.add(&draft(
        "Car Brake & Service Repair",
        "Front brake pads, rotors, and fluid flush at workshop.",
        Some(shift_days(today, -18)),
        1,
        None,
        expense(260_000, Some("Transport")),
    ))?;
    store.toggle(car_repair)?;

    let freelance = store.add(&draft(
        "Freelance UI Audit",
        "Invoice #1042 settled via wire transfer.",
        Some(shift_days(today, -25)),
        3,
        None,
        income(85_000, Some("Freelance")),
    ))?;
    store.toggle(freelance)?;

    let internet = store.add(&draft(
        "Fiber Internet Bill",
        "Auto-debited monthly broadband.",
        Some(shift_days(today, -35)),
        4,
        None,
        expense(7_999, Some("Utilities")),
    ))?;
    store.toggle(internet)?;

    // Uncategorized priced task (exercises Uncategorized filter chip)
    let coffee = store.add(&draft(
        "Coffee & Pastries Catch-up",
        "Quick catch-up with Alex downtown.",
        Some(shift_days(today, -9)),
        6,
        None,
        expense(1_850, None),
    ))?;
    store.toggle(coffee)?;

    // Two unpaid overdue bills (done: false, due < today -> Unpaid Due + Pending pills)
    store.add(&draft(
        "Electricity Bill",
        "Quarterly power statement — pay via BPAY before late fee.",
        Some(shift_days(today, -4)),
        1,
        None,
        expense(14_280, Some("Utilities")),
    ))?;
    store.add(&draft(
        "Water & Sewer Bill",
        "Municipal water usage charge.",
        Some(shift_days(today, -1)),
        2,
        None,
        expense(6_420, Some("Utilities")),
    ))?;

    // Past non-priced tasks (completed & overdue)
    let past_done = store.add(&draft(
        "Submit Expense Report",
        "Uploaded receipts for Q3 travel.",
        Some(shift_days(today, -11)),
        2,
        None,
        None,
    ))?;
    store.toggle(past_done)?;

    store.add(&draft(
        "Return Library Books",
        "Two architecture books due at central branch.",
        Some(shift_days(today, -2)),
        3,
        None,
        None,
    ))?;

    // -------------------------------------------------------------------------
    // 4. Today (Dense Day: mix of priorities, priced/unpriced, done/open)
    // -------------------------------------------------------------------------

    store.add(&draft(
        "Review Monthly Budget",
        "Compare actual spending against plan and reconcile pending bills.",
        Some(today),
        1,
        None,
        None,
    ))?;
    store.add(&draft(
        "Phone Plan Auto-Pay",
        "Monthly mobile carrier charge.",
        Some(today),
        4,
        None,
        expense(4_500, Some("Utilities")),
    ))?;
    let today_done = store.add(&draft(
        "Morning Run (5km)",
        "Easy pace around the park loop.",
        Some(today),
        5,
        None,
        None,
    ))?;
    store.toggle(today_done)?;
    store.add(&draft(
        "Pick Up Prescription",
        "Pharmacy closes at 6:00 PM.",
        Some(today),
        2,
        None,
        expense(2_240, Some("Health")),
    ))?;

    // -------------------------------------------------------------------------
    // 5. Future Regular Tasks (Near-Term & Long-Term)
    // -------------------------------------------------------------------------

    store.add(&draft(
        "Dentist Checkup",
        "Routine 6-month cleaning with Dr. Patel.",
        Some(shift_days(today, 5)),
        3,
        None,
        expense(18_000, Some("Health")),
    ))?;
    store.add(&draft(
        "Tax Refund Deposit",
        "Expected direct deposit from tax office.",
        Some(shift_days(today, 9)),
        4,
        None,
        income(62_000, Some("Tax")),
    ))?;
    store.add(&draft(
        "Book Holiday Flights",
        "Compare morning departures and baggage allowance.",
        Some(shift_days(today, 14)),
        2,
        None,
        expense(48_550, Some("Travel")),
    ))?;
    store.add(&draft(
        "Renew Driver License",
        "Bring proof of address and current card.",
        Some(shift_days(today, 19)),
        2,
        None,
        None,
    ))?;
    store.add(&draft(
        "Call Parents",
        "Coordinate weekend dinner plans.",
        Some(shift_days(today, 3)),
        5,
        None,
        None,
    ))?;
    store.add(&draft(
        "Annual Car Insurance",
        "Compare quotes 1 week before auto-renewal.",
        Some(shift_days(today, 48)),
        1,
        None,
        expense(94_000, Some("Transport")),
    ))?;
    store.add(&draft(
        "Quarterly Performance Bonus",
        "Estimated net payout after withholding.",
        Some(shift_days(today, 62)),
        4,
        None,
        income(150_000, Some("Salary")),
    ))?;
    store.add(&draft(
        "Schedule Home Inspection",
        "Check gutters and roof seals before winter.",
        Some(shift_days(today, 95)),
        3,
        None,
        None,
    ))?;

    // -------------------------------------------------------------------------
    // 6. Undated Tasks (Priced & Non-Priced, Open & Completed)
    // -------------------------------------------------------------------------

    store.add(&draft(
        "Mechanical Keyboard",
        "Tactile switches, compact 75% layout.",
        None,
        5,
        None,
        expense(18_900, Some("Tech")),
    ))?;
    store.add(&draft(
        "Sell Old 27\" Monitor",
        "List on local marketplace with stand and DP cable.",
        None,
        6,
        None,
        income(12_000, Some("Tech")),
    ))?;
    store.add(&draft(
        "Organize Garage Shelves",
        "Label storage bins and donate unused camping gear.",
        None,
        4,
        None,
        None,
    ))?;
    store.add(&draft(
        "Read Rust Performance Book",
        "Focus on profiling and allocation patterns.",
        None,
        6,
        None,
        None,
    ))?;
    let done_undated = store.add(&draft(
        "Clean Desk Cable Tray",
        "Velcro-tie monitor power bricks.",
        None,
        5,
        None,
        None,
    ))?;
    store.toggle(done_undated)?;

    store.validate()?;
    Ok(store)
}

fn parse_args() -> Result<(PathBuf, Date), String> {
    let mut args = std::env::args().skip(1);
    let mut output: Option<PathBuf> = None;
    let mut today: Option<Date> = None;

    while let Some(arg) = args.next() {
        if arg == "--today" {
            let raw = args
                .next()
                .ok_or_else(|| "Missing YYYY-MM-DD value after --today".to_owned())?;
            let parsed = raw
                .parse::<Date>()
                .map_err(|_| format!("Invalid --today date '{raw}' (expected YYYY-MM-DD)"))?;
            today = Some(parsed);
        } else if output.is_none() {
            output = Some(PathBuf::from(arg));
        } else {
            return Err(format!("Unexpected argument: {arg}"));
        }
    }

    let path = output.unwrap_or_else(|| PathBuf::from("data/test-run.json"));
    let anchor_date = today.unwrap_or_else(|| Local::now().date_naive());
    Ok((path, anchor_date))
}

fn main() -> Result<(), String> {
    let (path, today) = parse_args()?;
    let store = build_test_store(today)?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(&store)
        .map_err(|e| format!("Failed to serialize store: {e}"))?;
    std::fs::write(&path, format!("{json}\n"))
        .map_err(|e| format!("Failed to write {}: {e}", path.display()))?;

    println!(
        "Wrote {} ({} tasks, {} recurring series, anchored to {})",
        path.display(),
        store.tasks.len(),
        store.series.len(),
        today
    );
    Ok(())
}
