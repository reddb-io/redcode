//! 1:1 port of `packages/app/src/shell/titlebar/tab-order.ts`.

use std::collections::HashSet;

pub fn adjacent_tab_key(order: &[String], current: Option<&str>, offset: isize) -> Option<String> {
    let current = current.filter(|s| !s.is_empty())?;
    if order.is_empty() {
        return None;
    }
    let index = order.iter().position(|key| key == current)? as isize;
    let len = order.len() as isize;
    let next = (index + offset).rem_euclid(len) as usize;
    order.get(next).cloned()
}

pub fn merge_visible_tab_order(all: &[String], current: &[String], next: &[String]) -> Vec<String> {
    let visible: HashSet<&str> = current.iter().map(String::as_str).collect();
    let mut reordered = next.iter();

    all.iter()
        .map(|key| {
            if visible.contains(key.as_str()) {
                reordered.next().cloned().unwrap_or_else(|| key.clone())
            } else {
                key.clone()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn merges_reordered_visible_tabs_around_hidden_tabs() {
        assert_eq!(
            merge_visible_tab_order(
                &s(&["a", "hidden", "b", "c"]),
                &s(&["a", "b", "c"]),
                &s(&["c", "a", "b"]),
            ),
            s(&["c", "hidden", "a", "b"]),
        );
    }

    #[test]
    fn adjacent_tab_key_wraps_in_both_directions() {
        let order = s(&["a", "b", "c"]);
        assert_eq!(adjacent_tab_key(&order, Some("a"), -1), Some("c".into()));
        assert_eq!(adjacent_tab_key(&order, Some("c"), 1), Some("a".into()));
        assert_eq!(adjacent_tab_key(&order, Some("missing"), 1), None);
        assert_eq!(adjacent_tab_key(&order, None, 1), None);
    }
}
