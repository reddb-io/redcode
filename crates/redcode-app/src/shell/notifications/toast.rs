//! 1:1 port of `packages/app/src/shell/notifications/toast.tsx`.
//!
//! Headless toast wrapper (Rule 6: no DOM/JSX) that resolves icon names, normalizes action
//! variants (`"dismiss"` -> `"secondary"`, callback -> `"primary"`), bounds long descriptions,
//! deduplicates active toasts, and supports dismissing by ID.

use crate::ui::feedback::toast::description::{HasDescription, bound_toast_description};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, LazyLock, Mutex};

pub type ToastActionCallback = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToastVariant {
    #[default]
    Default,
    Success,
    Error,
    Loading,
}

impl ToastVariant {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Success => "success",
            Self::Error => "error",
            Self::Loading => "loading",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToastActionVariant {
    Primary,
    Secondary,
}

impl ToastActionVariant {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Secondary => "secondary",
        }
    }
}

#[derive(Clone)]
pub enum ToastActionOnClick {
    Dismiss,
    Callback(ToastActionCallback),
}

impl fmt::Debug for ToastActionOnClick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dismiss => f.write_str("Dismiss"),
            Self::Callback(_) => f.write_str("Callback(<fn>)"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ToastAction {
    pub label: String,
    pub variant: Option<ToastActionVariant>,
    pub on_click: ToastActionOnClick,
}

impl ToastAction {
    pub fn dismiss(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            variant: None,
            on_click: ToastActionOnClick::Dismiss,
        }
    }

    pub fn callback(label: impl Into<String>, on_click: ToastActionCallback) -> Self {
        Self {
            label: label.into(),
            variant: None,
            on_click: ToastActionOnClick::Callback(on_click),
        }
    }
}

/// App-level toast options matching `AppToastOptions` in `shell/notifications/toast.tsx`.
#[derive(Clone, Debug, Default)]
pub struct AppToastOptions {
    pub title: Option<String>,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub variant: Option<ToastVariant>,
    pub duration: Option<u64>,
    pub persistent: Option<bool>,
    pub actions: Option<Vec<ToastAction>>,
}

impl HasDescription for AppToastOptions {
    fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    fn set_description(&mut self, description: Option<String>) {
        self.description = description;
    }
}

/// Shorthand input matching `AppToastOptions | string`.
#[derive(Clone, Debug)]
pub enum ShowToastInput {
    Message(String),
    Options(AppToastOptions),
}

impl From<String> for ShowToastInput {
    fn from(value: String) -> Self {
        Self::Message(value)
    }
}

impl From<&str> for ShowToastInput {
    fn from(value: &str) -> Self {
        Self::Message(value.to_owned())
    }
}

impl From<AppToastOptions> for ShowToastInput {
    fn from(value: AppToastOptions) -> Self {
        Self::Options(value)
    }
}

#[derive(Clone, Debug)]
pub struct ResolvedToastAction {
    pub label: String,
    pub variant: ToastActionVariant,
    pub on_click: ToastActionOnClick,
}

#[derive(Clone, Debug)]
pub struct ActiveToast {
    pub id: i64,
    pub title: Option<String>,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub variant: ToastVariant,
    pub duration: Option<u64>,
    pub persistent: bool,
    pub actions: Vec<ResolvedToastAction>,
    pub pulse_count: u64,
}

/// Resolves the icon name for a toast (`resolveIcon` in `shell/notifications/toast.tsx`).
/// Defaults to `"check"` for `ToastVariant::Success` when no explicit icon is provided.
pub fn resolve_toast_icon(icon: Option<&str>, variant: Option<ToastVariant>) -> Option<String> {
    let name = icon.or_else(|| (variant == Some(ToastVariant::Success)).then_some("check"));
    name.filter(|value| !value.is_empty()).map(str::to_owned)
}

fn normalize_actions(actions: Option<Vec<ToastAction>>) -> Vec<ResolvedToastAction> {
    actions
        .unwrap_or_default()
        .into_iter()
        .map(|action| {
            let variant = match action.on_click {
                ToastActionOnClick::Dismiss => ToastActionVariant::Secondary,
                ToastActionOnClick::Callback(_) => ToastActionVariant::Primary,
            };
            ResolvedToastAction {
                label: action.label,
                variant,
                on_click: action.on_click,
            }
        })
        .collect()
}

fn dedupe_key(
    title: Option<&str>,
    description: Option<&str>,
    variant: Option<ToastVariant>,
    duration: Option<u64>,
    persistent: Option<bool>,
    actions: &[ResolvedToastAction],
) -> String {
    let action_pairs: Option<Vec<(&str, &str)>> = if actions.is_empty() {
        None
    } else {
        Some(
            actions
                .iter()
                .map(|a| (a.label.as_str(), a.variant.as_str()))
                .collect(),
        )
    };
    json!({
        "title": title,
        "description": description,
        "variant": variant.map(ToastVariant::as_str),
        "duration": duration,
        "persistent": persistent,
        "actions": action_pairs,
    })
    .to_string()
}

/// Headless toast store mirroring `@opencode/ui/toast`'s `toaster` and `showToast` deduplication.
#[derive(Clone, Debug, Default)]
pub struct Toaster {
    next_id: i64,
    toasts: Vec<ActiveToast>,
    by_key: HashMap<String, i64>,
    key_by_id: HashMap<i64, String>,
}

impl Toaster {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn toasts(&self) -> &[ActiveToast] {
        &self.toasts
    }

    pub fn get(&self, toast_id: i64) -> Option<&ActiveToast> {
        self.toasts.iter().find(|toast| toast.id == toast_id)
    }

    pub fn show(&mut self, input: impl Into<ShowToastInput>) -> i64 {
        let raw = match input.into() {
            ShowToastInput::Message(message) => AppToastOptions {
                description: Some(message),
                ..AppToastOptions::default()
            },
            ShowToastInput::Options(mut options) => {
                options.icon = resolve_toast_icon(options.icon.as_deref(), options.variant);
                options
            }
        };

        let bounded = bound_toast_description(raw);
        let actions = normalize_actions(bounded.actions);
        let key = dedupe_key(
            bounded.title.as_deref(),
            bounded.description.as_deref(),
            bounded.variant,
            bounded.duration,
            bounded.persistent,
            &actions,
        );

        let existing_id = self.by_key.get(&key).copied();
        if let Some(id) = existing_id {
            if self.toasts.last().is_some_and(|top| top.id == id) {
                if let Some(top) = self.toasts.last_mut() {
                    top.title = bounded.title;
                    top.description = bounded.description;
                    top.icon = bounded.icon;
                    top.variant = bounded.variant.unwrap_or_default();
                    top.duration = bounded.duration;
                    top.persistent = bounded.persistent.unwrap_or(false);
                    top.actions = actions;
                    top.pulse_count += 1;
                }
                return id;
            }
            self.dismiss(Some(id));
        }

        self.next_id -= 1;
        let id = self.next_id;
        let entry = ActiveToast {
            id,
            title: bounded.title,
            description: bounded.description,
            icon: bounded.icon,
            variant: bounded.variant.unwrap_or_default(),
            duration: bounded.duration,
            persistent: bounded.persistent.unwrap_or(false),
            actions,
            pulse_count: 0,
        };
        self.by_key.insert(key.clone(), id);
        self.key_by_id.insert(id, key);
        self.toasts.push(entry);
        id
    }

    pub fn dismiss(&mut self, toast_id: Option<i64>) -> bool {
        match toast_id {
            None => {
                let had_any = !self.toasts.is_empty();
                self.toasts.clear();
                self.by_key.clear();
                self.key_by_id.clear();
                had_any
            }
            Some(id) => {
                if let Some(key) = self.key_by_id.remove(&id)
                    && self.by_key.get(&key) == Some(&id)
                {
                    self.by_key.remove(&key);
                }
                let before = self.toasts.len();
                self.toasts.retain(|item| item.id != id);
                self.toasts.len() != before
            }
        }
    }

    /// Invokes a toast action by index and dismisses the toast, matching `createToastActions`.
    pub fn trigger_action(&mut self, toast_id: i64, action_index: usize) -> bool {
        let callback = self
            .toasts
            .iter()
            .find(|toast| toast.id == toast_id)
            .and_then(|toast| toast.actions.get(action_index))
            .map(|action| match &action.on_click {
                ToastActionOnClick::Dismiss => None,
                ToastActionOnClick::Callback(cb) => Some(Arc::clone(cb)),
            });

        let Some(maybe_cb) = callback else {
            return false;
        };
        if let Some(cb) = maybe_cb {
            cb();
        }
        self.dismiss(Some(toast_id));
        true
    }
}

static GLOBAL_TOASTER: LazyLock<Mutex<Toaster>> = LazyLock::new(|| Mutex::new(Toaster::new()));

/// Headless toast region handle mirroring `ToastRegion` in `shell/notifications/toast.tsx`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToastRegion;

impl ToastRegion {
    pub fn new() -> Self {
        Self
    }

    pub fn active_toasts(&self) -> Vec<ActiveToast> {
        GLOBAL_TOASTER.lock().unwrap().toasts().to_vec()
    }

    pub fn clear(&self) {
        GLOBAL_TOASTER.lock().unwrap().dismiss(None);
    }
}

pub fn toast_region() -> ToastRegion {
    ToastRegion::new()
}

pub fn show_toast(options: impl Into<ShowToastInput>) -> i64 {
    GLOBAL_TOASTER.lock().unwrap().show(options)
}

pub fn dismiss_toast(toast_id: i64) -> bool {
    GLOBAL_TOASTER.lock().unwrap().dismiss(Some(toast_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::feedback::toast::description::TOAST_DESCRIPTION_LIMIT;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn resolves_success_default_icon_and_preserves_explicit_override() {
        assert_eq!(
            resolve_toast_icon(None, Some(ToastVariant::Success)).as_deref(),
            Some("check")
        );
        assert_eq!(
            resolve_toast_icon(Some("info"), Some(ToastVariant::Success)).as_deref(),
            Some("info")
        );
        assert_eq!(resolve_toast_icon(None, Some(ToastVariant::Error)), None);
        assert_eq!(resolve_toast_icon(None, Some(ToastVariant::Default)), None);
        assert_eq!(resolve_toast_icon(None, None), None);
        assert_eq!(
            resolve_toast_icon(Some(""), Some(ToastVariant::Success)),
            None
        );
    }

    #[test]
    fn normalizes_action_variants_from_on_click_and_triggers_actions() {
        let mut toaster = Toaster::new();
        let clicks = Arc::new(AtomicUsize::new(0));
        let clicks_cb = Arc::clone(&clicks);

        let id = toaster.show(AppToastOptions {
            title: Some("Update available".to_owned()),
            variant: Some(ToastVariant::Success),
            actions: Some(vec![
                ToastAction {
                    label: "Dismiss".to_owned(),
                    variant: Some(ToastActionVariant::Primary),
                    on_click: ToastActionOnClick::Dismiss,
                },
                ToastAction {
                    label: "Install".to_owned(),
                    variant: Some(ToastActionVariant::Secondary),
                    on_click: ToastActionOnClick::Callback(Arc::new(move || {
                        clicks_cb.fetch_add(1, Ordering::SeqCst);
                    })),
                },
            ]),
            ..AppToastOptions::default()
        });

        let toast = toaster.get(id).unwrap();
        assert_eq!(toast.icon.as_deref(), Some("check"));
        assert_eq!(toast.actions.len(), 2);
        assert_eq!(toast.actions[0].variant, ToastActionVariant::Secondary);
        assert_eq!(toast.actions[1].variant, ToastActionVariant::Primary);

        assert!(toaster.trigger_action(id, 1));
        assert_eq!(clicks.load(Ordering::SeqCst), 1);
        assert!(toaster.get(id).is_none());
    }

    #[test]
    fn pulses_top_duplicate_and_replaces_buried_duplicate() {
        let mut toaster = Toaster::new();
        let first = toaster.show("Saved");
        assert_eq!(first, -1);

        // Repeating the top toast reuses its ID and pulses it.
        let pulsed = toaster.show("Saved");
        assert_eq!(pulsed, first);
        assert_eq!(toaster.toasts().len(), 1);
        assert_eq!(toaster.get(first).unwrap().pulse_count, 1);

        // Showing another toast buries the first one; re-showing the first replaces it at the top.
        let second = toaster.show("Other");
        assert_eq!(second, -2);
        let replaced = toaster.show("Saved");
        assert_eq!(replaced, -3);
        assert_eq!(toaster.toasts().len(), 2);
        assert_eq!(toaster.toasts()[0].id, second);
        assert_eq!(toaster.toasts()[1].id, replaced);
    }

    #[test]
    fn bounds_long_descriptions_before_publishing() {
        let mut toaster = Toaster::new();
        let long = "x".repeat(TOAST_DESCRIPTION_LIMIT + 500);
        let id = toaster.show(AppToastOptions {
            title: Some("Error".to_owned()),
            description: Some(long),
            variant: Some(ToastVariant::Error),
            ..AppToastOptions::default()
        });

        let desc = toaster.get(id).unwrap().description.as_deref().unwrap();
        assert_eq!(desc.encode_utf16().count(), TOAST_DESCRIPTION_LIMIT + 1);
        assert!(desc.ends_with('…'));
    }

    #[test]
    fn global_show_toast_and_dismiss_toast_manage_toast_region() {
        let region = toast_region();
        let id = show_toast(AppToastOptions {
            title: Some("global-toast-test-unique".to_owned()),
            variant: Some(ToastVariant::Success),
            ..AppToastOptions::default()
        });
        assert!(region.active_toasts().iter().any(|t| t.id == id));
        assert!(dismiss_toast(id));
        assert!(!region.active_toasts().iter().any(|t| t.id == id));
    }
}
