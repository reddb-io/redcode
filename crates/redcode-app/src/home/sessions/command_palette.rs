//! 1:1 port of `packages/app/src/home/sessions/command-palette.tsx`.
//!
//! Headless Home command palette controller and action builder (Rule 6: no DOM/JSX;
//! Rule 8: English-only).

use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::server::registry::{ServerConnection, ServerConnectionAny};
use crate::shell::commands::command::{
    CommandOptionsAccessor, CommandSource, command_palette_options,
};
use crate::shell::commands::palette::{
    CloseDialogFn, CommandPaletteEntry, CommandPaletteEntryType, PaletteHighlight,
    ServerSessionEntries, ServerSessionEntriesProps, create_command_palette_command_entry,
    create_server_session_entries,
};
use crate::shell::commands::search::{
    CommandPaletteSearch, CommandPaletteSearchProps, create_command_palette_search,
};
use crate::shell::commands::session_entries::{
    OpenedProjectsFn, SessionGetFn, SessionLoadFn, StoredProjectsFn,
};
use std::sync::{Arc, Mutex};

/// Maximum number of local command entries shown when the Home palette query is empty.
pub const HOME_COMMAND_PALETTE_EMPTY_LIMIT: usize = 5;

pub type SessionSelectFn = Arc<dyn Fn(&CommandPaletteEntry) + Send + Sync>;

/// Case-insensitive substring matcher over an entry's title, description, and category
/// (mirrors `matchesCommandPaletteEntry` from `shell/commands/dialog.tsx`).
pub fn matches_command_palette_entry(entry: &CommandPaletteEntry, query: &str) -> bool {
    let value = query.to_lowercase();
    let title_match = entry.title.to_lowercase().contains(&value);
    let desc_match = entry
        .description
        .as_deref()
        .is_some_and(|text| text.to_lowercase().contains(&value));
    let category_match = entry.category.to_lowercase().contains(&value);
    title_match || desc_match || category_match
}

/// Inputs for [`HomeCommandPalette`] (`HomeCommandPalette(props)`).
pub struct HomeCommandPaletteProps {
    pub server: ServerConnectionAny,
    pub on_select_session: SessionSelectFn,
    pub command_options: CommandOptionsAccessor,
    pub close_dialog: CloseDialogFn,
    pub language: LanguageContext,
    pub opened_projects: OpenedProjectsFn,
    pub stored_projects: StoredProjectsFn,
    pub load_sessions: SessionLoadFn,
    pub get_session: SessionGetFn,
    pub debounce_ms: Option<u64>,
}

/// Headless Home command palette controller mirroring `HomeCommandPalette`.
#[derive(Clone)]
pub struct HomeCommandPalette {
    command_options: CommandOptionsAccessor,
    close_dialog: CloseDialogFn,
    language: LanguageContext,
    on_select_session: SessionSelectFn,
    sessions: ServerSessionEntries,
    highlight_state: Arc<Mutex<PaletteHighlight>>,
}

impl HomeCommandPalette {
    pub fn new(props: HomeCommandPaletteProps) -> Self {
        let lang_untitled = props.language.clone();
        let lang_category = props.language.clone();
        let lang_recent = props.language.clone();

        let sessions = create_server_session_entries(ServerSessionEntriesProps {
            server: ServerConnection::key(&props.server),
            opened: props.opened_projects,
            stored: props.stored_projects,
            load: props.load_sessions,
            get: props.get_session,
            untitled: Arc::new(move || lang_untitled.t("command.session.new", None)),
            category: Arc::new(move || lang_category.t("command.category.session", None)),
            recent_category: Arc::new(move || lang_recent.t("palette.group.recentSessions", None)),
            debounce_ms: props.debounce_ms,
        });

        Self {
            command_options: props.command_options,
            close_dialog: props.close_dialog,
            language: props.language,
            on_select_session: props.on_select_session,
            sessions,
            highlight_state: Arc::new(Mutex::new(PaletteHighlight::new())),
        }
    }

    pub fn placeholder(&self) -> String {
        self.language.t("palette.search.placeholder.home", None)
    }

    pub fn command_entries(&self) -> Vec<CommandPaletteEntry> {
        let category = self.language.t("palette.group.commands", None);
        command_palette_options(&(self.command_options)())
            .into_iter()
            .map(|option| create_command_palette_command_entry(option, category.clone()))
            .collect()
    }

    pub fn items(&self, query: &str) -> Vec<CommandPaletteEntry> {
        if query.is_empty() {
            return self
                .command_entries()
                .into_iter()
                .take(HOME_COMMAND_PALETTE_EMPTY_LIMIT)
                .collect();
        }
        self.command_entries()
            .into_iter()
            .filter(|entry| matches_command_palette_entry(entry, query))
            .collect()
    }

    pub fn sessions(&self) -> &ServerSessionEntries {
        &self.sessions
    }

    /// Creates a [`CommandPaletteSearch`] wired with this palette's local `items` and `[sessions]` source.
    pub fn create_search(&self, initial_query: impl Into<String>) -> CommandPaletteSearch {
        let palette = self.clone();
        let sessions = self.sessions.clone();
        create_command_palette_search(CommandPaletteSearchProps {
            query: initial_query.into(),
            items: Arc::new(move |query| palette.items(query)),
            sources: vec![Arc::new(move |query, _signal| {
                let sessions = sessions.clone();
                Box::pin(async move { Ok(sessions.search(&query).await) })
            })],
        })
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
                (self.on_select_session)(item);
            }
            CommandPaletteEntryType::File => {}
        }
    }

    pub fn close(&self) {
        (self.close_dialog)();
    }

    /// Cleans up pending session searches and uncommitted preview highlight (`onCleanup`).
    pub fn dispose(&self) {
        self.sessions.dispose();
        self.highlight_state.lock().unwrap().dispose();
    }
}

/// Convenience constructor mirroring `HomeCommandPalette(props)`.
pub fn home_command_palette(props: HomeCommandPaletteProps) -> HomeCommandPalette {
    HomeCommandPalette::new(props)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::{Info as SessionInfo, Time};
    use crate::schema::session_id::SessionID;
    use crate::schema::token_usage;
    use crate::shell::commands::command::CommandOption;
    use serde_json::Value;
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
            ("palette.group.recentSessions", "Recent sessions"),
            ("palette.search.placeholder.home", "Search sessions and commands..."),
            ("command.session.new", "New session"),
            ("command.category.session", "Session"),
        ]);
        lang
    }

    fn make_session(id: &str, title: &str) -> SessionInfo {
        let sid: SessionID = serde_json::from_value(Value::String(id.to_owned())).unwrap();
        SessionInfo {
            id: sid,
            parent_id: None,
            fork: None,
            project_id: project::ID::new("prj_1"),
            agent: None,
            model: None,
            cost: USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: Time {
                created: DateTimeUtcFromMillis(1),
                updated: DateTimeUtcFromMillis(10),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: Some(title.to_owned()),
            share: None,
            location: location::Ref {
                directory: AbsolutePath::new("/repos/app"),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    #[tokio::test]
    async fn filters_commands_caps_empty_query_and_combines_with_server_sessions() {
        let opts: Vec<CommandOption> = (0..7)
            .map(|i| {
                let mut opt = CommandOption::new(format!("cmd.{i}"), format!("Action {i}"));
                if i == 6 {
                    opt.description = Some("Special deployment helper".to_owned());
                }
                opt
            })
            .collect();

        let selected_sessions = Arc::new(Mutex::new(Vec::<String>::new()));
        let selected_sessions_cb = Arc::clone(&selected_sessions);
        let closed = Arc::new(AtomicUsize::new(0));
        let closed_cb = Arc::clone(&closed);

        let palette = home_command_palette(HomeCommandPaletteProps {
            server: local_server(),
            on_select_session: Arc::new(move |entry| {
                if let Some(ref sid) = entry.session_id {
                    selected_sessions_cb.lock().unwrap().push(sid.clone());
                }
            }),
            command_options: Arc::new(move || opts.clone()),
            close_dialog: Arc::new(move || {
                closed_cb.fetch_add(1, Ordering::SeqCst);
            }),
            language: test_language(),
            opened_projects: Arc::new(Vec::new),
            stored_projects: Arc::new(Vec::new),
            load_sessions: Arc::new(|_q, _sig| {
                Box::pin(async { Ok(vec![make_session("ses_1", "Deploy prod")]) })
            }),
            get_session: Arc::new(|_, _| Box::pin(async { Err("none".to_owned()) })),
            debounce_ms: Some(0),
        });

        assert_eq!(palette.placeholder(), "Search sessions and commands...");
        assert_eq!(palette.items("").len(), HOME_COMMAND_PALETTE_EMPTY_LIMIT);

        let matched = palette.items("DEPLOYMENT");
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].id, "command:cmd.6");

        let search = palette.create_search("deploy");
        let combined = search.refresh().await;
        assert_eq!(combined.len(), 2);
        assert_eq!(combined[0].id, "command:cmd.6");
        assert_eq!(combined[1].session_id.as_deref(), Some("ses_1"));

        palette.select(Some(&combined[1]));
        assert_eq!(*selected_sessions.lock().unwrap(), vec!["ses_1"]);
        assert_eq!(closed.load(Ordering::SeqCst), 1);

        palette.dispose();
    }

    #[test]
    fn manages_command_highlight_cleanup_and_command_selection() {
        let cleanups = Arc::new(AtomicUsize::new(0));
        let cleanups_cb = Arc::clone(&cleanups);
        let selected = Arc::new(Mutex::new(Vec::<Option<CommandSource>>::new()));
        let selected_cb = Arc::clone(&selected);
        let closed = Arc::new(AtomicUsize::new(0));
        let closed_cb = Arc::clone(&closed);

        let mut opt = CommandOption::new("settings.open", "Open Settings");
        opt.on_highlight = Some(Arc::new(move || {
            let c = Arc::clone(&cleanups_cb);
            Some(Box::new(move || {
                c.fetch_add(1, Ordering::SeqCst);
            }))
        }));
        opt.on_select = Some(Arc::new(move |source, _| {
            selected_cb.lock().unwrap().push(source);
        }));

        let palette = home_command_palette(HomeCommandPaletteProps {
            server: local_server(),
            on_select_session: Arc::new(|_| {}),
            command_options: Arc::new(move || vec![opt.clone()]),
            close_dialog: Arc::new(move || {
                closed_cb.fetch_add(1, Ordering::SeqCst);
            }),
            language: test_language(),
            opened_projects: Arc::new(Vec::new),
            stored_projects: Arc::new(Vec::new),
            load_sessions: Arc::new(|_, _| Box::pin(async { Ok(Vec::new()) })),
            get_session: Arc::new(|_, _| Box::pin(async { Err("none".to_owned()) })),
            debounce_ms: Some(0),
        });

        let entry = palette.items("").into_iter().next().unwrap();
        palette.highlight(Some(&entry));
        palette.dispose();
        assert_eq!(cleanups.load(Ordering::SeqCst), 1);

        // Highlight then commit -> preview cleanup is skipped on dispose.
        let palette2 = palette.clone();
        let entry2 = palette2.items("").into_iter().next().unwrap();
        palette2.highlight(Some(&entry2));
        palette2.select(Some(&entry2));
        assert_eq!(*selected.lock().unwrap(), vec![Some(CommandSource::Palette)]);
        assert_eq!(closed.load(Ordering::SeqCst), 1);
        palette2.dispose();
        assert_eq!(cleanups.load(Ordering::SeqCst), 1);
    }
}
