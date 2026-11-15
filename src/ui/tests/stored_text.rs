use super::*;

/// Budgets created before the English source migration store Russian default names.
/// They must stay untouched on disk and still be drawn in English.
#[test]
fn budget_with_older_stored_default_names_renders_in_english() {
    let root = std::env::temp_dir().join(format!("stored-text-ui-{}", id()));
    let mut b = Budget::new("EUR");
    b.add_account("Checking", "EUR", true, 100_000, "2026-01-01")
        .unwrap();
    for (category, (group, name)) in b.categories.iter_mut().zip([
        ("Ежемесячные счета", "Аренда / ипотека"),
        ("Ежемесячные счета", "Электричество"),
    ]) {
        assert_eq!(category.group, "Monthly Bills");
        category.group = group.into();
        category.name = name.into();
    }
    for group in &mut b.category_groups {
        if group.name == "Monthly Bills" {
            group.name = "Ежемесячные счета".into();
        }
    }
    b.transactions[0].payee = "Начальный остаток".into();
    let stored = serde_json::to_value(&b).unwrap();
    let ctx = egui::Context::default();
    let mut store = Store::open(&root.join("budget.sqlite3")).unwrap();
    store.save(&b).unwrap();
    let mut app = App::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        store,
        b,
        false,
    );
    app.month = "2026-01".into();
    let output = ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1440., 900.),
            )),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.budget(ui));
        },
    );
    let texts: Vec<String> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    for expected in ["Monthly Bills", "Rent/Mortgage", "Electricity", "Groceries"] {
        assert!(texts.iter().any(|t| t == expected), "missing {expected}");
    }
    assert!(
        !texts
            .iter()
            .any(|t| t.chars().any(|c| ('А'..='я').contains(&c))),
        "untranslated text: {texts:?}"
    );
    assert_eq!(serde_json::to_value(&app.b).unwrap(), stored);
    assert_eq!(
        serde_json::to_value(app.store.load().unwrap().unwrap()).unwrap(),
        stored
    );
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}
