//! 1:1 port of `packages/app/src/runtime/server/global-sync/eviction.ts`.

use crate::runtime::server::global_sync::types::{DisposeCheck, EvictPlan};

pub fn pick_directories_to_evict(input: &EvictPlan) -> Vec<String> {
    let mut pending_overflow = input.stores.len().saturating_sub(input.max);

    let mut sorted: Vec<String> = input
        .stores
        .iter()
        .filter(|dir| !input.pins.contains(*dir))
        .cloned()
        .collect();

    sorted.sort_by_key(|dir| {
        input
            .state
            .get(dir)
            .map(|s| s.last_access_at)
            .unwrap_or(0)
    });

    let mut output = Vec::new();
    for dir in sorted {
        let last = input
            .state
            .get(&dir)
            .map(|s| s.last_access_at)
            .unwrap_or(0);
        let idle = input.now.saturating_sub(last) >= input.ttl;

        if !idle && pending_overflow == 0 {
            continue;
        }
        output.push(dir);
        pending_overflow = pending_overflow.saturating_sub(1);
    }

    output
}

pub fn can_dispose_directory(input: &DisposeCheck) -> bool {
    if input.directory.is_empty() {
        return false;
    }
    if !input.has_store {
        return false;
    }
    if input.pinned {
        return false;
    }
    if input.booting {
        return false;
    }
    if input.loading_sessions {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::global_sync::types::DirState;
    use std::collections::{HashMap, HashSet};

    #[test]
    fn pick_directories_to_evict_keeps_pinned_stores_and_evicts_idle_stores() {
        let state = HashMap::from([
            ("a".to_string(), DirState { last_access_at: 1_000 }),
            ("b".to_string(), DirState { last_access_at: 4_900 }),
            ("c".to_string(), DirState { last_access_at: 4_800 }),
            ("d".to_string(), DirState { last_access_at: 3_000 }),
        ]);
        let picks = pick_directories_to_evict(&EvictPlan {
            stores: vec![
                "a".to_string(),
                "b".to_string(),
                "c".to_string(),
                "d".to_string(),
            ],
            state,
            pins: HashSet::from(["a".to_string()]),
            max: 2,
            ttl: 1_500,
            now: 5_000,
        });

        assert_eq!(picks, vec!["d".to_string(), "c".to_string()]);
    }

    #[test]
    fn can_dispose_directory_respects_all_guards() {
        let cases = [
            (true, false, false, false),
            (false, true, false, false),
            (false, false, true, false),
            (false, false, false, true),
        ];
        for (pinned, booting, loading_sessions, expected) in cases {
            assert_eq!(
                can_dispose_directory(&DisposeCheck {
                    directory: "dir".to_string(),
                    has_store: true,
                    pinned,
                    booting,
                    loading_sessions,
                }),
                expected
            );
        }
    }
}
