//! 1:1 headless port of `packages/session-ui/src/context/markdown.tsx`.
//!
//! Host-independent markdown context and provider inheritance model (Rule 6 — no JSX/DOM).

use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownImageBlob {
    pub bytes: Vec<u8>,
    pub mime: Option<String>,
}

pub type ReadMarkdownImage = Arc<dyn Fn(&str) -> Option<MarkdownImageBlob> + Send + Sync>;

/// Open a local file path linked from markdown. The path is decoded and may be relative or absolute.
pub type OpenMarkdownLocalFile = Arc<dyn Fn(&str) + Send + Sync>;

/// Whether an inline-code path names a file that exists. Inline code is styled as a file link
/// only when this says yes; without it, inline code stays plain.
pub type MarkdownLocalFileExists = Arc<dyn Fn(&str) -> bool + Send + Sync>;

pub type OpenMarkdownSession = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Clone, Default)]
pub struct MarkdownProviderProps {
    pub read_image: Option<ReadMarkdownImage>,
    pub open_local_file: Option<OpenMarkdownLocalFile>,
    pub local_file_exists: Option<MarkdownLocalFileExists>,
    pub open_session: Option<OpenMarkdownSession>,
}

#[derive(Clone, Default)]
pub struct MarkdownContextValue {
    pub read_image: Option<ReadMarkdownImage>,
    pub open_local_file: Option<OpenMarkdownLocalFile>,
    pub local_file_exists: Option<MarkdownLocalFileExists>,
    pub open_session: Option<OpenMarkdownSession>,
}

impl MarkdownContextValue {
    pub fn read_image(&self, path: &str) -> Option<MarkdownImageBlob> {
        self.read_image.as_ref().and_then(|f| f(path))
    }

    pub fn open_local_file(&self, path: &str) -> bool {
        if let Some(ref f) = self.open_local_file {
            f(path);
            true
        } else {
            false
        }
    }

    pub fn local_file_exists(&self, path: &str) -> Option<bool> {
        self.local_file_exists.as_ref().map(|f| f(path))
    }

    pub fn open_session(&self, session_id: &str) -> bool {
        if let Some(ref f) = self.open_session {
            f(session_id);
            true
        } else {
            false
        }
    }
}

/// Headless provider mirroring `MarkdownProvider` in `packages/session-ui/src/context/markdown.tsx`.
///
/// Matches the exact inheritance semantics of the TypeScript provider:
/// - `read_image` and `open_local_file` come strictly from `props` (NOT inherited from `parent`).
/// - `local_file_exists` and `open_session` fall back to `parent` when omitted on `props`.
#[derive(Clone, Default)]
pub struct MarkdownProvider {
    value: MarkdownContextValue,
}

impl MarkdownProvider {
    pub fn new(props: MarkdownProviderProps, parent: Option<&MarkdownProvider>) -> Self {
        let parent_ctx = use_markdown(parent);
        Self {
            value: MarkdownContextValue {
                read_image: props.read_image,
                open_local_file: props.open_local_file,
                local_file_exists: props
                    .local_file_exists
                    .or_else(|| parent_ctx.and_then(|p| p.local_file_exists.clone())),
                open_session: props
                    .open_session
                    .or_else(|| parent_ctx.and_then(|p| p.open_session.clone())),
            },
        }
    }

    pub fn value(&self) -> &MarkdownContextValue {
        &self.value
    }

    pub fn into_value(self) -> MarkdownContextValue {
        self.value
    }
}

/// Mirrors `useMarkdown = () => useContext(context)`: returns `None` when outside a provider.
pub fn use_markdown(provider: Option<&MarkdownProvider>) -> Option<&MarkdownContextValue> {
    provider.map(MarkdownProvider::value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn returns_none_outside_provider() {
        assert!(use_markdown(None).is_none());
    }

    #[test]
    fn inherits_local_file_exists_and_open_session_but_not_read_image_or_open_local_file() {
        let opened_files = Arc::new(Mutex::new(Vec::<String>::new()));
        let opened_sessions = Arc::new(Mutex::new(Vec::<String>::new()));

        let files_cb = Arc::clone(&opened_files);
        let sessions_cb = Arc::clone(&opened_sessions);

        let parent = MarkdownProvider::new(
            MarkdownProviderProps {
                read_image: Some(Arc::new(|path| {
                    Some(MarkdownImageBlob {
                        bytes: path.as_bytes().to_vec(),
                        mime: Some("image/png".to_owned()),
                    })
                })),
                open_local_file: Some(Arc::new(move |path| {
                    files_cb.lock().unwrap().push(path.to_owned());
                })),
                local_file_exists: Some(Arc::new(|path| path == "src/lib.rs")),
                open_session: Some(Arc::new(move |id| {
                    sessions_cb.lock().unwrap().push(id.to_owned());
                })),
            },
            None,
        );

        let child = MarkdownProvider::new(MarkdownProviderProps::default(), Some(&parent));
        let ctx = use_markdown(Some(&child)).unwrap();

        // Not inherited from parent
        assert!(ctx.read_image("chart.png").is_none());
        assert!(!ctx.open_local_file("src/lib.rs"));
        assert!(opened_files.lock().unwrap().is_empty());

        // Inherited from parent
        assert_eq!(ctx.local_file_exists("src/lib.rs"), Some(true));
        assert_eq!(ctx.local_file_exists("missing.rs"), Some(false));
        assert!(ctx.open_session("ses_42"));
        assert_eq!(*opened_sessions.lock().unwrap(), vec!["ses_42".to_owned()]);
    }

    #[test]
    fn child_overrides_inherited_callbacks_when_supplied() {
        let parent = MarkdownProvider::new(
            MarkdownProviderProps {
                local_file_exists: Some(Arc::new(|_| true)),
                ..MarkdownProviderProps::default()
            },
            None,
        );
        let child = MarkdownProvider::new(
            MarkdownProviderProps {
                local_file_exists: Some(Arc::new(|_| false)),
                ..MarkdownProviderProps::default()
            },
            Some(&parent),
        );
        assert_eq!(
            use_markdown(Some(&child)).unwrap().local_file_exists("any"),
            Some(false)
        );
    }
}
