use eframe::egui::{self, Align, Color32, FontId, Pos2, Response, Ui, WidgetText};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Ru,
}
impl Language {
    pub fn install(self, ctx: &egui::Context) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("language"), self));
    }
    pub fn current(ctx: &egui::Context) -> Self {
        ctx.data(|d| d.get_temp(egui::Id::new("language")).unwrap_or_default())
    }
    /// Interface text is English at the source. The only mapping left is for text that
    /// budgets created before the English migration still store: default category and
    /// group names, generated payees and the default budget and account names.
    pub fn translate(self, source: &str) -> String {
        if source == budgettinker::credit::INITIAL_DEBT_GROUP {
            return "Starting Debt".into();
        }
        if !source
            .chars()
            .any(|c| ('А'..='я').contains(&c) || c == 'ё' || c == 'Ё')
        {
            return source.into();
        }
        let dictionary = DICTIONARY.get_or_init(|| {
            serde_json::from_str(include_str!("../locales/stored-text.json"))
                .expect("valid stored-text catalogue")
        });
        if let Some(text) = dictionary.get(source) {
            return text.clone();
        }
        for (pattern, english) in dictionary.iter().filter(|(p, _)| p.contains('{')) {
            if let Some(values) = capture(pattern, source) {
                let mut result = english.clone();
                for (key, value) in values {
                    result = result.replacen(&key, &self.translate(&value), 1);
                }
                return result;
            }
        }
        source.into()
    }
}
static DICTIONARY: OnceLock<BTreeMap<String, String>> = OnceLock::new();
fn capture(pattern: &str, source: &str) -> Option<Vec<(String, String)>> {
    let mut pattern = pattern;
    let mut source = source;
    let mut values = vec![];
    while let Some(open) = pattern.find('{') {
        source = source.strip_prefix(&pattern[..open])?;
        let close = pattern[open..].find('}')? + open;
        let token = &pattern[open..=close];
        let tail = &pattern[close + 1..];
        let literal_end = tail.find('{').unwrap_or(tail.len());
        let literal = &tail[..literal_end];
        let end = if literal.is_empty() {
            source.len()
        } else {
            source.find(literal)?
        };
        values.push((token.into(), source[..end].into()));
        source = &source[end..];
        pattern = tail;
    }
    (source == pattern).then_some(values)
}
pub fn tr(ctx: &egui::Context, text: impl AsRef<str>) -> String {
    Language::current(ctx).translate(text.as_ref())
}
pub fn tr_language(language: Language, text: &str) -> String {
    language.translate(text)
}
pub fn widget(ui: &Ui, text: impl Into<WidgetText>) -> WidgetText {
    let text = text.into();
    let translated = tr(ui.ctx(), text.text());
    if translated == text.text() {
        return text;
    }
    match text {
        WidgetText::RichText(rich) => {
            let job = WidgetText::RichText(rich).into_layout_job(
                ui.style(),
                egui::FontSelection::Default,
                Align::Center,
            );
            let mut job = Arc::unwrap_or_clone(job);
            job.text = translated;
            for section in &mut job.sections {
                section.byte_range = 0..job.text.len();
            }
            WidgetText::LayoutJob(Arc::new(job))
        }
        _ => translated.into(),
    }
}
pub trait LocalizedUi {
    fn l_label(&mut self, text: impl Into<WidgetText>) -> Response;
    fn l_strong(&mut self, text: impl Into<WidgetText>) -> Response;
    fn l_checkbox(&mut self, value: &mut bool, text: impl Into<WidgetText>) -> Response;
    fn l_selectable_value<T: PartialEq>(
        &mut self,
        current: &mut T,
        value: T,
        text: impl Into<WidgetText>,
    ) -> Response;
}
impl LocalizedUi for Ui {
    fn l_label(&mut self, text: impl Into<WidgetText>) -> Response {
        self.label(widget(self, text))
    }
    fn l_strong(&mut self, text: impl Into<WidgetText>) -> Response {
        self.label(widget(self, text).strong())
    }
    fn l_checkbox(&mut self, value: &mut bool, text: impl Into<WidgetText>) -> Response {
        self.checkbox(value, widget(self, text))
    }
    fn l_selectable_value<T: PartialEq>(
        &mut self,
        current: &mut T,
        value: T,
        text: impl Into<WidgetText>,
    ) -> Response {
        self.selectable_value(current, value, widget(self, text))
    }
}
pub trait LocalizedPainter {
    fn l_text(
        &self,
        pos: Pos2,
        anchor: egui::Align2,
        text: impl ToString,
        font: FontId,
        color: Color32,
    ) -> egui::Rect;
}
impl LocalizedPainter for egui::Painter {
    fn l_text(
        &self,
        pos: Pos2,
        anchor: egui::Align2,
        text: impl ToString,
        font: FontId,
        color: Color32,
    ) -> egui::Rect {
        self.text(pos, anchor, tr(self.ctx(), text.to_string()), font, color)
    }
}
pub trait LocalizedResponse {
    fn l_on_hover_text(self, text: impl Into<WidgetText>) -> Self;
}
impl LocalizedResponse for Response {
    fn l_on_hover_text(self, text: impl Into<WidgetText>) -> Self {
        let text = text.into();
        let translated = tr(&self.ctx, text.text());
        self.on_hover_text(translated)
    }
}
pub fn number(value: i64, currency: &str) -> String {
    let raw = budgettinker::model::plain(value, currency);
    let (whole, decimal) = raw
        .split_once('.')
        .map_or((raw.as_str(), None), |(a, b)| (a, Some(b)));
    let (sign, digits) = whole.strip_prefix('-').map_or(("", whole), |v| ("-", v));
    let mut result = sign.to_owned();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            result.push(',');
        }
        result.push(c);
    }
    if let Some(decimal) = decimal {
        result.push('.');
        result.push_str(decimal);
    }
    result
}
pub fn money(value: i64, currency: &str) -> String {
    let symbol = match currency {
        "EUR" => "€",
        "USD" => "$",
        "GBP" => "£",
        "JPY" => "¥",
        "RUB" => "₽",
        _ => return format!("{} {currency}", number(value, currency)),
    };
    let number = number(value, currency);
    if let Some(n) = number.strip_prefix('-') {
        format!("-{symbol}{n}")
    } else {
        format!("{symbol}{number}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn english_source_text_passes_through_unchanged() {
        for text in ["Budget", "All amounts in EUR", "Row 2: Account not found"] {
            assert_eq!(Language::En.translate(text), text);
            assert_eq!(Language::Ru.translate(text), text);
        }
    }
    #[test]
    fn text_stored_by_older_budgets_is_shown_in_english() {
        for (stored, shown) in [
            ("Начальный остаток", "Starting Balance"),
            ("Корректировка остатка", "Balance Adjustment"),
            ("Повседневные расходы", "Everyday Expenses"),
            ("Аренда / ипотека", "Rent/Mortgage"),
            ("Мой бюджет", "My Budget"),
            ("Перевод → Наличные", "Transfer → Наличные"),
            ("Перевод ← Checking", "Transfer ← Checking"),
        ] {
            assert_eq!(Language::En.translate(stored), shown);
        }
    }
    #[test]
    fn preserves_unknown_account_names_and_currency_values() {
        assert_eq!(Language::En.translate("Мой личный счёт"), "Мой личный счёт");
        assert_eq!(Language::En.translate("test USD"), "test USD");
        assert_eq!(
            Language::En.translate("Моя категория пользователя"),
            "Моя категория пользователя"
        );
    }

    #[test]
    fn formatting_never_changes_stored_minor_units() {
        assert_eq!(number(123456789, "EUR"), "1,234,567.89");
        assert_eq!(money(-123456, "USD"), "-$1,234.56");
        assert_eq!(number(123456, "JPY"), "123,456");
    }
}
