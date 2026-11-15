use super::*;

impl App {
    pub(in crate::ui) fn chrome_dialog(&mut self, ctx: &egui::Context) {
        let mut c = std::mem::take(&mut self.chrome);
        let Some(overlay) = c.overlay.clone() else {
            self.chrome = c;
            return;
        };
        let width = if matches!(overlay, Overlay::Payees) {
            720.
        } else if matches!(overlay, Overlay::Wifi) {
            464.
        } else {
            575.
        };
        let title = match &overlay {
            Overlay::Export => "Export",
            Overlay::Fresh => "Make a Fresh Start",
            Overlay::Wifi => "Wi-Fi Sync with Mobile Device",
            Overlay::Payees => "Payee Settings",
            Overlay::About => "About BudgetTinker",
            Overlay::Diagnostics => "Diagnostics Mode",
            Overlay::Technical => "Technical Information",
            Overlay::Help(_) => "BudgetTinker Help",
            Overlay::SavedVersion => "Version Saved",
            Overlay::LoadVersion(_) => "Load Another Version",
        };
        let mut close = false;
        let response = modal(ctx, "chrome_dialog").show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            header(ui, title, width);
            body(ui, width, |ui| {
                ui.spacing_mut().item_spacing.y = 8.;
                match &overlay {
                    Overlay::Export => {
                        ui.l_label("Choose how you would like to export your data:");
                        ui.add_space(14.);
                        for (kind, label, description) in [
                            ("csv", "Export to CSV", "Transactions from all accounts. Open in Excel or other spreadsheet programs."),
                            ("qif", "Export to QIF", "Export transactions for use in other financial programs."),
                            ("budget", "Export Budget to CSV", "Monthly category budgets, outflows and balances."),
                        ] {
                            let (r, hit) = ui.allocate_exact_size(Vec2::new(width - 56., 78.), egui::Sense::click());
                            classic::gradient(ui.painter(), r, 4., Color32::WHITE, Color32::from_gray(233));
                            ui.painter().rect_stroke(r.shrink(0.5), 4., Stroke::new(if hit.hovered() { 1.5_f32 } else { 1_f32 }, if hit.hovered() { Color32::from_rgb(0, 174, 238) } else { classic::BORDER }), egui::StrokeKind::Inside);
                            ui.painter().text(r.min + Vec2::new(15., 13.), egui::Align2::LEFT_TOP, i18n::tr(ctx, label), crate::palette::bold(16.), INK);
                            let description = ui.painter().layout(i18n::tr(ctx, description), FontId::proportional(12.), INK, r.width() - 30.);
                            ui.painter().galley(r.min + Vec2::new(15., 36.), description, INK);
                            if hit.clicked() && let Some(path) = self.choose_file(true, if kind == "qif" { "qif" } else { "csv" }, ctx) {
                                let result = match kind { "qif" => store::export_qif(&self.b, Path::new(&path)), "budget" => store::export_budget_csv(&self.b, Path::new(&path)), _ => store::export_csv(&self.b, Path::new(&path)) };
                                match result { Ok(()) => close = true, Err(e) => c.error = e }
                            }
                            ui.add_space(10.);
                        }
                    }
                    Overlay::Fresh => {
                        ui.l_label(RichText::new("Make a fresh start with your budget").font(crate::palette::bold(17.)).color(GREEN));
                        ui.l_label("Keep your accounts, current balances, categories and scheduled transactions in a new budget. Start transaction history and budgeting afresh.");
                        ui.add_space(12.);
                        ui.l_label(RichText::new("Your original budget will be kept in its own file.").strong());
                    }
                    Overlay::Wifi => {
                        ui.l_label("Step 1: Connect your mobile device to the same Wi-Fi network.");
                        ui.l_label("Step 2: Open the Sync screen on your mobile device.");
                        ui.add_space(15.);
                        ui.l_label("Sync with mobile apps is not yet implemented.");
                        ui.add_space(20.);
                        ui.l_label("Mobile Device IP Address:");
                        ui.add_enabled(false, egui::TextEdit::singleline(&mut c.payee).desired_width(400.).margin(8));
                        ui.add_space(8.); ui.l_label("Mobile Device Passcode:");
                        ui.add_enabled(false, egui::TextEdit::singleline(&mut c.renamed_payee).password(true).desired_width(400.).margin(8));
                    }
                    Overlay::Payees => self.payee_settings(ui, &mut c),
                    Overlay::About => {
                        ui.horizontal_top(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(64.), egui::Sense::hover());
                            crate::icons::draw(ui.painter(), r.shrink(10.), 0, crate::palette::LIME);
                            ui.vertical(|ui| {
                                ui.l_label(RichText::new("BudgetTinker").font(crate::palette::bold(18.)).color(GREEN));
                                ui.l_label(format!(
                                    "Version: {} - {}",
                                    env!("CARGO_PKG_VERSION"),
                                    env!("BUDGETTINKER_GIT_SHA"),
                                ));
                                ui.l_label("Local desktop budgeting.");
                                ui.add_space(12.);
                                ui.l_label("Local envelope budgeting, built with Rust and egui.");
                            });
                        });
                    }
                    Overlay::Diagnostics => {
                        ui.l_label("Diagnostics show the budget location, app version and local storage status. No data is sent anywhere.");
                        if ui.l_checkbox(&mut self.preferences.diagnostics, "Enable Diagnostics Mode").changed() { self.save_preferences(); }
                    }
                    Overlay::Technical => {
                        ui.l_label(format!("BudgetTinker {} - {} · {} / {}", env!("CARGO_PKG_VERSION"), env!("BUDGETTINKER_GIT_SHA"), std::env::consts::OS, std::env::consts::ARCH));
                        ui.l_label(format!("Accounts: {} · Categories: {} · Transactions: {}", self.b.accounts.len(), self.b.categories.len(), self.b.transactions.len()));
                        ui.l_label("Storage: SQLite · automatic saving · 100 versions");
                        ui.label(self.store.path.display().to_string());
                        if classic::button(ui, "Copy Information").clicked() { ctx.copy_text(format!("BudgetTinker {} - {}\n{} / {}\n{}", env!("CARGO_PKG_VERSION"), env!("BUDGETTINKER_GIT_SHA"), std::env::consts::OS, std::env::consts::ARCH, self.store.path.display())); }
                    }
                    Overlay::Help(topic) => {
                        let (heading, content) = match topic.as_str() {
                            "privacy" => ("Privacy", "Your budget and backups are stored locally. Transactions, account names and categories are not sent to a server."),
                            "release_notes" => ("Release Notes", "Native macOS menus; budget setup and properties; saved versions; transaction and budget exports; payee settings; classic desktop controls."),
                            "credit_basics" | "credit_payments" => ("Credit Cards in BudgetTinker", "Add the card as a budget account with a negative starting balance. Starting Debt holds that old debt and carries its negative balance forward. Budget money to that category to reduce the old debt.\n\nBudget new purchases and interest in their spending categories. Record a payment as a transfer from Checking to the card; it does not create another expense or reduce the old-debt category a second time. A categorized refund restores money to its original category, even after a payment.\n\nThe card balance includes new purchases and payments, so it can differ from the Starting Debt category balance. Existing accounts are preserved; their starting balances are not recategorized automatically."),
                            _ => ("Getting Started", "1. Add accounts and starting balances.\n\n2. Assign money to categories in the Budgeted column. Click an amount to edit it. Enter or Tab moves to the next category.\n\n3. Record income, expenses and transfers in the register. Income without a category increases Available to Budget.\n\n4. Reconcile cleared transactions with bank statements.\n\n5. Review reports and save backups from the File menu."),
                        };
                        let heading = if topic == "release_notes" {
                            format!("{heading} {}", env!("CARGO_PKG_VERSION"))
                        } else {
                            heading.to_owned()
                        };
                        ui.l_label(RichText::new(heading).font(crate::palette::bold(18.)).color(GREEN));
                        ui.add_space(10.); ui.l_label(content);
                    }
                    Overlay::SavedVersion => { ui.l_label("Your budget version has been saved. Open it from File → Load Another Version."); }
                    Overlay::LoadVersion(_) => { ui.l_label("Load the selected budget version? The current state will be kept in version history. You can undo this from Edit → Undo."); }
                }
                let error = if !c.error.is_empty() { &c.error } else if self.is_error { &self.notice } else { "" };
                if !error.is_empty() { ui.l_label(RichText::new(error).color(RED)); }
            });
            footer(ui, width, |ui| {
                match overlay {
                    Overlay::Fresh => if classic::button(ui, "Make a Fresh Start").clicked()
                        && let Some(path) = self.choose_file(true, "budgettinker", ctx) {
                        let result = self.b.fresh_start().and_then(|budget| self.switch_budget(Path::new(&path), Some(budget)));
                        match result { Ok(()) => { close = true; c.screen = None; }, Err(e) => c.error = e }
                    },
                    Overlay::LoadVersion(id) => if classic::button(ui, "Load Version").clicked() {
                        match self.store.version(id).and_then(|b| self.commit(b)) { Ok(()) => close = true, Err(e) => c.error = e }
                    },
                    Overlay::Wifi => { ui.add_enabled(false, classic::Button::new("Sync Now")); }
                    _ => {}
                }
                if classic::button(ui, if matches!(overlay, Overlay::Fresh | Overlay::Export | Overlay::LoadVersion(_) | Overlay::Wifi) { "Cancel" } else { "Close" }).clicked() { close = true; }
            });
        });
        if close || response.should_close() {
            c.overlay = None;
            c.error.clear();
        }
        c.versions_dirty |= self.chrome.versions_dirty;
        self.chrome = c;
    }
}
