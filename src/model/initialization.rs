use super::*;

impl Budget {
    pub fn fresh_start(&self) -> Result<Self> {
        let mut next = self.clone();
        next.name = format!("{} (Fresh Start)", self.name);
        next.transactions.clear();
        next.register_meta.clear();
        next.allocations.clear();
        next.overspending_rules.clear();
        next.default_overspending_rule = OverspendingRule::AvailableToBudget;
        for account in &self.accounts {
            let balance = self.balance(&account.id, None, false);
            let category = if account.on_budget
                && (balance < 0
                    || (balance == 0
                        && matches!(
                            account.account_type.as_str(),
                            "credit" | "line_of_credit" | "mortgage" | "liability"
                        ))) {
                Some(next.create_initial_debt_category(
                    &account.id,
                    &account.name,
                    &current_month(),
                ))
            } else {
                None
            };
            if balance == 0 {
                continue;
            }
            let (base_amount, snapshot) =
                self.to_base(balance, &account.currency, &current_month())?;
            next.transactions.push(Transaction {
                check_number: None,
                flag: None,
                id: id(),
                account: account.id.clone(),
                date: today(),
                payee: "Starting Balance".into(),
                memo: String::new(),
                amount: balance,
                base_amount,
                snapshot,
                income_month: None,
                category,
                cleared: true,
                reconciled: false,
                transfer: None,
                splits: vec![],
            });
        }
        Ok(next)
    }
    pub fn new(base: &str) -> Self {
        let groups = [
            (
                "Monthly Bills",
                vec!["Rent/Mortgage", "Electricity", "Internet", "Phone"],
            ),
            (
                "Everyday Expenses",
                vec![
                    "Groceries",
                    "Restaurants",
                    "Transportation",
                    "Medical",
                    "Clothing",
                    "Household Goods",
                ],
            ),
            (
                "Rainy Day Funds",
                vec!["Emergency Fund", "Home Maintenance", "Insurance"],
            ),
            ("Savings Goals", vec!["Vacation", "Major Purchases"]),
            ("Debt", vec!["Loan Payment"]),
        ];
        Self {
            version: 1,
            name: "My Budget".into(),
            base: base.into(),
            accounts: vec![],
            categories: groups
                .into_iter()
                .flat_map(|(g, ns)| {
                    ns.into_iter().map(move |n| Category {
                        id: id(),
                        group: g.into(),
                        name: n.into(),
                        hidden: false,
                    })
                })
                .collect(),
            category_groups: vec![],
            transactions: vec![],
            allocations: BTreeMap::new(),
            default_overspending_rule: OverspendingRule::AvailableToBudget,
            overspending_rules: BTreeMap::new(),
            snapshots: vec![],
            scheduled: vec![],
            payee_rules: BTreeMap::new(),
            notes: BTreeMap::new(),
            register_meta: BTreeMap::new(),
        }
    }
}
