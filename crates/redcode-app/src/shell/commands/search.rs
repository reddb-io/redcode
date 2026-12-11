//! 1:1 port of `packages/app/src/shell/commands/search.ts`.
//!
//! Combines synchronous local command palette items with asynchronous remote sources,
//! aborting superseded in-flight queries and dropping stale remote results while a new query loads.

use crate::session::requests::websearch::AbortSignal;
use crate::shell::commands::entries::{CommandPaletteEntry, unique_command_palette_entries};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub type CommandPaletteSearchFuture =
    Pin<Box<dyn Future<Output = Result<Vec<CommandPaletteEntry>, String>> + Send>>;
pub type CommandPaletteLocalItemsFn =
    Arc<dyn Fn(&str) -> Vec<CommandPaletteEntry> + Send + Sync>;
pub type CommandPaletteSourceFn =
    Arc<dyn Fn(String, AbortSignal) -> CommandPaletteSearchFuture + Send + Sync>;

/// Input configuration matching `createCommandPaletteSearch`'s props.
pub struct CommandPaletteSearchProps {
    pub query: String,
    pub items: CommandPaletteLocalItemsFn,
    pub sources: Vec<CommandPaletteSourceFn>,
}

struct SourceState {
    load: CommandPaletteSourceFn,
    abort: Option<AbortSignal>,
    loading: bool,
    generation: u64,
    latest_query: String,
    latest_items: Vec<CommandPaletteEntry>,
}

struct SearchInner {
    query: String,
    items: CommandPaletteLocalItemsFn,
    sources: Vec<SourceState>,
}

/// Reactive headless command palette search coordinator returned by [`create_command_palette_search`].
#[derive(Clone)]
pub struct CommandPaletteSearch {
    inner: Arc<Mutex<SearchInner>>,
}

impl CommandPaletteSearch {
    pub fn query(&self) -> String {
        self.inner.lock().unwrap().query.clone()
    }

    /// Updates the trimmed query string, aborting any in-flight remote source requests.
    pub fn set_query(&self, query: impl Into<String>) {
        let trimmed = query.into().trim().to_owned();
        let mut guard = self.inner.lock().unwrap();
        if guard.query == trimmed {
            return;
        }
        guard.query = trimmed;
        for source in &mut guard.sources {
            if let Some(prev) = source.abort.take() {
                prev.abort();
            }
            source.loading = false;
            source.generation = source.generation.wrapping_add(1);
        }
    }

    /// Returns merged deduplicated local + current-query remote items.
    /// Remote results from older queries are never kept selectable while a new query loads.
    pub fn items(&self) -> Vec<CommandPaletteEntry> {
        let (query, local_fn, remote_items) = {
            let guard = self.inner.lock().unwrap();
            let query = guard.query.clone();
            let local_fn = Arc::clone(&guard.items);
            let mut remote = Vec::new();
            for source in &guard.sources {
                if source.latest_query == query {
                    remote.extend(source.latest_items.iter().cloned());
                }
            }
            (query, local_fn, remote)
        };

        let mut combined = local_fn(&query);
        combined.extend(remote_items);
        unique_command_palette_entries(combined)
    }

    /// Returns `true` while any remote source has an in-flight search request.
    pub fn loading(&self) -> bool {
        self.inner
            .lock()
            .unwrap()
            .sources
            .iter()
            .any(|source| source.loading)
    }

    /// Starts all remote sources for the current query in background tokio tasks, aborting any
    /// previous in-flight requests.
    pub fn start_refresh(&self) -> Vec<tokio::task::JoinHandle<()>> {
        let tasks = {
            let mut guard = self.inner.lock().unwrap();
            let query = guard.query.clone();
            let mut prepared = Vec::with_capacity(guard.sources.len());
            for (index, source) in guard.sources.iter_mut().enumerate() {
                if let Some(prev) = source.abort.take() {
                    prev.abort();
                }
                let signal = AbortSignal::new();
                source.abort = Some(signal.clone());
                source.loading = true;
                source.generation = source.generation.wrapping_add(1);
                prepared.push((
                    index,
                    source.generation,
                    query.clone(),
                    signal,
                    Arc::clone(&source.load),
                ));
            }
            prepared
        };

        tasks
            .into_iter()
            .map(|(index, generation, query, signal, load)| {
                let inner = Arc::clone(&self.inner);
                tokio::spawn(async move {
                    let loaded = load(query.clone(), signal).await.unwrap_or_default();
                    let mut guard = inner.lock().unwrap();
                    if let Some(source) = guard.sources.get_mut(index)
                        && source.generation == generation
                    {
                        source.latest_query = query;
                        source.latest_items = loaded;
                        source.loading = false;
                        source.abort = None;
                    }
                })
            })
            .collect()
    }

    /// Runs all remote sources concurrently for the current query and returns the merged results.
    pub async fn refresh(&self) -> Vec<CommandPaletteEntry> {
        let handles = self.start_refresh();
        for handle in handles {
            let _ = handle.await;
        }
        self.items()
    }

    /// Updates the query and awaits all remote sources for it.
    pub async fn search(&self, query: impl Into<String>) -> Vec<CommandPaletteEntry> {
        self.set_query(query);
        self.refresh().await
    }

    /// Aborts all active remote requests (mirrors `onCleanup(() => abort?.abort())`).
    pub fn dispose(&self) {
        let mut guard = self.inner.lock().unwrap();
        for source in &mut guard.sources {
            if let Some(prev) = source.abort.take() {
                prev.abort();
            }
            source.loading = false;
            source.generation = source.generation.wrapping_add(1);
        }
    }
}

pub fn create_command_palette_search(props: CommandPaletteSearchProps) -> CommandPaletteSearch {
    let query = props.query.trim().to_owned();
    let sources = props
        .sources
        .into_iter()
        .map(|load| SourceState {
            load,
            abort: None,
            loading: false,
            generation: 0,
            latest_query: String::new(),
            latest_items: Vec::new(),
        })
        .collect();

    CommandPaletteSearch {
        inner: Arc::new(Mutex::new(SearchInner {
            query,
            items: props.items,
            sources,
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::commands::entries::{
        CommandPaletteEntryType, create_command_palette_file_entry,
    };
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::sync::Notify;

    fn cmd_entry(id: &str, title: &str) -> CommandPaletteEntry {
        CommandPaletteEntry {
            id: id.to_owned(),
            entry_type: CommandPaletteEntryType::Command,
            title: title.to_owned(),
            description: None,
            keybind: None,
            category: "Commands".to_owned(),
            option: None,
            path: None,
            directory: None,
            session_id: None,
            server: None,
            project: None,
            archived: None,
            updated: None,
        }
    }

    #[tokio::test]
    async fn merges_local_and_remote_results_with_deduplication_and_trims_query() {
        let search = create_command_palette_search(CommandPaletteSearchProps {
            query: "  alpha  ".to_owned(),
            items: Arc::new(|q| vec![cmd_entry("shared", &format!("local:{q}")), cmd_entry("local-only", q)]),
            sources: vec![
                Arc::new(|q, _signal| {
                    Box::pin(async move {
                        Ok(vec![
                            cmd_entry("shared", "remote-dup"),
                            create_command_palette_file_entry(format!("src/{q}.rs"), "Files"),
                        ])
                    })
                }),
                Arc::new(|_q, _signal| Box::pin(async { Err("network error".to_owned()) })),
            ],
        });

        assert_eq!(search.query(), "alpha");
        let results = search.refresh().await;
        let ids_and_titles: Vec<(&str, &str)> = results
            .iter()
            .map(|e| (e.id.as_str(), e.title.as_str()))
            .collect();
        assert_eq!(
            ids_and_titles,
            vec![
                ("shared", "local:alpha"),
                ("local-only", "alpha"),
                ("file:src/alpha.rs", "src/alpha.rs"),
            ]
        );
        assert!(!search.loading());
    }

    #[tokio::test]
    async fn drops_stale_remote_results_when_query_changes_and_aborts_in_flight() {
        let gate = Arc::new(Notify::new());
        let first_aborted = Arc::new(AtomicBool::new(false));
        let gate_cb = Arc::clone(&gate);
        let aborted_cb = Arc::clone(&first_aborted);

        let search = create_command_palette_search(CommandPaletteSearchProps {
            query: "one".to_owned(),
            items: Arc::new(|q| vec![cmd_entry("local", q)]),
            sources: vec![Arc::new(move |q, signal| {
                let gate_cb = Arc::clone(&gate_cb);
                let aborted_cb = Arc::clone(&aborted_cb);
                Box::pin(async move {
                    if q == "slow" {
                        tokio::select! {
                            () = signal.cancelled() => {
                                aborted_cb.store(true, Ordering::SeqCst);
                                return Ok(vec![cmd_entry("stale", "stale")]);
                            }
                            () = gate_cb.notified() => {}
                        }
                    }
                    Ok(vec![cmd_entry(&format!("remote:{q}"), &q)])
                })
            })],
        });

        // Initial search populates remote results for "one".
        let first = search.refresh().await;
        assert_eq!(first.len(), 2);
        assert_eq!(first[1].id, "remote:one");

        // Changing query immediately hides "remote:one" while local results remain available.
        search.set_query("slow");
        let during_change = search.items();
        assert_eq!(during_change.len(), 1);
        assert_eq!(during_change[0].id, "local");
        assert_eq!(during_change[0].title, "slow");

        // Start slow remote search, observe loading == true, then supersede with "two".
        let handles = search.start_refresh();
        assert!(search.loading());
        tokio::task::yield_now().await;

        let second = search.search("two").await;
        for h in handles {
            let _ = h.await;
        }
        assert!(first_aborted.load(Ordering::SeqCst));
        assert!(!search.loading());
        assert_eq!(
            second.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            vec!["local", "remote:two"]
        );
    }

    #[tokio::test]
    async fn dispose_aborts_in_flight_requests() {
        let aborted = Arc::new(AtomicBool::new(false));
        let aborted_cb = Arc::clone(&aborted);
        let search = create_command_palette_search(CommandPaletteSearchProps {
            query: "q".to_owned(),
            items: Arc::new(|_| Vec::new()),
            sources: vec![Arc::new(move |_q, signal| {
                let aborted_cb = Arc::clone(&aborted_cb);
                Box::pin(async move {
                    signal.cancelled().await;
                    aborted_cb.store(true, Ordering::SeqCst);
                    Ok(Vec::new())
                })
            })],
        });

        let handles = search.start_refresh();
        assert!(search.loading());
        tokio::task::yield_now().await;

        search.dispose();
        assert!(!search.loading());
        for h in handles {
            let _ = h.await;
        }
        assert!(aborted.load(Ordering::SeqCst));
    }
}
