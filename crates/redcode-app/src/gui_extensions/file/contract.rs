//! 1:1 port of `packages/gui-extensions/src/file/contract.ts`.
//!
//! Headless Rust contracts and registries exposed by the `file` extension (`FileTree`,
//! `OpenInApp`, and `FileViewer`) without DOM/JSX rendering (Rule 6).

use crate::gui_extensions::review::contract::ChangeKind;
use crate::gui_extensions::sdk::core::{Contract, Registry};
use crate::gui_extensions::sdk::{MountedSession, SessionScreen};
use crate::util::artifact::ArtifactKind;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, LazyLock};

/// Contract identifier for [`FileTree`] (`Contract.define<FileTree, "file.tree">("file.tree")`).
pub const FILE_TREE_CONTRACT_ID: &str = "file.tree";

/// Contract identifier for [`OpenInApp`] (`Contract.define<OpenInApp, "file.openInApp">("file.openInApp")`).
pub const OPEN_IN_APP_CONTRACT_ID: &str = "file.openInApp";

/// Registry identifier for [`FileViewer`] (`Registry.define<FileViewer>("file.viewer")`).
pub const FILE_VIEWER_REGISTRY_ID: &str = "file.viewer";

/// Callback invoked when the user selects a file in [`FileTree`] or its flat list.
pub type FileClickHandler = Arc<dyn Fn(&str) + Send + Sync>;

/// Callback reporting toolbar facts (e.g. `"3 sheets"`) from a [`FileViewer`].
pub type FileDetailsHandler = Arc<dyn Fn(&[String]) + Send + Sync>;

/// Callback reporting a viewer failure so the file view falls back to its binary placeholder.
pub type FileErrorHandler = Arc<dyn Fn(Option<&str>) + Send + Sync>;

/// Pre-flight byte validator for [`FileViewer::problem`].
pub type FileViewerProblemFn = Arc<dyn Fn(&[u8]) -> Option<String> + Send + Sync>;

/// Headless view renderer for [`FileViewer::view`].
pub type FileViewerViewFn = Arc<dyn Fn(FileViewerProps) -> String + Send + Sync>;

/// Props passed to [`FileTree::tree`].
#[derive(Clone)]
pub struct FileTreeProps {
    /// The session screen that owns the rendered files.
    pub screen: SessionScreen,
    pub session: MountedSession,
    /// The files to show, as a tree of only these paths.
    pub allowed: Vec<String>,
    pub kinds: Option<HashMap<String, ChangeKind>>,
    pub active: Option<String>,
    pub on_file_click: FileClickHandler,
}

impl FileTreeProps {
    /// Invokes [`Self::on_file_click`] with `path`.
    pub fn file_click(&self, path: &str) {
        (self.on_file_click)(path);
    }
}

impl fmt::Debug for FileTreeProps {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileTreeProps")
            .field("session", &self.session)
            .field("allowed", &self.allowed)
            .field("kinds", &self.kinds)
            .field("active", &self.active)
            .finish_non_exhaustive()
    }
}

/// Props passed to [`FileTree::list`].
#[derive(Clone)]
pub struct FileListProps {
    /// The session screen that owns the rendered files.
    pub screen: SessionScreen,
    pub session: MountedSession,
    pub files: Vec<String>,
    pub kinds: Option<HashMap<String, ChangeKind>>,
    pub active: Option<String>,
    /// Keyboard highlight of search results; takes over the selected row while set.
    pub highlighted: Option<String>,
    pub on_file_click: FileClickHandler,
}

impl FileListProps {
    /// Invokes [`Self::on_file_click`] with `path`.
    pub fn file_click(&self, path: &str) {
        (self.on_file_click)(path);
    }
}

impl fmt::Debug for FileListProps {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileListProps")
            .field("session", &self.session)
            .field("files", &self.files)
            .field("kinds", &self.kinds)
            .field("active", &self.active)
            .field("highlighted", &self.highlighted)
            .finish_non_exhaustive()
    }
}

/// The file browser's virtualized tree and flat list, for other panels that list workspace files.
pub trait FileTree: Send + Sync {
    fn tree(&self, props: FileTreeProps) -> String;
    fn list(&self, props: FileListProps) -> String;
}

/// Typed contract token matching `export const FileTree = Contract.define<FileTree, "file.tree">("file.tree")`.
pub static FILE_TREE_CONTRACT: LazyLock<Contract<Arc<dyn FileTree>>> =
    LazyLock::new(|| Contract::define(FILE_TREE_CONTRACT_ID));

/// Returns the typed [`Contract`] token for [`FileTree`].
pub fn file_tree_contract() -> Contract<Arc<dyn FileTree>> {
    FILE_TREE_CONTRACT.clone()
}

/// Props passed to [`OpenInApp::button`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenInAppProps {
    /// The session screen whose workspace opens.
    pub screen: SessionScreen,
    pub session: MountedSession,
}

/// The desktop "Open in" button, for a panel header that shows it in place of the tab strip's.
pub trait OpenInApp: Send + Sync {
    /// Returns `None` on the web or for a remote server. While it is mounted, the tab strip leaves out its own.
    fn button(&self, props: OpenInAppProps) -> Option<String>;
}

/// Typed contract token matching `export const OpenInApp = Contract.define<OpenInApp, "file.openInApp">("file.openInApp")`.
pub static OPEN_IN_APP_CONTRACT: LazyLock<Contract<Arc<dyn OpenInApp>>> =
    LazyLock::new(|| Contract::define(OPEN_IN_APP_CONTRACT_ID));

/// Returns the typed [`Contract`] token for [`OpenInApp`].
pub fn open_in_app_contract() -> Contract<Arc<dyn OpenInApp>> {
    OPEN_IN_APP_CONTRACT.clone()
}

/// Props passed to a [`FileViewer`]'s `view` component.
#[derive(Clone)]
pub struct FileViewerProps {
    /// The file's bytes, which this view owns: it may move their buffer elsewhere instead of copying it.
    pub bytes: Vec<u8>,
    /// Shows facts about the file, such as `"3 sheets"`, in the toolbar before its size.
    pub on_details: FileDetailsHandler,
    /// The file could not be opened; the file view shows its binary placeholder instead, with `reason` when given.
    pub on_error: FileErrorHandler,
}

impl FileViewerProps {
    /// Reports toolbar facts via [`Self::on_details`].
    pub fn details(&self, details: &[String]) {
        (self.on_details)(details);
    }

    /// Reports a load/render failure via [`Self::on_error`].
    pub fn error(&self, reason: Option<&str>) {
        (self.on_error)(reason);
    }
}

impl fmt::Debug for FileViewerProps {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileViewerProps")
            .field("bytes_len", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

/// A viewer for a kind of file the file view does not render itself, such as an Office document.
#[derive(Clone)]
pub struct FileViewer {
    /// The kinds it renders. A file the first matching viewer cannot open, or no viewer lists, shows as binary.
    pub kinds: Vec<ArtifactKind>,
    /// Why these bytes cannot be shown, checked before `view` or its engine loads.
    /// Returns `None` for bytes `view` should open.
    pub problem: Option<FileViewerProblemFn>,
    /// Renders one file in the file view's stage. Bind it with `bind_extension` in setup.
    pub view: FileViewerViewFn,
}

impl FileViewer {
    /// Returns whether this viewer handles `kind`.
    pub fn handles(&self, kind: ArtifactKind) -> bool {
        self.kinds.contains(&kind)
    }

    /// Evaluates [`Self::problem`], returning `None` when no validator is registered or bytes are valid.
    pub fn check_problem(&self, bytes: &[u8]) -> Option<String> {
        self.problem.as_ref().and_then(|check| check(bytes))
    }

    /// Invokes [`Self::view`] with `props`.
    pub fn render(&self, props: FileViewerProps) -> String {
        (self.view)(props)
    }

    /// Returns the typed registry token matching `export const FileViewer = Registry.define<FileViewer>("file.viewer")`.
    pub fn registry() -> Registry<Self> {
        FILE_VIEWER_REGISTRY.clone()
    }
}

impl fmt::Debug for FileViewer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileViewer")
            .field("kinds", &self.kinds)
            .field("has_problem_check", &self.problem.is_some())
            .finish_non_exhaustive()
    }
}

/// Typed registry token matching `export const FileViewer = Registry.define<FileViewer>("file.viewer")`.
pub static FILE_VIEWER_REGISTRY: LazyLock<Registry<FileViewer>> =
    LazyLock::new(|| Registry::define(FILE_VIEWER_REGISTRY_ID));

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct StubFileTree;

    impl FileTree for StubFileTree {
        fn tree(&self, props: FileTreeProps) -> String {
            if let Some(first) = props.allowed.first() {
                props.file_click(first);
            }
            format!("tree:{}:{}", props.session.key, props.allowed.len())
        }

        fn list(&self, props: FileListProps) -> String {
            if let Some(highlighted) = props.highlighted.as_deref() {
                props.file_click(highlighted);
            }
            format!("list:{}:{}", props.session.key, props.files.len())
        }
    }

    struct StubOpenInApp {
        desktop_local: bool,
    }

    impl OpenInApp for StubOpenInApp {
        fn button(&self, props: OpenInAppProps) -> Option<String> {
            self.desktop_local
                .then(|| format!("open-in-app:{}", props.session.key))
        }
    }

    #[test]
    fn contracts_and_registry_tokens_expose_expected_ids() {
        let tree = file_tree_contract();
        assert_eq!(tree.kind, "contract");
        assert_eq!(tree.id, "file.tree");

        let open_in_app = open_in_app_contract();
        assert_eq!(open_in_app.kind, "contract");
        assert_eq!(open_in_app.id, "file.openInApp");

        let viewer = FileViewer::registry();
        assert_eq!(viewer.kind, "registry");
        assert_eq!(viewer.id, "file.viewer");
    }

    #[test]
    fn file_tree_and_open_in_app_contracts_forward_props_and_callbacks() {
        let clicked = Arc::new(Mutex::new(Vec::<String>::new()));
        let clicked_tree = Arc::clone(&clicked);
        let clicked_list = Arc::clone(&clicked);

        let mut kinds = HashMap::new();
        kinds.insert("src/main.rs".to_owned(), ChangeKind::Add);

        let session = MountedSession {
            key: "sidecar\nses_1".to_owned(),
        };
        let tree_impl = StubFileTree;

        let tree_out = tree_impl.tree(FileTreeProps {
            screen: SessionScreen {},
            session: session.clone(),
            allowed: vec!["src/main.rs".to_owned(), "README.md".to_owned()],
            kinds: Some(kinds.clone()),
            active: Some("src/main.rs".to_owned()),
            on_file_click: Arc::new(move |path| clicked_tree.lock().unwrap().push(path.to_owned())),
        });
        assert_eq!(tree_out, "tree:sidecar\nses_1:2");

        let list_out = tree_impl.list(FileListProps {
            screen: SessionScreen {},
            session: session.clone(),
            files: vec!["README.md".to_owned()],
            kinds: Some(kinds),
            active: None,
            highlighted: Some("README.md".to_owned()),
            on_file_click: Arc::new(move |path| clicked_list.lock().unwrap().push(path.to_owned())),
        });
        assert_eq!(list_out, "list:sidecar\nses_1:1");
        assert_eq!(*clicked.lock().unwrap(), vec!["src/main.rs", "README.md"]);

        let desktop_btn = StubOpenInApp { desktop_local: true }.button(OpenInAppProps {
            screen: SessionScreen {},
            session: session.clone(),
        });
        assert_eq!(desktop_btn.as_deref(), Some("open-in-app:sidecar\nses_1"));

        let web_btn = StubOpenInApp { desktop_local: false }.button(OpenInAppProps {
            screen: SessionScreen {},
            session,
        });
        assert_eq!(web_btn, None);
    }

    #[test]
    fn file_viewer_validates_bytes_and_reports_details_and_errors() {
        let viewer = FileViewer {
            kinds: vec![ArtifactKind::Spreadsheet, ArtifactKind::Document],
            problem: Some(Arc::new(|bytes: &[u8]| {
                if bytes.starts_with(b"PK") {
                    None
                } else {
                    Some("not an Office archive".to_owned())
                }
            })),
            view: Arc::new(|props: FileViewerProps| {
                if props.bytes.len() < 4 {
                    props.error(Some("truncated"));
                    return "binary-fallback".to_owned();
                }
                props.details(&["3 sheets".to_owned()]);
                format!("office-view:{}", props.bytes.len())
            }),
        };

        assert!(viewer.handles(ArtifactKind::Spreadsheet));
        assert!(viewer.handles(ArtifactKind::Document));
        assert!(!viewer.handles(ArtifactKind::Pdf));
        assert_eq!(
            viewer.check_problem(b"plain text").as_deref(),
            Some("not an Office archive")
        );
        assert_eq!(viewer.check_problem(b"PK\x03\x04"), None);

        let details = Arc::new(Mutex::new(Vec::<String>::new()));
        let errors = Arc::new(Mutex::new(Vec::<Option<String>>::new()));

        let details_cb = Arc::clone(&details);
        let errors_cb = Arc::clone(&errors);
        let rendered = viewer.render(FileViewerProps {
            bytes: b"PK\x03\x04payload".to_vec(),
            on_details: Arc::new(move |items| details_cb.lock().unwrap().extend_from_slice(items)),
            on_error: Arc::new(move |reason| {
                errors_cb
                    .lock()
                    .unwrap()
                    .push(reason.map(str::to_owned));
            }),
        });
        assert_eq!(rendered, "office-view:11");
        assert_eq!(*details.lock().unwrap(), vec!["3 sheets"]);
        assert!(errors.lock().unwrap().is_empty());

        let errors_cb2 = Arc::clone(&errors);
        let fallback = viewer.render(FileViewerProps {
            bytes: b"PK".to_vec(),
            on_details: Arc::new(|_| {}),
            on_error: Arc::new(move |reason| {
                errors_cb2
                    .lock()
                    .unwrap()
                    .push(reason.map(str::to_owned));
            }),
        });
        assert_eq!(fallback, "binary-fallback");
        assert_eq!(*errors.lock().unwrap(), vec![Some("truncated".to_owned())]);
    }
}
