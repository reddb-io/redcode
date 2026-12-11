//! 1:1 port of `packages/app/src/runtime/extension/settings-pages.ts`.

use crate::gui_extensions::sdk::registries::{
    SettingsAvailability, SettingsHostPage, SettingsHostSection, SettingsPage,
};
use crate::runtime::platform::platform::PlatformKind;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Mobile viewport breakpoint matching `createMediaQuery("(max-width: 767px)")`.
pub const MOBILE_MAX_WIDTH_PX: f64 = 767.0;

pub fn is_mobile_viewport(width_px: f64) -> bool {
    width_px <= MOBILE_MAX_WIDTH_PX
}

/// A settings page contribution item as exposed by the extension host (`Item<SettingsPage>`).
#[derive(Clone)]
pub struct SettingsPageItem {
    pub key: String,
    pub extension: String,
    pub value: SettingsPage,
}

/// Reactive accessor returning contributed settings pages in contribution order.
pub type SettingsPageSource = Arc<dyn Fn() -> Vec<SettingsPageItem> + Send + Sync>;

/// Reactive accessor reporting whether the current viewport matches `(max-width: 767px)`.
pub type MobileAccessor = Arc<dyn Fn() -> bool + Send + Sync>;

/// Extension settings pages that apply to the current platform and viewport (`createSettingsPages`).
#[derive(Clone)]
pub struct SettingsPages {
    source: SettingsPageSource,
    platform: PlatformKind,
    mobile: MobileAccessor,
}

impl SettingsPages {
    /// All applicable settings page contributions (standalone pages, host-page sections, and rows).
    pub fn items(&self) -> Vec<SettingsPageItem> {
        let is_mobile = (self.mobile)();
        (self.source)()
            .into_iter()
            .filter(|item| match item.value.available {
                Some(SettingsAvailability::Desktop) => self.platform == PlatformKind::Desktop,
                Some(SettingsAvailability::Mobile) => is_mobile,
                None => true,
            })
            .collect()
    }

    /// Settings pages without a host page, in contribution order.
    pub fn pages(&self) -> Vec<SettingsPageItem> {
        self.items()
            .into_iter()
            .filter(|item| item.value.page.is_none())
            .collect()
    }

    /// The tab ids of standalone settings [`Self::pages`].
    pub fn tabs(&self) -> BTreeSet<String> {
        self.pages()
            .into_iter()
            .map(|item| item.value.id)
            .collect()
    }

    /// Sections on a host page, or with `section`, the rows placed in that host section.
    pub fn sections(
        &self,
        page: SettingsHostPage,
        section: Option<SettingsHostSection>,
    ) -> Vec<SettingsPageItem> {
        self.items()
            .into_iter()
            .filter(|item| item.value.page == Some(page) && item.value.section == section)
            .collect()
    }
}

/// Extension settings pages that apply to this platform and viewport (`createSettingsPages`).
pub fn create_settings_pages(
    source: SettingsPageSource,
    platform: PlatformKind,
    mobile: MobileAccessor,
) -> SettingsPages {
    SettingsPages {
        source,
        platform,
        mobile,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn page_item(
        extension: &str,
        id: &str,
        page: Option<SettingsHostPage>,
        section: Option<SettingsHostSection>,
        available: Option<SettingsAvailability>,
    ) -> SettingsPageItem {
        SettingsPageItem {
            key: format!("{extension}/{id}"),
            extension: extension.to_owned(),
            value: SettingsPage {
                id: id.to_owned(),
                page,
                section,
                title: id.to_owned(),
                icon: None,
                available,
                entries: Vec::new(),
                render: Arc::new(|_| String::new()),
            },
        }
    }

    #[test]
    fn filters_by_platform_and_reactive_mobile_viewport() {
        let all = Arc::new(vec![
            page_item("ext", "always-page", None, None, None),
            page_item(
                "ext",
                "desktop-page",
                None,
                None,
                Some(SettingsAvailability::Desktop),
            ),
            page_item(
                "ext",
                "mobile-page",
                None,
                None,
                Some(SettingsAvailability::Mobile),
            ),
            page_item(
                "ext",
                "general-section",
                Some(SettingsHostPage::General),
                None,
                None,
            ),
            page_item(
                "ext",
                "general-row",
                Some(SettingsHostPage::General),
                Some(SettingsHostSection::General),
                None,
            ),
            page_item(
                "ext",
                "servers-desktop",
                Some(SettingsHostPage::Servers),
                None,
                Some(SettingsAvailability::Desktop),
            ),
            page_item(
                "ext",
                "extensions-plugins",
                Some(SettingsHostPage::Extensions),
                Some(SettingsHostSection::Plugins),
                None,
            ),
        ]);

        let mobile_flag = Arc::new(AtomicBool::new(false));
        let desktop_pages = {
            let items = Arc::clone(&all);
            let mobile = Arc::clone(&mobile_flag);
            create_settings_pages(
                Arc::new(move || (*items).clone()),
                PlatformKind::Desktop,
                Arc::new(move || mobile.load(Ordering::SeqCst)),
            )
        };

        // Wide desktop viewport: includes always + desktop, excludes mobile.
        let page_ids: Vec<String> = desktop_pages
            .pages()
            .into_iter()
            .map(|p| p.value.id)
            .collect();
        assert_eq!(page_ids, vec!["always-page", "desktop-page"]);
        assert_eq!(
            desktop_pages.tabs(),
            BTreeSet::from(["always-page".to_owned(), "desktop-page".to_owned()])
        );

        // Sections on host page vs rows in host section.
        let general_sections: Vec<String> = desktop_pages
            .sections(SettingsHostPage::General, None)
            .into_iter()
            .map(|p| p.value.id)
            .collect();
        assert_eq!(general_sections, vec!["general-section"]);

        let general_rows: Vec<String> = desktop_pages
            .sections(SettingsHostPage::General, Some(SettingsHostSection::General))
            .into_iter()
            .map(|p| p.value.id)
            .collect();
        assert_eq!(general_rows, vec!["general-row"]);

        let servers_sections: Vec<String> = desktop_pages
            .sections(SettingsHostPage::Servers, None)
            .into_iter()
            .map(|p| p.value.id)
            .collect();
        assert_eq!(servers_sections, vec!["servers-desktop"]);

        let plugins_rows: Vec<String> = desktop_pages
            .sections(
                SettingsHostPage::Extensions,
                Some(SettingsHostSection::Plugins),
            )
            .into_iter()
            .map(|p| p.value.id)
            .collect();
        assert_eq!(plugins_rows, vec!["extensions-plugins"]);

        // Narrow viewport enables mobile-only pages reactively.
        mobile_flag.store(true, Ordering::SeqCst);
        let narrow_page_ids: Vec<String> = desktop_pages
            .pages()
            .into_iter()
            .map(|p| p.value.id)
            .collect();
        assert_eq!(
            narrow_page_ids,
            vec!["always-page", "desktop-page", "mobile-page"]
        );

        // Web platform excludes desktop-only pages and sections.
        let web_pages = {
            let items = Arc::clone(&all);
            create_settings_pages(
                Arc::new(move || (*items).clone()),
                PlatformKind::Web,
                Arc::new(|| false),
            )
        };
        let web_page_ids: Vec<String> = web_pages
            .pages()
            .into_iter()
            .map(|p| p.value.id)
            .collect();
        assert_eq!(web_page_ids, vec!["always-page"]);
        assert!(
            web_pages
                .sections(SettingsHostPage::Servers, None)
                .is_empty()
        );
    }

    #[test]
    fn mobile_viewport_matches_max_width_767_px() {
        assert!(is_mobile_viewport(320.0));
        assert!(is_mobile_viewport(767.0));
        assert!(!is_mobile_viewport(767.5));
        assert!(!is_mobile_viewport(768.0));
    }
}
