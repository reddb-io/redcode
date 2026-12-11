//! 1:1 headless port of `packages/app/src/composer/voice.tsx`.
//!
//! Rule 6: pure voice controller, bounded cross-navigation recovery store,
//! and headless control presentation state (no DOM/JSX).

use crate::composer::editor::actions::{ComposerStateStore, create_composer_editor_actions};
use crate::composer::schema::{ComposerStore, ContentPart};
use crate::composer::state::ComposerState;
use crate::runtime::i18n::language::LanguageContext;
use crate::schema::voice::{Settings as VoiceSettings, VoiceMode, VoiceProvider};
use crate::util::voice_input::{
    AbortHandle, BoxFuture as VoiceBoxFuture, DraftSnapshot, RealtimeFactory, RecorderFactory,
    VoiceError, VoiceInputConfig, VoiceInputController, VoiceOpError, VoicePhase, VoiceState,
    create_voice_input,
};
use crate::util::voice_realtime::VoiceRealtimeAccess;
use crate::util::voice_recorder::voice_audio_base64;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{LazyLock, Mutex};

/// Maximum number of unsent voice transcripts retained across navigation/unmount.
pub const RECOVERED_VOICE_LIMIT: usize = 20;

/// Bounded LRU-style map retaining unsent speech per composer owner key.
#[derive(Default)]
pub struct RecoveredVoiceStore {
    entries: VecDeque<(String, String)>,
}

impl RecoveredVoiceStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn set(&mut self, key: String, value: String) {
        self.entries.retain(|(k, _)| k != &key);
        self.entries.push_back((key, value));
        while self.entries.len() > RECOVERED_VOICE_LIMIT {
            self.entries.pop_front();
        }
    }

    pub fn delete(&mut self, key: &str) {
        self.entries.retain(|(k, _)| k != key);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

static RECOVERED_VOICE: LazyLock<Mutex<RecoveredVoiceStore>> =
    LazyLock::new(|| Mutex::new(RecoveredVoiceStore::new()));

pub fn clear_recovered_voice() {
    RECOVERED_VOICE.lock().unwrap().clear();
}

/// Minimal config document entry shape read by `prepare()` in `voice.tsx`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceConfigEntry {
    Document { voice: Option<VoiceSettings> },
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposerVoiceRoute {
    pub pathname: String,
    pub search: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposerVoiceTarget {
    ActiveSession { session_id: String },
    NewSession,
}

impl ComposerVoiceTarget {
    fn id_segment(&self) -> &str {
        match self {
            Self::ActiveSession { session_id } => session_id.as_str(),
            Self::NewSession => "new",
        }
    }
}

pub type ServerKeyAccessor = Rc<dyn Fn() -> String>;
pub type DirectoryAccessor = Rc<dyn Fn() -> String>;
pub type RouteAccessor = Rc<dyn Fn() -> ComposerVoiceRoute>;
pub type TargetAccessor = Rc<dyn Fn() -> ComposerVoiceTarget>;
pub type VoiceDeviceAccessor = Rc<dyn Fn() -> Option<String>>;
pub type ConfigGetFn = Rc<dyn Fn(String) -> VoiceBoxFuture<Result<Vec<VoiceConfigEntry>, VoiceOpError>>>;
pub type RequestMicrophoneFn = Rc<dyn Fn() -> VoiceBoxFuture<bool>>;
pub type VoiceRealtimeFn =
    Rc<dyn Fn(String) -> VoiceBoxFuture<Result<VoiceRealtimeAccess, VoiceOpError>>>;
pub type VoiceTranscribeFn =
    Rc<dyn Fn(String, String, AbortHandle) -> VoiceBoxFuture<Result<String, VoiceOpError>>>;
pub type WriteClipboardFn = Rc<dyn Fn(&str)>;

/// Dependency bundle for [`create_composer_voice`].
pub struct ComposerVoiceInput {
    pub composer: ComposerState,
    pub server_key: ServerKeyAccessor,
    pub directory: DirectoryAccessor,
    pub route: RouteAccessor,
    pub target: TargetAccessor,
    pub device: VoiceDeviceAccessor,
    pub recorder: RecorderFactory,
    pub realtime: Option<RealtimeFactory>,
    pub config_get: ConfigGetFn,
    pub request_microphone: Option<RequestMicrophoneFn>,
    pub voice_realtime: VoiceRealtimeFn,
    pub voice_transcribe: VoiceTranscribeFn,
    pub write_clipboard: Option<WriteClipboardFn>,
}

struct SnapshotStore(ComposerStore);

impl ComposerStateStore for SnapshotStore {
    fn state(&self) -> &ComposerStore {
        &self.0
    }

    fn update(&mut self, f: impl FnOnce(&mut ComposerStore)) {
        f(&mut self.0);
    }
}

fn part_content(part: &ContentPart) -> Option<&str> {
    match part {
        ContentPart::Text(p) => Some(&p.content),
        ContentPart::File(p) => Some(&p.content),
        ContentPart::Agent(p) => Some(&p.content),
        ContentPart::Skill(p) => Some(&p.content),
        ContentPart::Image(_) | ContentPart::Path(_) => None,
    }
}

fn prompt_text_len(prompt: &[ContentPart]) -> usize {
    prompt
        .iter()
        .filter_map(part_content)
        .map(|s| s.encode_utf16().count())
        .sum()
}

fn utf16_prefix_str(s: &str, max_units: usize) -> &str {
    let mut units = 0usize;
    for (byte_idx, ch) in s.char_indices() {
        if units >= max_units {
            return &s[..byte_idx];
        }
        units += ch.len_utf16();
    }
    s
}

/// Inserts transcribed `text` at `cursor` with the exact whitespace separator rule from `voice.tsx`.
pub fn insert_voice_transcript(composer: &ComposerState, cursor: usize, text: &str) {
    let snapshot = composer.store_snapshot();
    let full_text: String = snapshot
        .prompt
        .iter()
        .filter_map(part_content)
        .collect();
    let before = utf16_prefix_str(&full_text, cursor);
    let prefix = if !before.is_empty() && !before.chars().last().is_some_and(char::is_whitespace) {
        " "
    } else {
        ""
    };
    let formatted = format!("{prefix}{text} ");

    let mut actions = create_composer_editor_actions(SnapshotStore(snapshot));
    actions.set_cursor(cursor);
    actions.add_text(&formatted);
    let updated = actions.into_inner().0;
    composer.update_store(|store| *store = updated);
}

fn remember_transcript(key: &str, state: &VoiceState) {
    let text = state
        .transcript
        .as_deref()
        .filter(|s| !s.is_empty())
        .or_else(|| state.live.as_deref().filter(|s| !s.is_empty()));
    let Some(text) = text else {
        return;
    };
    RECOVERED_VOICE
        .lock()
        .unwrap()
        .set(key.to_owned(), text.to_owned());
}

fn restored_voice_state(key: &str) -> Option<VoiceState> {
    let text = RECOVERED_VOICE.lock().unwrap().get(key)?.to_owned();
    Some(VoiceState {
        phase: VoicePhase::Error,
        seconds: 0,
        level: 0.0,
        error: Some(VoiceError::Changed),
        transcript: Some(text),
        live: None,
        detail: None,
        retry: false,
    })
}

/// Headless composer voice controller matching `createComposerVoice` in `voice.tsx`.
#[derive(Clone)]
pub struct ComposerVoice {
    state: Rc<RefCell<VoiceState>>,
    voice: VoiceInputController,
    server_key: ServerKeyAccessor,
    directory: DirectoryAccessor,
    route: RouteAccessor,
    target: TargetAccessor,
    device: VoiceDeviceAccessor,
    write_clipboard: Option<WriteClipboardFn>,
    captured_owner: Rc<RefCell<String>>,
}

impl ComposerVoice {
    pub fn owner(&self) -> String {
        let route = (self.route)();
        let target = (self.target)();
        format!(
            "{}:{}{}:{}:{}",
            (self.server_key)(),
            route.pathname,
            route.search,
            (self.directory)(),
            target.id_segment()
        )
    }

    pub fn state(&self) -> VoiceState {
        self.state.borrow().clone()
    }

    pub fn busy(&self) -> bool {
        matches!(
            self.state.borrow().phase,
            VoicePhase::Preparing | VoicePhase::Recording | VoicePhase::Transcribing
        )
    }

    pub async fn start(&self) {
        let device = (self.device)().filter(|d| !d.is_empty());
        self.voice.start(device).await;
    }

    pub async fn finish(&self) {
        self.voice.finish().await;
    }

    pub fn cancel(&self) {
        RECOVERED_VOICE.lock().unwrap().delete(&self.owner());
        self.voice.cancel();
    }

    pub async fn retry(&self) {
        self.voice.retry().await;
    }

    /// Copies the recovered/failed transcript to the clipboard if present.
    pub fn copy(&self) -> bool {
        let transcript = self
            .state
            .borrow()
            .transcript
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let Some(text) = transcript else {
            return false;
        };
        if let Some(ref writer) = self.write_clipboard {
            writer(&text);
        }
        true
    }

    /// Reconciles owner identity changes (mirrors the Solid effect watching `owner()`).
    pub fn sync_owner(&self) {
        let next = self.owner();
        let prev = self.captured_owner.borrow().clone();
        if next == prev {
            return;
        }
        remember_transcript(&prev, &self.state.borrow());
        self.voice.cancel();
        *self.captured_owner.borrow_mut() = next.clone();
        if let Some(restored) = restored_voice_state(&next) {
            *self.state.borrow_mut() = restored;
        }
    }

    /// Persists any unsent speech for the captured owner and cancels active recording (mirrors `onCleanup`).
    pub fn dispose(&self) {
        let prev = self.captured_owner.borrow().clone();
        remember_transcript(&prev, &self.state.borrow());
        self.voice.cancel();
    }
}

/// Creates a [`ComposerVoice`] controller mirroring `createComposerVoice`.
pub fn create_composer_voice(input: ComposerVoiceInput) -> ComposerVoice {
    let state = Rc::new(RefCell::new(VoiceState::default()));
    let cursor = Rc::new(RefCell::new(0usize));

    let composer_read = input.composer.clone();
    let server_read = Rc::clone(&input.server_key);
    let dir_read = Rc::clone(&input.directory);
    let target_read = Rc::clone(&input.target);

    let composer_prep = input.composer.clone();
    let dir_prep = Rc::clone(&input.directory);
    let cursor_prep = Rc::clone(&cursor);
    let config_get = Rc::clone(&input.config_get);
    let req_mic = input.request_microphone.clone();
    let realtime_api = Rc::clone(&input.voice_realtime);

    let dir_tr = Rc::clone(&input.directory);
    let transcribe_api = Rc::clone(&input.voice_transcribe);

    let composer_ins = input.composer.clone();
    let cursor_ins = Rc::clone(&cursor);

    let state_change = Rc::clone(&state);

    let voice = create_voice_input(VoiceInputConfig {
        recorder: input.recorder,
        realtime: input.realtime,
        read: Box::new(move || {
            let owner = format!(
                "{}:{}:{}",
                (server_read)(),
                (dir_read)(),
                (target_read)().id_segment()
            );
            let revision = serde_json::to_string(&(
                composer_read.current(),
                composer_read.mode_current(),
                composer_read.context_items(),
            ))
            .unwrap_or_default();
            DraftSnapshot { owner, revision }
        }),
        prepare: Box::new(move || {
            let dir = (dir_prep)();
            let composer = composer_prep.clone();
            let cursor = Rc::clone(&cursor_prep);
            let config_get = Rc::clone(&config_get);
            let req_mic = req_mic.clone();
            let realtime_api = Rc::clone(&realtime_api);

            Box::pin(async move {
                let entries = (config_get)(dir.clone()).await?;
                let selected = entries
                    .into_iter()
                    .filter_map(|entry| match entry {
                        VoiceConfigEntry::Document { voice } => voice,
                        VoiceConfigEntry::Other => None,
                    })
                    .next_back();
                let Some(selected) = selected else {
                    return Err(VoiceOpError::new("unavailable"));
                };

                let prompt = composer.current();
                let next_cursor = composer
                    .cursor()
                    .map(|c| c.max(0.0) as usize)
                    .unwrap_or_else(|| prompt_text_len(&prompt));
                *cursor.borrow_mut() = next_cursor;

                if let Some(ref request_mic) = req_mic
                    && !(request_mic)().await
                {
                    return Err(VoiceOpError::dom(
                        "NotAllowedError",
                        "Microphone permission denied",
                    ));
                }

                if selected.provider == VoiceProvider::Elevenlabs
                    && selected.mode == Some(VoiceMode::Realtime)
                {
                    let access = (realtime_api)(dir).await?;
                    return Ok(Some(access));
                }

                Ok(None)
            })
        }),
        transcribe: Box::new(move |audio, signal| {
            let dir = (dir_tr)();
            let transcribe_api = Rc::clone(&transcribe_api);
            Box::pin(async move {
                let encoded = voice_audio_base64(&audio);
                (transcribe_api)(encoded, dir, signal).await
            })
        }),
        insert: Box::new(move |text| {
            insert_voice_transcript(&composer_ins, *cursor_ins.borrow(), &text);
        }),
        change: Box::new(move |next| {
            *state_change.borrow_mut() = next.clone();
        }),
    });

    let route_val = (input.route)();
    let initial_owner = format!(
        "{}:{}{}:{}:{}",
        (input.server_key)(),
        route_val.pathname,
        route_val.search,
        (input.directory)(),
        (input.target)().id_segment()
    );
    if let Some(restored) = restored_voice_state(&initial_owner) {
        *state.borrow_mut() = restored;
    }

    ComposerVoice {
        state,
        voice,
        server_key: input.server_key,
        directory: input.directory,
        route: input.route,
        target: input.target,
        device: input.device,
        write_clipboard: input.write_clipboard,
        captured_owner: Rc::new(RefCell::new(initial_owner)),
    }
}

fn voice_error_key(error: VoiceError) -> &'static str {
    match error {
        VoiceError::Permission => "permission",
        VoiceError::Unavailable => "unavailable",
        VoiceError::Capture => "capture",
        VoiceError::Transcription => "transcription",
        VoiceError::Changed => "changed",
        VoiceError::Empty => "empty",
    }
}

/// Formats elapsed recording seconds as `m:ss`, matching `ComposerVoiceControl`.
pub fn format_recording_duration(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Props for the headless [`composer_voice_control`] projection.
pub struct ComposerVoiceControlProps<'a> {
    pub voice: &'a ComposerVoice,
    pub disabled: bool,
    pub language: &'a LanguageContext,
}

/// Pure headless presentation state matching `ComposerVoiceControl` (Rule 6: no DOM/JSX).
#[derive(Clone, Debug, PartialEq)]
pub struct ComposerVoiceControlState {
    pub aria_busy: bool,
    pub show_status: bool,
    pub status_text: Option<String>,
    pub show_detail: bool,
    pub detail: Option<String>,
    pub detail_summary: String,
    pub live: Option<String>,
    pub show_retry: bool,
    pub retry_label: String,
    pub show_copy: bool,
    pub copy_label: String,
    pub cancel_label: String,
    pub recording: bool,
    pub level: f64,
    pub toggle_label: String,
    pub toggle_disabled: bool,
}

/// Derives headless control state matching `ComposerVoiceControl` in `voice.tsx`.
pub fn composer_voice_control(props: ComposerVoiceControlProps<'_>) -> ComposerVoiceControlState {
    let state = props.voice.state();
    let busy = props.voice.busy();
    let recording = state.phase == VoicePhase::Recording;
    let show_status = busy || state.phase == VoicePhase::Error;

    let status_text = if show_status {
        Some(if recording {
            format_recording_duration(state.seconds)
        } else if let Some(error) = state.error {
            props
                .language
                .t(&format!("voice.error.{}", voice_error_key(error)), None)
        } else {
            let key = if state.phase == VoicePhase::Preparing {
                "voice.preparing"
            } else {
                "voice.transcribing"
            };
            props.language.t(key, None)
        })
    } else {
        None
    };

    let show_detail = state.phase == VoicePhase::Error
        && state.detail.as_deref().is_some_and(|d| !d.is_empty());
    let show_retry = state.retry && state.error != Some(VoiceError::Changed);
    let show_copy = state.transcript.as_deref().is_some_and(|t| !t.is_empty());
    let toggle_label = props
        .language
        .t(if recording { "voice.stop" } else { "voice.start" }, None);
    let toggle_disabled = props.disabled
        || state.phase == VoicePhase::Preparing
        || state.phase == VoicePhase::Transcribing;

    ComposerVoiceControlState {
        aria_busy: busy,
        show_status,
        status_text,
        show_detail,
        detail: state.detail,
        detail_summary: props.language.t("voice.error.details", None),
        live: state.live,
        show_retry,
        retry_label: props.language.t("voice.retry", None),
        show_copy,
        copy_label: props.language.t("voice.copy", None),
        cancel_label: props.language.t("voice.cancel", None),
        recording,
        level: state.level,
        toggle_label,
        toggle_disabled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::state::{InitialPrompt, create_memory_composer_state};
    use crate::util::voice_input::{RecorderStartOptions, VoiceRecorderClient};

    struct StubRecorder {
        started_devices: Rc<RefCell<Vec<Option<String>>>>,
    }

    impl VoiceRecorderClient for StubRecorder {
        fn start(&mut self, options: RecorderStartOptions) -> VoiceBoxFuture<Result<(), VoiceOpError>> {
            self.started_devices.borrow_mut().push(options.device);
            Box::pin(async { Ok(()) })
        }

        fn stop(&mut self) -> VoiceBoxFuture<Result<Vec<u8>, VoiceOpError>> {
            Box::pin(async { Ok(b"wav-bytes".to_vec()) })
        }

        fn cancel(&mut self) {}
    }

    fn test_settings(provider: VoiceProvider, mode: Option<VoiceMode>) -> VoiceSettings {
        VoiceSettings {
            provider,
            mode,
            model: "whisper-1".to_owned(),
            connection: None,
            base_url: None,
            language: None,
        }
    }

    #[test]
    fn insert_voice_transcript_adds_leading_space_only_after_non_whitespace() {
        let empty = create_memory_composer_state(None);
        insert_voice_transcript(&empty, 0, "hello");
        assert!(matches!(
            &empty.current()[0],
            ContentPart::Text(t) if t.content == "hello "
        ));

        let with_word = create_memory_composer_state(Some(&InitialPrompt {
            prompt: Some("fix".to_owned()),
            model: None,
        }));
        insert_voice_transcript(&with_word, 3, "tests");
        assert!(matches!(
            &with_word.current()[0],
            ContentPart::Text(t) if t.content == "fix tests "
        ));

        let with_space = create_memory_composer_state(Some(&InitialPrompt {
            prompt: Some("fix ".to_owned()),
            model: None,
        }));
        insert_voice_transcript(&with_space, 4, "tests");
        assert!(matches!(
            &with_space.current()[0],
            ContentPart::Text(t) if t.content == "fix tests "
        ));
    }

    #[test]
    fn recovered_voice_store_evicts_oldest_above_limit() {
        let mut store = RecoveredVoiceStore::new();
        for idx in 0..=RECOVERED_VOICE_LIMIT {
            store.set(format!("owner-{idx}"), format!("text-{idx}"));
        }
        assert_eq!(store.len(), RECOVERED_VOICE_LIMIT);
        assert_eq!(store.get("owner-0"), None);
        assert_eq!(store.get("owner-1"), Some("text-1"));
        assert_eq!(
            store.get(&format!("owner-{RECOVERED_VOICE_LIMIT}")),
            Some(format!("text-{RECOVERED_VOICE_LIMIT}").as_str())
        );
    }

    #[tokio::test]
    async fn records_transcribes_inserts_and_recovers_unsent_speech_across_navigation() {
        let composer = create_memory_composer_state(Some(&InitialPrompt {
            prompt: Some("draft".to_owned()),
            model: None,
        }));
        let devices = Rc::new(RefCell::new(Vec::new()));
        let devices_rec = Rc::clone(&devices);
        let copied = Rc::new(RefCell::new(Vec::<String>::new()));
        let copied_cb = Rc::clone(&copied);
        let route_state = Rc::new(RefCell::new(ComposerVoiceRoute {
            pathname: "/session/s1".to_owned(),
            search: String::new(),
        }));
        let route_reader = Rc::clone(&route_state);

        let voice = create_composer_voice(ComposerVoiceInput {
            composer: composer.clone(),
            server_key: Rc::new(|| "local".to_owned()),
            directory: Rc::new(|| "/repo".to_owned()),
            route: Rc::new(move || route_reader.borrow().clone()),
            target: Rc::new(|| ComposerVoiceTarget::ActiveSession {
                session_id: "s1".to_owned(),
            }),
            device: Rc::new(|| Some("mic-1".to_owned())),
            recorder: Box::new(move || {
                Rc::new(RefCell::new(StubRecorder {
                    started_devices: Rc::clone(&devices_rec),
                }))
            }),
            realtime: None,
            config_get: Rc::new(|_| {
                Box::pin(async {
                    Ok(vec![VoiceConfigEntry::Document {
                        voice: Some(test_settings(VoiceProvider::Openai, Some(VoiceMode::Batch))),
                    }])
                })
            }),
            request_microphone: Some(Rc::new(|| Box::pin(async { true }))),
            voice_realtime: Rc::new(|_| Box::pin(async { Err(VoiceOpError::new("unused")) })),
            voice_transcribe: Rc::new(|audio_b64, _dir, _sig| {
                Box::pin(async move {
                    assert!(!audio_b64.is_empty());
                    Ok("spoken words".to_owned())
                })
            }),
            write_clipboard: Some(Rc::new(move |text| {
                copied_cb.borrow_mut().push(text.to_owned());
            })),
        });

        voice.start().await;
        assert_eq!(voice.state().phase, VoicePhase::Recording);
        assert!(voice.busy());
        assert_eq!(*devices.borrow(), vec![Some("mic-1".to_owned())]);

        let lang = LanguageContext::default();
        let ctrl_state = composer_voice_control(ComposerVoiceControlProps {
            voice: &voice,
            disabled: false,
            language: &lang,
        });
        assert!(ctrl_state.recording);
        assert!(ctrl_state.aria_busy);
        assert_eq!(ctrl_state.status_text.as_deref(), Some("0:00"));
        assert!(!ctrl_state.toggle_disabled);

        voice.finish().await;
        assert_eq!(voice.state().phase, VoicePhase::Idle);
        assert!(matches!(
            &composer.current()[0],
            ContentPart::Text(t) if t.content == "draft spoken words "
        ));

        // Simulate changed-draft error holding an unsent transcript, then navigate away and back.
        voice.state.borrow_mut().phase = VoicePhase::Error;
        voice.state.borrow_mut().error = Some(VoiceError::Changed);
        voice.state.borrow_mut().transcript = Some("unsent speech".to_owned());
        voice.state.borrow_mut().retry = true;

        let err_ctrl = composer_voice_control(ComposerVoiceControlProps {
            voice: &voice,
            disabled: false,
            language: &lang,
        });
        assert!(!err_ctrl.show_retry);
        assert!(err_ctrl.show_copy);
        assert!(voice.copy());
        assert_eq!(*copied.borrow(), vec!["unsent speech"]);

        route_state.borrow_mut().pathname = "/session/s2".to_owned();
        voice.sync_owner();
        assert_eq!(voice.state().phase, VoicePhase::Idle);

        route_state.borrow_mut().pathname = "/session/s1".to_owned();
        voice.sync_owner();
        assert_eq!(voice.state().phase, VoicePhase::Error);
        assert_eq!(voice.state().error, Some(VoiceError::Changed));
        assert_eq!(voice.state().transcript.as_deref(), Some("unsent speech"));

        voice.cancel();
        assert_eq!(voice.state().phase, VoicePhase::Idle);
        assert_eq!(voice.state().transcript, None);
    }

    #[tokio::test]
    async fn prepare_rejects_when_voice_config_missing_or_microphone_denied() {
        let composer = create_memory_composer_state(None);

        let unavailable = create_composer_voice(ComposerVoiceInput {
            composer: composer.clone(),
            server_key: Rc::new(|| "local".to_owned()),
            directory: Rc::new(|| "/repo".to_owned()),
            route: Rc::new(|| ComposerVoiceRoute {
                pathname: "/new".to_owned(),
                search: String::new(),
            }),
            target: Rc::new(|| ComposerVoiceTarget::NewSession),
            device: Rc::new(|| None),
            recorder: Box::new(|| {
                Rc::new(RefCell::new(StubRecorder {
                    started_devices: Rc::new(RefCell::new(Vec::new())),
                }))
            }),
            realtime: None,
            config_get: Rc::new(|_| Box::pin(async { Ok(Vec::new()) })),
            request_microphone: None,
            voice_realtime: Rc::new(|_| Box::pin(async { Err(VoiceOpError::new("unused")) })),
            voice_transcribe: Rc::new(|_, _, _| Box::pin(async { Ok(String::new()) })),
            write_clipboard: None,
        });
        unavailable.start().await;
        assert_eq!(unavailable.state().phase, VoicePhase::Error);
        assert_eq!(unavailable.state().error, Some(VoiceError::Unavailable));

        let denied = create_composer_voice(ComposerVoiceInput {
            composer,
            server_key: Rc::new(|| "local".to_owned()),
            directory: Rc::new(|| "/repo".to_owned()),
            route: Rc::new(|| ComposerVoiceRoute {
                pathname: "/new-denied".to_owned(),
                search: String::new(),
            }),
            target: Rc::new(|| ComposerVoiceTarget::NewSession),
            device: Rc::new(|| None),
            recorder: Box::new(|| {
                Rc::new(RefCell::new(StubRecorder {
                    started_devices: Rc::new(RefCell::new(Vec::new())),
                }))
            }),
            realtime: None,
            config_get: Rc::new(|_| {
                Box::pin(async {
                    Ok(vec![VoiceConfigEntry::Document {
                        voice: Some(test_settings(VoiceProvider::Openai, None)),
                    }])
                })
            }),
            request_microphone: Some(Rc::new(|| Box::pin(async { false }))),
            voice_realtime: Rc::new(|_| Box::pin(async { Err(VoiceOpError::new("unused")) })),
            voice_transcribe: Rc::new(|_, _, _| Box::pin(async { Ok(String::new()) })),
            write_clipboard: None,
        });
        denied.start().await;
        assert_eq!(denied.state().phase, VoicePhase::Error);
        assert_eq!(denied.state().error, Some(VoiceError::Permission));
    }
}
