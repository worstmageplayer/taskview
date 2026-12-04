# taskview product plan

## Purpose

A Linux desktop calendar built with Rust and `egui`/`eframe` for seeing tasks in calendar context: what is due, which weekday it falls on, and how many days remain. Task entry should stay quick and unfinished work visible. Layout, colours, and typography may be redesigned without changing the behaviours below.

Ask the user before deciding any unresolved product behaviour.

## Calendar and views

The app opens in **Month** with today's date marker visible, a continuous scrolling timeline, and a sidebar for **Overdue**, **Today**, **Undated**, and **Later**.

### Calendar stages and List

| View | Shown | Interaction |
| --- | --- | --- |
| **Year** | Compact month cards; unfinished task counts on dates and up to 3 colored Event dot markers per date | Read-only grid (no task creation); select a month to open Month |
| **Month** | Every Event and task title on its date (Events pinned above tasks; rows grow instead of truncating) | Date number opens Day; day background opens dated entry |
| **Day** | Selected date's Events and tasks, notes, priority, and controls in main panel | Read, edit, complete (tasks), or delete; sidebar omits selected date |
| **List** | Chronological dated feed (overdue tasks first, Today always, future dates below, with Events pinned above tasks on each day of their span and at most the current or next upcoming occurrence per recurring Event series) plus Undated sidebar | Fixed **Completed** toggle opens reverse-chronological Completed view (with completed undated tasks in sidebar; Events omitted) and restores Tasks scroll position on return |
| **Finance** | Top 4-metric summary strip (`Money In`, `Money Out`, `Window Net`, `Unpaid Due`), single continuous interactive balance timeline spanning Past, Today, and Future (toolbar `1W`, `1M`, `3M`, `6M`, `12M` presets and **Today** re-center, plus drag-to-pan and scroll-to-zoom), Monthly Cashflow (P&L) table with savings rate (trimming leading and trailing zero-activity months while preserving interior zero months, with an empty state when all months are zero), category-filtered Accounting Ledger with running balance and `Paid` (expense) / `Received` (income) / `Pending` / `Scheduled` status, and Undated priced tasks sidebar | Combines Finance-only **Transactions** and actionable **priced Tasks**. Balance curve starts at `$0` before the earliest dated financial item and accumulates scheduled dates; Transactions auto-settle (`Paid` / `Received` when date ≤ today, `Scheduled` when date > today); priced Tasks start `Pending`, count toward `Unpaid Due`, and clicking `Paid` / `Received` / `Pending` toggles completion for materialized priced tasks; clicking a ledger row opens the editor (materializing projected recurring occurrences on demand); **New Transaction** (`Ctrl+N` in Finance) opens the editor in Transaction mode with Category expanded and a toggle to create an actionable Task instead |

- Calendar sidebar stays available across Year, Month, and Day (supporting completion, reopening, and editing in every stage).
- List remains editable regardless of the last active Calendar stage.

### Navigation and shortcuts

- Scroll moves periods in Month/Year and tasks in Day/List/sidebar; **Left/Right** or toolbar arrows move between periods/days.
- **Alt+scroll**, **Alt+Up/Down**, or visible **Year / Month / Day** controls switch stages while preserving the selected date; **Escape** moves to a broader stage when no dialog is open.
- **Today** returns to the current date in the active stage; **Calendar / List / Finance** switches screens.
- **Ctrl+N** (or **New Task**) opens the editor; **Enter** in title or **Ctrl+Enter** saves; **Cancel** or **Escape** closes (dismissing an open date picker/menu first).
- On a focused task card: **Space** or **Enter** toggles completion; **F2** opens the editor (Day, List, and sidebar cards also provide an Edit pencil). On a focused Event card: clicking, **Space**, **Enter**, or **F2** opens the editor directly.

## Tasks, events, transactions, and quick entry

- **Tasks**: required **Title**; optional **Notes**; optional **Due date** (undated tasks appear in the Undated sidebar) with optional **Due Time** (`HH:MM`) and optional IANA **Timezone** (`TZID`); optional **URL**; numeric **Priority** (default `5`, `1` is highest); completion state; optional **Recurrence**; optional **Finance** entry (**Income** or **Expense**, `$` amount with 2 decimal places stored as integer cents, and optional freeform **Category** with suggestions from previously used categories and starter presets) for actionable bills and payments that appear in Calendar, List, Overdue, and Finance. Reminders are dated tasks, not a separate type.
- **Events**: non-completable dated calendar items (holidays, birthdays, multi-day festivals, trips, milestones) with required **Title**, required **Start Date**, optional inclusive **End Date** (on or after Start Date for multi-day spans), optional **Start Time** and **End Time** (`HH:MM`), optional IANA **Timezone** (`TZID`), optional **Location**, optional **URL**, **Color** (curated 6-color preset palette defaulting to Lavender), optional **Notes**, and optional **Recurrence**. Events have no completion state, overdue state, priority, or finance amount; they stay omitted from Overdue, Undated, Completed, and Finance, and do not count toward Year view's unfinished task badges (showing up to 3 colored dot indicators per date instead).
- **Times & timezones**: when an item stores a time and an IANA `TZID` different from the user's local system timezone, taskview places and displays it in the user's local system timezone while preserving and showing the original `TZID` in Day view and the editor. Times, locations, and URLs are displayed in Day view and the editor (keeping Month and List cards date-only).
- **Transactions**: Finance-only cashflow entries (everyday spending, salary, autopay) with required **Title**, **Date**, and **Finance** entry (**Income** or **Expense**, `$` amount in integer cents, and optional **Category**), plus optional **Notes** and **Recurrence**. Transactions have no priority or overdue state, stay hidden from Calendar (Year/Month/Day), List, and the Overdue sidebar, and auto-settle on their date (`Paid`/`Received` when date ≤ today, `Scheduled` when date > today).
- **Card amounts**: priced tasks show a compact signed amount (e.g. `+$2,400`, `-$1,800`, omitting `.00` when whole) in the card footer across Month, Day, List, Sidebar, and Finance views (plus category when space permits outside Month).
- **Date labels**: show weekday and relative offset (e.g. `Friday, 20 Nov · in 4 days`) and how late overdue tasks are; expose each card's full date to assistive technology.
- **Quick entry**: saving a task requires only a title; saving an event requires a title and start date; saving a transaction requires a title, date, and amount. Default date is today in Month/List/Finance, the selected date in Day, or the clicked date from a Month cell.
- **Date choices**: **No Date** (tasks only), **Today**, **Tomorrow**, **On a Date** (picker/segmented input), and **Days from Today…** (previews resolved date). Do not parse dates from title text.
- **Editor modal**: in Calendar and List, a **Task / Event** toggle at the top switches between Task and Event modes (and allows converting existing items between Task and Event). In Task mode, show **Notes**, **Priority**, and optional **Amount** (fixed-width **Expense / Income** toggle and optional `$` input; leaving it blank omits the amount) directly, revealing **Category** (with suggestion chips) once an amount is entered. In Event mode, show **Start Date**, optional **End Date** (for multi-day spans), **Color**, **Notes**, and **Repeat** (omitting Priority and Finance). In Finance, **New Transaction** opens in Transaction mode (Date and Amount required, Category visible, Priority hidden) with a toggle to switch between **Transaction** and **Task**; existing items can also be converted between Transaction and priced Task in the editor. **Repeat** opens a temporary schedule popup (**Done** applies to draft, **Turn Off** removes it, outside click/Escape discards popup edits). Size editor to content, scrolling fields above fixed actions; block background and keep focus inside (outside clicks leave it open).
- **Discard & close Undo**: cancelling a changed draft or requesting window close with one open dismisses the editor and offers **Undo** in the bottom banner to reopen the unsaved draft; a subsequent close exits once writes finish.
- **Deleting**: separate from completing; offers **Undo** in the bottom banner. Saving preserves calendar context and scroll position.
- **Write errors**: storage errors, failed completions, durability warnings, and failed saves (**Recover Draft** / **Retry Calendar**) appear as persistent error notifications until dismissed or resolved. On failed calendar expansion, retain the last saved range and allow retrying the same period.

## Ordering, overdue, and completed tasks

- **Sorting**: within a date or sidebar group, Events pin above tasks (sorted by start date, end date, case-insensitive title, and ID); tasks sort by numeric priority ascending, then due date, case-insensitive title, and ID. Multi-day Events appear as an individual card on each day of their span (`Day k of N`) in Month, Day, and List (Today and future dates), while past Events remain visible on their calendar dates.
- **Overdue**: unfinished tasks past their due date appear in an expanded sidebar group (hidden when empty; in Day, excludes the selected date from membership and count) and before upcoming dates in List, while remaining on their original calendar dates. Events never become overdue.
- **Calendar completion**: completed tasks stay visible, dimmed and struck through in their original order (even on future dates). Completing an overdue task updates the overdue count immediately; while other overdue tasks remain, its card stays in place for undo until navigation or an edit refreshes sidebar membership (passive scrolling does not rebuild the sidebar). At zero, Overdue hides immediately; reopening a past-due task restores it.
- **List completion**: completing a task hides it from the active feed/sidebar (animating toward **Completed**; immediate in reduced motion) and shows it in **Completed**; clicking a completed task reopens it.

## Recurring tasks, events, and transactions

Each recurring task occurrence is an ordinary task with its own due date, completion state, and independent overdue tracking. Recurring **Events** share the same schedule rules, previews/limits, and **Only This Occurrence** / **This and Future Occurrences** editing, preserving their multi-day span on each occurrence. Recurring **Transactions** share the same schedule rules, previews/limits, and **Only This Occurrence** / **This and Future Occurrences** editing, but remain Finance-only (auto-settling on their date and omitted from Calendar, List, Overdue, and Later).

- **Schedules**: every X days; every X weeks (Monday–Sunday weeks anchored to start week, excluding dates before start, and always including the start date's weekday—locked in the picker, smart-swapping when `Starts On` changes, with conflicting `Weekdays`/`Weekends` presets disabled); every weekday; every weekend day; selected weekdays; monthly (clamping missing days to month end and returning to the original day in longer months); yearly (clamping Feb 29 to Feb 28 in non-leap years and returning to Feb 29 in leap years); and full RFC 5545 `RRULE` schedules (including `BYDAY` nth-weekday rules, `BYMONTHDAY`, `BYMONTH`, `BYSETPOS`, and `EXDATE` exclusions) for imported or advanced recurring series. Schedules follow planned dates regardless of when occurrences are completed.
- **Previews & limits**: preview next occurrence and upcoming dates while configuring. Support indefinite schedules, a total occurrence count (including the first), a scheduled-week count for weekly schedules (Monday–Sunday blocks including the start week), or an inclusive end date.
- **Materialization & Later**: generate occurrences as the user browses ahead without extending unrelated series. **Later** starts tomorrow and shows future one-off tasks and Events plus at most the next unfinished upcoming occurrence per task series and next upcoming occurrence per Event series (omitted if due/active today or on the selected Day; advancing when that task occurrence is completed).
- **Editing & deleting**: offer **Only This Occurrence** and **This and Future Occurrences**. Moving one occurrence does not shift the series. Bulk future edits/deletions preserve completed and individually edited later occurrences without duplicating their slots; editing the selected occurrence preserves its completion state on the first actual replacement, and replacement counts include it.

## Importing `.ics` (iCalendar) files

- **Entry points**: toolbar **Import .ics** button (native file picker) and drag-and-drop of `.ics` files onto the application window.
- **Confirmation modal**: displays the file name, parsed Event and Task counts, duplicate count (matched by stored `ics_uid`), a **Skip Existing / Update Existing** duplicate handling toggle (defaulting to Skip Existing), an **Event Color** preset picker for imported Events, and any parse warnings before confirming.
- **Mapping**: `VEVENT` imports as Events (converting exclusive `DTEND` on all-day events to inclusive `end_date`, preserving start/end time, `TZID`, `LOCATION`, `URL`, `DESCRIPTION`, `UID`, `RRULE`, `EXDATE`, and `RECURRENCE-ID` overrides); `VTODO` imports as Tasks (preserving `DUE`/`DTSTART`, time, `TZID`, `PRIORITY`, `STATUS:COMPLETED`, `URL`, `DESCRIPTION`, `UID`, and `RRULE`); `STATUS:CANCELLED` components are skipped.

## First-version scope

- Linux desktop only (`x86-64` Wayland/X11); local v3 JSON storage with custom-path option (events, event series, transactions, transaction series, and optional time/timezone/location/URL/UID/RRULE fields are stored as optional defaulted fields so existing v3 files continue to load without migration).
- Out of scope: OS/reminder notifications, natural-language date parsing, data migration, backups, export, and sync. Incompatible files must be rejected without overwriting.
