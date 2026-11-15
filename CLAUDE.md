# BudgetTinker — notes for Claude Code

@AGENTS.md

AGENTS.md above is the binding guide (structure, data safety, required checks, release rules).
This file adds what it does not cover. A private `CLAUDE.local.md`, when present, names the
reference application and where its research notes live; never copy that material here.

## Product intent

BudgetTinker follows the philosophy and look of a classic local desktop envelope-budgeting
application. Judge every feature against that reference, not against modern web budgeting.

- **Every unit of money gets a job.** Income lands in Available to Budget and is assigned to
  categories; the month card always balances:
  `Not Budgeted (previous) + Overspent (previous) + Income − Budgeted = Available`.
- **Balances roll over.** Positive category balances carry forward. Overspending either
  reduces next month's Available to Budget or stays in the category, per category and month.
- **Income belongs to a budget month** (this month or the next), independent of the date
  the cash reached the account. Account balances, net worth and reports use the cash date.
- **Transfers are neutral** inside the budget and categorized only across the budget boundary.
- **Local and manual.** No sign-in, cloud sync or bank connection. Targets, goals and other
  modern-service features are out of scope unless the owner asks for them.
- **Classic interface.** Teal sidebar, silver gradient buttons, adjacent month columns with
  Budgeted / Outflows / Balance, inline register editing, anchored popups. Colors, geometry
  and artwork are approved: change them only when the task is a visual one, and draw
  everything in egui — never import the reference application's assets or screenshots.

## Things that are easy to get wrong

- **Interface text is English at the source.** Write new UI and error strings in English.
  `locales/stored-text.json` (`src/i18n.rs`, used by the `l_label` / `l_text` helpers) only
  maps Russian default names that budgets created before the migration still store —
  categories, groups, generated payees. Do not add interface strings to it, and keep
  displaying stored names through those helpers so old budgets stay readable.
- **Totals: use `Budget::totals()`** (`src/model/ledger.rs`) whenever more than one
  category or month value is needed. `category_balance`, `available`, `overspent` and
  `month_summary` on `Budget` each read the whole register; calling them per row per frame
  made the budget screen take seconds at 10,000 transactions. UI code that also mutates
  the application takes owned `MonthTotals` through `App::frame_totals`.
- **`App.b` is replaced, never edited in place**, by `commit`, `undo` and budget opening.
  Each of them increments `App.revision`; keep that invariant if you add another path.
- **The reference brand name does not appear in tracked files.** Wire-format constants that
  need it are assembled from fragments (see `src/credit.rs`). Keep it that way in code,
  docs, tests and commit content.
- **Hard-coded test counts go stale.** Report the count you actually observed.

## Working here

```sh
cargo test --locked --bin budgettinker <name>     # egui/UI tests live in the binary
cargo test --locked --test totals_index           # one integration suite
cargo run --release --locked --example perf -- 30000 60   # calculation timings, no files written
```

- If `cargo` is not on `PATH`, look for a rustup install before concluding Rust is missing;
  stable with edition 2024 support is enough (1.99 and 1.100 both pass every check).
- `scripts/audit-dependencies.py` needs cargo-deny 0.20.2 under `target/audit-tools`
  (install command in docs/DEPENDENCY-AUDIT.md) and network access for the advisory database.
- Live GUI checks need Accessibility and Screen Recording permission for the host process.
  Over SSH they are normally denied: the app still launches and `lsof` confirms its database,
  but say plainly that no visual inspection happened and rely on egui event tests instead.
- The temporary demo directory may be anywhere outside the repository; it only has to be new.
