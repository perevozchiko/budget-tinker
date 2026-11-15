//! The one-pass totals index must agree with the original scanning calculations.
use budgettinker::{model::*, store};

/// Scanning implementations the index replaced, kept verbatim as the reference.
mod reference {
    use super::*;

    pub fn category_balance(b: &Budget, month: &str, category: &str) -> i64 {
        let mut months: std::collections::BTreeSet<&str> = b
            .allocations
            .keys()
            .chain(b.overspending_rules.keys())
            .filter_map(|k| k.split_once('/'))
            .filter(|(m, c)| *c == category && *m <= month)
            .map(|(m, _)| m)
            .collect();
        months.extend(
            b.transactions
                .iter()
                .filter(|t| &t.date[..7] <= month)
                .map(|t| &t.date[..7]),
        );
        months.insert(month);
        let mut balance = 0;
        for m in months {
            balance += b.allocated(m, category) + b.activity(m, category);
            if m < month
                && matches!(
                    b.overspending_rule(m, category),
                    OverspendingRule::AvailableToBudget
                )
            {
                balance = balance.max(0);
            }
        }
        balance
    }
    pub fn overspent(b: &Budget, month: &str) -> i64 {
        b.categories
            .iter()
            .filter(|c| {
                matches!(
                    b.overspending_rule(month, &c.id),
                    OverspendingRule::AvailableToBudget
                )
            })
            .map(|c| category_balance(b, month, &c.id).min(0))
            .sum()
    }
    pub fn available(b: &Budget, month: &str) -> Result<i64> {
        Ok(b.net_worth(month, true)?
            - b.deferred_income(month)
            - b.categories
                .iter()
                .map(|c| category_balance(b, month, &c.id))
                .sum::<i64>())
    }
    pub fn month_summary(b: &Budget, month: &str) -> Result<MonthSummary> {
        let previous = month_shift(month, -1);
        let not_budgeted = available(b, &previous)?;
        let available = available(b, month)?;
        let overspent = overspent(b, &previous);
        let budgeted = b.categories.iter().map(|c| b.allocated(month, &c.id)).sum();
        let activity: i64 = b.categories.iter().map(|c| b.activity(month, &c.id)).sum();
        let income = b.net_worth(month, true)? - b.net_worth(&previous, true)? - activity
            + b.deferred_income(&previous)
            - b.deferred_income(month);
        Ok(MonthSummary {
            not_budgeted,
            overspent,
            budgeted,
            available,
            income,
        })
    }
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self, bound: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % bound
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.next(items.len() as u64) as usize]
    }
}

fn row(account: &str, date: &str, amount: i64) -> Transaction {
    Transaction {
        check_number: None,
        flag: None,
        id: id(),
        account: account.into(),
        date: date.into(),
        payee: "Payee".into(),
        memo: String::new(),
        amount,
        base_amount: 0,
        snapshot: None,
        income_month: None,
        category: None,
        cleared: false,
        reconciled: false,
        transfer: None,
        splits: vec![],
    }
}

/// A valid document mixing every input the totals depend on.
fn synthetic(seed: u64) -> Budget {
    let mut random = Lcg(seed);
    let mut b = Budget::new("EUR");
    if seed.is_multiple_of(2) {
        b.default_overspending_rule = OverspendingRule::AvailableToBudget;
    }
    let months: Vec<String> = (0..12).map(|n| month_shift("2025-01", n)).collect();
    for month in &months {
        b.add_snapshot(
            month,
            "USD",
            85_000_000 + random.next(10_000_000) as i64,
            &format!("{month}-01"),
            "test",
        )
        .unwrap();
    }
    let checking = b
        .add_account("Checking", "EUR", true, 400_000, "2025-01-01")
        .unwrap();
    let cash = b
        .add_account("Cash", "EUR", true, 20_000, "2025-01-01")
        .unwrap();
    let dollars = b
        .add_account("Dollars", "USD", true, 150_000, "2025-01-01")
        .unwrap();
    // A negative opening balance creates a starting-debt category with its own rule.
    let card = b
        .add_typed_account("Card", "EUR", true, -90_000, "2025-02-03", "credit")
        .unwrap();
    let brokerage = b
        .add_account("Brokerage", "EUR", false, 700_000, "2025-01-01")
        .unwrap();
    let budget_accounts = [checking.clone(), cash.clone(), dollars, card];
    let categories: Vec<String> = b.categories.iter().map(|c| c.id.clone()).collect();
    b.categories[1].hidden = true;
    for month in &months {
        for category in &categories {
            match random.next(4) {
                0 => {}
                1 => b
                    .allocate(month, category, -(random.next(5_000) as i64))
                    .unwrap(),
                _ => b
                    .allocate(month, category, random.next(30_000) as i64)
                    .unwrap(),
            }
            if random.next(25) == 0 {
                let rule = if random.next(2) == 0 {
                    OverspendingRule::AvailableToBudget
                } else {
                    OverspendingRule::CategoryBalance
                };
                b.set_overspending_rule(month, category, rule).unwrap();
            }
        }
    }
    for _ in 0..300 {
        let date = format!("{}-{:02}", random.pick(&months), 1 + random.next(28));
        let account = random.pick(&budget_accounts).clone();
        let category = random.pick(&categories).clone();
        let amount = 100 + random.next(20_000) as i64;
        match random.next(12) {
            0 => {
                let mut t = row(&account, &date, amount * 10);
                if random.next(2) == 0 {
                    t.income_month = Some(month_shift(&date[..7], random.next(2) as i32));
                }
                b.put_transaction(t).unwrap();
            }
            1 => {
                let mut t = row(&account, &date, amount);
                t.category = Some(category);
                b.put_transaction(t).unwrap();
            }
            2 => {
                let mut t = row(&account, &date, -amount);
                t.splits = vec![
                    Split {
                        category: Some(category),
                        amount: -amount / 3,
                        ..Default::default()
                    },
                    Split {
                        category: Some(random.pick(&categories).clone()),
                        amount: -amount - (-amount / 3),
                        ..Default::default()
                    },
                ];
                b.put_transaction(t).unwrap();
            }
            3 => {
                // Income split between this month, the next month and a category.
                let mut t = row(&account, &date, 3 * amount);
                t.splits = vec![
                    Split {
                        amount,
                        income_month: Some(date[..7].into()),
                        ..Default::default()
                    },
                    Split {
                        amount,
                        income_month: Some(month_shift(&date[..7], 1)),
                        ..Default::default()
                    },
                    Split {
                        category: Some(category),
                        amount,
                        ..Default::default()
                    },
                ];
                b.put_transaction(t).unwrap();
            }
            4 => {
                // One part leaves the budget, the other moves between budget accounts.
                let mut t = row(&checking, &date, -2 * amount);
                t.splits = vec![
                    Split {
                        category: Some(category),
                        amount: -amount,
                        transfer: Some(SplitTransfer {
                            link: id(),
                            account: brokerage.clone(),
                        }),
                        ..Default::default()
                    },
                    Split {
                        amount: -amount,
                        transfer: Some(SplitTransfer {
                            link: id(),
                            account: cash.clone(),
                        }),
                        ..Default::default()
                    },
                ];
                b.put_transaction(t).unwrap();
            }
            5 => b
                .transfer(&checking, &cash, amount, amount, &date, "")
                .unwrap(),
            6 => b
                .transfer(&checking, &brokerage, amount, amount, &date, "")
                .unwrap(),
            _ => {
                let mut t = row(&account, &date, -amount);
                t.category = Some(category);
                b.put_transaction(t).unwrap();
            }
        }
    }
    store::validate(&b).expect("synthetic budget must be a valid document");
    b
}

#[test]
fn index_matches_the_scanning_calculations_for_every_month_and_category() {
    for seed in 1..=4 {
        let b = synthetic(seed);
        let totals = b.totals();
        let mut nonzero = [false; 4];
        // Two months before the first activity through two months after the last.
        for offset in -2..14 {
            let month = month_shift("2025-01", offset);
            let view = totals.month(&month);
            for c in &b.categories {
                let balance = reference::category_balance(&b, &month, &c.id);
                let context = format!("seed {seed}, {month}, {}", c.id);
                assert_eq!(totals.category_balance(&month, &c.id), balance, "{context}");
                assert_eq!(b.category_balance(&month, &c.id), balance, "{context}");
                assert_eq!(view.category_balance(&c.id), balance, "{context}");
                let activity = b.activity(&month, &c.id);
                assert_eq!(totals.activity(&month, &c.id), activity, "{context}");
                assert_eq!(view.activity(&c.id), activity, "{context}");
                assert_eq!(
                    view.previous_activity(&c.id),
                    b.activity(&month_shift(&month, -1), &c.id),
                    "{context}"
                );
                assert_eq!(
                    totals.allocated(&month, &c.id),
                    b.allocated(&month, &c.id),
                    "{context}"
                );
                assert_eq!(
                    totals.overspending_rule(&month, &c.id),
                    *b.overspending_rule(&month, &c.id),
                    "{context}"
                );
                nonzero[0] |= balance < 0;
                nonzero[1] |= activity != 0;
            }
            let context = format!("seed {seed}, {month}");
            let overspent = reference::overspent(&b, &month);
            assert_eq!(totals.overspent(&month), overspent, "{context}");
            assert_eq!(b.overspent(&month), overspent, "{context}");
            assert_eq!(
                view.overspent_previous,
                reference::overspent(&b, &month_shift(&month, -1)),
                "{context}"
            );
            let deferred = b.deferred_income(&month);
            assert_eq!(totals.deferred_income(&month), deferred, "{context}");
            nonzero[2] |= overspent != 0;
            nonzero[3] |= deferred != 0;
            for on_budget_only in [false, true] {
                assert_eq!(
                    totals.net_worth(&month, on_budget_only),
                    b.net_worth(&month, on_budget_only),
                    "{context}"
                );
            }
            // Months without a stored exchange rate must fail identically.
            let available = reference::available(&b, &month);
            assert_eq!(totals.available(&month), available, "{context}");
            assert_eq!(b.available(&month), available, "{context}");
            assert_eq!(view.available, available, "{context}");
            let summary = reference::month_summary(&b, &month);
            assert_eq!(totals.month_summary(&month), summary, "{context}");
            assert_eq!(b.month_summary(&month), summary, "{context}");
            assert_eq!(view.summary, summary, "{context}");
        }
        assert_eq!(nonzero, [true; 4], "seed {seed} must exercise every total");
    }
}

#[test]
fn index_keeps_prefix_activity_and_invalid_month_errors() {
    let b = synthetic(7);
    let totals = b.totals();
    let category = &b.categories[0].id;
    // A year prefix is not a month key; it keeps the scanning method's prefix match.
    assert_eq!(
        totals.activity("2025", category),
        b.activity("2025", category)
    );
    assert!(totals.month_summary("2025-13").is_err());
    assert_eq!(
        totals.month_summary("2025"),
        Err("Некорректный месяц или категория".into())
    );
}
