//! Times the calculations behind one budget-screen frame on an in-memory synthetic budget.
//! Usage: `cargo run --release --locked --example perf -- [transactions] [months] [new-file]`.
//! Nothing is written unless a path to a file that does not exist yet is given.
use budgettinker::{
    model::*,
    store::{self, Store},
};
use std::time::Instant;

/// Deterministic generator, so repeated runs time the same document.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self, bound: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % bound
    }
}

fn transaction(account: &str, date: String, amount: i64, category: Option<String>) -> Transaction {
    Transaction {
        check_number: None,
        flag: None,
        id: id(),
        account: account.into(),
        date,
        payee: "Synthetic payee".into(),
        memo: String::new(),
        amount,
        base_amount: amount,
        snapshot: None,
        income_month: None,
        category,
        cleared: true,
        reconciled: false,
        transfer: None,
        splits: vec![],
    }
}

fn synthetic(count: usize, months: i32) -> Budget {
    let mut random = Lcg(42);
    let mut b = Budget::new("EUR");
    let last = current_month();
    let first = month_shift(&last, 1 - months);
    let opening = format!("{first}-01");
    let accounts = [
        b.add_account("Checking", "EUR", true, 500_000, &opening)
            .unwrap(),
        b.add_account("Cash", "EUR", true, 50_000, &opening)
            .unwrap(),
        b.add_account("Card", "EUR", true, 0, &opening).unwrap(),
        b.add_account("Brokerage", "EUR", false, 900_000, &opening)
            .unwrap(),
    ];
    let categories: Vec<_> = b.categories.iter().map(|c| c.id.clone()).collect();
    for offset in 0..months {
        let month = month_shift(&first, offset);
        for category in &categories {
            b.allocate(&month, category, 1_000 + random.next(40_000) as i64)
                .unwrap();
        }
    }
    // The current month only uses its first day: later dates could be in the future.
    while b.transactions.len() < count {
        let offset = random.next(months as u64) as i32;
        let day = if offset == months - 1 {
            1
        } else {
            1 + random.next(28)
        };
        let date = format!("{}-{day:02}", month_shift(&first, offset));
        let account = &accounts[random.next(accounts.len() as u64) as usize];
        let category = categories[random.next(categories.len() as u64) as usize].clone();
        let mut row = match random.next(20) {
            0 => transaction(account, date, 250_000, None),
            _ => transaction(account, date, -(100 + random.next(9_000) as i64), None),
        };
        if row.amount > 0 {
            // Every other salary is held for the following month.
            if random.next(2) == 0 {
                row.income_month = Some(month_shift(&row.date[..7], 1));
            }
        } else if random.next(25) == 0 {
            let part = row.amount / 2;
            row.splits = vec![
                Split {
                    category: Some(category.clone()),
                    amount: part,
                    ..Default::default()
                },
                Split {
                    category: Some(categories[0].clone()),
                    amount: row.amount - part,
                    ..Default::default()
                },
            ];
        } else {
            row.category = Some(category);
        }
        b.transactions.push(row);
    }
    store::validate(&b).expect("synthetic budget must be a valid document");
    b
}

fn timed<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let value = f();
    println!(
        "{label:<44}{:>12.3} ms",
        start.elapsed().as_secs_f64() * 1e3
    );
    value
}

fn main() {
    let mut args = std::env::args().skip(1);
    let count = args.next().and_then(|v| v.parse().ok()).unwrap_or(10_000);
    let months = args
        .next()
        .and_then(|v| v.parse().ok())
        .unwrap_or(36)
        .max(2);
    let b = timed("build synthetic budget", || synthetic(count, months));
    if let Some(path) = args.next() {
        let path = std::path::PathBuf::from(path);
        assert!(!path.exists(), "refusing to overwrite {}", path.display());
        Store::open(&path).unwrap().save(&b).unwrap();
        println!("saved synthetic budget to {}", path.display());
    }
    let month = current_month();
    println!(
        "{} transactions, {} categories, {months} months",
        b.transactions.len(),
        b.categories.len()
    );
    let balances = timed("category_balance, every category", || {
        b.categories
            .iter()
            .map(|c| b.category_balance(&month, &c.id))
            .sum::<i64>()
    });
    let activity = timed("activity, every category", || {
        b.categories
            .iter()
            .map(|c| b.activity(&month, &c.id))
            .sum::<i64>()
    });
    let available = timed("available", || b.available(&month).unwrap());
    let summary = timed("month_summary", || b.month_summary(&month).unwrap());
    let totals = timed("totals: three visible months", || {
        let totals = b.totals();
        (0..3)
            .map(|n| {
                let month = month_shift(&month, n - 2);
                let summary = totals.month_summary(&month).unwrap();
                let rows: i64 = b
                    .categories
                    .iter()
                    .map(|c| {
                        totals.activity(&month, &c.id) + totals.category_balance(&month, &c.id)
                    })
                    .sum();
                summary.available + rows
            })
            .sum::<i64>()
    });
    // Printed so the optimizer keeps the work and runs can be compared for equal results.
    println!(
        "checks: {balances} {activity} {available} {} {totals}",
        summary.income
    );
}
