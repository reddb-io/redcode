//! 1:1 port of `packages/app/src/runtime/server/data.ts`.

use crate::runtime::persistence::uuid::uuid;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
struct SessionMutation {
    id: String,
    session_id: String,
}

pub trait HasSessionId {
    fn session_id(&self) -> &str;
}

impl HasSessionId for crate::schema::session::Info {
    fn session_id(&self) -> &str {
        self.id.as_str()
    }
}

/// Optimistic session removal store matching `createSessionMutations`.
#[derive(Clone, Debug, Default)]
pub struct SessionMutations {
    mutations: Vec<SessionMutation>,
}

impl SessionMutations {
    pub fn new() -> Self {
        Self::default()
    }

    /// Filters out sessions currently hidden by an in-flight or awaiting-event optimistic removal.
    pub fn apply<T: HasSessionId + Clone>(&self, sessions: &[T]) -> Vec<T> {
        if self.mutations.is_empty() {
            return sessions.to_vec();
        }
        let removed: HashSet<&str> = self
            .mutations
            .iter()
            .map(|m| m.session_id.as_str())
            .collect();
        sessions
            .iter()
            .filter(|s| !removed.contains(s.session_id()))
            .cloned()
            .collect()
    }

    /// Begins an optimistic removal, returning the mutation ID used for rollback on failure.
    pub fn begin_remove(&mut self, session_id: impl Into<String>) -> String {
        let id = uuid();
        self.mutations.push(SessionMutation {
            id: id.clone(),
            session_id: session_id.into(),
        });
        id
    }

    /// Rolls back one failed removal mutation by its ID.
    pub fn rollback(&mut self, mutation_id: &str) {
        self.mutations.retain(|m| m.id != mutation_id);
    }

    /// Runs a synchronous removal operation, rolling back on `Err` and keeping the optimistic
    /// removal applied on `Ok` until `deleted(session_id)` arrives.
    pub fn remove<E>(
        &mut self,
        session_id: &str,
        op: impl FnOnce(&str) -> Result<(), E>,
    ) -> Result<(), E> {
        let id = self.begin_remove(session_id);
        match op(session_id) {
            Ok(()) => Ok(()),
            Err(err) => {
                self.rollback(&id);
                Err(err)
            }
        }
    }

    /// Clears pending removal mutations once the server emits `session.deleted`.
    pub fn deleted(&mut self, session_id: &str) {
        self.mutations.retain(|m| m.session_id != session_id);
    }
}

pub fn create_session_mutations() -> SessionMutations {
    SessionMutations::new()
}

pub fn create_desktop_data() -> SessionMutations {
    create_session_mutations()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct StubSession {
        id: String,
    }

    impl HasSessionId for StubSession {
        fn session_id(&self) -> &str {
            &self.id
        }
    }

    #[test]
    fn keeps_a_successful_removal_applied_until_its_event_arrives() {
        let session = StubSession {
            id: "ses_test".to_string(),
        };
        let mut mutation = create_session_mutations();

        let _handle = mutation.begin_remove(&session.id);
        assert!(mutation.apply(std::slice::from_ref(&session)).is_empty());

        // Still hidden after request succeeds, until `session.deleted` arrives.
        assert!(mutation.apply(std::slice::from_ref(&session)).is_empty());

        mutation.deleted(&session.id);
        assert_eq!(
            mutation.apply(std::slice::from_ref(&session)),
            vec![session]
        );
    }

    #[test]
    fn rolls_back_a_failed_removal() {
        let session = StubSession {
            id: "ses_test".to_string(),
        };
        let mut mutation = create_session_mutations();

        let result: Result<(), &str> = mutation.remove(&session.id, |_| Err("offline"));
        assert_eq!(result, Err("offline"));
        assert_eq!(
            mutation.apply(std::slice::from_ref(&session)),
            vec![session]
        );
    }
}
