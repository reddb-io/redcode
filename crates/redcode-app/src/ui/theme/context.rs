//! 1:1 headless port of `packages/ui/src/theme/context.tsx`.
//!
//! Manages theme selection, color-scheme resolution, storage persistence/migration,
//! CSS variable rendering/caching, preview/commit/cancel lifecycles, and cross-tab
//! storage/media updates without any DOM or JSX dependencies (Rule 6).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::runtime::persistence::storage::KvStorage;
use crate::ui::context::helper::{SimpleContext, create_simple_context};
use crate::ui::theme::resolve::{resolve_theme_variant, theme_to_css};
use crate::ui::theme::themes::application::{APPLICATION_THEME_ID, application_theme};
use crate::ui::theme::types::DesktopTheme;
use crate::ui::theme::v2::resolve::{resolve_theme_variant_v2, theme_v2_to_css};

pub const THEME_CONTEXT_NAME: &str = "Theme";
pub const THEME_STYLE_ID: &str = "oc-theme";
/// The built-in theme was called `oc-2` before the design system replaced it.
pub const LEGACY_DEFAULT_THEME_ID: &str = "oc-2";

pub const STORAGE_KEY_THEME_ID: &str = "opencode-theme-id";
pub const STORAGE_KEY_COLOR_SCHEME: &str = "opencode-color-scheme";
pub const STORAGE_KEY_THEME_CSS_LIGHT: &str = "opencode-theme-css-light";
pub const STORAGE_KEY_THEME_CSS_DARK: &str = "opencode-theme-css-dark";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorScheme {
    Light,
    Dark,
    #[default]
    System,
}

impl ColorScheme {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorMode {
    #[default]
    Light,
    Dark,
}

impl ColorMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }

    pub fn resolve(scheme: ColorScheme, system_mode: Self) -> Self {
        match scheme {
            ColorScheme::Light => Self::Light,
            ColorScheme::Dark => Self::Dark,
            ColorScheme::System => system_mode,
        }
    }
}

/// Sorted list of bundled JSON theme IDs matching `import.meta.glob("./themes/*.json")`.
pub const KNOWN_THEME_IDS: &[&str] = &[
    "amoled",
    "aura",
    "ayu",
    "carbonfox",
    "catppuccin",
    "catppuccin-frappe",
    "catppuccin-macchiato",
    "cobalt2",
    "cursor",
    "dracula",
    "everforest",
    "flexoki",
    "github",
    "gruvbox",
    "kanagawa",
    "lucent-orng",
    "material",
    "matrix",
    "mercury",
    "monokai",
    "nightowl",
    "nord",
    "one-dark",
    "onedarkpro",
    "orng",
    "osaka-jade",
    "palenight",
    "rosepine",
    "shadesofpurple",
    "solarized",
    "synthwave84",
    "tokyonight",
    "vercel",
    "vesper",
    "zenburn",
];

pub fn is_known_theme(id: &str) -> bool {
    KNOWN_THEME_IDS.binary_search(&id).is_ok()
}

pub fn builtin_theme_name(id: &str) -> Option<&'static str> {
    match id {
        APPLICATION_THEME_ID => Some("Redcode"),
        "amoled" => Some("AMOLED"),
        "aura" => Some("Aura"),
        "ayu" => Some("Ayu"),
        "carbonfox" => Some("Carbonfox"),
        "catppuccin" => Some("Catppuccin"),
        "catppuccin-frappe" => Some("Catppuccin Frappe"),
        "catppuccin-macchiato" => Some("Catppuccin Macchiato"),
        "cobalt2" => Some("Cobalt2"),
        "cursor" => Some("Cursor"),
        "dracula" => Some("Dracula"),
        "everforest" => Some("Everforest"),
        "flexoki" => Some("Flexoki"),
        "github" => Some("GitHub"),
        "gruvbox" => Some("Gruvbox"),
        "kanagawa" => Some("Kanagawa"),
        "lucent-orng" => Some("Lucent Orng"),
        "material" => Some("Material"),
        "matrix" => Some("Matrix"),
        "mercury" => Some("Mercury"),
        "monokai" => Some("Monokai"),
        "nightowl" => Some("Night Owl"),
        "nord" => Some("Nord"),
        "one-dark" => Some("One Dark"),
        "onedarkpro" => Some("One Dark Pro"),
        "orng" => Some("Orng"),
        "osaka-jade" => Some("Osaka Jade"),
        "palenight" => Some("Palenight"),
        "rosepine" => Some("Rose Pine"),
        "shadesofpurple" => Some("Shades of Purple"),
        "solarized" => Some("Solarized"),
        "synthwave84" => Some("Synthwave '84"),
        "tokyonight" => Some("Tokyonight"),
        "vercel" => Some("Vercel"),
        "vesper" => Some("Vesper"),
        "zenburn" => Some("Zenburn"),
        _ => None,
    }
}

/// First paint, before the theme's stylesheet applies.
/// The built-in theme paints the design system's sunken surface.
pub fn theme_background(theme_id: &str, is_dark: bool) -> &'static str {
    if theme_id == APPLICATION_THEME_ID {
        if is_dark { "#07080a" } else { "#f4f5f7" }
    } else if is_dark {
        "#080808"
    } else {
        "#fafafa"
    }
}

pub fn resolve_stored_theme(
    id: Option<&str>,
    registered: Option<&BTreeMap<String, DesktopTheme>>,
) -> String {
    match id {
        Some(LEGACY_DEFAULT_THEME_ID) => APPLICATION_THEME_ID.to_owned(),
        Some(candidate)
            if candidate == APPLICATION_THEME_ID
                || (!candidate.is_empty()
                    && (is_known_theme(candidate)
                        || registered.is_some_and(|map| map.contains_key(candidate)))) =>
        {
            candidate.to_owned()
        }
        _ => APPLICATION_THEME_ID.to_owned(),
    }
}

/// Headless snapshot of the CSS and host attributes produced when a theme is applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedThemeSnapshot {
    pub style_id: &'static str,
    pub data_theme: &'static str,
    pub data_color_theme: String,
    pub data_color_scheme: ColorMode,
    pub scheme: ColorScheme,
    pub background_color: &'static str,
    pub theme_color_meta: &'static str,
    pub variant_css: String,
    pub full_css: String,
    pub preload_removed: bool,
}

fn render_variant_css(theme: &DesktopTheme, mode: ColorMode) -> Result<String> {
    let is_dark = mode.is_dark();
    let variant = if is_dark { &theme.dark } else { &theme.light };
    let tokens = resolve_theme_variant(variant, is_dark)?;
    let css = theme_to_css(&tokens);
    let v2 = theme_v2_to_css(&resolve_theme_variant_v2(variant, is_dark)?);
    Ok(format!("{css}\n  {v2}"))
}

pub fn render_theme_snapshot(
    theme: &DesktopTheme,
    theme_id: &str,
    mode: ColorMode,
    scheme: ColorScheme,
) -> Result<AppliedThemeSnapshot> {
    let is_dark = mode.is_dark();
    let variant_css = render_variant_css(theme, mode)?;
    let mix_blend = if is_dark { "plus-lighter" } else { "multiply" };
    let full_css = format!(
        ":root {{\n  color-scheme: {};\n  --text-mix-blend-mode: {mix_blend};\n  {variant_css}\n}}",
        mode.as_str()
    );
    let bg = theme_background(theme_id, is_dark);
    Ok(AppliedThemeSnapshot {
        style_id: THEME_STYLE_ID,
        data_theme: "application",
        data_color_theme: theme_id.to_owned(),
        data_color_scheme: mode,
        scheme,
        background_color: bg,
        theme_color_meta: bg,
        variant_css,
        full_css,
        preload_removed: true,
    })
}

fn storage_read(storage: Option<&Arc<dyn KvStorage>>, key: &str) -> Option<String> {
    storage.and_then(|s| s.get_item(key).ok().flatten())
}

fn storage_write(storage: Option<&Arc<dyn KvStorage>>, key: &str, value: &str) {
    if let Some(s) = storage {
        let _ = s.set_item(key, value);
    }
}

fn storage_drop(storage: Option<&Arc<dyn KvStorage>>, key: &str) {
    if let Some(s) = storage {
        let _ = s.remove_item(key);
    }
}

fn clear_cached_css(storage: Option<&Arc<dyn KvStorage>>) {
    storage_drop(storage, STORAGE_KEY_THEME_CSS_LIGHT);
    storage_drop(storage, STORAGE_KEY_THEME_CSS_DARK);
}

pub fn cache_theme_variants(
    storage: Option<&Arc<dyn KvStorage>>,
    theme: &DesktopTheme,
    theme_id: &str,
) {
    if theme_id == APPLICATION_THEME_ID {
        return;
    }
    for mode in [ColorMode::Light, ColorMode::Dark] {
        if let Ok(css) = render_variant_css(theme, mode) {
            let key = if mode.is_dark() {
                STORAGE_KEY_THEME_CSS_DARK
            } else {
                STORAGE_KEY_THEME_CSS_LIGHT
            };
            storage_write(storage, key, &css);
        }
    }
}

pub type OnThemeAppliedFn = Arc<dyn Fn(&DesktopTheme, ColorMode, ColorScheme) + Send + Sync>;
pub type ThemeLoaderFn = Arc<dyn Fn(&str) -> Option<DesktopTheme> + Send + Sync>;
pub type SystemModeFn = Arc<dyn Fn() -> ColorMode + Send + Sync>;

#[derive(Clone, Default)]
pub struct ThemeProps {
    pub default_theme: Option<String>,
    pub storage: Option<Arc<dyn KvStorage>>,
    pub system_mode: Option<SystemModeFn>,
    pub theme_loader: Option<ThemeLoaderFn>,
    pub on_theme_applied: Option<OnThemeAppliedFn>,
}

struct ThemeStore {
    themes: BTreeMap<String, DesktopTheme>,
    theme_id: String,
    color_scheme: ColorScheme,
    mode: ColorMode,
    preview_theme_id: Option<String>,
    preview_scheme: Option<ColorScheme>,
    last_applied: Option<AppliedThemeSnapshot>,
}

/// Headless theme context controller mirroring the value returned by `useTheme()`.
#[derive(Clone)]
pub struct ThemeController {
    store: Arc<Mutex<ThemeStore>>,
    default_theme: Option<String>,
    storage: Option<Arc<dyn KvStorage>>,
    system_mode: Option<SystemModeFn>,
    theme_loader: Option<ThemeLoaderFn>,
    on_theme_applied: Option<OnThemeAppliedFn>,
}

impl Default for ThemeController {
    fn default() -> Self {
        Self::new(ThemeProps::default())
    }
}

impl ThemeController {
    pub fn new(props: ThemeProps) -> Self {
        let raw_theme = storage_read(props.storage.as_ref(), STORAGE_KEY_THEME_ID)
            .or_else(|| props.default_theme.clone());
        let theme_id = resolve_stored_theme(raw_theme.as_deref(), None);

        if let Some(ref raw) = raw_theme
            && !raw.is_empty()
            && raw != &theme_id
        {
            storage_write(props.storage.as_ref(), STORAGE_KEY_THEME_ID, &theme_id);
            clear_cached_css(props.storage.as_ref());
        }

        let color_scheme = storage_read(props.storage.as_ref(), STORAGE_KEY_COLOR_SCHEME)
            .as_deref()
            .and_then(ColorScheme::parse)
            .unwrap_or(ColorScheme::System);
        let sys_mode = props
            .system_mode
            .as_ref()
            .map_or(ColorMode::Light, |f| f());
        let mode = ColorMode::resolve(color_scheme, sys_mode);

        let mut themes = BTreeMap::new();
        themes.insert(APPLICATION_THEME_ID.to_owned(), application_theme());

        let controller = Self {
            store: Arc::new(Mutex::new(ThemeStore {
                themes,
                theme_id,
                color_scheme,
                mode,
                preview_theme_id: None,
                preview_scheme: None,
                last_applied: None,
            })),
            default_theme: props.default_theme,
            storage: props.storage,
            system_mode: props.system_mode,
            theme_loader: props.theme_loader,
            on_theme_applied: props.on_theme_applied,
        };

        controller.apply_current_if_loaded();
        controller
    }

    fn current_system_mode(&self) -> ColorMode {
        self.system_mode.as_ref().map_or(ColorMode::Light, |f| f())
    }

    fn apply_theme(
        &self,
        theme: &DesktopTheme,
        theme_id: &str,
        mode: ColorMode,
        scheme: ColorScheme,
    ) {
        if let Ok(snapshot) = render_theme_snapshot(theme, theme_id, mode, scheme) {
            if theme_id != APPLICATION_THEME_ID {
                let key = if mode.is_dark() {
                    STORAGE_KEY_THEME_CSS_DARK
                } else {
                    STORAGE_KEY_THEME_CSS_LIGHT
                };
                storage_write(self.storage.as_ref(), key, &snapshot.variant_css);
            }
            self.store.lock().unwrap().last_applied = Some(snapshot);
        }
        if let Some(ref cb) = self.on_theme_applied {
            cb(theme, mode, scheme);
        }
    }

    fn apply_current_if_loaded(&self) {
        let maybe = {
            let guard = self.store.lock().unwrap();
            guard.themes.get(&guard.theme_id).cloned().map(|theme| {
                (
                    theme,
                    guard.theme_id.clone(),
                    guard.mode,
                    guard.color_scheme,
                )
            })
        };
        if let Some((theme, id, mode, scheme)) = maybe {
            self.apply_theme(&theme, &id, mode, scheme);
        }
    }

    pub fn load_theme(&self, id: &str) -> Option<DesktopTheme> {
        if id.is_empty() {
            return None;
        }
        if let Some(hit) = self.store.lock().unwrap().themes.get(id).cloned() {
            return Some(hit);
        }
        if !is_known_theme(id) {
            return None;
        }
        let loaded = self.theme_loader.as_ref().and_then(|loader| loader(id))?;
        self.store
            .lock()
            .unwrap()
            .themes
            .insert(id.to_owned(), loaded.clone());
        Some(loaded)
    }

    /// Mirrors `onMount`: re-syncs stored theme/colorScheme and caches active theme variants.
    pub fn mount(&self) {
        let raw_theme = storage_read(self.storage.as_ref(), STORAGE_KEY_THEME_ID)
            .or_else(|| self.default_theme.clone());
        let saved_theme = {
            let guard = self.store.lock().unwrap();
            resolve_stored_theme(raw_theme.as_deref(), Some(&guard.themes))
        };
        let saved_scheme = storage_read(self.storage.as_ref(), STORAGE_KEY_COLOR_SCHEME)
            .as_deref()
            .and_then(ColorScheme::parse)
            .unwrap_or(ColorScheme::System);

        if let Some(ref raw) = raw_theme
            && !raw.is_empty()
            && raw != &saved_theme
        {
            storage_write(self.storage.as_ref(), STORAGE_KEY_THEME_ID, &saved_theme);
            clear_cached_css(self.storage.as_ref());
        }

        let resolved_mode = ColorMode::resolve(saved_scheme, self.current_system_mode());
        {
            let mut guard = self.store.lock().unwrap();
            if saved_theme != guard.theme_id {
                guard.theme_id = saved_theme.clone();
            }
            if saved_scheme != guard.color_scheme {
                guard.color_scheme = saved_scheme;
            }
            guard.mode = resolved_mode;
        }

        if let Some(theme) = self.load_theme(&saved_theme) {
            let still_active = self.store.lock().unwrap().theme_id == saved_theme;
            if still_active {
                cache_theme_variants(self.storage.as_ref(), &theme, &saved_theme);
                self.apply_current_if_loaded();
            }
        }
    }

    /// Mirrors cross-tab `window.addEventListener("storage", onStorage)`.
    pub fn on_storage_event(&self, key: &str, new_value: Option<&str>) {
        let Some(value) = new_value.filter(|v| !v.is_empty()) else {
            return;
        };

        if key == STORAGE_KEY_THEME_ID {
            let next = {
                let guard = self.store.lock().unwrap();
                resolve_stored_theme(Some(value), Some(&guard.themes))
            };
            if next != value {
                storage_write(self.storage.as_ref(), STORAGE_KEY_THEME_ID, &next);
                clear_cached_css(self.storage.as_ref());
            }
            self.store.lock().unwrap().theme_id = next.clone();
            if next == APPLICATION_THEME_ID {
                clear_cached_css(self.storage.as_ref());
                self.apply_current_if_loaded();
                return;
            }
            if let Some(theme) = self.load_theme(&next) {
                let still_active = self.store.lock().unwrap().theme_id == next;
                if still_active {
                    cache_theme_variants(self.storage.as_ref(), &theme, &next);
                    self.apply_current_if_loaded();
                }
            }
            return;
        }

        if key == STORAGE_KEY_COLOR_SCHEME
            && let Some(scheme) = ColorScheme::parse(value)
        {
            let resolved_mode = ColorMode::resolve(scheme, self.current_system_mode());
            {
                let mut guard = self.store.lock().unwrap();
                guard.color_scheme = scheme;
                guard.mode = resolved_mode;
            }
            self.apply_current_if_loaded();
        }
    }

    /// Mirrors `matchMedia("(prefers-color-scheme: dark)")` change listener.
    pub fn on_system_mode_change(&self, system_mode: ColorMode) {
        let should_apply = {
            let mut guard = self.store.lock().unwrap();
            if guard.color_scheme != ColorScheme::System {
                false
            } else {
                guard.mode = system_mode;
                true
            }
        };
        if should_apply {
            self.apply_current_if_loaded();
        }
    }

    pub fn theme_id(&self) -> String {
        self.store.lock().unwrap().theme_id.clone()
    }

    pub fn color_scheme(&self) -> ColorScheme {
        self.store.lock().unwrap().color_scheme
    }

    pub fn mode(&self) -> ColorMode {
        self.store.lock().unwrap().mode
    }

    pub fn preview_theme_id(&self) -> Option<String> {
        self.store.lock().unwrap().preview_theme_id.clone()
    }

    pub fn preview_scheme(&self) -> Option<ColorScheme> {
        self.store.lock().unwrap().preview_scheme
    }

    pub fn last_applied(&self) -> Option<AppliedThemeSnapshot> {
        self.store.lock().unwrap().last_applied.clone()
    }

    pub fn ids(&self) -> Vec<String> {
        let extra: Vec<String> = {
            let guard = self.store.lock().unwrap();
            guard
                .themes
                .keys()
                .filter(|id| !is_known_theme(id))
                .cloned()
                .collect()
        };
        let mut all: Vec<String> = KNOWN_THEME_IDS.iter().map(|&id| id.to_owned()).collect();
        all.extend(extra);
        all
    }

    pub fn name(&self, id: &str) -> String {
        if let Some(theme) = self.store.lock().unwrap().themes.get(id) {
            return theme.name.clone();
        }
        builtin_theme_name(id).unwrap_or(id).to_owned()
    }

    pub fn load_themes(&self) -> BTreeMap<String, DesktopTheme> {
        for &id in KNOWN_THEME_IDS {
            let _ = self.load_theme(id);
        }
        self.themes()
    }

    pub fn themes(&self) -> BTreeMap<String, DesktopTheme> {
        self.store.lock().unwrap().themes.clone()
    }

    pub fn set_theme(&self, id: &str) -> bool {
        if id.is_empty() {
            return false;
        }
        {
            let guard = self.store.lock().unwrap();
            if id != APPLICATION_THEME_ID && !is_known_theme(id) && !guard.themes.contains_key(id) {
                return false;
            }
        }

        self.store.lock().unwrap().theme_id = id.to_owned();
        if id == APPLICATION_THEME_ID {
            storage_write(self.storage.as_ref(), STORAGE_KEY_THEME_ID, id);
            clear_cached_css(self.storage.as_ref());
            self.apply_current_if_loaded();
            return true;
        }

        if let Some(theme) = self.load_theme(id) {
            let still_active = self.store.lock().unwrap().theme_id == id;
            if still_active {
                cache_theme_variants(self.storage.as_ref(), &theme, id);
                storage_write(self.storage.as_ref(), STORAGE_KEY_THEME_ID, id);
                self.apply_current_if_loaded();
            }
        }
        true
    }

    pub fn set_color_scheme(&self, scheme: ColorScheme) {
        storage_write(self.storage.as_ref(), STORAGE_KEY_COLOR_SCHEME, scheme.as_str());
        let resolved_mode = ColorMode::resolve(scheme, self.current_system_mode());
        {
            let mut guard = self.store.lock().unwrap();
            guard.color_scheme = scheme;
            guard.mode = resolved_mode;
        }
        self.apply_current_if_loaded();
    }

    pub fn register_theme(&self, theme: DesktopTheme) {
        let is_active = {
            let mut guard = self.store.lock().unwrap();
            let active = guard.theme_id == theme.id;
            guard.themes.insert(theme.id.clone(), theme);
            active
        };
        if is_active {
            self.apply_current_if_loaded();
        }
    }

    pub fn preview_theme(&self, id: &str) {
        if id.is_empty() {
            return;
        }
        {
            let mut guard = self.store.lock().unwrap();
            if id != APPLICATION_THEME_ID && !is_known_theme(id) && !guard.themes.contains_key(id) {
                return;
            }
            guard.preview_theme_id = Some(id.to_owned());
        }

        let Some(theme) = self.load_theme(id) else {
            return;
        };
        let target = {
            let guard = self.store.lock().unwrap();
            if guard.preview_theme_id.as_deref() != Some(id) {
                return;
            }
            let mode = match guard.preview_scheme {
                Some(scheme) => ColorMode::resolve(scheme, self.current_system_mode()),
                None => guard.mode,
            };
            let scheme = guard.preview_scheme.unwrap_or(guard.color_scheme);
            (mode, scheme)
        };
        self.apply_theme(&theme, id, target.0, target.1);
    }

    pub fn preview_color_scheme(&self, scheme: ColorScheme) {
        let (mode, id) = {
            let mut guard = self.store.lock().unwrap();
            guard.preview_scheme = Some(scheme);
            let mode = ColorMode::resolve(scheme, self.current_system_mode());
            let id = guard
                .preview_theme_id
                .clone()
                .unwrap_or_else(|| guard.theme_id.clone());
            (mode, id)
        };

        let Some(theme) = self.load_theme(&id) else {
            return;
        };
        let still_matches = {
            let guard = self.store.lock().unwrap();
            let active_id = guard
                .preview_theme_id
                .as_deref()
                .unwrap_or(guard.theme_id.as_str());
            active_id == id && guard.preview_scheme == Some(scheme)
        };
        if still_matches {
            self.apply_theme(&theme, &id, mode, scheme);
        }
    }

    pub fn commit_preview(&self) {
        let (preview_theme_id, preview_scheme) = {
            let guard = self.store.lock().unwrap();
            (guard.preview_theme_id.clone(), guard.preview_scheme)
        };

        if let Some(ref id) = preview_theme_id {
            self.set_theme(id);
        }
        if let Some(scheme) = preview_scheme {
            self.set_color_scheme(scheme);
        }

        let mut guard = self.store.lock().unwrap();
        guard.preview_theme_id = None;
        guard.preview_scheme = None;
    }

    pub fn cancel_preview(&self) {
        let (id, mode, scheme) = {
            let mut guard = self.store.lock().unwrap();
            guard.preview_theme_id = None;
            guard.preview_scheme = None;
            (guard.theme_id.clone(), guard.mode, guard.color_scheme)
        };
        if let Some(theme) = self.load_theme(&id) {
            self.apply_theme(&theme, &id, mode, scheme);
        }
    }
}

/// Headless provider wrapper matching `ThemeProvider`.
#[derive(Clone)]
pub struct ThemeProvider {
    controller: ThemeController,
}

impl Default for ThemeProvider {
    fn default() -> Self {
        Self::new(ThemeProps::default())
    }
}

impl ThemeProvider {
    pub fn new(props: ThemeProps) -> Self {
        Self {
            controller: create_theme_context().provide(props),
        }
    }

    pub fn value(&self) -> &ThemeController {
        &self.controller
    }
}

/// Builds the `SimpleContext` descriptor backing `ThemeProvider` / `useTheme`.
pub fn create_theme_context() -> SimpleContext<ThemeController, ThemeProps> {
    create_simple_context(THEME_CONTEXT_NAME, None, ThemeController::new)
}

/// Resolves the active theme controller from an optional provider, mirroring `useTheme`.
pub fn use_theme(provider: Option<&ThemeProvider>) -> Result<&ThemeController> {
    let ctx = create_theme_context();
    ctx.require(provider.map(ThemeProvider::value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::persistence::storage::MemoryKvStorage;
    use crate::ui::theme::types::{ThemePaletteColors, ThemeVariant};

    fn sample_theme(id: &str, name: &str) -> DesktopTheme {
        let light = ThemeVariant {
            seeds: None,
            palette: Some(ThemePaletteColors {
                neutral: "#eceff4".to_owned(),
                ink: "#2e3440".to_owned(),
                primary: "#5e81ac".to_owned(),
                success: "#8fbcbb".to_owned(),
                warning: "#d08770".to_owned(),
                error: "#bf616a".to_owned(),
                info: "#81a1c1".to_owned(),
                accent: Some("#bf616a".to_owned()),
                interactive: None,
                diff_add: Some("#a3be8c".to_owned()),
                diff_delete: Some("#bf616a".to_owned()),
            }),
            overrides: None,
            v2_overrides: None,
        };
        let dark = ThemeVariant {
            seeds: None,
            palette: Some(ThemePaletteColors {
                neutral: "#2e3440".to_owned(),
                ink: "#e5e9f0".to_owned(),
                primary: "#88c0d0".to_owned(),
                success: "#a3be8c".to_owned(),
                warning: "#d08770".to_owned(),
                error: "#bf616a".to_owned(),
                info: "#81a1c1".to_owned(),
                accent: Some("#d57780".to_owned()),
                interactive: None,
                diff_add: Some("#81a1c1".to_owned()),
                diff_delete: Some("#bf616a".to_owned()),
            }),
            overrides: None,
            v2_overrides: None,
        };
        DesktopTheme {
            schema: None,
            name: name.to_owned(),
            id: id.to_owned(),
            light,
            dark,
        }
    }

    #[test]
    fn known_theme_ids_are_strictly_sorted_and_named() {
        assert_eq!(KNOWN_THEME_IDS.len(), 35);
        assert!(KNOWN_THEME_IDS.windows(2).all(|w| w[0] < w[1]));
        for &id in KNOWN_THEME_IDS {
            assert!(is_known_theme(id));
            assert!(builtin_theme_name(id).is_some(), "missing name for {id}");
        }
        assert_eq!(builtin_theme_name(APPLICATION_THEME_ID), Some("Redcode"));
        assert!(!is_known_theme(APPLICATION_THEME_ID));
    }

    #[test]
    fn theme_background_and_stored_theme_resolution_match_spec() {
        assert_eq!(theme_background(APPLICATION_THEME_ID, true), "#07080a");
        assert_eq!(theme_background(APPLICATION_THEME_ID, false), "#f4f5f7");
        assert_eq!(theme_background("nord", true), "#080808");
        assert_eq!(theme_background("nord", false), "#fafafa");

        assert_eq!(
            resolve_stored_theme(Some(LEGACY_DEFAULT_THEME_ID), None),
            APPLICATION_THEME_ID
        );
        assert_eq!(resolve_stored_theme(Some("nord"), None), "nord");
        assert_eq!(
            resolve_stored_theme(Some("missing"), None),
            APPLICATION_THEME_ID
        );
        assert_eq!(resolve_stored_theme(Some(""), None), APPLICATION_THEME_ID);
        assert_eq!(resolve_stored_theme(None, None), APPLICATION_THEME_ID);

        let mut custom = BTreeMap::new();
        custom.insert("my-custom".to_owned(), sample_theme("my-custom", "My Custom"));
        assert_eq!(
            resolve_stored_theme(Some("my-custom"), Some(&custom)),
            "my-custom"
        );
    }

    #[test]
    fn migrates_legacy_theme_id_on_init_and_clears_stale_css_caches() {
        let storage = Arc::new(MemoryKvStorage::new());
        storage.set_raw(STORAGE_KEY_THEME_ID, LEGACY_DEFAULT_THEME_ID);
        storage.set_raw(STORAGE_KEY_THEME_CSS_LIGHT, "--old-light: #fff;");
        storage.set_raw(STORAGE_KEY_THEME_CSS_DARK, "--old-dark: #000;");

        let provider = ThemeProvider::new(ThemeProps {
            storage: Some(Arc::clone(&storage) as Arc<dyn KvStorage>),
            system_mode: Some(Arc::new(|| ColorMode::Dark)),
            ..ThemeProps::default()
        });
        let theme = use_theme(Some(&provider)).unwrap();

        assert_eq!(theme.theme_id(), APPLICATION_THEME_ID);
        assert_eq!(theme.color_scheme(), ColorScheme::System);
        assert_eq!(theme.mode(), ColorMode::Dark);
        assert_eq!(
            storage.get_raw(STORAGE_KEY_THEME_ID).as_deref(),
            Some(APPLICATION_THEME_ID)
        );
        assert_eq!(storage.get_raw(STORAGE_KEY_THEME_CSS_LIGHT), None);
        assert_eq!(storage.get_raw(STORAGE_KEY_THEME_CSS_DARK), None);

        let applied = theme.last_applied().unwrap();
        assert_eq!(applied.data_theme, "application");
        assert_eq!(applied.data_color_theme, APPLICATION_THEME_ID);
        assert_eq!(applied.data_color_scheme, ColorMode::Dark);
        assert_eq!(applied.background_color, "#07080a");
        assert!(applied.full_css.contains("color-scheme: dark;"));
        assert!(applied.full_css.contains("--text-mix-blend-mode: plus-lighter;"));
    }

    #[test]
    fn switches_loads_caches_and_reverts_application_theme() {
        let storage = Arc::new(MemoryKvStorage::new());
        let applied_events = Arc::new(Mutex::new(Vec::<(String, ColorMode, ColorScheme)>::new()));
        let events_cb = Arc::clone(&applied_events);

        let controller = ThemeController::new(ThemeProps {
            storage: Some(Arc::clone(&storage) as Arc<dyn KvStorage>),
            theme_loader: Some(Arc::new(|id| match id {
                "nord" => Some(sample_theme("nord", "Nord")),
                _ => None,
            })),
            on_theme_applied: Some(Arc::new(
                move |theme: &DesktopTheme, mode: ColorMode, scheme: ColorScheme| {
                    events_cb
                        .lock()
                        .unwrap()
                        .push((theme.id.clone(), mode, scheme));
                },
            )),
            ..ThemeProps::default()
        });

        assert!(!controller.set_theme(""));
        assert!(!controller.set_theme("does-not-exist"));
        assert_eq!(controller.theme_id(), APPLICATION_THEME_ID);

        assert!(controller.set_theme("nord"));
        assert_eq!(controller.theme_id(), "nord");
        assert_eq!(storage.get_raw(STORAGE_KEY_THEME_ID).as_deref(), Some("nord"));
        assert!(storage.get_raw(STORAGE_KEY_THEME_CSS_LIGHT).is_some());
        assert!(storage.get_raw(STORAGE_KEY_THEME_CSS_DARK).is_some());
        assert_eq!(controller.name("nord"), "Nord");
        assert_eq!(controller.name("tokyonight"), "Tokyonight");
        assert_eq!(controller.name("unknown-x"), "unknown-x");

        controller.set_color_scheme(ColorScheme::Dark);
        assert_eq!(controller.color_scheme(), ColorScheme::Dark);
        assert_eq!(controller.mode(), ColorMode::Dark);
        assert_eq!(
            storage.get_raw(STORAGE_KEY_COLOR_SCHEME).as_deref(),
            Some("dark")
        );

        assert!(controller.set_theme(APPLICATION_THEME_ID));
        assert_eq!(
            storage.get_raw(STORAGE_KEY_THEME_ID).as_deref(),
            Some(APPLICATION_THEME_ID)
        );
        assert_eq!(storage.get_raw(STORAGE_KEY_THEME_CSS_LIGHT), None);
        assert_eq!(storage.get_raw(STORAGE_KEY_THEME_CSS_DARK), None);
        assert!(applied_events.lock().unwrap().len() >= 3);
    }

    #[test]
    fn preview_commit_cancel_and_custom_theme_registration() {
        let storage = Arc::new(MemoryKvStorage::new());
        let controller = ThemeController::new(ThemeProps {
            storage: Some(Arc::clone(&storage) as Arc<dyn KvStorage>),
            theme_loader: Some(Arc::new(|id| match id {
                "nord" => Some(sample_theme("nord", "Nord")),
                _ => None,
            })),
            ..ThemeProps::default()
        });

        controller.register_theme(sample_theme("custom-lab", "Custom Lab"));
        let ids = controller.ids();
        assert!(ids.contains(&"nord".to_owned()));
        assert!(ids.contains(&APPLICATION_THEME_ID.to_owned()));
        assert!(ids.contains(&"custom-lab".to_owned()));
        assert_eq!(controller.name("custom-lab"), "Custom Lab");

        // Preview does not mutate persisted themeId or colorScheme
        controller.preview_theme("nord");
        controller.preview_color_scheme(ColorScheme::Dark);
        assert_eq!(controller.theme_id(), APPLICATION_THEME_ID);
        assert_eq!(controller.color_scheme(), ColorScheme::System);
        assert_eq!(controller.preview_theme_id().as_deref(), Some("nord"));
        assert_eq!(controller.preview_scheme(), Some(ColorScheme::Dark));
        let applied = controller.last_applied().unwrap();
        assert_eq!(applied.data_color_theme, "nord");
        assert_eq!(applied.data_color_scheme, ColorMode::Dark);

        // Cancel restores active theme
        controller.cancel_preview();
        assert_eq!(controller.preview_theme_id(), None);
        assert_eq!(controller.preview_scheme(), None);
        assert_eq!(
            controller.last_applied().unwrap().data_color_theme,
            APPLICATION_THEME_ID
        );

        // Commit persists previewed theme and scheme
        controller.preview_theme("custom-lab");
        controller.preview_color_scheme(ColorScheme::Dark);
        controller.commit_preview();
        assert_eq!(controller.theme_id(), "custom-lab");
        assert_eq!(controller.color_scheme(), ColorScheme::Dark);
        assert_eq!(controller.mode(), ColorMode::Dark);
        assert_eq!(
            storage.get_raw(STORAGE_KEY_THEME_ID).as_deref(),
            Some("custom-lab")
        );
        assert_eq!(
            storage.get_raw(STORAGE_KEY_COLOR_SCHEME).as_deref(),
            Some("dark")
        );
    }

    #[test]
    fn handles_storage_events_system_mode_changes_and_missing_provider() {
        let storage = Arc::new(MemoryKvStorage::new());
        let controller = ThemeController::new(ThemeProps {
            storage: Some(Arc::clone(&storage) as Arc<dyn KvStorage>),
            theme_loader: Some(Arc::new(|id| match id {
                "dracula" => Some(sample_theme("dracula", "Dracula")),
                _ => None,
            })),
            ..ThemeProps::default()
        });

        controller.on_system_mode_change(ColorMode::Dark);
        assert_eq!(controller.mode(), ColorMode::Dark);

        controller.on_storage_event(STORAGE_KEY_THEME_ID, Some("dracula"));
        assert_eq!(controller.theme_id(), "dracula");
        assert!(storage.get_raw(STORAGE_KEY_THEME_CSS_DARK).is_some());

        controller.on_storage_event(STORAGE_KEY_COLOR_SCHEME, Some("light"));
        assert_eq!(controller.color_scheme(), ColorScheme::Light);
        assert_eq!(controller.mode(), ColorMode::Light);

        // System change is ignored when scheme is explicitly light
        controller.on_system_mode_change(ColorMode::Dark);
        assert_eq!(controller.mode(), ColorMode::Light);

        // Legacy storage event migrates back to application and clears CSS caches
        controller.on_storage_event(STORAGE_KEY_THEME_ID, Some(LEGACY_DEFAULT_THEME_ID));
        assert_eq!(controller.theme_id(), APPLICATION_THEME_ID);
        assert_eq!(storage.get_raw(STORAGE_KEY_THEME_CSS_DARK), None);

        let Err(err) = use_theme(None) else {
            panic!("expected error outside ThemeProvider");
        };
        assert_eq!(
            err.to_string(),
            "Theme context must be used within a context provider"
        );
    }
}
