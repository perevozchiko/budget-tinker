use super::*;
use std::collections::{BTreeSet, HashMap};
use std::ops::Bound;

/// Every key up to and including `last`.
fn through(last: &str) -> (Bound<&str>, Bound<&str>) {
    (Bound::Unbounded, Bound::Included(last))
}

/// One-pass index of category activity, allocations and account movements.
///
/// It answers the same questions as the scanning methods on [`Budget`], with identical
/// results, without reading every transaction again for each category and month.
/// It borrows the budget, so it can never describe an older document.
pub struct BudgetTotals<'a> {
    budget: &'a Budget,
    /// Category → month → base-currency activity on budget accounts.
    activity: HashMap<&'a str, BTreeMap<&'a str, i64>>,
    /// Every month that has a transaction, on any account.
    transaction_months: BTreeSet<&'a str>,
    /// Category → month → allocation.
    allocations: HashMap<&'a str, BTreeMap<&'a str, i64>>,
    /// Category → rule changes in stored key order.
    rules: HashMap<&'a str, Vec<(&'a str, OverspendingRule)>>,
    /// Per account, in `budget.accounts` order: date → account-currency movement.
    account_days: Vec<BTreeMap<&'a str, i64>>,
    /// Income held for a later month: (transaction month, assigned month, base value).
    deferred: Vec<(&'a str, &'a str, i64)>,
}

/// Owned totals of one budget month, for views that also mutate the application.
#[derive(Clone, Debug)]
pub struct MonthTotals {
    pub summary: Result<MonthSummary>,
    pub available: Result<i64>,
    /// Overspending of the previous month charged to this month's available amount.
    pub overspent_previous: i64,
    activity: HashMap<String, i64>,
    previous_activity: HashMap<String, i64>,
    balances: HashMap<String, i64>,
}

impl MonthTotals {
    pub fn activity(&self, category: &str) -> i64 {
        self.activity.get(category).copied().unwrap_or(0)
    }
    /// Activity of the same category in the preceding month.
    pub fn previous_activity(&self, category: &str) -> i64 {
        self.previous_activity.get(category).copied().unwrap_or(0)
    }
    pub fn category_balance(&self, category: &str) -> i64 {
        self.balances.get(category).copied().unwrap_or(0)
    }
}

impl Budget {
    pub fn totals(&self) -> BudgetTotals<'_> {
        BudgetTotals::new(self)
    }
}

impl<'a> BudgetTotals<'a> {
    pub fn new(budget: &'a Budget) -> Self {
        let mut accounts = HashMap::new();
        for (index, account) in budget.accounts.iter().enumerate() {
            accounts.entry(account.id.as_str()).or_insert(index);
        }
        let mut totals = Self {
            budget,
            activity: HashMap::new(),
            transaction_months: BTreeSet::new(),
            allocations: HashMap::new(),
            rules: HashMap::new(),
            account_days: vec![BTreeMap::new(); budget.accounts.len()],
            deferred: Vec::new(),
        };
        for (key, value) in &budget.allocations {
            if let Some((month, category)) = key.split_once('/') {
                totals
                    .allocations
                    .entry(category)
                    .or_default()
                    .insert(month, *value);
            }
        }
        for (key, rule) in &budget.overspending_rules {
            if let Some((month, category)) = key.split_once('/') {
                totals
                    .rules
                    .entry(category)
                    .or_default()
                    .push((month, *rule));
            }
        }
        for t in &budget.transactions {
            let month = t.date.get(..7).unwrap_or(&t.date);
            totals.transaction_months.insert(month);
            let Some(&index) = accounts.get(t.account.as_str()) else {
                continue;
            };
            *totals.account_days[index].entry(&t.date).or_default() += t.amount;
            if !budget.accounts[index].on_budget {
                continue;
            }
            // `Budget::has_category_flow` for a row already known to be on budget.
            let flows = t.transfer.is_none() || t.category.is_some() || t.income_month.is_some();
            if t.splits.is_empty() {
                if let Some(assigned) = &t.income_month
                    && t.date.get(..7).is_some()
                {
                    totals.deferred.push((month, assigned, t.base_amount));
                }
                if flows && let Some(category) = &t.category {
                    totals.add_activity(category, month, t.base_amount);
                }
                continue;
            }
            let values = budget.split_base_amounts(t).expect("validated split");
            for (part, value) in t.splits.iter().zip(values) {
                if !budget.split_has_category_flow(t, part) {
                    continue;
                }
                if let Some(assigned) = &part.income_month
                    && t.date.get(..7).is_some()
                {
                    totals.deferred.push((month, assigned, value));
                }
                if flows && let Some(category) = &part.category {
                    totals.add_activity(category, month, value);
                }
            }
        }
        totals
    }

    fn add_activity(&mut self, category: &'a str, month: &'a str, value: i64) {
        *self
            .activity
            .entry(category)
            .or_default()
            .entry(month)
            .or_default() += value;
    }

    pub fn activity(&self, month: &str, category: &str) -> i64 {
        if month.len() != 7 {
            // Only a whole month matches the index keys; keep prefix semantics otherwise.
            return self.budget.activity(month, category);
        }
        self.activity
            .get(category)
            .and_then(|months| months.get(month))
            .copied()
            .unwrap_or(0)
    }

    pub fn allocated(&self, month: &str, category: &str) -> i64 {
        self.allocations
            .get(category)
            .and_then(|months| months.get(month))
            .copied()
            .unwrap_or(0)
    }

    pub fn overspending_rule(&self, month: &str, category: &str) -> OverspendingRule {
        self.rules
            .get(category)
            .and_then(|rules| rules.iter().rev().find(|(m, _)| *m <= month))
            .map(|(_, rule)| *rule)
            .unwrap_or(self.budget.default_overspending_rule)
    }

    pub fn category_balance(&self, month: &str, category: &str) -> i64 {
        let mut months: BTreeSet<&str> = self
            .transaction_months
            .range::<str, _>(through(month))
            .copied()
            .collect();
        if let Some(allocations) = self.allocations.get(category) {
            months.extend(allocations.range::<str, _>(through(month)).map(|(m, _)| *m));
        }
        if let Some(rules) = self.rules.get(category) {
            months.extend(rules.iter().map(|(m, _)| *m).filter(|m| *m <= month));
        }
        months.insert(month);
        let mut balance = 0;
        for m in months {
            balance += self.allocated(m, category) + self.activity(m, category);
            if m < month
                && matches!(
                    self.overspending_rule(m, category),
                    OverspendingRule::AvailableToBudget
                )
            {
                balance = balance.max(0);
            }
        }
        balance
    }

    pub fn overspent(&self, month: &str) -> i64 {
        self.budget
            .categories
            .iter()
            .filter(|c| {
                matches!(
                    self.overspending_rule(month, &c.id),
                    OverspendingRule::AvailableToBudget
                )
            })
            .map(|c| self.category_balance(month, &c.id).min(0))
            .sum()
    }

    pub fn deferred_income(&self, month: &str) -> i64 {
        self.deferred
            .iter()
            .filter(|(date, assigned, _)| *date <= month && *assigned > month)
            .map(|(_, _, value)| value)
            .sum()
    }

    pub fn net_worth(&self, month: &str, on_budget_only: bool) -> Result<i64> {
        let end = Budget::month_end(month);
        let mut sum = 0;
        for (account, days) in self.budget.accounts.iter().zip(&self.account_days) {
            if on_budget_only && !account.on_budget {
                continue;
            }
            let balance: i64 = days
                .range::<str, _>(through(&end))
                .map(|(_, value)| value)
                .sum();
            if balance != 0 {
                sum += self.budget.to_base(balance, &account.currency, month)?.0;
            }
        }
        Ok(sum)
    }

    pub fn available(&self, month: &str) -> Result<i64> {
        Ok(self.net_worth(month, true)?
            - self.deferred_income(month)
            - self
                .budget
                .categories
                .iter()
                .map(|c| self.category_balance(month, &c.id))
                .sum::<i64>())
    }

    pub fn month_summary(&self, month: &str) -> Result<MonthSummary> {
        if !valid_month(month) {
            return Err("Некорректный месяц или категория".into());
        }
        let previous = month_shift(month, -1);
        let not_budgeted = self.available(&previous)?;
        let available = self.available(month)?;
        let overspent = self.overspent(&previous);
        let budgeted = self
            .budget
            .categories
            .iter()
            .map(|c| self.allocated(month, &c.id))
            .sum();
        let activity: i64 = self
            .budget
            .categories
            .iter()
            .map(|c| self.activity(month, &c.id))
            .sum();
        let income = self.net_worth(month, true)? - self.net_worth(&previous, true)? - activity
            + self.deferred_income(&previous)
            - self.deferred_income(month);
        Ok(MonthSummary {
            not_budgeted,
            overspent,
            budgeted,
            available,
            income,
        })
    }

    /// Everything the budget screen shows for one valid month.
    pub fn month(&self, month: &str) -> MonthTotals {
        let categories = || self.budget.categories.iter();
        let previous = month_shift(month, -1);
        MonthTotals {
            summary: self.month_summary(month),
            available: self.available(month),
            overspent_previous: self.overspent(&previous),
            activity: categories()
                .map(|c| (c.id.clone(), self.activity(month, &c.id)))
                .collect(),
            previous_activity: categories()
                .map(|c| (c.id.clone(), self.activity(&previous, &c.id)))
                .collect(),
            balances: categories()
                .map(|c| (c.id.clone(), self.category_balance(month, &c.id)))
                .collect(),
        }
    }
}
