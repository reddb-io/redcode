//! 1:1 port of `packages/session-ui/src/message/attachment-media-machine.ts`.

use crate::schema::prompt::{Attachment, FileSource};
use serde::{Deserialize, Serialize};

/// A media read that never settles shows the failed tile after this long.
pub const ATTACHMENT_MEDIA_TIMEOUT_MS: u64 = 15_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum AttachmentMediaTarget {
    None,
    Direct { src: String },
    Unreadable,
    Remote { key: String, uri: String, mime: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum AttachmentMediaState {
    Idle { attempt: u64 },
    Loading { attempt: u64, key: String },
    Ready { attempt: u64, key: String, src: String },
    Failed { attempt: u64, key: String },
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttachmentMediaEvent {
    TargetSynced { target: AttachmentMediaTarget },
    RetryRequested { target: AttachmentMediaTarget },
    ReadSucceeded { attempt: u64, src: String },
    ReadFailed { attempt: u64 },
    ReadTimedOut { attempt: u64 },
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttachmentMediaEffect {
    Read {
        attempt: u64,
        uri: String,
        mime: String,
        timeout_ms: u64,
    },
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentMediaTransition {
    pub state: AttachmentMediaState,
    pub effects: Vec<AttachmentMediaEffect>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentMediaViewStatus {
    Idle,
    Loading,
    Ready,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentMediaView {
    pub status: AttachmentMediaViewStatus,
    pub src: Option<String>,
    pub placeholder: bool,
    pub clickable: bool,
    pub can_retry: bool,
}

pub const NONE_ATTACHMENT_MEDIA_TARGET: AttachmentMediaTarget = AttachmentMediaTarget::None;
pub const UNREADABLE_ATTACHMENT_MEDIA_TARGET: AttachmentMediaTarget =
    AttachmentMediaTarget::Unreadable;
pub const INITIAL_ATTACHMENT_MEDIA_STATE: AttachmentMediaState =
    AttachmentMediaState::Idle { attempt: 0 };
pub const DISPOSED_ATTACHMENT_MEDIA_STATE: AttachmentMediaState = AttachmentMediaState::Disposed;
pub const DISPOSED_ATTACHMENT_MEDIA_EVENT: AttachmentMediaEvent = AttachmentMediaEvent::Disposed;

pub type PeekMediaFn<'a> = &'a dyn Fn(&str, &str) -> Option<String>;

pub struct ResolveAttachmentMediaOptions<'a> {
    pub peek_media: Option<PeekMediaFn<'a>>,
    pub has_reader: bool,
}

pub fn resolve_attachment_media_target(
    file: &Attachment,
    options: &ResolveAttachmentMediaOptions<'_>,
) -> AttachmentMediaTarget {
    let (mime, source, data, uri) = match file {
        Attachment::File(f) => (
            f.mime.as_str(),
            &f.source,
            Some(f.data.as_str()),
            None,
        ),
        Attachment::MediaFile(m) => (
            m.mime.as_str(),
            &m.source,
            None,
            Some(m.uri.as_str()),
        ),
    };

    if !mime.starts_with("image/") {
        return NONE_ATTACHMENT_MEDIA_TARGET;
    }
    if let FileSource::Uri { uri } = source {
        return AttachmentMediaTarget::Direct { src: uri.clone() };
    }
    if let Some(data) = data {
        return AttachmentMediaTarget::Direct {
            src: format!("data:{mime};base64,{data}"),
        };
    }

    let Some(uri) = uri.filter(|u| !u.is_empty()) else {
        return UNREADABLE_ATTACHMENT_MEDIA_TARGET;
    };
    if let Some(peek) = options.peek_media
        && let Some(peeked) = peek(uri, mime)
    {
        return AttachmentMediaTarget::Direct { src: peeked };
    }
    if options.has_reader {
        return AttachmentMediaTarget::Remote {
            key: format!("{mime}:{uri}"),
            uri: uri.to_owned(),
            mime: mime.to_owned(),
        };
    }
    if uri.starts_with("media:") {
        return UNREADABLE_ATTACHMENT_MEDIA_TARGET;
    }
    AttachmentMediaTarget::Direct {
        src: uri.to_owned(),
    }
}

pub fn transition_attachment_media(
    state: &AttachmentMediaState,
    event: AttachmentMediaEvent,
) -> AttachmentMediaTransition {
    if matches!(state, AttachmentMediaState::Disposed) {
        return AttachmentMediaTransition {
            state: state.clone(),
            effects: vec![],
        };
    }
    match event {
        AttachmentMediaEvent::Disposed => AttachmentMediaTransition {
            state: DISPOSED_ATTACHMENT_MEDIA_STATE,
            effects: if matches!(state, AttachmentMediaState::Loading { .. }) {
                vec![AttachmentMediaEffect::Cancel]
            } else {
                vec![]
            },
        },
        AttachmentMediaEvent::TargetSynced { target } => sync(state, target),
        AttachmentMediaEvent::RetryRequested { target } => {
            if let (
                AttachmentMediaState::Failed {
                    attempt,
                    key: state_key,
                },
                AttachmentMediaTarget::Remote { key, uri, mime },
            ) = (state, target)
                && *state_key == key
            {
                return start_read(*attempt, false, key, uri, mime);
            }
            AttachmentMediaTransition {
                state: state.clone(),
                effects: vec![],
            }
        }
        AttachmentMediaEvent::ReadSucceeded { attempt, src } => {
            let AttachmentMediaState::Loading {
                attempt: active,
                key,
            } = state
            else {
                return AttachmentMediaTransition {
                    state: state.clone(),
                    effects: vec![],
                };
            };
            if attempt != *active {
                return AttachmentMediaTransition {
                    state: state.clone(),
                    effects: vec![],
                };
            }
            if !src.is_empty() {
                AttachmentMediaTransition {
                    state: AttachmentMediaState::Ready {
                        attempt: *active,
                        key: key.clone(),
                        src,
                    },
                    effects: vec![AttachmentMediaEffect::Cancel],
                }
            } else {
                AttachmentMediaTransition {
                    state: AttachmentMediaState::Failed {
                        attempt: *active,
                        key: key.clone(),
                    },
                    effects: vec![AttachmentMediaEffect::Cancel],
                }
            }
        }
        AttachmentMediaEvent::ReadFailed { attempt }
        | AttachmentMediaEvent::ReadTimedOut { attempt } => {
            let AttachmentMediaState::Loading {
                attempt: active,
                key,
            } = state
            else {
                return AttachmentMediaTransition {
                    state: state.clone(),
                    effects: vec![],
                };
            };
            if attempt != *active {
                return AttachmentMediaTransition {
                    state: state.clone(),
                    effects: vec![],
                };
            }
            AttachmentMediaTransition {
                state: AttachmentMediaState::Failed {
                    attempt: *active,
                    key: key.clone(),
                },
                effects: vec![AttachmentMediaEffect::Cancel],
            }
        }
    }
}

pub fn view_attachment_media(
    state: &AttachmentMediaState,
    target: &AttachmentMediaTarget,
) -> AttachmentMediaView {
    match target {
        AttachmentMediaTarget::None => AttachmentMediaView {
            status: AttachmentMediaViewStatus::Idle,
            src: None,
            placeholder: false,
            clickable: false,
            can_retry: false,
        },
        AttachmentMediaTarget::Direct { src } => AttachmentMediaView {
            status: AttachmentMediaViewStatus::Ready,
            src: Some(src.clone()),
            placeholder: false,
            clickable: true,
            can_retry: false,
        },
        AttachmentMediaTarget::Unreadable => AttachmentMediaView {
            status: AttachmentMediaViewStatus::Failed,
            src: None,
            placeholder: false,
            clickable: false,
            can_retry: false,
        },
        AttachmentMediaTarget::Remote { key, .. } => match state {
            AttachmentMediaState::Ready {
                key: state_key,
                src,
                ..
            } if state_key == key => AttachmentMediaView {
                status: AttachmentMediaViewStatus::Ready,
                src: Some(src.clone()),
                placeholder: false,
                clickable: true,
                can_retry: false,
            },
            AttachmentMediaState::Failed { key: state_key, .. } if state_key == key => {
                AttachmentMediaView {
                    status: AttachmentMediaViewStatus::Failed,
                    src: None,
                    placeholder: false,
                    clickable: true,
                    can_retry: true,
                }
            }
            _ => AttachmentMediaView {
                status: AttachmentMediaViewStatus::Loading,
                src: None,
                placeholder: true,
                clickable: false,
                can_retry: false,
            },
        },
    }
}

fn sync(
    state: &AttachmentMediaState,
    target: AttachmentMediaTarget,
) -> AttachmentMediaTransition {
    let (attempt, state_key, is_loading, is_idle) = match state {
        AttachmentMediaState::Idle { attempt } => (*attempt, None, false, true),
        AttachmentMediaState::Loading { attempt, key } => {
            (*attempt, Some(key.as_str()), true, false)
        }
        AttachmentMediaState::Ready { attempt, key, .. } => {
            (*attempt, Some(key.as_str()), false, false)
        }
        AttachmentMediaState::Failed { attempt, key } => {
            (*attempt, Some(key.as_str()), false, false)
        }
        AttachmentMediaState::Disposed => unreachable!(),
    };

    if let AttachmentMediaTarget::Remote { key, uri, mime } = target {
        if !is_idle && state_key == Some(key.as_str()) {
            return AttachmentMediaTransition {
                state: state.clone(),
                effects: vec![],
            };
        }
        return start_read(attempt, is_loading, key, uri, mime);
    }

    if is_idle {
        return AttachmentMediaTransition {
            state: state.clone(),
            effects: vec![],
        };
    }

    AttachmentMediaTransition {
        state: AttachmentMediaState::Idle { attempt },
        effects: if is_loading {
            vec![AttachmentMediaEffect::Cancel]
        } else {
            vec![]
        },
    }
}

fn start_read(
    current_attempt: u64,
    was_loading: bool,
    key: String,
    uri: String,
    mime: String,
) -> AttachmentMediaTransition {
    let attempt = current_attempt + 1;
    let effect = AttachmentMediaEffect::Read {
        attempt,
        uri,
        mime,
        timeout_ms: ATTACHMENT_MEDIA_TIMEOUT_MS,
    };
    let effects = if was_loading {
        vec![AttachmentMediaEffect::Cancel, effect]
    } else {
        vec![effect]
    };
    AttachmentMediaTransition {
        state: AttachmentMediaState::Loading { attempt, key },
        effects,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::prompt::{Base64, FileAttachment, MediaFileAttachment, MediaRef};

    fn hash(ch: char) -> String {
        format!("media:{}", ch.to_string().repeat(64))
    }

    fn media(uri: &str, mime: &str) -> Attachment {
        Attachment::MediaFile(MediaFileAttachment {
            uri: MediaRef::parse(uri).unwrap(),
            mime: mime.to_owned(),
            source: FileSource::Inline,
            name: Some("screenshot.png".to_owned()),
            description: None,
            mention: None,
            bytes: None,
            width: None,
            height: None,
        })
    }

    fn replay(events: Vec<AttachmentMediaEvent>) -> AttachmentMediaState {
        events
            .into_iter()
            .fold(INITIAL_ATTACHMENT_MEDIA_STATE, |current, event| {
                transition_attachment_media(&current, event).state
            })
    }

    #[test]
    fn reads_media_reference_with_bounded_timeout() {
        let hash_a = hash('a');
        let opts = ResolveAttachmentMediaOptions {
            peek_media: None,
            has_reader: true,
        };
        let target_a = resolve_attachment_media_target(&media(&hash_a, "image/png"), &opts);
        let next = transition_attachment_media(
            &INITIAL_ATTACHMENT_MEDIA_STATE,
            AttachmentMediaEvent::TargetSynced {
                target: target_a.clone(),
            },
        );
        assert_eq!(
            next.effects,
            vec![AttachmentMediaEffect::Read {
                attempt: 1,
                uri: hash_a,
                mime: "image/png".to_owned(),
                timeout_ms: ATTACHMENT_MEDIA_TIMEOUT_MS,
            }]
        );
        let loading_view = view_attachment_media(&next.state, &target_a);
        assert_eq!(loading_view.status, AttachmentMediaViewStatus::Loading);
        assert!(loading_view.placeholder);

        let ready_a = replay(vec![
            AttachmentMediaEvent::TargetSynced {
                target: target_a.clone(),
            },
            AttachmentMediaEvent::ReadSucceeded {
                attempt: 1,
                src: "blob:a".to_owned(),
            },
        ]);
        let ready_view = view_attachment_media(&ready_a, &target_a);
        assert_eq!(ready_view.status, AttachmentMediaViewStatus::Ready);
        assert_eq!(ready_view.src.as_deref(), Some("blob:a"));
        assert!(ready_view.clickable);
    }

    #[test]
    fn switching_slots_never_shows_previous_image_and_ignores_its_completion() {
        let opts = ResolveAttachmentMediaOptions {
            peek_media: None,
            has_reader: true,
        };
        let target_a = resolve_attachment_media_target(&media(&hash('a'), "image/png"), &opts);
        let target_b = resolve_attachment_media_target(&media(&hash('b'), "image/png"), &opts);
        let ready_a = replay(vec![
            AttachmentMediaEvent::TargetSynced {
                target: target_a.clone(),
            },
            AttachmentMediaEvent::ReadSucceeded {
                attempt: 1,
                src: "blob:a".to_owned(),
            },
        ]);
        assert_eq!(view_attachment_media(&ready_a, &target_b).src, None);

        let loading_a = transition_attachment_media(
            &INITIAL_ATTACHMENT_MEDIA_STATE,
            AttachmentMediaEvent::TargetSynced { target: target_a },
        )
        .state;
        let switched = transition_attachment_media(
            &loading_a,
            AttachmentMediaEvent::TargetSynced {
                target: target_b.clone(),
            },
        );
        assert_eq!(switched.effects[0], AttachmentMediaEffect::Cancel);
        let stale = transition_attachment_media(
            &switched.state,
            AttachmentMediaEvent::ReadSucceeded {
                attempt: 1,
                src: "blob:a".to_owned(),
            },
        );
        assert_eq!(stale.state, switched.state);
        assert_eq!(
            view_attachment_media(&stale.state, &target_b).status,
            AttachmentMediaViewStatus::Loading
        );
    }

    #[test]
    fn failures_settle_as_failed_and_support_retry() {
        let hash_a = hash('a');
        let opts = ResolveAttachmentMediaOptions {
            peek_media: None,
            has_reader: true,
        };
        let target_a = resolve_attachment_media_target(&media(&hash_a, "image/png"), &opts);

        for failure in [
            AttachmentMediaEvent::ReadFailed { attempt: 1 },
            AttachmentMediaEvent::ReadSucceeded {
                attempt: 1,
                src: String::new(),
            },
            AttachmentMediaEvent::ReadTimedOut { attempt: 1 },
        ] {
            let loading = transition_attachment_media(
                &INITIAL_ATTACHMENT_MEDIA_STATE,
                AttachmentMediaEvent::TargetSynced {
                    target: target_a.clone(),
                },
            )
            .state;
            let settled = transition_attachment_media(&loading, failure);
            assert_eq!(settled.effects, vec![AttachmentMediaEffect::Cancel]);
            let view = view_attachment_media(&settled.state, &target_a);
            assert_eq!(view.status, AttachmentMediaViewStatus::Failed);
            assert!(view.can_retry);

            let retry = transition_attachment_media(
                &settled.state,
                AttachmentMediaEvent::RetryRequested {
                    target: target_a.clone(),
                },
            );
            assert_eq!(
                retry.effects,
                vec![AttachmentMediaEffect::Read {
                    attempt: 2,
                    uri: hash_a.clone(),
                    mime: "image/png".to_owned(),
                    timeout_ms: ATTACHMENT_MEDIA_TIMEOUT_MS,
                }]
            );
        }
    }

    #[test]
    fn media_ref_without_reader_is_failed_but_not_clickable() {
        let target = resolve_attachment_media_target(
            &media(&hash('a'), "image/png"),
            &ResolveAttachmentMediaOptions {
                peek_media: None,
                has_reader: false,
            },
        );
        let view = view_attachment_media(&INITIAL_ATTACHMENT_MEDIA_STATE, &target);
        assert_eq!(view.status, AttachmentMediaViewStatus::Failed);
        assert!(!view.clickable);
        assert!(!view.can_retry);
    }

    #[test]
    fn inline_direct_cached_and_non_image_attachments_read_nothing() {
        let opts = ResolveAttachmentMediaOptions {
            peek_media: None,
            has_reader: true,
        };
        let inline = Attachment::File(FileAttachment {
            mime: "image/png".to_owned(),
            source: FileSource::Inline,
            data: Base64::parse("AAAA").unwrap(),
            name: None,
            description: None,
            mention: None,
        });
        let direct = Attachment::File(FileAttachment {
            mime: "image/png".to_owned(),
            source: FileSource::Uri {
                uri: "blob:x".to_owned(),
            },
            data: Base64::parse("").unwrap(),
            name: None,
            description: None,
            mention: None,
        });
        let peek = |_: &str, _: &str| Some("blob:cached".to_owned());
        let cached = resolve_attachment_media_target(
            &media(&hash('a'), "image/png"),
            &ResolveAttachmentMediaOptions {
                peek_media: Some(&peek),
                has_reader: true,
            },
        );
        assert_eq!(
            resolve_attachment_media_target(&inline, &opts),
            AttachmentMediaTarget::Direct {
                src: "data:image/png;base64,AAAA".to_owned()
            }
        );
        assert_eq!(
            resolve_attachment_media_target(&direct, &opts),
            AttachmentMediaTarget::Direct {
                src: "blob:x".to_owned()
            }
        );
        assert_eq!(
            cached,
            AttachmentMediaTarget::Direct {
                src: "blob:cached".to_owned()
            }
        );
        assert_eq!(
            resolve_attachment_media_target(&media(&hash('a'), "application/pdf"), &opts),
            NONE_ATTACHMENT_MEDIA_TARGET
        );
    }

    #[test]
    fn disposing_cancels_active_read_and_ignores_later_completion() {
        let opts = ResolveAttachmentMediaOptions {
            peek_media: None,
            has_reader: true,
        };
        let target_a = resolve_attachment_media_target(&media(&hash('a'), "image/png"), &opts);
        let loading = transition_attachment_media(
            &INITIAL_ATTACHMENT_MEDIA_STATE,
            AttachmentMediaEvent::TargetSynced { target: target_a },
        )
        .state;
        let disposed = transition_attachment_media(&loading, DISPOSED_ATTACHMENT_MEDIA_EVENT);
        assert_eq!(disposed.effects, vec![AttachmentMediaEffect::Cancel]);
        assert_eq!(
            transition_attachment_media(
                &disposed.state,
                AttachmentMediaEvent::ReadSucceeded {
                    attempt: 1,
                    src: "blob:a".to_owned()
                }
            ),
            AttachmentMediaTransition {
                state: disposed.state,
                effects: vec![],
            }
        );
    }
}
