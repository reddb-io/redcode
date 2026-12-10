//! 1:1 port of `packages/gui-extensions/src/terminal/title.ts`.

const TEMPLATE: &str = "Terminal {{number}}";

const NUMBERED: [&str; 8] = [
    TEMPLATE,
    "محطة طرفية {{number}}",
    "Терминал {{number}}",
    "ターミナル {{number}}",
    "터미널 {{number}}",
    "เทอร์มินัล {{number}}",
    "终端 {{number}}",
    "終端機 {{number}}",
];

pub fn default_title(number: usize) -> String {
    TEMPLATE.replace("{{number}}", &number.to_string())
}

pub fn is_default_title(title: &str, number: usize) -> bool {
    let num = number.to_string();
    NUMBERED
        .iter()
        .any(|text| title == text.replace("{{number}}", &num))
}

pub fn title_number(title: &str, max: usize) -> Option<usize> {
    (1..=max).find(|&number| is_default_title(title, number))
}

pub fn terminal_tab_label<F>(title: Option<&str>, title_number: Option<f64>, mut t: F) -> String
where
    F: FnMut(&str, Option<usize>) -> String,
{
    let title = title.unwrap_or("");
    let number = title_number.unwrap_or(0.0);
    let is_default =
        number.is_finite() && number > 0.0 && is_default_title(title, number as usize);

    if !title.is_empty() && !is_default {
        return title.to_string();
    }

    if number.is_finite() && number > 0.0 {
        return t("title.numbered", Some(number as usize));
    }

    if !title.is_empty() {
        return title.to_string();
    }

    t("tab.title", None)
}
