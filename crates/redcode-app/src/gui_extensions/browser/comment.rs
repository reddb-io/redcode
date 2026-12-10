//! 1:1 port of `packages/gui-extensions/src/browser/comment.ts`.

use crate::gui_extensions::browser::ipc::PaneElement;
use crate::gui_extensions::sdk::{ComposerNote, LiveNote};
use crate::plugin_browser::rpc::{Ref as BrowserRef, TabID};
use crate::util::uuid::uuid;
use serde::{Deserialize, Serialize};

/// A comment on a picked element. The ref is absent once the page navigated.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementComment {
    pub origin: String,
    #[serde(rename = "tabID")]
    pub tab_id: TabID,
    pub url: String,
    pub element: PaneElement,
    pub comment: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageNoteInput {
    pub origin: String,
    pub tab_id: TabID,
    pub url: String,
    pub title: String,
    pub label: String,
    pub comment: String,
}

/// The tab a note's href names, and its element ref while the note is live.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteHref {
    pub tab_id: TabID,
    pub r#ref: Option<BrowserRef>,
}

/// The composer note for a comment. A ref names an element only inside the desktop process that picked
/// it; a later process can hand the same ref to another element, so only the live note carries it.
pub fn comment_note(input: &ElementComment) -> ComposerNote {
    let ref_val = input.element.r#ref.as_ref();
    let live = ref_val.map(|r| LiveNote {
        subject: subject(input, Some(r.as_str())),
        href: Some(format!("{}#{}", input.tab_id.as_str(), r.as_str())),
    });

    ComposerNote {
        origin: input.origin.clone(),
        comment_id: uuid(),
        label: input.element.label.clone(),
        icon: "select-element".to_string(),
        subject: subject(input, None),
        comment: input.comment.clone(),
        href: Some(input.tab_id.as_str().to_string()),
        live,
    }
}

/// The composer note for a comment on a whole page; its chip shows the page's tab again.
pub fn page_note(input: &PageNoteInput) -> ComposerNote {
    let title = if input.title.is_empty() {
        String::new()
    } else {
        format!(
            " titled {}",
            serde_json::to_string(&input.title).unwrap_or_default()
        )
    };

    ComposerNote {
        origin: input.origin.clone(),
        comment_id: uuid(),
        label: input.label.clone(),
        icon: "outline-globe".to_string(),
        subject: format!(
            "the page in browser tab {} at {}{title}",
            input.tab_id.as_str(),
            input.url
        ),
        comment: input.comment.clone(),
        href: Some(input.tab_id.as_str().to_string()),
        live: None,
    }
}

/// The tab a note's href names, and its element ref while the note is live.
pub fn read_href(href: &str) -> Option<NoteHref> {
    let mut parts = href.split('#');
    let raw_tab = parts.next()?;
    let raw_ref = parts.next();
    let tab_id = TabID::parse(raw_tab).ok()?;
    let r#ref = raw_ref
        .filter(|r| !r.is_empty())
        .and_then(|r| BrowserRef::parse(r).ok());
    Some(NoteHref { tab_id, r#ref })
}

fn subject(input: &ElementComment, ref_str: Option<&str>) -> String {
    let element = &input.element;
    let mut details: Vec<String> = Vec::new();

    if let Some(ref role) = element.role
        && !role.is_empty()
    {
        details.push(format!("role {role}"));
    }
    if let Some(ref name) = element.name
        && !name.is_empty()
    {
        details.push(format!(
            "accessible name {}",
            serde_json::to_string(name).unwrap_or_default()
        ));
    }
    if let Some(ref text) = element.text
        && !text.is_empty()
        && element.name.as_deref() != Some(text.as_str())
    {
        let clipped: String = text.chars().take(80).collect();
        details.push(format!(
            "text {}",
            serde_json::to_string(&clipped).unwrap_or_default()
        ));
    }
    if !element.selector.is_empty() {
        let shadow = if element.selector.contains(" >>> ") {
            " (\">>>\" enters a shadow root)"
        } else {
            ""
        };
        details.push(format!(
            "selector {}{shadow}",
            serde_json::to_string(&element.selector).unwrap_or_default()
        ));
    }
    if let Some(r) = ref_str
        && !r.is_empty()
    {
        details.push(format!(
            "browser ref @{r}, usable as ref in any browser tool including browser.evaluate until the page navigates"
        ));
    }

    let label_json = serde_json::to_string(&element.label).unwrap_or_default();
    let suffix = if details.is_empty() {
        String::new()
    } else {
        format!(" ({})", details.join("; "))
    };
    format!(
        "the {label_json} element in browser tab {} at {}{suffix}",
        input.tab_id.as_str(),
        input.url
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_comment() -> ElementComment {
        ElementComment {
            origin: "browser".to_string(),
            tab_id: TabID::make("tab_00000000-0000-4000-8000-000000000000"),
            url: "http://localhost:5173/".to_string(),
            element: PaneElement {
                r#ref: Some(BrowserRef::make("e42")),
                selector: "#save".to_string(),
                label: "button#save".to_string(),
                role: None,
                name: None,
                text: None,
            },
            comment: "Rename this".to_string(),
        }
    }

    #[test]
    fn explains_selector_crossing_into_shadow_root() {
        let base = base_comment();
        let mut shadow = base.clone();
        shadow.element.selector = "#card >>> div > button".to_string();

        assert!(
            comment_note(&shadow)
                .subject
                .contains("selector \"#card >>> div > button\" (\">>>\" enters a shadow root)")
        );
        assert!(!comment_note(&base).subject.contains("shadow root"));
    }

    #[test]
    fn leaves_out_selector_that_was_too_long_to_keep() {
        let mut no_selector = base_comment();
        no_selector.element.selector = String::new();
        assert_eq!(
            comment_note(&no_selector).live.unwrap().subject,
            "the \"button#save\" element in browser tab tab_00000000-0000-4000-8000-000000000000 at http://localhost:5173/ (browser ref @e42, usable as ref in any browser tool including browser.evaluate until the page navigates)"
        );
    }
}
