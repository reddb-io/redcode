//! Types-first stub for `packages/app/src/settings/surface.tsx`.
//!
//! Re-exports `SettingsView` and related settings route types alongside the
//! headless `SettingsSurface` context contract so downstream modules can depend
//! on them before the full surface controller port lands.

pub use crate::settings::route::{
    SettingsExtensionTab, SettingsHostView, SettingsProjectParent, SettingsProjectTab,
    SettingsRootOrExtensionTab, SettingsRootTab, SettingsServerTab, SettingsSubtab,
    SettingsTransientView, SettingsView,
};
use crate::shell::state::layout::LayoutRoute;
use crate::ui::context::helper::{SimpleContext, create_simple_context};
use anyhow::Result;

pub const SETTINGS_SURFACE_CONTEXT_NAME: &str = "SettingsSurface";

/// Snapshot of settings search state owned by the settings surface controller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSearchState {
    pub query: String,
    pub origin: Option<SettingsView>,
    pub selected: String,
    pub highlighted: String,
    pub scroll_top: i64,
    pub activation: u64,
    pub expanded: bool,
}

impl Default for SettingsSearchState {
    fn default() -> Self {
        Self {
            query: String::new(),
            origin: None,
            selected: String::new(),
            highlighted: String::new(),
            scroll_top: 0,
            activation: 0,
            expanded: true,
        }
    }
}

/// Headless state contract matching `useSettingsSurface`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSurfaceState {
    pub active: bool,
    pub route: LayoutRoute,
    pub view: SettingsView,
    pub search: SettingsSearchState,
}

impl Default for SettingsSurfaceState {
    fn default() -> Self {
        Self {
            active: false,
            route: LayoutRoute::Home,
            view: SettingsView::Root {
                tab: SettingsRootTab::General.into(),
                subtab: None,
                target: None,
                search_activation: None,
            },
            search: SettingsSearchState::default(),
        }
    }
}

/// Headless provider wrapper matching `SettingsSurfaceProvider`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsSurfaceProvider {
    state: SettingsSurfaceState,
}

impl SettingsSurfaceProvider {
    pub fn new(state: SettingsSurfaceState) -> Self {
        Self { state }
    }

    pub fn state(&self) -> &SettingsSurfaceState {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut SettingsSurfaceState {
        &mut self.state
    }
}

/// Builds the `SimpleContext` descriptor for `SettingsSurface` (`gate: false`).
pub fn create_settings_surface_context()
-> SimpleContext<SettingsSurfaceState, SettingsSurfaceState> {
    create_simple_context(SETTINGS_SURFACE_CONTEXT_NAME, Some(false), |state| state)
}

/// Resolves the active settings surface state, mirroring `useSettingsSurface`.
pub fn use_settings_surface(
    provider: Option<&SettingsSurfaceProvider>,
) -> Result<&SettingsSurfaceState> {
    let ctx = create_settings_surface_context();
    ctx.require(provider.map(SettingsSurfaceProvider::state))
}
