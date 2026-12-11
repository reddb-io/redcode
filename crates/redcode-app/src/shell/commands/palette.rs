//! 1:1 port of `packages/app/src/shell/commands/palette.ts`.
//!
//! Command palette entry builders, preferred command ordering, recent/root file lists,
//! server session entries wiring, highlight preview cleanup, and selection routing.

use crate::gui_extensions::sdk::MountedSession;
use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::server::registry::{ServerConnection, ServerConnectionAny};
use crate::runtime::server::types::{FileNode, FileNodeType};
use crate::shell::commands::command::{
    CommandHighlightCleanup, CommandOption, CommandOptionsAccessor, CommandSource,
    command_palette_options,
};
use crate::shell::commands::session_entries::{
    OpenedProjectsFn, SessionGetFn, SessionLoadFn, StoredProjectsFn,
};
use crate::shell::tabs::tabs::{SessionTab, TabsController};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub use crate::shell::commands::entries::{
    CommandPaletteEntry, CommandPaletteEntryType, create_command_palette_file_entry,
    unique_command_palette_entries,
};
pub use crate::shell::commands::session_entries::{
    ServerSessionEntries, ServerSessionEntriesProps, create_server_session_entries,
};

pub const ENTRY_LIMIT: usize = 5;

/// The palette opens with these host commands. Featured extension commands list before the view toggles.
pub const COMMON_COMMAND_IDS: &[&str] = &[
    "session.new",
    "workspace.new",
    "session.previous",
    "session.next",
];

pub const COMMON_VIEW_COMMAND_IDS: &[&str] = &["review.toggle"];

/// Link-opening payload emitted by [`create_command_palette_file_opener`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteLinkOpenRequest {
    pub href: String,
    pub exact: bool,
    pub background: bool,
    pub session: Option<MountedSession>,
}

pub type PaletteLinksOpenFn = Arc<dyn Fn(PaletteLinkOpenRequest) + Send + Sync>;
pub type CurrentSessionAccessor = Arc<dyn Fn() -> Option<MountedSession> + Send + Sync>;
pub type OnOpenFileFn = Arc<dyn Fn(&str) + Send + Sync>;
pub type PaletteFileOpener = Arc<dyn Fn(&str) + Send + Sync>;
pub type BoolAccessor = Arc<dyn Fn() -> bool + Send + Sync>;
pub type StringListAccessor = Arc<dyn Fn() -> Vec<String> + Send + Sync>;
pub type OptionalStringAccessor = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type RootFilesAccessor = Arc<dyn Fn() -> Vec<FileNode> + Send + Sync>;
pub type ProjectActionFn = Arc<dyn Fn(&str) + Send + Sync>;
pub type CloseDialogFn = Arc<dyn Fn() + Send + Sync>;

/// Creates a file opener that routes through extension links and invokes optional `on_open_file`.
pub fn create_command_palette_file_opener(
    open_link: PaletteLinksOpenFn,
    current_session: CurrentSessionAccessor,
    on_open_file: Option<OnOpenFileFn>,
) -> PaletteFileOpener {
    Arc::new(move |path: &str| {
        open_link(PaletteLinkOpenRequest {
            href: path.to_owned(),
            exact: true,
            background: true,
            session: current_session(),
        });
        if let Some(ref cb) = on_open_file {
            cb(path);
        }
    })
}

/// The highlighted option's preview cleanup, and whether the palette committed a choice.
#[derive(Default)]
pub struct PaletteHighlight {
    pub cleanup: Option<CommandHighlightCleanup>,
    pub committed: bool,
}

impl PaletteHighlight {
    pub fn new() -> Self {
        Self::default()
    }

    /// Cleans up the previous highlighted option's preview and activates the next command preview.
    pub fn highlight(&mut self, item: Option<&CommandPaletteEntry>) {
        if let Some(cleanup) = self.cleanup.take() {
            cleanup();
        }
        let Some(entry) = item else {
            return;
        };
        if entry.entry_type != CommandPaletteEntryType::Command {
            return;
        }
        self.cleanup = entry
            .option
            .as_ref()
            .and_then(|option| option.on_highlight.as_ref())
            .and_then(|on_highlight| on_highlight());
    }

    /// Marks the palette selection as committed, discarding preview cleanup without running it.
    pub fn commit(&mut self) {
        self.committed = true;
        self.cleanup = None;
    }

    /// Runs any active preview cleanup unless a selection was committed (`onCleanup`).
    pub fn dispose(&mut self) {
        if self.committed {
            return;
        }
        if let Some(cleanup) = self.cleanup.take() {
            cleanup();
        }
    }
}

/// Builds a [`CommandPaletteEntry`] for a registered [`CommandOption`].
pub fn create_command_palette_command_entry(
    option: CommandOption,
    category: impl Into<String>,
) -> CommandPaletteEntry {
    CommandPaletteEntry {
        id: format!("command:{}", option.id),
        entry_type: CommandPaletteEntryType::Command,
        title: option.title.clone(),
        description: option.description.clone(),
        keybind: option.keybind.clone(),
        category: category.into(),
        option: Some(option),
        path: None,
        directory: None,
        session_id: None,
        server: None,
        project: None,
        archived: None,
        updated: None,
    }
}

/// Dependencies and props for [`create_command_palette_model`].
pub struct CommandPaletteModelInput {
    pub files_only: Option<BoolAccessor>,
    pub on_open_file: Option<OnOpenFileFn>,
    pub command_options: CommandOptionsAccessor,
    pub language: LanguageContext,
    pub root_files: RootFilesAccessor,
    pub opened_files: StringListAccessor,
    pub active_file: OptionalStringAccessor,
    pub open_link: PaletteLinksOpenFn,
    pub current_session: CurrentSessionAccessor,
    pub server: ServerConnectionAny,
    pub opened_projects: OpenedProjectsFn,
    pub stored_projects: StoredProjectsFn,
    pub load_sessions: SessionLoadFn,
    pub get_session: SessionGetFn,
    pub on_open_project: ProjectActionFn,
    pub on_touch_project: ProjectActionFn,
    pub tabs: Arc<Mutex<TabsController>>,
    pub close_dialog: CloseDialogFn,
    pub debounce_ms: Option<u64>,
}

/// Stateful headless command palette model returned by [`create_command_palette_model`].
#[derive(Clone)]
pub struct CommandPaletteModel {
    files_only: BoolAccessor,
    command_options: CommandOptionsAccessor,
    language: LanguageContext,
    root_files: RootFilesAccessor,
    opened_files: StringListAccessor,
    active_file: OptionalStringAccessor,
    open_file: PaletteFileOpener,
    sessions: ServerSessionEntries,
    on_open_project: ProjectActionFn,
    on_touch_project: ProjectActionFn,
    tabs: Arc<Mutex<TabsController>>,
    close_dialog: CloseDialogFn,
    highlight_state: Arc<Mutex<PaletteHighlight>>,
}

impl CommandPaletteModel {
    pub fn language(&self) -> &LanguageContext {
        &self.language
    }

    pub fn sessions(&self) -> &ServerSessionEntries {
        &self.sessions
    }

    pub fn allowed_commands(&self) -> Vec<CommandOption> {
        if (self.files_only)() {
            return Vec::new();
        }
        command_palette_options(&(self.command_options)())
    }

    pub fn command_entries(&self) -> Vec<CommandPaletteEntry> {
        let category = self.language.t("palette.group.commands", None);
        self.allowed_commands()
            .into_iter()
            .map(|option| create_command_palette_command_entry(option, category.clone()))
            .collect()
    }

    pub fn preferred_command_entries(&self) -> Vec<CommandPaletteEntry> {
        let all = self.allowed_commands();

        let mut ids: Vec<String> = Vec::with_capacity(
            COMMON_COMMAND_IDS.len() + all.len() + COMMON_VIEW_COMMAND_IDS.len(),
        );
        ids.extend(COMMON_COMMAND_IDS.iter().map(|s| (*s).to_owned()));
        for option in &all {
            if option.featured.unwrap_or(false) {
                ids.push(option.id.clone());
            }
        }
        ids.extend(COMMON_VIEW_COMMAND_IDS.iter().map(|s| (*s).to_owned()));

        let mut order: HashMap<String, usize> = HashMap::with_capacity(ids.len());
        for (index, id) in ids.into_iter().enumerate() {
            order.insert(id, index);
        }

        let mut picked: Vec<CommandOption> = all
            .iter()
            .filter(|option| order.contains_key(&option.id))
            .cloned()
            .collect();

        let sorted = if picked.is_empty() {
            all.into_iter().take(ENTRY_LIMIT).collect()
        } else {
            picked.sort_by_key(|option| order.get(&option.id).copied().unwrap_or(0));
            picked
        };

        let category = self.language.t("palette.group.commands", None);
        sorted
            .into_iter()
            .map(|option| create_command_palette_command_entry(option, category.clone()))
            .collect()
    }

    pub fn recent_file_entries(&self) -> Vec<CommandPaletteEntry> {
        let all = (self.opened_files)();
        let active = (self.active_file)().filter(|path| !path.is_empty());
        let order: Vec<String> = match active {
            Some(active_path) => {
                let mut list = Vec::with_capacity(all.len() + 1);
                list.push(active_path.clone());
                list.extend(all.into_iter().filter(|path| path != &active_path));
                list
            }
            None => all,
        };
        let category = self.language.t("palette.group.files", None);
        order
            .into_iter()
            .take(ENTRY_LIMIT)
            .map(|path| create_command_palette_file_entry(path, category.clone()))
            .collect()
    }

    pub fn root_file_entries(&self) -> Vec<CommandPaletteEntry> {
        let category = self.language.t("palette.group.files", None);
        let mut paths: Vec<String> = (self.root_files)()
            .into_iter()
            .filter(|node| node.kind == FileNodeType::File)
            .map(|node| node.path)
            .collect();
        paths.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
        paths
            .into_iter()
            .take(ENTRY_LIMIT)
            .map(|path| create_command_palette_file_entry(path, category.clone()))
            .collect()
    }

    pub fn highlight(&self, item: Option<&CommandPaletteEntry>) {
        self.highlight_state.lock().unwrap().highlight(item);
    }

    pub fn select(&self, item: Option<&CommandPaletteEntry>) {
        let Some(item) = item else {
            return;
        };
        self.highlight_state.lock().unwrap().commit();
        self.close();

        match item.entry_type {
            CommandPaletteEntryType::Command => {
                if let Some(on_select) = item
                    .option
                    .as_ref()
                    .and_then(|option| option.on_select.as_ref())
                {
                    on_select(Some(CommandSource::Palette), None);
                }
            }
            CommandPaletteEntryType::Session => {
                let (Some(session_id), Some(server)) = (
                    item.session_id.as_deref().filter(|s| !s.is_empty()),
                    item.server.clone(),
                ) else {
                    return;
                };
                let directory = item
                    .project
                    .as_ref()
                    .map(|project| project.worktree.as_str())
                    .filter(|s| !s.is_empty())
                    .or_else(|| item.directory.as_deref().filter(|s| !s.is_empty()));
                if let Some(dir) = directory {
                    (self.on_open_project)(dir);
                    (self.on_touch_project)(dir);
                }
                let mut tabs = self.tabs.lock().unwrap();
                let tab = tabs.add_session_tab(SessionTab {
                    server,
                    session_id: session_id.to_owned(),
                    route_session_id: None,
                    route_parent_id: None,
                });
                tabs.select(&tab);
            }
            CommandPaletteEntryType::File => {
                if let Some(path) = item.path.as_deref().filter(|s| !s.is_empty()) {
                    (self.open_file)(path);
                }
            }
        }
    }

    pub fn close(&self) {
        (self.close_dialog)();
    }

    /// Aborts any in-flight session search and runs uncommitted preview cleanup (`onCleanup`).
    pub fn dispose(&self) {
        self.sessions.dispose();
        self.highlight_state.lock().unwrap().dispose();
    }
}

/// Builds a [`CommandPaletteModel`] (`createCommandPaletteModel`).
pub fn create_command_palette_model(input: CommandPaletteModelInput) -> CommandPaletteModel {
    let open_file = create_command_palette_file_opener(
        input.open_link,
        input.current_session,
        input.on_open_file,
    );

    let lang_untitled = input.language.clone();
    let lang_category = input.language.clone();
    let lang_recent = input.language.clone();

    let sessions = create_server_session_entries(ServerSessionEntriesProps {
        server: ServerConnection::key(&input.server),
        opened: input.opened_projects,
        stored: input.stored_projects,
        load: input.load_sessions,
        get: input.get_session,
        untitled: Arc::new(move || lang_untitled.t("command.session.new", None)),
        category: Arc::new(move || lang_category.t("command.category.session", None)),
        recent_category: Arc::new(move || lang_recent.t("palette.group.recentSessions", None)),
        debounce_ms: input.debounce_ms,
    });

    CommandPaletteModel {
        files_only: input.files_only.unwrap_or_else(|| Arc::new(|| false)),
        command_options: input.command_options,
        language: input.language,
        root_files: input.root_files,
        opened_files: input.opened_files,
        active_file: input.active_file,
        open_file,
        sessions,
        on_open_project: input.on_open_project,
        on_touch_project: input.on_touch_project,
        tabs: input.tabs,
        close_dialog: input.close_dialog,
        highlight_state: Arc::new(Mutex::new(PaletteHighlight::new())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::shell::state::layout::LocalProject;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn local_server() -> ServerConnectionAny {
        ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: "http://127.0.0.1:4096".to_owned(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    fn test_language() -> LanguageContext {
        let lang = LanguageContext::default();
        lang.insert_messages([
            ("palette.group.commands", "Commands"),
            ("palette.group.files", "Files"),
            ("palette.group.recentSessions", "Recent sessions"),
            ("command.session.new", "New session"),
            ("command.category.session", "Session"),
        ]);
        lang
    }

    fn file_node(path: &str, kind: FileNodeType) -> FileNode {
        FileNode {
            name: path.to_owned(),
            path: path.to_owned(),
            absolute: format!("/repo/{path}"),
            kind,
            ignored: false,
        }
    }

    #[test]
    fn builds_preferred_commands_recent_files_and_root_files_in_exact_order() {
        let files_only = Arc::new(Mutex::new(false));
        let files_only_reader = Arc::clone(&files_only);

        let mut opt_review = CommandOption::new("review.toggle", "Toggle Review");
        opt_review.keybind = Some("mod+r".to_owned());
        let mut opt_ext = CommandOption::new("ext.featured", "Featured Ext");
        opt_ext.featured = Some(true);
        let opt_new = CommandOption::new("session.new", "New Session");
        let opt_ws = CommandOption::new("workspace.new", "New Workspace");
        let mut opt_hidden = CommandOption::new("hidden.cmd", "Hidden");
        opt_hidden.hidden = Some(true);
        let opt_file_open = CommandOption::new("file.open", "Open File");

        let opts = vec![
            opt_review,
            opt_ext,
            opt_ws,
            opt_new,
            opt_hidden,
            opt_file_open,
        ];

        let model = create_command_palette_model(CommandPaletteModelInput {
            files_only: Some(Arc::new(move || *files_only_reader.lock().unwrap())),
            on_open_file: None,
            command_options: Arc::new(move || opts.clone()),
            language: test_language(),
            root_files: Arc::new(|| {
                vec![
                    file_node("src", FileNodeType::Directory),
                    file_node("z.txt", FileNodeType::File),
                    file_node("Cargo.toml", FileNodeType::File),
                    file_node("a.md", FileNodeType::File),
                    file_node("d.rs", FileNodeType::File),
                    file_node("b.rs", FileNodeType::File),
                    file_node("e.rs", FileNodeType::File),
                ]
            }),
            opened_files: Arc::new(|| {
                vec![
                    "src/a.rs".to_owned(),
                    "src/active.rs".to_owned(),
                    "src/b.rs".to_owned(),
                    "src/c.rs".to_owned(),
                    "src/d.rs".to_owned(),
                    "src/e.rs".to_owned(),
                ]
            }),
            active_file: Arc::new(|| Some("src/active.rs".to_owned())),
            open_link: Arc::new(|_| {}),
            current_session: Arc::new(|| None),
            server: local_server(),
            opened_projects: Arc::new(Vec::new),
            stored_projects: Arc::new(Vec::new),
            load_sessions: Arc::new(|_, _| Box::pin(async { Ok(Vec::new()) })),
            get_session: Arc::new(|_, _| Box::pin(async { Err("none".to_owned()) })),
            on_open_project: Arc::new(|_| {}),
            on_touch_project: Arc::new(|_| {}),
            tabs: Arc::new(Mutex::new(TabsController::new())),
            close_dialog: Arc::new(|| {}),
            debounce_ms: Some(0),
        });

        // Preferred commands: common IDs first, then featured extension commands, then view toggles.
        let preferred_ids: Vec<String> = model
            .preferred_command_entries()
            .into_iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(
            preferred_ids,
            vec![
                "command:session.new",
                "command:workspace.new",
                "command:ext.featured",
                "command:review.toggle",
            ]
        );

        // Recent files put active first without duplicating it, capped at ENTRY_LIMIT (5).
        let recent_paths: Vec<String> = model
            .recent_file_entries()
            .into_iter()
            .filter_map(|e| e.path)
            .collect();
        assert_eq!(
            recent_paths,
            vec![
                "src/active.rs",
                "src/a.rs",
                "src/b.rs",
                "src/c.rs",
                "src/d.rs",
            ]
        );

        // Root files filter directories out, sort case-insensitively, and cap at ENTRY_LIMIT (5).
        let root_paths: Vec<String> = model
            .root_file_entries()
            .into_iter()
            .filter_map(|e| e.path)
            .collect();
        assert_eq!(
            root_paths,
            vec!["a.md", "b.rs", "Cargo.toml", "d.rs", "e.rs"]
        );

        // filesOnly disables all commands.
        *files_only.lock().unwrap() = true;
        assert!(model.command_entries().is_empty());
        assert!(model.preferred_command_entries().is_empty());
    }

    #[test]
    fn falls_back_to_first_five_commands_when_no_preferred_ids_exist() {
        let opts: Vec<CommandOption> = (0..7)
            .map(|i| CommandOption::new(format!("custom.{i}"), format!("Custom {i}")))
            .collect();
        let model = create_command_palette_model(CommandPaletteModelInput {
            files_only: None,
            on_open_file: None,
            command_options: Arc::new(move || opts.clone()),
            language: test_language(),
            root_files: Arc::new(Vec::new),
            opened_files: Arc::new(Vec::new),
            active_file: Arc::new(|| None),
            open_link: Arc::new(|_| {}),
            current_session: Arc::new(|| None),
            server: local_server(),
            opened_projects: Arc::new(Vec::new),
            stored_projects: Arc::new(Vec::new),
            load_sessions: Arc::new(|_, _| Box::pin(async { Ok(Vec::new()) })),
            get_session: Arc::new(|_, _| Box::pin(async { Err("none".to_owned()) })),
            on_open_project: Arc::new(|_| {}),
            on_touch_project: Arc::new(|_| {}),
            tabs: Arc::new(Mutex::new(TabsController::new())),
            close_dialog: Arc::new(|| {}),
            debounce_ms: Some(0),
        });

        let preferred: Vec<String> = model
            .preferred_command_entries()
            .into_iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(preferred.len(), ENTRY_LIMIT);
        assert_eq!(preferred[0], "command:custom.0");
        assert_eq!(preferred[4], "command:custom.4");
    }

    #[test]
    fn handles_highlight_preview_cleanup_and_select_for_commands_sessions_and_files() {
        let cleanups = Arc::new(AtomicUsize::new(0));
        let selected_sources = Arc::new(Mutex::new(Vec::<Option<CommandSource>>::new()));
        let opened_links = Arc::new(Mutex::new(Vec::<PaletteLinkOpenRequest>::new()));
        let opened_files_cb = Arc::new(Mutex::new(Vec::<String>::new()));
        let opened_projects = Arc::new(Mutex::new(Vec::<String>::new()));
        let touched_projects = Arc::new(Mutex::new(Vec::<String>::new()));
        let closed_dialogs = Arc::new(AtomicUsize::new(0));
        let tabs = Arc::new(Mutex::new(TabsController::new()));

        let cleanups_ref = Arc::clone(&cleanups);
        let selected_ref = Arc::clone(&selected_sources);
        let mut cmd = CommandOption::new("theme.preview", "Preview Theme");
        cmd.on_highlight = Some(Arc::new(move || {
            let c = Arc::clone(&cleanups_ref);
            Some(Box::new(move || {
                c.fetch_add(1, Ordering::SeqCst);
            }))
        }));
        cmd.on_select = Some(Arc::new(move |source, _| {
            selected_ref.lock().unwrap().push(source);
        }));
        let cmd_entry = create_command_palette_command_entry(cmd, "Commands");

        let links_ref = Arc::clone(&opened_links);
        let open_file_ref = Arc::clone(&opened_files_cb);
        let open_proj_ref = Arc::clone(&opened_projects);
        let touch_proj_ref = Arc::clone(&touched_projects);
        let close_ref = Arc::clone(&closed_dialogs);

        let model = create_command_palette_model(CommandPaletteModelInput {
            files_only: None,
            on_open_file: Some(Arc::new(move |path| {
                open_file_ref.lock().unwrap().push(path.to_owned());
            })),
            command_options: Arc::new(Vec::new),
            language: test_language(),
            root_files: Arc::new(Vec::new),
            opened_files: Arc::new(Vec::new),
            active_file: Arc::new(|| None),
            open_link: Arc::new(move |req| {
                links_ref.lock().unwrap().push(req);
            }),
            current_session: Arc::new(|| {
                Some(MountedSession {
                    key: "mounted:1".to_owned(),
                })
            }),
            server: local_server(),
            opened_projects: Arc::new(Vec::new),
            stored_projects: Arc::new(Vec::new),
            load_sessions: Arc::new(|_, _| Box::pin(async { Ok(Vec::new()) })),
            get_session: Arc::new(|_, _| Box::pin(async { Err("none".to_owned()) })),
            on_open_project: Arc::new(move |dir| {
                open_proj_ref.lock().unwrap().push(dir.to_owned());
            }),
            on_touch_project: Arc::new(move |dir| {
                touch_proj_ref.lock().unwrap().push(dir.to_owned());
            }),
            tabs: Arc::clone(&tabs),
            close_dialog: Arc::new(move || {
                close_ref.fetch_add(1, Ordering::SeqCst);
            }),
            debounce_ms: Some(0),
        });

        // Highlight then clear triggers cleanup; highlight then commit does NOT run cleanup on dispose.
        model.highlight(Some(&cmd_entry));
        assert_eq!(cleanups.load(Ordering::SeqCst), 0);
        model.highlight(None);
        assert_eq!(cleanups.load(Ordering::SeqCst), 1);

        model.highlight(Some(&cmd_entry));
        model.select(Some(&cmd_entry));
        assert_eq!(
            *selected_sources.lock().unwrap(),
            vec![Some(CommandSource::Palette)]
        );
        assert_eq!(closed_dialogs.load(Ordering::SeqCst), 1);

        // Selecting a session opens & touches its project worktree and selects a session tab.
        let session_entry = CommandPaletteEntry {
            id: "session:local:ses_42".to_owned(),
            entry_type: CommandPaletteEntryType::Session,
            title: "Session 42".to_owned(),
            description: Some("Repo".to_owned()),
            keybind: None,
            category: "Session".to_owned(),
            option: None,
            path: None,
            directory: Some("/fallback".to_owned()),
            session_id: Some("ses_42".to_owned()),
            server: Some(ServerConnection::key(&local_server())),
            project: Some(LocalProject {
                project: None,
                worktree: "/worktree".to_owned(),
                expanded: true,
            }),
            archived: None,
            updated: Some(10),
        };
        model.select(Some(&session_entry));
        assert_eq!(*opened_projects.lock().unwrap(), vec!["/worktree"]);
        assert_eq!(*touched_projects.lock().unwrap(), vec!["/worktree"]);
        assert_eq!(tabs.lock().unwrap().store().len(), 1);
        assert!(
            tabs.lock()
                .unwrap()
                .last_navigated()
                .unwrap()
                .contains("/session/ses_42")
        );

        // Selecting a file routes through links.open + on_open_file.
        let file_entry = create_command_palette_file_entry("src/lib.rs", "Files");
        model.select(Some(&file_entry));
        assert_eq!(*opened_files_cb.lock().unwrap(), vec!["src/lib.rs"]);
        let links = opened_links.lock().unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(
            links[0],
            PaletteLinkOpenRequest {
                href: "src/lib.rs".to_owned(),
                exact: true,
                background: true,
                session: Some(MountedSession {
                    key: "mounted:1".to_owned(),
                }),
            }
        );

        // Disposing after a commit does not invoke the preview cleanup.
        model.dispose();
        assert_eq!(cleanups.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn dispose_runs_uncommitted_highlight_cleanup() {
        let cleanups = Arc::new(AtomicUsize::new(0));
        let cleanups_ref = Arc::clone(&cleanups);
        let mut cmd = CommandOption::new("theme.preview", "Preview Theme");
        cmd.on_highlight = Some(Arc::new(move || {
            let c = Arc::clone(&cleanups_ref);
            Some(Box::new(move || {
                c.fetch_add(1, Ordering::SeqCst);
            }))
        }));
        let entry = create_command_palette_command_entry(cmd, "Commands");

        let model = create_command_palette_model(CommandPaletteModelInput {
            files_only: None,
            on_open_file: None,
            command_options: Arc::new(Vec::new),
            language: test_language(),
            root_files: Arc::new(Vec::new),
            opened_files: Arc::new(Vec::new),
            active_file: Arc::new(|| None),
            open_link: Arc::new(|_| {}),
            current_session: Arc::new(|| None),
            server: local_server(),
            opened_projects: Arc::new(Vec::new),
            stored_projects: Arc::new(Vec::new),
            load_sessions: Arc::new(|_, _| Box::pin(async { Ok(Vec::new()) })),
            get_session: Arc::new(|_, _| Box::pin(async { Err("none".to_owned()) })),
            on_open_project: Arc::new(|_| {}),
            on_touch_project: Arc::new(|_| {}),
            tabs: Arc::new(Mutex::new(TabsController::new())),
            close_dialog: Arc::new(|| {}),
            debounce_ms: Some(0),
        });

        model.highlight(Some(&entry));
        model.dispose();
        assert_eq!(cleanups.load(Ordering::SeqCst), 1);
    }
}
