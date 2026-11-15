use super::*;

impl App {
    pub(in crate::ui) fn chrome_screen(&mut self, ctx: &egui::Context) {
        let mut c = std::mem::take(&mut self.chrome);
        let Some(screen) = c.screen else {
            self.chrome = c;
            return;
        };
        egui::CentralPanel::default().frame(Frame::new().fill(TEAL)).show(ctx, |ui| {
            crate::palette::paint_fabric(ui.painter(), &self.fabric, ui.max_rect());
            ui.visuals_mut().override_text_color = Some(Color32::WHITE);
            let height: f32 = if screen == Screen::Preferences { 490. } else if screen == Screen::Open { 295. } else if screen == Screen::New { 510. } else { 430. };
            let available = ui.max_rect();
            let form = egui::Rect::from_center_size(available.center(), Vec2::new(650., height.min(available.height() - 30.)));
            ui.scope_builder(egui::UiBuilder::new().max_rect(form), |ui| {
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(Vec2::new(200., height), Layout::top_down(Align::RIGHT), |ui| {
                        let title = match screen { Screen::Preferences => "Settings", Screen::Properties => "Budget\nProperties", Screen::New => "Budget\nSetup", Screen::Open => "Open\nBudget" };
                        ui.l_label(RichText::new(title).font(crate::palette::bold(30.)).color(Color32::WHITE));
                    });
                    ui.add_space(18.);
                    ui.allocate_ui_with_layout(Vec2::new(420., height), Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(7., 6.);
                        match screen {
                            Screen::Preferences => {
                                section(ui, "Startup", |ui| { if ui.l_checkbox(&mut self.preferences.open_recent, "On startup, open the most recently accessed budget.").changed() { self.save_preferences(); } });
                                section(ui, "Cloud Sync: Deactivated", |ui| {
                                    ui.l_label("Your budget is saved on this Mac. Dropbox and mobile sync are not connected.");
                                    ui.add_enabled_ui(false, |ui| { classic::button(ui, "Activate Cloud Sync"); });
                                });
                                section(ui, "Local Budget Folder", |ui| {
                                    let mut path = self.store.path.parent().unwrap_or(Path::new(".")).display().to_string();
                                    ui.add(egui::TextEdit::singleline(&mut path).desired_width(400.).interactive(false).text_color(INK));
                                    if classic::button(ui, if cfg!(target_os = "macos") { "Show in Finder" } else { "Show Budget Folder" }).clicked() && let Err(error) = crate::desktop::reveal_budget(&self.store.path) { c.error = error; }
                                });
                                if classic::large_button(ui, "Done", Vec2::new(160., 46.), true).clicked() { c.screen = None; }
                            }
                            Screen::Open => {
                                ui.l_label(RichText::new("Choose a BudgetTinker budget").size(17.));
                                ui.l_label("Open a SQLite budget file or restore a JSON backup.");
                                ui.add_space(14.);
                                if classic::large_button(ui, "Open a budget", Vec2::new(400., 46.), true).clicked()
                                    && let Some(path) = self.choose_file(false, "budgettinker", ctx) {
                                        match self.switch_budget(Path::new(&path), None) { Ok(()) => c.screen = None, Err(e) => c.error = e }
                                }
                                if classic::large_button(ui, "Restore a JSON backup", Vec2::new(400., 46.), false).clicked() { c.screen = None; self.open(DialogKind::Restore); }
                                if classic::large_button(ui, "Import Legacy Budget…", Vec2::new(400., 46.), false).clicked() { c.screen = None; self.open(DialogKind::ImportLegacyBudget); }
                                if classic::button(ui, "Cancel").clicked() { c.screen = None; }
                            }
                            Screen::Properties | Screen::New => {
                                section(ui, "Budget Name:", |ui| { ui.add(egui::TextEdit::singleline(&mut c.name).font(FontId::proportional(18.)).margin(9).text_color(INK).desired_width(400.)); });
                                section(ui, "Budget Storage", |ui| {
                                    ui.l_label("Your budget is saved automatically on this Mac.");
                                    ui.l_label("No, leave it local");
                                });
                                section(ui, "Currency & Date Formats:", |ui| {
                                    egui::Grid::new("budget_formats").spacing([12., 8.]).show(ui, |ui| {
                                        ui.l_label("Currency:");
                                        ui.add_enabled_ui(screen == Screen::New || (self.b.accounts.is_empty() && self.b.snapshots.is_empty() && self.b.allocations.is_empty()), |ui| { ui.visuals_mut().override_text_color = Some(INK); currency_combo(ui, "property_currency", &mut c.currency); });
                                        ui.end_row();
                                        ui.l_label("Number Format:"); ui.label(format!("{}9,876.54", match c.currency.as_str() { "EUR" => "€", "USD" => "$", "GBP" => "£", _ => "" })); ui.end_row();
                                        ui.l_label("Date Format:"); ui.label(today()); ui.end_row();
                                    });
                                });
                                ui.horizontal(|ui| {
                                    if classic::large_button(ui, "Cancel", Vec2::new(130., 46.), false).clicked() { c.screen = None; }
                                    if classic::large_button(ui, if screen == Screen::New { "Create Budget" } else { "Save Changes" }, Vec2::new(192., 46.), true).clicked() {
                                        let mut canceled = false;
                                        let result = if c.name.trim().is_empty() { Err("Enter a budget name".into()) }
                                        else if screen == Screen::New {
                                            if let Some(path) = self.choose_file(true, "budgettinker", ctx) {
                                                let mut b = Budget::new(&c.currency); b.name = c.name.trim().into();
                                                self.switch_budget(Path::new(&path), Some(b))
                                            } else { canceled = true; Ok(()) }
                                        } else {
                                            let mut b = self.b.clone(); b.name = c.name.trim().into(); b.base = c.currency.clone(); self.commit(b)
                                        };
                                        match result { Ok(()) if !canceled => c.screen = None, Ok(()) => {}, Err(e) => c.error = e }
                                    }
                                });
                            }
                        }
                        let error = if !c.error.is_empty() { &c.error } else if self.is_error { &self.notice } else { "" };
                        if !error.is_empty() { ui.l_label(RichText::new(error).color(Color32::from_rgb(255, 233, 131))); }
                    });
                });
            });
        });
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            c.screen = None;
        }
        c.versions_dirty |= self.chrome.versions_dirty;
        self.chrome = c;
    }
}
