//! 1:1 port of `packages/session-ui/src/document.ts`.

use serde::{Deserialize, Serialize};

use crate::schema::file_diff::Info as FileDiffInfo;
use crate::schema::session_message::Info as SessionMessageInfo;
use crate::session_ui::timeline::projection::SessionStatus;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionDocument {
    #[serde(rename = "sessionID")]
    pub session_id: String,
    pub messages: Vec<SessionMessageInfo>,
    pub status: SessionStatus,
    pub diffs: Vec<FileDiffInfo>,
}

impl SessionDocument {
    pub fn new(session_id: impl Into<String>) -> Self {
        Self {
            session_id: session_id.into(),
            messages: Vec::new(),
            status: SessionStatus::Idle,
            diffs: Vec::new(),
        }
    }
}

impl Default for SessionDocument {
    fn default() -> Self {
        Self::new(String::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::file_diff::FileDiffStatus;
    use crate::schema::schema::{DateTimeUtcFromMillis, NonNegativeInt};
    use crate::schema::session_message::{CreatedTime, ID as MessageId, User};
    use serde_json::json;

    #[test]
    fn round_trips_session_document_with_camel_case_session_id() {
        let doc = SessionDocument {
            session_id: "ses_123".to_owned(),
            messages: vec![SessionMessageInfo::User(User {
                id: MessageId::parse("msg_1").unwrap(),
                metadata: None,
                time: CreatedTime {
                    created: DateTimeUtcFromMillis::from_millis(1_700_000_000_000),
                },
                text: "Hello".to_owned(),
                files: None,
                agents: None,
                skills: None,
            })],
            status: SessionStatus::Busy,
            diffs: vec![FileDiffInfo {
                file: "src/lib.rs".to_owned(),
                patch: "@@ -1 +1 @@\n-old\n+new".to_owned(),
                additions: NonNegativeInt::new(1).unwrap(),
                deletions: NonNegativeInt::new(1).unwrap(),
                status: FileDiffStatus::Modified,
            }],
        };

        let value = serde_json::to_value(&doc).unwrap();
        assert_eq!(value["sessionID"], json!("ses_123"));
        assert_eq!(value["status"], json!({ "type": "busy" }));
        assert_eq!(value["diffs"][0]["file"], json!("src/lib.rs"));

        let decoded: SessionDocument = serde_json::from_value(value).unwrap();
        assert_eq!(decoded, doc);
    }

    #[test]
    fn default_and_new_initialize_idle_empty_document() {
        let doc = SessionDocument::new("ses_empty");
        assert_eq!(doc.session_id, "ses_empty");
        assert!(doc.messages.is_empty());
        assert_eq!(doc.status, SessionStatus::Idle);
        assert!(doc.diffs.is_empty());

        let def = SessionDocument::default();
        assert_eq!(def.session_id, "");
        assert_eq!(def.status, SessionStatus::Idle);
    }
}
