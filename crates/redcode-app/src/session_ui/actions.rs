//! 1:1 port of `packages/session-ui/src/actions.ts`.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use serde_json::{Map, Value};

use crate::schema::prompt::Attachment as PromptAttachment;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionUserCommentSelection {
    pub start_line: u64,
    pub end_line: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionUserComment {
    File {
        path: String,
        comment: String,
        selection: Option<SessionUserCommentSelection>,
    },
    /// A comment on something other than file lines, such as an element picked in a page.
    Note {
        comment: String,
        label: String,
        icon: String,
    },
}

impl Serialize for SessionUserComment {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = Map::new();
        match self {
            Self::File {
                path,
                comment,
                selection,
            } => {
                map.insert("type".to_owned(), Value::String("file".to_owned()));
                map.insert("path".to_owned(), Value::String(path.clone()));
                map.insert("comment".to_owned(), Value::String(comment.clone()));
                if let Some(sel) = selection {
                    let sel_value = serde_json::to_value(sel).map_err(serde::ser::Error::custom)?;
                    map.insert("selection".to_owned(), sel_value);
                }
            }
            Self::Note {
                comment,
                label,
                icon,
            } => {
                map.insert("type".to_owned(), Value::String("note".to_owned()));
                map.insert("comment".to_owned(), Value::String(comment.clone()));
                map.insert("label".to_owned(), Value::String(label.clone()));
                map.insert("icon".to_owned(), Value::String(icon.clone()));
            }
        }
        Value::Object(map).serialize(serializer)
    }
}

#[derive(Deserialize)]
struct RawFileComment {
    path: String,
    comment: String,
    #[serde(default)]
    selection: Option<SessionUserCommentSelection>,
}

#[derive(Deserialize)]
struct RawNoteComment {
    comment: String,
    label: String,
    icon: String,
}

impl<'de> Deserialize<'de> for SessionUserComment {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let kind = {
            let Some(obj) = value.as_object() else {
                return Err(de::Error::custom("expected SessionUserComment object"));
            };
            match obj.get("type") {
                None => None,
                Some(Value::String(s)) => Some(s.clone()),
                Some(_) => {
                    return Err(de::Error::custom(
                        "SessionUserComment.type must be 'file' or 'note'",
                    ));
                }
            }
        };
        match kind.as_deref() {
            Some("note") => {
                let raw: RawNoteComment =
                    serde_json::from_value(value).map_err(de::Error::custom)?;
                Ok(Self::Note {
                    comment: raw.comment,
                    label: raw.label,
                    icon: raw.icon,
                })
            }
            Some("file") | None => {
                let raw: RawFileComment =
                    serde_json::from_value(value).map_err(de::Error::custom)?;
                Ok(Self::File {
                    path: raw.path,
                    comment: raw.comment,
                    selection: raw.selection,
                })
            }
            Some(other) => Err(de::Error::custom(format!(
                "unknown SessionUserComment type {other:?}"
            ))),
        }
    }
}

/// An attachment delivered to the model as a path on the server instead of inline bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionUserAttachmentReference {
    pub name: String,
    pub mime: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionMessageActionInput {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    #[serde(rename = "messageID")]
    pub message_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewChangesInput {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    #[serde(rename = "messageID")]
    pub message_id: String,
    pub files: Vec<String>,
}

/// Delivery state for an input the server has not delivered yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PendingInputStatus {
    Starting,
    Steering,
    Stranded,
    Queued,
    Sending,
}

impl PendingInputStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Steering => "steering",
            Self::Stranded => "stranded",
            Self::Queued => "queued",
            Self::Sending => "sending",
        }
    }

    /// Shows as waiting only while `steering` behind delivered work or `stranded` by an execution that ended.
    pub const fn is_waiting(self) -> bool {
        matches!(self, Self::Steering | Self::Stranded)
    }
}

pub type ActionFuture = Pin<Box<dyn Future<Output = ()> + Send>>;
pub type OpenAttachmentFn = Arc<dyn Fn(PromptAttachment) + Send + Sync>;
pub type SessionMessageActionFn =
    Arc<dyn Fn(SessionMessageActionInput) -> ActionFuture + Send + Sync>;
pub type ViewChangesFn = Arc<dyn Fn(ViewChangesInput) + Send + Sync>;
pub type PendingStatusFn = Arc<dyn Fn(&str) -> Option<PendingInputStatus> + Send + Sync>;

/// An input the server has not delivered yet. Like the TUI, a pending steer can move to the queue or be deleted;
/// it shows as waiting only while `steering` behind delivered work or `stranded` by an execution that ended.
#[derive(Clone)]
pub struct SessionPendingActions {
    pub status: PendingStatusFn,
    pub queue: SessionMessageActionFn,
    pub remove: SessionMessageActionFn,
}

impl fmt::Debug for SessionPendingActions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionPendingActions")
            .field("status", &"<fn>")
            .field("queue", &"<fn>")
            .field("remove", &"<fn>")
            .finish()
    }
}

impl SessionPendingActions {
    pub fn status(&self, message_id: &str) -> Option<PendingInputStatus> {
        (self.status)(message_id)
    }

    pub async fn queue(&self, input: SessionMessageActionInput) {
        (self.queue)(input).await;
    }

    pub async fn remove(&self, input: SessionMessageActionInput) {
        (self.remove)(input).await;
    }
}

#[derive(Clone, Default)]
pub struct SessionUserActions {
    pub open_attachment: Option<OpenAttachmentFn>,
    pub revert: Option<SessionMessageActionFn>,
    /// Starts a new session from the history before this prompt, with the prompt back in the composer.
    pub fork: Option<SessionMessageActionFn>,
    /// Opens the changes a turn made, given the paths its edited-files card lists.
    pub view_changes: Option<ViewChangesFn>,
    pub pending: Option<SessionPendingActions>,
}

impl fmt::Debug for SessionUserActions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionUserActions")
            .field("open_attachment", &self.open_attachment.as_ref().map(|_| "<fn>"))
            .field("revert", &self.revert.as_ref().map(|_| "<fn>"))
            .field("fork", &self.fork.as_ref().map(|_| "<fn>"))
            .field("view_changes", &self.view_changes.as_ref().map(|_| "<fn>"))
            .field("pending", &self.pending)
            .finish()
    }
}

impl SessionUserActions {
    pub fn open_attachment(&self, file: PromptAttachment) {
        if let Some(cb) = &self.open_attachment {
            cb(file);
        }
    }

    pub async fn revert(&self, input: SessionMessageActionInput) {
        if let Some(cb) = &self.revert {
            cb(input).await;
        }
    }

    pub async fn fork(&self, input: SessionMessageActionInput) {
        if let Some(cb) = &self.fork {
            cb(input).await;
        }
    }

    pub fn view_changes(&self, input: ViewChangesInput) {
        if let Some(cb) = &self.view_changes {
            cb(input);
        }
    }

    pub fn pending_status(&self, message_id: &str) -> Option<PendingInputStatus> {
        self.pending.as_ref().and_then(|p| p.status(message_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::prompt::{Base64, FileAttachment, FileSource};
    use serde_json::json;
    use std::sync::Mutex;

    #[test]
    fn deserializes_file_comment_with_or_without_type_and_note_comment() {
        let implicit_file = json!({
            "path": "src/main.rs",
            "comment": "Check bounds",
            "selection": { "startLine": 10, "endLine": 14 }
        });
        let parsed: SessionUserComment = serde_json::from_value(implicit_file).unwrap();
        assert_eq!(
            parsed,
            SessionUserComment::File {
                path: "src/main.rs".to_owned(),
                comment: "Check bounds".to_owned(),
                selection: Some(SessionUserCommentSelection {
                    start_line: 10,
                    end_line: 14,
                }),
            }
        );

        let explicit_file = json!({
            "type": "file",
            "path": "README.md",
            "comment": "Clarify setup"
        });
        let parsed_explicit: SessionUserComment = serde_json::from_value(explicit_file).unwrap();
        assert_eq!(
            parsed_explicit,
            SessionUserComment::File {
                path: "README.md".to_owned(),
                comment: "Clarify setup".to_owned(),
                selection: None,
            }
        );

        let note = SessionUserComment::Note {
            comment: "Misaligned button".to_owned(),
            label: "Save button".to_owned(),
            icon: "cursor".to_owned(),
        };
        let encoded_note = serde_json::to_value(&note).unwrap();
        assert_eq!(
            encoded_note,
            json!({
                "type": "note",
                "comment": "Misaligned button",
                "label": "Save button",
                "icon": "cursor"
            })
        );
        assert_eq!(
            serde_json::from_value::<SessionUserComment>(encoded_note).unwrap(),
            note
        );

        assert!(serde_json::from_value::<SessionUserComment>(json!({ "type": "unknown" })).is_err());
    }

    #[test]
    fn round_trips_attachment_reference_and_pending_status() {
        let attachment = SessionUserAttachmentReference {
            name: "screenshot.png".to_owned(),
            mime: "image/png".to_owned(),
            path: "/tmp/screenshot.png".to_owned(),
        };
        let value = serde_json::to_value(&attachment).unwrap();
        assert_eq!(
            serde_json::from_value::<SessionUserAttachmentReference>(value).unwrap(),
            attachment
        );

        assert!(PendingInputStatus::Steering.is_waiting());
        assert!(PendingInputStatus::Stranded.is_waiting());
        assert!(!PendingInputStatus::Starting.is_waiting());
        assert!(!PendingInputStatus::Queued.is_waiting());
        assert!(!PendingInputStatus::Sending.is_waiting());
        assert_eq!(PendingInputStatus::Queued.as_str(), "queued");
    }

    #[tokio::test]
    async fn invokes_configured_session_user_actions() {
        let log = Arc::new(Mutex::new(Vec::<String>::new()));

        let log_open = Arc::clone(&log);
        let log_revert = Arc::clone(&log);
        let log_fork = Arc::clone(&log);
        let log_changes = Arc::clone(&log);
        let log_queue = Arc::clone(&log);
        let log_remove = Arc::clone(&log);

        let actions = SessionUserActions {
            open_attachment: Some(Arc::new(move |file| {
                if let PromptAttachment::File(f) = file {
                    log_open.lock().unwrap().push(format!("open:{}", f.mime));
                }
            })),
            revert: Some(Arc::new(move |input: SessionMessageActionInput| -> ActionFuture {
                let l = Arc::clone(&log_revert);
                Box::pin(async move {
                    l.lock()
                        .unwrap()
                        .push(format!("revert:{}:{}", input.session_id, input.message_id));
                })
            })),
            fork: Some(Arc::new(move |input: SessionMessageActionInput| -> ActionFuture {
                let l = Arc::clone(&log_fork);
                Box::pin(async move {
                    l.lock()
                        .unwrap()
                        .push(format!("fork:{}:{}", input.session_id, input.message_id));
                })
            })),
            view_changes: Some(Arc::new(move |input: ViewChangesInput| {
                log_changes.lock().unwrap().push(format!(
                    "changes:{}:{}:{}",
                    input.session_id,
                    input.message_id,
                    input.files.join(",")
                ));
            })),
            pending: Some(SessionPendingActions {
                status: Arc::new(|id: &str| match id {
                    "msg_steer" => Some(PendingInputStatus::Steering),
                    "msg_queued" => Some(PendingInputStatus::Queued),
                    _ => None,
                }),
                queue: Arc::new(move |input: SessionMessageActionInput| -> ActionFuture {
                    let l = Arc::clone(&log_queue);
                    Box::pin(async move {
                        l.lock()
                            .unwrap()
                            .push(format!("queue:{}:{}", input.session_id, input.message_id));
                    })
                }),
                remove: Arc::new(move |input: SessionMessageActionInput| -> ActionFuture {
                    let l = Arc::clone(&log_remove);
                    Box::pin(async move {
                        l.lock()
                            .unwrap()
                            .push(format!("remove:{}:{}", input.session_id, input.message_id));
                    })
                }),
            }),
        };

        actions.open_attachment(PromptAttachment::File(FileAttachment {
            data: Base64::parse("YWJj").unwrap(),
            mime: "text/plain".to_owned(),
            source: FileSource::Inline,
            name: Some("note.txt".to_owned()),
            description: None,
            mention: None,
        }));
        actions
            .revert(SessionMessageActionInput {
                session_id: "ses_1".to_owned(),
                message_id: "msg_1".to_owned(),
            })
            .await;
        actions
            .fork(SessionMessageActionInput {
                session_id: "ses_1".to_owned(),
                message_id: "msg_2".to_owned(),
            })
            .await;
        actions.view_changes(ViewChangesInput {
            session_id: "ses_1".to_owned(),
            message_id: "msg_3".to_owned(),
            files: vec!["a.rs".to_owned(), "b.rs".to_owned()],
        });

        assert_eq!(
            actions.pending_status("msg_steer"),
            Some(PendingInputStatus::Steering)
        );
        assert_eq!(actions.pending_status("msg_missing"), None);

        let pending = actions.pending.as_ref().unwrap();
        pending
            .queue(SessionMessageActionInput {
                session_id: "ses_1".to_owned(),
                message_id: "msg_steer".to_owned(),
            })
            .await;
        pending
            .remove(SessionMessageActionInput {
                session_id: "ses_1".to_owned(),
                message_id: "msg_queued".to_owned(),
            })
            .await;

        assert_eq!(
            *log.lock().unwrap(),
            vec![
                "open:text/plain",
                "revert:ses_1:msg_1",
                "fork:ses_1:msg_2",
                "changes:ses_1:msg_3:a.rs,b.rs",
                "queue:ses_1:msg_steer",
                "remove:ses_1:msg_queued",
            ]
        );
    }
}
