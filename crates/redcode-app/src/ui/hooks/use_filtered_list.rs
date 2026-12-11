//! 1:1 port of `packages/ui/src/hooks/use-filtered-list.tsx`.
//!
//! Pure headless filtered/grouped/keyboard-navigable list hook mirroring
//! `fuzzysort` + `remeda` grouping + `solid-list` active-key navigation.

use std::cmp::Ordering;
use std::sync::Arc;

pub type FilteredListItemsFn<T> = Arc<dyn Fn(&str) -> Vec<T> + Send + Sync>;
pub type FilteredListKeyFn<T> = Arc<dyn Fn(&T) -> String + Send + Sync>;
pub type FilteredListGroupByFn<T> = Arc<dyn Fn(&T) -> String + Send + Sync>;
pub type FilteredListSortByFn<T> = Arc<dyn Fn(&T, &T) -> Ordering + Send + Sync>;
pub type FilteredListSortGroupsByFn<T> =
    Arc<dyn Fn(&FilteredListGroup<T>, &FilteredListGroup<T>) -> Ordering + Send + Sync>;
pub type FilteredListSkipFilterFn<T> = Arc<dyn Fn(&T) -> bool + Send + Sync>;
pub type FilteredListOnSelectFn<T> = Arc<dyn Fn(Option<&T>, usize) + Send + Sync>;
pub type FilteredListFieldGetter<T> = Arc<dyn Fn(&T, &str) -> Option<String> + Send + Sync>;

#[derive(Clone)]
pub enum FilteredListItems<T> {
    Static(Vec<T>),
    Dynamic(FilteredListItemsFn<T>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilteredListGroup<T> {
    pub category: String,
    pub items: Vec<T>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FilteredListKeyEvent<'a> {
    pub key: &'a str,
    pub is_composing: bool,
    pub ctrl_key: bool,
    pub meta_key: bool,
    pub alt_key: bool,
    pub shift_key: bool,
}

#[derive(Clone)]
pub struct FilteredListProps<T> {
    pub items: FilteredListItems<T>,
    pub key: FilteredListKeyFn<T>,
    pub filter_keys: Option<Vec<String>>,
    /// Optional property reader used alongside `filter_keys` (in place of JS dynamic property lookup).
    /// When omitted, `key(item)` is matched.
    pub field_getter: Option<FilteredListFieldGetter<T>>,
    pub current: Option<T>,
    pub group_by: Option<FilteredListGroupByFn<T>>,
    pub sort_by: Option<FilteredListSortByFn<T>>,
    pub sort_groups_by: Option<FilteredListSortGroupsByFn<T>>,
    pub skip_filter: Option<FilteredListSkipFilterFn<T>>,
    pub on_select: Option<FilteredListOnSelectFn<T>>,
    pub no_initial_selection: bool,
}

pub struct FilteredList<T> {
    props: FilteredListProps<T>,
    filter: String,
    grouped: Vec<FilteredListGroup<T>>,
    flat: Vec<T>,
    active: String,
}

impl<T: Clone> FilteredList<T> {
    pub fn new(props: FilteredListProps<T>) -> Self {
        let mut list = Self {
            props,
            filter: String::new(),
            grouped: Vec::new(),
            flat: Vec::new(),
            active: String::new(),
        };
        list.recompute_groups();
        list.active = list.initial_active();
        list
    }

    pub fn grouped(&self) -> &[FilteredListGroup<T>] {
        &self.grouped
    }

    pub fn filter(&self) -> &str {
        &self.filter
    }

    pub fn flat(&self) -> &[T] {
        &self.flat
    }

    pub fn active(&self) -> &str {
        &self.active
    }

    pub fn set_active(&mut self, value: impl Into<String>) {
        self.active = value.into();
    }

    pub fn reset(&mut self) {
        if self.props.no_initial_selection {
            self.active.clear();
            return;
        }

        if let Some(first) = self.flat.first() {
            self.active = (self.props.key)(first);
        }
    }

    pub fn refetch(&mut self) {
        self.recompute_groups();
        self.reset();
    }

    pub fn clear(&mut self) {
        self.on_input("");
    }

    pub fn on_input(&mut self, value: impl Into<String>) {
        self.filter = value.into();
        self.recompute_groups();
        self.reset();
    }

    /// Handles keyboard navigation and selection. Returns `true` if `preventDefault` applies.
    pub fn on_key_down(&mut self, event: FilteredListKeyEvent<'_>) -> bool {
        if event.key == "Enter" && !event.is_composing {
            if let Some(selected_index) = self
                .flat
                .iter()
                .position(|x| (self.props.key)(x) == self.active)
                && let Some(on_select) = &self.props.on_select
            {
                on_select(Some(&self.flat[selected_index]), selected_index);
            }
            return true;
        }

        if event.ctrl_key && !event.meta_key && !event.alt_key && !event.shift_key {
            if event.key == "n" || event.key == "p" {
                let nav_key = if event.key == "n" {
                    "ArrowDown"
                } else {
                    "ArrowUp"
                };
                self.navigate_key(nav_key);
                return true;
            }
            return false;
        }

        // Skip list navigation for text editing shortcuts (e.g., Option+Arrow, Option+Backspace on macOS).
        if event.alt_key || event.meta_key {
            return false;
        }

        self.navigate_key(event.key)
    }

    fn navigate_key(&mut self, key: &str) -> bool {
        let keys: Vec<String> = self.flat.iter().map(|x| (self.props.key)(x)).collect();
        if keys.is_empty() {
            return false;
        }

        let current_idx = keys.iter().position(|k| k == &self.active);
        match key {
            "ArrowDown" => {
                let next = match current_idx {
                    Some(idx) => (idx + 1) % keys.len(),
                    None => 0,
                };
                self.active = keys[next].clone();
                true
            }
            "ArrowUp" => {
                let prev = match current_idx {
                    Some(0) | None => keys.len() - 1,
                    Some(idx) => idx - 1,
                };
                self.active = keys[prev].clone();
                true
            }
            "Home" => {
                self.active = keys[0].clone();
                true
            }
            "End" => {
                self.active = keys[keys.len() - 1].clone();
                true
            }
            _ => false,
        }
    }

    fn initial_active(&self) -> String {
        if self.props.no_initial_selection {
            return String::new();
        }
        if let Some(current) = &self.props.current {
            return (self.props.key)(current);
        }
        self.flat
            .first()
            .map(|first| (self.props.key)(first))
            .unwrap_or_default()
    }

    fn recompute_groups(&mut self) {
        let needle = self.filter.to_lowercase();
        let all = match &self.props.items {
            FilteredListItems::Static(items) => items.clone(),
            FilteredListItems::Dynamic(fetch) => fetch(&self.filter),
        };

        let filtered = if needle.is_empty() {
            all
        } else {
            let (filterable, skipped): (Vec<T>, Vec<T>) = match &self.props.skip_filter {
                Some(skip) => all.into_iter().partition(|item| !skip(item)),
                None => (all, Vec::new()),
            };

            let mut scored: Vec<(i64, usize, T)> = filterable
                .into_iter()
                .enumerate()
                .filter_map(|(idx, item)| {
                    let score = self.score_item(&needle, &item)?;
                    Some((score, idx, item))
                })
                .collect();

            scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

            let mut out: Vec<T> = scored.into_iter().map(|(_, _, item)| item).collect();
            if !skipped.is_empty() {
                out.extend(skipped);
            }
            out
        };

        // Group items preserving first-seen category order (matching `remeda.groupBy` + `entries`).
        let mut groups: Vec<FilteredListGroup<T>> = Vec::new();
        for item in filtered {
            let category = match &self.props.group_by {
                Some(group_by) => group_by(&item),
                None => String::new(),
            };
            if let Some(existing) = groups.iter_mut().find(|g| g.category == category) {
                existing.items.push(item);
            } else {
                groups.push(FilteredListGroup {
                    category,
                    items: vec![item],
                });
            }
        }

        if let Some(sort_by) = &self.props.sort_by {
            for group in &mut groups {
                group.items.sort_by(|a, b| sort_by(a, b));
            }
        }

        if let Some(sort_groups_by) = &self.props.sort_groups_by {
            groups.sort_by(|a, b| sort_groups_by(a, b));
        }

        self.flat = groups
            .iter()
            .flat_map(|g| g.items.iter().cloned())
            .collect();
        self.grouped = groups;
    }

    fn score_item(&self, needle: &str, item: &T) -> Option<i64> {
        if let (Some(filter_keys), Some(getter)) =
            (&self.props.filter_keys, &self.props.field_getter)
        {
            return filter_keys
                .iter()
                .filter_map(|k| getter(item, k))
                .filter_map(|text| fuzzy_score(needle, &text))
                .max();
        }

        let target = (self.props.key)(item);
        fuzzy_score(needle, &target)
    }
}

pub fn use_filtered_list<T: Clone>(props: FilteredListProps<T>) -> FilteredList<T> {
    FilteredList::new(props)
}

/// Case-insensitive subsequence fuzzy scorer approximating `fuzzysort` ranking.
/// Higher scores indicate closer/earlier/contiguous/word-boundary matches.
pub fn fuzzy_score(needle_lower: &str, target: &str) -> Option<i64> {
    if needle_lower.is_empty() {
        return Some(0);
    }

    let needle_chars: Vec<char> = needle_lower.chars().collect();
    let target_orig: Vec<char> = target.chars().collect();
    let target_lower: Vec<char> = target.to_lowercase().chars().collect();

    let mut positions = Vec::with_capacity(needle_chars.len());
    let mut search_from = 0usize;
    for &nc in &needle_chars {
        let mut found = None;
        for (idx, &tc) in target_lower.iter().enumerate().skip(search_from) {
            if tc == nc {
                found = Some(idx);
                search_from = idx + 1;
                break;
            }
        }
        positions.push(found?);
    }

    let mut score: i64 = 0;
    for (i, &pos) in positions.iter().enumerate() {
        if pos == 0 {
            score += 32;
        } else if is_word_boundary(&target_orig, pos) {
            score += 24;
        }

        if i > 0 {
            let gap = pos - positions[i - 1] - 1;
            if gap == 0 {
                score += 18;
            } else {
                score -= (gap as i64) * 3;
            }
        } else {
            score -= (pos as i64) * 2;
        }
    }

    let extra_len = target_lower.len().saturating_sub(needle_chars.len()) as i64;
    score -= extra_len;

    if target_lower == needle_chars {
        score += 1_000;
    }

    Some(score)
}

fn is_word_boundary(chars: &[char], idx: usize) -> bool {
    if idx == 0 {
        return true;
    }
    let prev = chars[idx - 1];
    let curr = chars[idx];
    matches!(prev, ' ' | '-' | '_' | '/' | '\\' | '.' | ':')
        || (prev.is_lowercase() && curr.is_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Entry {
        id: &'static str,
        label: &'static str,
        group: &'static str,
        pinned: bool,
    }

    fn key_event(key: &str) -> FilteredListKeyEvent<'_> {
        FilteredListKeyEvent {
            key,
            ..FilteredListKeyEvent::default()
        }
    }

    #[test]
    fn filters_groups_sorts_and_appends_skipped_items() {
        let entries = vec![
            Entry {
                id: "b",
                label: "Build Project",
                group: "Actions",
                pinned: false,
            },
            Entry {
                id: "a",
                label: "Ask Agent",
                group: "Actions",
                pinned: false,
            },
            Entry {
                id: "c",
                label: "Create Custom",
                group: "Custom",
                pinned: true,
            },
        ];

        let mut list = use_filtered_list(FilteredListProps {
            items: FilteredListItems::Static(entries),
            key: Arc::new(|e: &Entry| e.id.to_owned()),
            filter_keys: Some(vec!["label".to_owned()]),
            field_getter: Some(Arc::new(|e: &Entry, k: &str| match k {
                "label" => Some(e.label.to_owned()),
                _ => None,
            })),
            current: None,
            group_by: Some(Arc::new(|e: &Entry| e.group.to_owned())),
            sort_by: Some(Arc::new(|a: &Entry, b: &Entry| a.id.cmp(b.id))),
            sort_groups_by: Some(Arc::new(|a, b| a.category.cmp(&b.category))),
            skip_filter: Some(Arc::new(|e: &Entry| e.pinned)),
            on_select: None,
            no_initial_selection: false,
        });

        assert_eq!(list.active(), "a");
        assert_eq!(list.grouped().len(), 2);
        assert_eq!(list.grouped()[0].category, "Actions");
        assert_eq!(
            list.flat().iter().map(|e| e.id).collect::<Vec<_>>(),
            vec!["a", "b", "c"]
        );

        // Filtering keeps matching items plus skipped pinned item.
        list.on_input("bld");
        assert_eq!(
            list.flat().iter().map(|e| e.id).collect::<Vec<_>>(),
            vec!["b", "c"]
        );
        assert_eq!(list.active(), "b");

        list.clear();
        assert_eq!(list.filter(), "");
        assert_eq!(list.flat().len(), 3);
    }

    #[test]
    fn keyboard_navigation_wraps_supports_ctrl_np_ignores_alt_meta_and_selects_on_enter() {
        let selected: Arc<Mutex<Vec<(String, usize)>>> = Arc::new(Mutex::new(Vec::new()));
        let selected_ref = Arc::clone(&selected);

        let mut list = use_filtered_list(FilteredListProps {
            items: FilteredListItems::Static(vec![
                "alpha".to_owned(),
                "beta".to_owned(),
                "gamma".to_owned(),
            ]),
            key: Arc::new(|s: &String| s.clone()),
            filter_keys: None,
            field_getter: None,
            current: Some("beta".to_owned()),
            group_by: None,
            sort_by: None,
            sort_groups_by: None,
            skip_filter: None,
            on_select: Some(Arc::new(move |val, idx| {
                if let Some(v) = val {
                    selected_ref.lock().unwrap().push((v.clone(), idx));
                }
            })),
            no_initial_selection: false,
        });

        assert_eq!(list.active(), "beta");

        // Ctrl+n -> ArrowDown -> gamma
        assert!(list.on_key_down(FilteredListKeyEvent {
            key: "n",
            ctrl_key: true,
            ..FilteredListKeyEvent::default()
        }));
        assert_eq!(list.active(), "gamma");

        // ArrowDown wraps to alpha
        assert!(list.on_key_down(key_event("ArrowDown")));
        assert_eq!(list.active(), "alpha");

        // Ctrl+p -> ArrowUp wraps back to gamma
        assert!(list.on_key_down(FilteredListKeyEvent {
            key: "p",
            ctrl_key: true,
            ..FilteredListKeyEvent::default()
        }));
        assert_eq!(list.active(), "gamma");

        // Option+ArrowDown is ignored
        assert!(!list.on_key_down(FilteredListKeyEvent {
            key: "ArrowDown",
            alt_key: true,
            ..FilteredListKeyEvent::default()
        }));
        assert_eq!(list.active(), "gamma");

        // Enter during IME composition does not select
        assert!(!list.on_key_down(FilteredListKeyEvent {
            key: "Enter",
            is_composing: true,
            ..FilteredListKeyEvent::default()
        }));
        assert!(selected.lock().unwrap().is_empty());

        // Enter selects current item
        assert!(list.on_key_down(key_event("Enter")));
        assert_eq!(*selected.lock().unwrap(), vec![("gamma".to_owned(), 2)]);
    }

    #[test]
    fn no_initial_selection_starts_and_resets_empty() {
        let mut list = use_filtered_list(FilteredListProps {
            items: FilteredListItems::Static(vec!["one".to_owned(), "two".to_owned()]),
            key: Arc::new(|s: &String| s.clone()),
            filter_keys: None,
            field_getter: None,
            current: Some("one".to_owned()),
            group_by: None,
            sort_by: None,
            sort_groups_by: None,
            skip_filter: None,
            on_select: None,
            no_initial_selection: true,
        });

        assert_eq!(list.active(), "");
        list.set_active("two");
        assert_eq!(list.active(), "two");
        list.reset();
        assert_eq!(list.active(), "");
    }
}
