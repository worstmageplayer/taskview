# taskview product plan

## Purpose

A Linux desktop calendar built with Rust and `egui`/`eframe` for seeing tasks in calendar context: what is due, which weekday it falls on, and how many days remain. Task entry should stay quick and unfinished work visible. Layout, colours, and typography may be redesigned without changing the behaviours below.

Ask the user before deciding any unresolved product behaviour.

## Calendar and views

The app opens in **Month** with today's date marker visible, a continuous scrolling timeline, and a sidebar for **Overdue**, **Today**, **Undated**, and **Later**.

### Calendar stages and List

| View | Shown | Interaction |
| --- | --- | --- |
| **Year** | Compact month cards; unfinished task counts on dates | Read-only grid (no task creation); select a month to open Month |
| **Month** | Every task title on its due date (rows grow instead of truncating) | Date number opens Day; day background opens dated task entry |
| **Day** | Selected date's tasks, notes, priority, and controls in main panel | Read, edit, complete, or delete; sidebar omits selected date |
| **List** | Chronological dated feed (overdue dates first, Today always, future dates below) plus Undated sidebar | Fixed **Completed** toggle opens reverse-chronological Completed view (with completed undated tasks in sidebar) and restores Tasks scroll position on return |
| **Finance** | Single continuous interactive balance timeline spanning Past, Today, and Future (`1W`, `1M`, `3M`, `6M`, `12M` presets plus drag-to-pan, scroll-to-zoom, and **Today** re-center), date-anchored current balance (`Set Balance` / `Update Balance`), 4-metric summary strip (`Money In`, `Money Out`, `Window Net`, `Unpaid Due`), Monthly Cashflow (P&L) table with savings rate, category-filtered Accounting Ledger with running balance and `Paid` / `Pending` / `Scheduled` status, and Undated priced sidebar | Balance curve follows scheduled due dates anchored to the user's real balance; clicking `Paid` / `Pending` toggles completion for materialized items; clicking a ledger row opens the editor (materializing projected recurring occurrences on demand); **New Task** opens the editor with Category expanded |

- Calendar sidebar stays available across Year, Month, and Day (supporting completion, reopening, and editing in every stage).
- List remains editable regardless of the last active Calendar stage.

### Navigation and shortcuts

- Scroll moves periods in Month/Year and tasks in Day/List/sidebar; **Left/Right** or toolbar arrows move between periods/days.
- **Alt+scroll**, **Alt+Up/Down**, or visible **Year / Month / Day** controls switch stages while preserving the selected date; **Escape** moves to a broader stage when no dialog is open.
- **Today** returns to the current date in the active stage; **Calendar / List / Finance** switches screens.
- **Ctrl+N** (or **New Task**) opens the editor; **Enter** in title or **Ctrl+Enter** saves; **Cancel** or **Escape** closes (dismissing an open date picker/menu first).
- On a focused task card: **Space** or **Enter** toggles completion; **F2** opens the editor (Day, List, and sidebar cards also provide an Edit pencil).

## Tasks and quick entry

- **Fields**: required **Title**; optional **Notes**; optional **Due date** (undated tasks appear in the Undated sidebar); numeric **Priority** (default `5`, `1` is highest); completion state; optional **Recurrence**; optional **Finance** entry (**Income** or **Expense**, `$` amount with 2 decimal places stored as integer cents, and optional freeform **Category** with suggestions from previously used categories and starter presets). Reminders are dated tasks, not a separate type.
- **Card amounts**: priced tasks show a compact signed amount (e.g. `+$2,400`, `-$1,800`, omitting `.00` when whole) in the card footer across Month, Day, List, Sidebar, and Finance views (plus category when space permits outside Month).
- **Date labels**: show weekday and relative offset (e.g. `Friday, 20 Nov · in 4 days`) and how late overdue tasks are; expose each card's full date to assistive technology.
- **Quick entry**: saving requires only a title. Default date is today in Month/List/Finance, the selected date in Day, or the clicked date from a Month cell.
- **Date choices**: **No Date**, **Today**, **Tomorrow**, **On a Date** (picker/segmented input), and **Days from Today…** (previews resolved date). Do not parse dates from title text.
- **Editor modal**: show **Notes**, **Priority**, and optional **Amount** (fixed-width **Expense / Income** toggle and optional `$` input; leaving it blank omits the amount) directly; **Category** (with suggestion chips) appears once an amount is entered or when creating from Finance; **Repeat** opens a temporary schedule popup (**Done** applies to draft, **Turn Off** removes it, outside click/Escape discards popup edits). Size editor to content, scrolling fields above fixed actions; block background and keep focus inside (outside clicks leave it open).
- **Discard & close Undo**: cancelling a changed draft or requesting window close with one open dismisses the editor and offers **Undo** in the bottom banner to reopen the unsaved draft; a subsequent close exits once writes finish.
- **Deleting**: separate from completing; offers **Undo** in the bottom banner. Saving preserves calendar context and scroll position.
- **Write errors**: storage errors, failed completions, durability warnings, and failed saves (**Recover Draft** / **Retry Calendar**) appear as persistent error notifications until dismissed or resolved. On failed calendar expansion, retain the last saved range and allow retrying the same period.

## Ordering, overdue, and completed tasks

- **Sorting**: within a date or sidebar group, sort by numeric priority ascending, then due date, case-insensitive title, and ID.
- **Overdue**: unfinished tasks past their due date appear in an expanded sidebar group (hidden when empty; in Day, excludes the selected date from membership and count) and before upcoming dates in List, while remaining on their original calendar dates.
- **Calendar completion**: completed tasks stay visible, dimmed and struck through in their original order (even on future dates). Completing an overdue task updates the overdue count immediately; while other overdue tasks remain, its card stays in place for undo until navigation or an edit refreshes sidebar membership (passive scrolling does not rebuild the sidebar). At zero, Overdue hides immediately; reopening a past-due task restores it.
- **List completion**: completing a task hides it from the active feed/sidebar (animating toward **Completed**; immediate in reduced motion) and shows it in **Completed**; clicking a completed task reopens it.

## Recurring tasks

Each occurrence is an ordinary task with its own due date, completion state, and independent overdue tracking.

- **Schedules**: every X days; every X weeks (Monday–Sunday weeks anchored to start week, excluding dates before start, and always including the start date's weekday—locked in the picker, smart-swapping when `Starts On` changes, with conflicting `Weekdays`/`Weekends` presets disabled); every weekday; every weekend day; selected weekdays; monthly (clamping missing days to month end and returning to the original day in longer months). Schedules follow planned dates regardless of when occurrences are completed.
- **Previews & limits**: preview next occurrence and upcoming dates while configuring. Support indefinite schedules, a total occurrence count (including the first), a scheduled-week count for weekly schedules (Monday–Sunday blocks including the start week), or an inclusive end date.
- **Materialization & Later**: generate occurrences as the user browses ahead without extending unrelated series. **Later** starts tomorrow and shows future one-off tasks plus at most the next unfinished upcoming occurrence per series (omitted if due today or on the selected Day; advancing when that occurrence is completed).
- **Editing & deleting**: offer **Only This Occurrence** and **This and Future Occurrences**. Moving one occurrence does not shift the series. Bulk future edits/deletions preserve completed and individually edited later occurrences without duplicating their slots; editing the selected occurrence preserves its completion state on the first actual replacement, and replacement counts include it.

## First-version scope

- Linux desktop only (`x86-64` Wayland/X11); local v3 JSON storage with custom-path option.
- Out of scope: OS/reminder notifications, task times, natural-language date parsing, data migration, backups, export, and sync. Incompatible files must be rejected without overwriting.
