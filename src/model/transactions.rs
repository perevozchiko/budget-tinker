use super::*;

impl Budget {
    pub fn prepare_transaction(&self, t: Transaction) -> Result<Transaction> {
        self.prepare_transaction_inner(t, false)
    }
    pub fn prepare_scheduled_transaction(&self, t: Transaction) -> Result<Transaction> {
        self.prepare_transaction_inner(t, true)
    }
    pub(super) fn prepare_transaction_inner(
        &self,
        mut t: Transaction,
        scheduled: bool,
    ) -> Result<Transaction> {
        if !valid_date(&t.date) {
            return Err("Use date format YYYY-MM-DD".into());
        }
        t.validate_income_month()?;
        if t.amount.unsigned_abs() > 100_000_000_000_000 {
            return Err("The transaction amount exceeds the limit".into());
        }
        if !scheduled && t.date > today() {
            return Err("Use a scheduled transaction for a future date".into());
        }
        let a = self.account(&t.account)?;
        if a.closed {
            return Err("Account is closed".into());
        }
        if t.transfer.is_some() {
            return Err("Use the transfer form for transfers".into());
        }
        if let Some(c) = &t.category
            && !self.categories.iter().any(|x| x.id == *c)
        {
            return Err("Category not found".into());
        }
        self.validate_splits(&t)?;
        if scheduled {
            t.cleared = false;
            t.base_amount = 0;
            t.snapshot = None;
            return Ok(t);
        }
        if let Some(old) = self.transactions.iter().find(|old| old.id == t.id) {
            if old.reconciled {
                return Err("Reconciled transactions cannot be edited".into());
            }
            if old.amount == t.amount
                && old.date[..7] == t.date[..7]
                && old.account == t.account
                && (t.amount != 0
                    || old.splits.iter().any(|s| s.amount != 0)
                        == t.splits.iter().any(|s| s.amount != 0))
            {
                t.base_amount = old.base_amount;
                t.snapshot = old.snapshot.clone();
                return Ok(t);
            }
        }
        (t.base_amount, t.snapshot) = self.transaction_value(&t)?;
        Ok(t)
    }
    pub fn put_transaction(&mut self, t: Transaction) -> Result<()> {
        let t = self.prepare_transaction(t)?;
        let old = self.transactions.iter().find(|x| x.id == t.id).cloned();
        if t.has_transfers() || old.as_ref().is_some_and(|t| t.has_transfers()) {
            let mut next = self.clone();
            next.sync_split_peers(old.as_ref(), &t)?;
            let tid = t.id.clone();
            let date = t.date.clone();
            if let Some(row) = next.transactions.iter_mut().find(|x| x.id == t.id) {
                *row = t;
            } else {
                next.transactions.push(t);
            }
            next.sync_component_date(&tid, &date, false)?;
            crate::store::validate(&next)?;
            *self = next;
        } else if let Some(row) = self.transactions.iter_mut().find(|x| x.id == t.id) {
            *row = t;
        } else {
            self.transactions.push(t);
        }
        Ok(())
    }
    pub fn transfer(
        &mut self,
        from: &str,
        to: &str,
        out: i64,
        incoming: i64,
        date: &str,
        memo: &str,
    ) -> Result<()> {
        if from == to || out <= 0 || incoming <= 0 || !valid_date(date) || date > today().as_str() {
            return Err("Check the accounts, date, and positive transfer amounts".into());
        }
        let a = self.account(from)?.clone();
        let b = self.account(to)?.clone();
        if a.closed || b.closed {
            return Err("Account is closed".into());
        }
        if a.currency == b.currency && out != incoming {
            return Err("Same-currency transfer amounts must match".into());
        }
        let (out_base, out_snap) = self.to_base(-out, &a.currency, &date[..7])?;
        let (in_base, in_snap) = self.to_base(incoming, &b.currency, &date[..7])?;
        let link = id();
        for (account, amount, base_amount, snapshot, payee) in [
            (
                a.id,
                -out,
                out_base,
                out_snap,
                format!("Transfer → {}", b.name),
            ),
            (
                b.id,
                incoming,
                in_base,
                in_snap,
                format!("Transfer ← {}", a.name),
            ),
        ] {
            self.transactions.push(Transaction {
                check_number: None,
                flag: None,
                id: id(),
                account,
                date: date.into(),
                payee,
                memo: memo.into(),
                amount,
                base_amount,
                snapshot,
                income_month: None,
                category: None,
                cleared: false,
                reconciled: false,
                transfer: Some(link.clone()),
                splits: vec![],
            });
        }
        Ok(())
    }
    pub fn delete_transaction(&mut self, tid: &str) -> Result<()> {
        let t = self
            .transactions
            .iter()
            .find(|t| t.id == tid)
            .ok_or("Transaction not found")?
            .clone();
        if t.reconciled {
            return Err("Reconciled transaction cannot be deleted".into());
        }
        let mut next = self.clone();
        for link in t.transfer_links() {
            next.remove_transfer_peer(link, tid, false)?;
        }
        next.transactions.retain(|t| t.id != tid);
        next.register_meta
            .retain(|id, _| next.transactions.iter().any(|t| &t.id == id));
        crate::store::validate(&next)?;
        *self = next;
        Ok(())
    }
}
