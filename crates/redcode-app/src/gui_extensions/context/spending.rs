//! 1:1 port of `packages/gui-extensions/src/context/spending.ts`.
//!
//! Shares the server's descendant-inclusive budget snapshot between the panel and header, and
//! formats session costs with provenance annotations (`+`, `*`, `~`).

use crate::schema::cost_assessment::{Summary, SummaryStatus};
use crate::schema::session_budget;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// Boxed `Send` future returned by async session spend synchronization.
pub type SpendFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Server data interface for reading and syncing descendant-inclusive session budget views.
pub trait SpendingServerData: Send + Sync {
    /// Stable identity for this server data controller (changes on replacement).
    fn data_id(&self) -> u64;

    /// Fetches/refreshes the server's spend snapshot for `session_id`.
    fn sync_spend(&self, session_id: &str) -> SpendFuture<Result<(), String>>;

    /// Reads the currently cached budget snapshot for `session_id`.
    fn get_spend(&self, session_id: &str) -> Option<session_budget::View>;
}

/// Routed session view consumed by [`SessionSpending`] (mirrors `MountedSession` in `spending.ts`).
#[derive(Clone)]
pub struct SpendingSession {
    pub id: String,
    pub connected: bool,
    pub data: Arc<dyn SpendingServerData>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SpendTargetKey {
    data_id: u64,
    session_id: String,
}

/// Controller created by [`create_session_spending`] that triggers `session.spend.sync` whenever
/// `(server.data, session.id)` changes while connected, and reads the cached budget snapshot.
#[derive(Clone)]
pub struct SessionSpending {
    last_target: Arc<Mutex<Option<SpendTargetKey>>>,
}

impl Default for SessionSpending {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionSpending {
    pub fn new() -> Self {
        Self {
            last_target: Arc::new(Mutex::new(None)),
        }
    }

    /// Synchronizes spending for `session` when `(data_id, session.id)` changes while connected
    /// and `session.id` is non-empty. Errors from `sync_spend` are swallowed as in TS.
    pub async fn sync(&self, session: &SpendingSession) -> bool {
        let next_key = if !session.id.is_empty() && session.connected {
            Some(SpendTargetKey {
                data_id: session.data.data_id(),
                session_id: session.id.clone(),
            })
        } else {
            None
        };

        let should_run = {
            let mut guard = self.last_target.lock().unwrap();
            if *guard == next_key {
                false
            } else {
                *guard = next_key.clone();
                next_key.is_some()
            }
        };

        if !should_run {
            return false;
        }

        let _ = session.data.sync_spend(&session.id).await;
        true
    }

    /// Reads the current cached spending snapshot for `session`, returning `None` when `session.id`
    /// is empty or nothing has been loaded yet.
    pub fn get(&self, session: &SpendingSession) -> Option<session_budget::View> {
        if session.id.is_empty() {
            return None;
        }
        session.data.get_spend(&session.id)
    }
}

/// Shares the server's descendant-inclusive budget snapshot between the panel and header
/// (`createSessionSpending`).
pub fn create_session_spending() -> SessionSpending {
    SessionSpending::new()
}

/// Formats a session cost amount using its [`Summary`] cost assessment provenance (`formatCost`).
pub fn format_cost<F, T>(
    amount: Option<f64>,
    assessment: Option<&Summary>,
    format_amount: F,
    t: T,
) -> String
where
    F: Fn(f64) -> String,
    T: Fn(&str) -> String,
{
    let Some(amount) = amount else {
        return t("cost.unavailable");
    };
    if let Some(summary) = assessment {
        match summary.status {
            SummaryStatus::Unknown => {
                if amount == 0.0 {
                    return t("cost.unknown");
                }
                return format!("{}+", format_amount(amount));
            }
            SummaryStatus::Legacy => return format!("{}*", format_amount(amount)),
            SummaryStatus::Estimated => return format!("~{}", format_amount(amount)),
            SummaryStatus::Reported | SummaryStatus::Empty => return format_amount(amount),
        }
    }
    format!("{}*", format_amount(amount))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::context::i18n::en::lookup;
    use crate::schema::schema::NonNegativeInt;
    use std::collections::HashMap;

    struct MockSpendData {
        data_id: u64,
        views: Mutex<HashMap<String, session_budget::View>>,
        synced: Mutex<Vec<String>>,
        fail: bool,
    }

    impl MockSpendData {
        fn new(data_id: u64) -> Self {
            Self {
                data_id,
                views: Mutex::new(HashMap::new()),
                synced: Mutex::new(Vec::new()),
                fail: false,
            }
        }
    }

    impl SpendingServerData for MockSpendData {
        fn data_id(&self) -> u64 {
            self.data_id
        }

        fn sync_spend(&self, session_id: &str) -> SpendFuture<Result<(), String>> {
            self.synced.lock().unwrap().push(session_id.to_owned());
            let fail = self.fail;
            Box::pin(async move {
                if fail {
                    Err("network error".to_owned())
                } else {
                    Ok(())
                }
            })
        }

        fn get_spend(&self, session_id: &str) -> Option<session_budget::View> {
            self.views.lock().unwrap().get(session_id).cloned()
        }
    }

    fn t(key: &str) -> String {
        lookup(key).unwrap_or(key).to_owned()
    }

    fn usd(amount: f64) -> String {
        format!("${amount:.2}")
    }

    #[test]
    fn format_cost_handles_all_assessment_provenance_states() {
        assert_eq!(format_cost(None, None, usd, t), "Cost unavailable");
        assert_eq!(
            format_cost(
                None,
                Some(&Summary {
                    status: SummaryStatus::Reported
                }),
                usd,
                t
            ),
            "Cost unavailable"
        );

        assert_eq!(
            format_cost(
                Some(0.0),
                Some(&Summary {
                    status: SummaryStatus::Unknown
                }),
                usd,
                t
            ),
            "Cost unknown"
        );
        assert_eq!(
            format_cost(
                Some(1.25),
                Some(&Summary {
                    status: SummaryStatus::Unknown
                }),
                usd,
                t
            ),
            "$1.25+"
        );

        assert_eq!(format_cost(Some(2.5), None, usd, t), "$2.50*");
        assert_eq!(
            format_cost(
                Some(2.5),
                Some(&Summary {
                    status: SummaryStatus::Legacy
                }),
                usd,
                t
            ),
            "$2.50*"
        );
        assert_eq!(
            format_cost(
                Some(3.0),
                Some(&Summary {
                    status: SummaryStatus::Estimated
                }),
                usd,
                t
            ),
            "~$3.00"
        );
        assert_eq!(
            format_cost(
                Some(4.2),
                Some(&Summary {
                    status: SummaryStatus::Reported
                }),
                usd,
                t
            ),
            "$4.20"
        );
        assert_eq!(
            format_cost(
                Some(0.0),
                Some(&Summary {
                    status: SummaryStatus::Empty
                }),
                usd,
                t
            ),
            "$0.00"
        );
    }

    #[tokio::test]
    async fn session_spending_syncs_keyed_on_data_and_session_id_and_reads_snapshot() {
        let data1 = Arc::new(MockSpendData::new(1));
        let view = session_budget::View {
            spent: session_budget::Totals {
                cost: 1.5,
                tokens: NonNegativeInt::new(1000).unwrap(),
                unpriced: NonNegativeInt::new(0).unwrap(),
            },
            ..session_budget::View::default()
        };
        data1.views.lock().unwrap().insert("ses_1".to_owned(), view.clone());

        let spending = create_session_spending();

        // Empty session id does not sync and reads None.
        let empty = SpendingSession {
            id: String::new(),
            connected: true,
            data: data1.clone(),
        };
        assert!(!spending.sync(&empty).await);
        assert_eq!(spending.get(&empty), None);

        // Connected session syncs once and deduplicates repeated calls.
        let s1 = SpendingSession {
            id: "ses_1".to_owned(),
            connected: true,
            data: data1.clone(),
        };
        assert!(spending.sync(&s1).await);
        assert!(!spending.sync(&s1).await);
        assert_eq!(*data1.synced.lock().unwrap(), vec!["ses_1"]);
        assert_eq!(spending.get(&s1), Some(view));

        // Disconnecting resets key, reconnecting syncs again; errors are swallowed.
        let disconnected = SpendingSession {
            connected: false,
            ..s1.clone()
        };
        assert!(!spending.sync(&disconnected).await);

        let data2 = Arc::new(MockSpendData {
            fail: true,
            ..MockSpendData::new(2)
        });
        let s1_replaced = SpendingSession {
            id: "ses_1".to_owned(),
            connected: true,
            data: data2.clone(),
        };
        assert!(spending.sync(&s1_replaced).await);
        assert_eq!(*data2.synced.lock().unwrap(), vec!["ses_1"]);
    }
}
