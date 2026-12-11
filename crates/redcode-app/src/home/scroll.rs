//! 1:1 port of `packages/app/src/home/scroll.ts`.
//!
//! Headless sticky-header opacity controller for the Home session list (Rule 6: no DOM/JSX).

use crate::home::sessions::records::HomeSessionRecord;
use crate::shell::navigation::model::NavigationDay;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

pub const HOME_SESSION_HEADER_STICKY_TOP: f64 = 12.0;

pub const HOME_SESSION_HEADER_TEXT_HEIGHT: f64 = 16.0;

pub const HOME_SESSION_HEADER_FADE_DISTANCE: f64 = 16.0;

pub type HomeSessionGroupId = NavigationDay;

/// Day-bucketed group of Home session records (`HomeSessionGroup` in `home/sessions/controller.tsx`).
#[derive(Clone, Debug, PartialEq)]
pub struct HomeSessionGroup {
    pub id: HomeSessionGroupId,
    pub title: String,
    pub sessions: Vec<HomeSessionRecord>,
}

pub type HomeSessionGroupsAccessor = Arc<dyn Fn() -> Vec<HomeSessionGroup> + Send + Sync>;

/// Headless scroll viewport metrics replacing `HTMLDivElement` (`scrollTop`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HomeScrollViewportMetrics {
    pub scroll_top: f64,
}

/// Headless sticky-header metrics replacing `HTMLDivElement` (`offsetTop` and computed `top`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HomeScrollHeaderMetrics {
    pub offset_top: f64,
    pub computed_top: Option<f64>,
}

struct HomeScrollState {
    title_opacity: HashMap<HomeSessionGroupId, f64>,
    header_refs: HashMap<HomeSessionGroupId, HomeScrollHeaderMetrics>,
    header_offsets: HashMap<HomeSessionGroupId, f64>,
    viewport: Option<HomeScrollViewportMetrics>,
    content_attached: bool,
    sticky_top: f64,
    disposed: bool,
}

impl Default for HomeScrollState {
    fn default() -> Self {
        Self {
            title_opacity: HashMap::new(),
            header_refs: HashMap::new(),
            header_offsets: HashMap::new(),
            viewport: None,
            content_attached: false,
            sticky_top: HOME_SESSION_HEADER_STICKY_TOP,
            disposed: false,
        }
    }
}

/// Viewport sub-API mirroring `controller.viewport` in `home/scroll.ts`.
#[derive(Clone)]
pub struct HomeScrollViewport {
    controller: HomeScrollController,
}

impl HomeScrollViewport {
    pub fn set_viewport(&self, metrics: HomeScrollViewportMetrics) {
        self.controller.set_viewport(metrics);
    }

    pub fn update(&self, scroll_top: f64) {
        self.controller.update(scroll_top);
    }
}

/// Header sub-API mirroring `controller.header` in `home/scroll.ts`.
#[derive(Clone)]
pub struct HomeScrollHeader {
    controller: HomeScrollController,
}

impl HomeScrollHeader {
    pub fn set_content(&self, attached: bool) {
        self.controller.set_content(attached);
    }

    pub fn set_header(&self, id: HomeSessionGroupId, metrics: HomeScrollHeaderMetrics) {
        self.controller.set_header(id, metrics);
    }

    pub fn title_opacity(&self, id: HomeSessionGroupId) -> f64 {
        self.controller.title_opacity(id)
    }
}

/// Headless Home scroll controller matching `HomeScrollController` in `home/scroll.ts`.
#[derive(Clone)]
pub struct HomeScrollController {
    groups: HomeSessionGroupsAccessor,
    state: Arc<Mutex<HomeScrollState>>,
}

impl HomeScrollController {
    pub fn viewport(&self) -> HomeScrollViewport {
        HomeScrollViewport {
            controller: self.clone(),
        }
    }

    pub fn header(&self) -> HomeScrollHeader {
        HomeScrollHeader {
            controller: self.clone(),
        }
    }

    /// Reconciles cached header refs/offsets when the group list changes (mirrors `createEffect`).
    pub fn reconcile_groups(&self) {
        let items = (self.groups)();
        let ids: HashSet<HomeSessionGroupId> = items.iter().map(|group| group.id).collect();
        {
            let mut state = self.state.lock().unwrap();
            if state.disposed {
                return;
            }
            state.header_refs.retain(|id, _| ids.contains(id));
            state.header_offsets.retain(|id, _| ids.contains(id));
            if items.is_empty() {
                state.content_attached = false;
            }
        }
        self.update_position_cache();
    }

    pub fn set_viewport(&self, metrics: HomeScrollViewportMetrics) {
        {
            let mut state = self.state.lock().unwrap();
            if state.disposed {
                return;
            }
            state.viewport = Some(metrics);
        }
        self.update_position_cache();
    }

    pub fn set_content(&self, attached: bool) {
        {
            let mut state = self.state.lock().unwrap();
            if state.disposed {
                return;
            }
            state.content_attached = attached;
        }
        self.update_position_cache();
    }

    pub fn set_header(&self, id: HomeSessionGroupId, metrics: HomeScrollHeaderMetrics) {
        {
            let mut state = self.state.lock().unwrap();
            if state.disposed {
                return;
            }
            state.header_refs.insert(id, metrics);
        }
        self.update_position_cache();
    }

    /// Recomputes cached header offsets and sticky-top CSS inset, then updates opacities.
    pub fn update_position_cache(&self) {
        let items = (self.groups)();
        let scroll_top = {
            let mut state = self.state.lock().unwrap();
            if state.disposed {
                return;
            }
            let Some(viewport) = state.viewport else {
                return;
            };

            if let Some(first_header) = items
                .iter()
                .find_map(|group| state.header_refs.get(&group.id))
                && let Some(top) = first_header.computed_top
                && top.is_finite()
            {
                state.sticky_top = top;
            }

            for group in &items {
                if let Some(header) = state.header_refs.get(&group.id).copied() {
                    state.header_offsets.insert(group.id, header.offset_top);
                }
            }

            viewport.scroll_top
        };

        self.update(scroll_top);
    }

    /// Recomputes each group header's rounded title opacity (`0.0..=1.0`, 3 decimal places)
    /// for the given `scroll_top`.
    pub fn update(&self, scroll_top: f64) {
        let items = (self.groups)();
        let mut state = self.state.lock().unwrap();
        if state.disposed {
            return;
        }
        if let Some(viewport) = state.viewport.as_mut() {
            viewport.scroll_top = scroll_top;
        }

        let fade_end = state.sticky_top + HOME_SESSION_HEADER_TEXT_HEIGHT;
        for (index, group) in items.iter().enumerate() {
            let next_offset = items[index + 1..]
                .iter()
                .find_map(|item| state.header_offsets.get(&item.id).copied());

            let next_top = next_offset.map(|offset| offset - scroll_top);
            let opacity = match next_top {
                None => 1.0,
                Some(top) => ((top - fade_end) / HOME_SESSION_HEADER_FADE_DISTANCE).clamp(0.0, 1.0),
            };
            let rounded = (opacity * 1000.0).round() / 1000.0;
            state.title_opacity.insert(group.id, rounded);
        }
    }

    pub fn title_opacity(&self, id: HomeSessionGroupId) -> f64 {
        self.state
            .lock()
            .unwrap()
            .title_opacity
            .get(&id)
            .copied()
            .unwrap_or(1.0)
    }

    pub fn content_attached(&self) -> bool {
        self.state.lock().unwrap().content_attached
    }

    pub fn sticky_top(&self) -> f64 {
        self.state.lock().unwrap().sticky_top
    }

    pub fn dispose(&self) {
        let mut state = self.state.lock().unwrap();
        state.disposed = true;
        state.content_attached = false;
    }
}

/// Creates a [`HomeScrollController`] mirroring `createHomeScrollController`.
pub fn create_home_scroll_controller(groups: HomeSessionGroupsAccessor) -> HomeScrollController {
    let controller = HomeScrollController {
        groups,
        state: Arc::new(Mutex::new(HomeScrollState::default())),
    };
    controller.reconcile_groups();
    controller
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(id: HomeSessionGroupId, title: &str) -> HomeSessionGroup {
        HomeSessionGroup {
            id,
            title: title.to_owned(),
            sessions: Vec::new(),
        }
    }

    #[test]
    fn fades_sticky_header_opacity_as_next_section_approaches() {
        let groups = Arc::new(Mutex::new(vec![
            group(HomeSessionGroupId::Today, "Today"),
            group(HomeSessionGroupId::Yesterday, "Yesterday"),
            group(HomeSessionGroupId::Older, "Older"),
        ]));
        let groups_ref = Arc::clone(&groups);
        let scroll =
            create_home_scroll_controller(Arc::new(move || groups_ref.lock().unwrap().clone()));

        // Default opacity is 1.0 before any viewport or headers mount.
        assert_eq!(scroll.header().title_opacity(HomeSessionGroupId::Today), 1.0);

        scroll
            .viewport()
            .set_viewport(HomeScrollViewportMetrics { scroll_top: 0.0 });
        scroll.header().set_content(true);
        scroll.header().set_header(
            HomeSessionGroupId::Today,
            HomeScrollHeaderMetrics {
                offset_top: 0.0,
                computed_top: Some(12.0),
            },
        );
        scroll.header().set_header(
            HomeSessionGroupId::Yesterday,
            HomeScrollHeaderMetrics {
                offset_top: 100.0,
                computed_top: Some(12.0),
            },
        );
        scroll.header().set_header(
            HomeSessionGroupId::Older,
            HomeScrollHeaderMetrics {
                offset_top: 240.0,
                computed_top: Some(12.0),
            },
        );

        // fade_end = 12 + 16 = 28; fade starts at next_top = 44 (scroll_top = 56).
        assert_eq!(scroll.header().title_opacity(HomeSessionGroupId::Today), 1.0);
        assert_eq!(scroll.header().title_opacity(HomeSessionGroupId::Older), 1.0);

        // Halfway through fade: scroll_top = 64 -> next_top = 36 -> (36 - 28) / 16 = 0.5.
        scroll.viewport().update(64.0);
        assert_eq!(scroll.header().title_opacity(HomeSessionGroupId::Today), 0.5);
        assert_eq!(
            scroll.header().title_opacity(HomeSessionGroupId::Yesterday),
            1.0
        );

        // Fully faded once next header reaches fade_end: scroll_top = 72 -> next_top = 28 -> 0.0.
        scroll.viewport().update(72.0);
        assert_eq!(scroll.header().title_opacity(HomeSessionGroupId::Today), 0.0);
        // Last group has no successor so its opacity always stays 1.0.
        assert_eq!(scroll.header().title_opacity(HomeSessionGroupId::Older), 1.0);
    }

    #[test]
    fn applies_computed_sticky_top_and_prunes_removed_groups() {
        let groups = Arc::new(Mutex::new(vec![
            group(HomeSessionGroupId::Today, "Today"),
            group(HomeSessionGroupId::Week, "This week"),
        ]));
        let groups_ref = Arc::clone(&groups);
        let scroll =
            create_home_scroll_controller(Arc::new(move || groups_ref.lock().unwrap().clone()));

        scroll
            .viewport()
            .set_viewport(HomeScrollViewportMetrics { scroll_top: 0.0 });
        scroll.header().set_content(true);
        scroll.header().set_header(
            HomeSessionGroupId::Today,
            HomeScrollHeaderMetrics {
                offset_top: 0.0,
                computed_top: Some(20.0),
            },
        );
        scroll.header().set_header(
            HomeSessionGroupId::Week,
            HomeScrollHeaderMetrics {
                offset_top: 60.0,
                computed_top: None,
            },
        );

        assert_eq!(scroll.sticky_top(), 20.0);
        // fade_end = 20 + 16 = 36; scroll_top = 20 -> next_top = 40 -> (40 - 36) / 16 = 0.25.
        scroll.viewport().update(20.0);
        assert_eq!(scroll.header().title_opacity(HomeSessionGroupId::Today), 0.25);

        // Removing the second group restores Today's opacity to 1.0.
        groups.lock().unwrap().truncate(1);
        scroll.reconcile_groups();
        assert_eq!(scroll.header().title_opacity(HomeSessionGroupId::Today), 1.0);
        assert!(scroll.content_attached());

        // Clearing all groups detaches content.
        groups.lock().unwrap().clear();
        scroll.reconcile_groups();
        assert!(!scroll.content_attached());
    }
}
