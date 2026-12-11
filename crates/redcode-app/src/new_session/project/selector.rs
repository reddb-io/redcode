//! 1:1 headless port of `packages/app/src/new-session/project/selector.tsx`.
//!
//! Rule 6: pure domain state, controller logic, and snapshot services only (no DOM/JSX).

use crate::runtime::i18n::language::{Direction, LanguageContext};
use crate::ui::data_display::project_avatar::data::display_name;
use crate::workspaces::path_key::path_key;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

const ACTION_PREFIX: &str = "action:";
const PROJECT_PREFIX: &str = "project:";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptProjectIcon {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(rename = "override", skip_serializing_if = "Option::is_none")]
    pub r#override: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptProjectServer {
    pub key: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptProject {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub worktree: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sandboxes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<PromptProjectIcon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<PromptProjectServer>,
}

pub type ProjectSelectFn = Arc<dyn Fn(&str, Option<&str>) + Send + Sync>;
pub type ProjectAddFn = Arc<dyn Fn(&str, Option<&str>) + Send + Sync>;
pub type ControlsAccessor = Arc<dyn Fn() -> PromptProjectControls + Send + Sync>;
pub type DoneCallback = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub struct PromptProjectControls {
    pub available: Vec<PromptProject>,
    pub directory: String,
    pub project_id: Option<String>,
    pub server: Option<String>,
    pub select: ProjectSelectFn,
    pub add: ProjectAddFn,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptProjectLabels {
    pub add: String,
    pub clear: String,
    pub new: String,
    pub search: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectionDirection {
    #[default]
    Forward,
    Backward,
}

/// Headless search input state mirroring the `HTMLInputElement` ref used for focus and selection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchInputState {
    pub value: String,
    pub selection_start: Option<usize>,
    pub selection_end: Option<usize>,
    pub selection_direction: SelectionDirection,
    pub focused: bool,
}

impl SearchInputState {
    pub fn focus(&mut self) {
        self.focused = true;
    }

    pub fn set_selection_range(
        &mut self,
        start: usize,
        end: usize,
        direction: SelectionDirection,
    ) {
        self.selection_start = Some(start);
        self.selection_end = Some(end);
        self.selection_direction = direction;
    }
}

/// Headless keyboard event payload for [`PromptProjectController::handle_search_keydown`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchKeyEvent {
    pub key: String,
    pub ctrl_key: bool,
    pub meta_key: bool,
    pub alt_key: bool,
    pub shift_key: bool,
    pub default_prevented: bool,
    pub is_composing: bool,
    pub target_is_input: bool,
    pub target_is_editable: bool,
}

fn encode_uri_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            )
        {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn decode_uri_component(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_owned())
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub fn project_key(project: &PromptProject) -> String {
    let server_key = project.server.as_ref().map_or("", |s| s.key.as_str());
    format!(
        "{PROJECT_PREFIX}{}:{}",
        encode_uri_component(server_key),
        encode_uri_component(&project.worktree)
    )
}

pub fn action_key(server: Option<&str>) -> String {
    format!("{ACTION_PREFIX}{}", encode_uri_component(server.unwrap_or("")))
}

#[derive(Clone, Debug, Default)]
struct PromptProjectStore {
    open: bool,
    search: String,
    active: String,
    search_ref: Option<SearchInputState>,
}

pub struct PromptProjectControllerInput {
    pub controls: ControlsAccessor,
    pub on_done: DoneCallback,
    pub language: Option<LanguageContext>,
}

#[derive(Clone)]
pub struct PromptProjectController {
    controls: ControlsAccessor,
    on_done: DoneCallback,
    language: LanguageContext,
    store: Arc<Mutex<PromptProjectStore>>,
}

impl PromptProjectController {
    fn current(&self) -> Option<PromptProject> {
        let controls = (self.controls)();
        let key = path_key(&controls.directory);
        let projects: Vec<PromptProject> = controls
            .available
            .into_iter()
            .filter(|project| {
                project.server.as_ref().is_none_or(|server| {
                    controls.server.as_deref() == Some(server.key.as_str())
                })
            })
            .collect();

        projects
            .iter()
            .find(|project| {
                path_key(&project.worktree) == key
                    || project
                        .sandboxes
                        .as_ref()
                        .is_some_and(|sandboxes| sandboxes.iter().any(|s| path_key(s) == key))
            })
            .or_else(|| {
                let project_id = controls.project_id.as_deref().filter(|id| !id.is_empty())?;
                projects
                    .iter()
                    .find(|project| project.id.as_deref() == Some(project_id))
            })
            .cloned()
    }

    pub fn selected(&self) -> Option<PromptProject> {
        self.current()
            .or_else(|| (self.controls)().available.into_iter().next())
    }

    pub fn empty(&self) -> bool {
        (self.controls)().available.is_empty()
    }

    pub fn projects(&self) -> Vec<PromptProject> {
        let search = self.store.lock().unwrap().search.trim().to_lowercase();
        let available = (self.controls)().available;
        if search.is_empty() {
            return available;
        }
        available
            .into_iter()
            .filter(|project| {
                display_name(project.name.as_deref(), &project.worktree)
                    .to_lowercase()
                    .contains(&search)
            })
            .collect()
    }

    pub fn servers(&self) -> Vec<PromptProjectServer> {
        let mut seen = HashSet::new();
        (self.controls)()
            .available
            .into_iter()
            .filter_map(|project| project.server)
            .filter(|server| seen.insert(server.key.clone()))
            .collect()
    }

    pub fn project_key(&self, project: &PromptProject) -> String {
        project_key(project)
    }

    pub fn action_key(&self, server: Option<&str>) -> String {
        action_key(server)
    }

    fn keys(&self) -> Vec<String> {
        let servers = self.servers();
        let projects = self.projects();
        if servers.len() <= 1 {
            let mut out: Vec<String> = projects.iter().map(project_key).collect();
            out.push(action_key(servers.first().map(|s| s.key.as_str())));
            return out;
        }

        let mut out = Vec::new();
        for server in &servers {
            for project in &projects {
                if project.server.as_ref().map(|s| s.key.as_str()) == Some(server.key.as_str()) {
                    out.push(project_key(project));
                }
            }
        }
        out.push(action_key(None));
        out
    }

    fn initial_active(&self) -> String {
        let selected_key = self.selected().as_ref().map(project_key);
        let options = self.keys();
        if let Some(ref key) = selected_key
            && options.contains(key)
        {
            return key.clone();
        }
        options.into_iter().next().unwrap_or_default()
    }

    fn close(&self) {
        {
            let mut store = self.store.lock().unwrap();
            store.open = false;
            store.search.clear();
            store.active.clear();
        }
        (self.on_done)();
    }

    pub fn open(&self) -> bool {
        self.store.lock().unwrap().open
    }

    pub fn search(&self) -> String {
        self.store.lock().unwrap().search.clone()
    }

    pub fn active(&self) -> String {
        self.store.lock().unwrap().active.clone()
    }

    pub fn labels(&self) -> PromptProjectLabels {
        PromptProjectLabels {
            add: self.language.t("session.new.project.add", None),
            clear: self.language.t("common.clear", None),
            new: self.language.t("session.new.project.new", None),
            search: self.language.t("session.new.project.search", None),
        }
    }

    pub fn select(&self, project: &PromptProject) {
        let current = self.current();
        let current_worktree = current.as_ref().map_or("", |p| p.worktree.as_str());
        let current_server = current
            .as_ref()
            .and_then(|p| p.server.as_ref())
            .map(|s| s.key.as_str());
        let next_server = project.server.as_ref().map(|s| s.key.as_str());

        if path_key(&project.worktree) != path_key(current_worktree)
            || next_server != current_server
        {
            ((self.controls)().select)(&project.worktree, next_server);
        }

        self.close();
    }

    pub fn add(&self, server: Option<&str>) {
        {
            let mut store = self.store.lock().unwrap();
            store.open = false;
            store.search.clear();
            store.active.clear();
        }
        let title = self.language.t("command.project.open", None);
        ((self.controls)().add)(&title, server);
    }

    pub fn set_open(&self, open: bool) {
        if open {
            let active = self.initial_active();
            let mut store = self.store.lock().unwrap();
            store.open = true;
            store.active = active;
            if let Some(ref mut input) = store.search_ref {
                input.focus();
            }
            return;
        }

        let mut store = self.store.lock().unwrap();
        store.open = false;
        store.search.clear();
        store.active.clear();
    }

    pub fn set_search(&self, value: impl Into<String>) {
        let value = value.into();
        let search = value.trim().to_lowercase();
        let first = (self.controls)().available.into_iter().find(|project| {
            search.is_empty()
                || display_name(project.name.as_deref(), &project.worktree)
                    .to_lowercase()
                    .contains(&search)
        });
        let servers = self.servers();
        let active = match first {
            Some(ref project) => project_key(project),
            None => action_key(if servers.len() > 1 {
                None
            } else {
                servers.first().map(|s| s.key.as_str())
            }),
        };

        let mut store = self.store.lock().unwrap();
        store.search = value;
        store.active = active;
    }

    pub fn clear_search(&self) {
        {
            let mut store = self.store.lock().unwrap();
            store.search.clear();
        }
        let active = self.initial_active();
        let mut store = self.store.lock().unwrap();
        store.active = active;
        if let Some(ref mut input) = store.search_ref {
            input.focus();
        }
    }

    pub fn set_active(&self, key: impl Into<String>) {
        self.store.lock().unwrap().active = key.into();
    }

    pub fn move_active(&self, delta: isize) {
        let options = self.keys();
        if options.is_empty() {
            return;
        }
        let mut store = self.store.lock().unwrap();
        let len = options.len() as isize;
        let start = options
            .iter()
            .position(|k| k == &store.active)
            .map_or(0isize, |idx| idx as isize);
        let next = ((start + delta) % len + len) % len;
        store.active = options[next as usize].clone();
    }

    pub fn active_project(&self) -> Option<PromptProject> {
        let active = self.store.lock().unwrap().active.clone();
        if !active.starts_with(PROJECT_PREFIX) {
            return None;
        }
        self.projects()
            .into_iter()
            .find(|project| project_key(project) == active)
    }

    pub fn active_server(&self) -> Option<String> {
        let active = self.store.lock().unwrap().active.clone();
        let suffix = active.strip_prefix(ACTION_PREFIX)?;
        let decoded = decode_uri_component(suffix);
        if decoded.is_empty() {
            None
        } else {
            Some(decoded)
        }
    }

    pub fn active_action(&self) -> bool {
        self.store
            .lock()
            .unwrap()
            .active
            .starts_with(ACTION_PREFIX)
    }

    pub fn set_search_ref(&self, input: SearchInputState) {
        self.store.lock().unwrap().search_ref = Some(input);
    }

    pub fn search_ref(&self) -> Option<SearchInputState> {
        self.store.lock().unwrap().search_ref.clone()
    }

    pub fn focus_search(&self) {
        if let Some(ref mut input) = self.store.lock().unwrap().search_ref {
            input.focus();
        }
    }

    pub fn handle_search_keydown(&self, event: &SearchKeyEvent) -> bool {
        let mut maybe_next_value: Option<String> = None;
        let handled = {
            let mut store = self.store.lock().unwrap();
            let current_search = store.search.clone();
            match store.search_ref.as_mut() {
                None => false,
                Some(input) => handle_document_search_keydown(
                    input,
                    event,
                    &current_search,
                    &mut maybe_next_value,
                ),
            }
        };
        if let Some(next_value) = maybe_next_value {
            self.set_search(next_value);
        }
        handled
    }
}

pub fn create_prompt_project_controller(
    input: PromptProjectControllerInput,
) -> PromptProjectController {
    PromptProjectController {
        controls: input.controls,
        on_done: input.on_done,
        language: input.language.unwrap_or_default(),
        store: Arc::new(Mutex::new(PromptProjectStore::default())),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectSelectorPlacement {
    #[default]
    Bottom,
    BottomStart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectSelectorAlign {
    Start,
    Center,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectSelectorItem {
    pub project: PromptProject,
    pub key: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectSelectorSnapshot {
    pub locale: &'static str,
    pub intl: &'static str,
    pub direction: Direction,
    pub open: bool,
    pub search: String,
    pub active: String,
    pub selected: Option<PromptProject>,
    pub selected_name: Option<String>,
    pub projects: Vec<ProjectSelectorItem>,
    pub servers: Vec<PromptProjectServer>,
    pub align: ProjectSelectorAlign,
}

#[derive(Clone)]
pub struct ProjectSelectorProps {
    pub controller: PromptProjectController,
    pub placement: Option<ProjectSelectorPlacement>,
}

#[derive(Clone)]
pub struct ProjectSelectorServices {
    pub controller: PromptProjectController,
    placement: Option<ProjectSelectorPlacement>,
}

impl ProjectSelectorServices {
    pub fn snapshot(&self) -> ProjectSelectorSnapshot {
        let selected = self.controller.selected();
        let selected_name = selected
            .as_ref()
            .map(|p| display_name(p.name.as_deref(), &p.worktree));
        let projects = self
            .controller
            .projects()
            .into_iter()
            .map(|project| {
                let key = self.controller.project_key(&project);
                let name = display_name(project.name.as_deref(), &project.worktree);
                ProjectSelectorItem { project, key, name }
            })
            .collect();
        let align = match self.placement {
            Some(ProjectSelectorPlacement::BottomStart) => ProjectSelectorAlign::Start,
            _ => ProjectSelectorAlign::Center,
        };
        ProjectSelectorSnapshot {
            locale: self.controller.language.locale(),
            intl: self.controller.language.intl(),
            direction: self.controller.language.direction(),
            open: self.controller.open(),
            search: self.controller.search(),
            active: self.controller.active(),
            selected,
            selected_name,
            projects,
            servers: self.controller.servers(),
            align,
        }
    }
}

pub fn create_project_selector_services(props: ProjectSelectorProps) -> ProjectSelectorServices {
    ProjectSelectorServices {
        controller: props.controller,
        placement: props.placement,
    }
}

/// Headless counterpart of `PromptProjectSelector`.
pub fn prompt_project_selector(props: ProjectSelectorProps) -> ProjectSelectorServices {
    create_project_selector_services(props)
}

/// Headless counterpart of `PromptProjectAddButton`.
pub fn prompt_project_add_button(controller: PromptProjectController) -> ProjectSelectorServices {
    create_project_selector_services(ProjectSelectorProps {
        controller,
        placement: None,
    })
}

enum SearchKeyAction {
    SelectAll,
    Move(isize),
    Home,
    End,
    DeleteBackward,
    DeleteForward,
    Insert(String),
}

fn search_key_action(event: &SearchKeyEvent) -> Option<SearchKeyAction> {
    if (event.ctrl_key || event.meta_key)
        && !event.alt_key
        && event.key.eq_ignore_ascii_case("a")
    {
        return Some(SearchKeyAction::SelectAll);
    }
    if event.ctrl_key || event.meta_key || event.alt_key {
        return None;
    }
    if event.key.chars().count() == 1 {
        return Some(SearchKeyAction::Insert(event.key.clone()));
    }
    match event.key.as_str() {
        "Backspace" => Some(SearchKeyAction::DeleteBackward),
        "Delete" => Some(SearchKeyAction::DeleteForward),
        "ArrowLeft" => Some(SearchKeyAction::Move(-1)),
        "ArrowRight" => Some(SearchKeyAction::Move(1)),
        "Home" => Some(SearchKeyAction::Home),
        "End" => Some(SearchKeyAction::End),
        _ => None,
    }
}

fn char_slice(s: &str, start: usize, end: usize) -> String {
    s.chars().skip(start).take(end.saturating_sub(start)).collect()
}

fn handle_document_search_keydown(
    input: &mut SearchInputState,
    event: &SearchKeyEvent,
    input_value: &str,
    next_value: &mut Option<String>,
) -> bool {
    if event.default_prevented
        || event.is_composing
        || event.target_is_input
        || event.target_is_editable
    {
        return false;
    }

    let Some(action) = search_key_action(event) else {
        return false;
    };

    input.focus();
    let len = input_value.chars().count();
    let start = input.selection_start.unwrap_or(len).min(len);
    let end = input.selection_end.unwrap_or(len).min(len);

    match action {
        SearchKeyAction::SelectAll => {
            input.set_selection_range(0, len, SelectionDirection::Forward);
            true
        }
        SearchKeyAction::Move(delta) => {
            if !event.shift_key && start != end {
                let caret = if delta < 0 { start } else { end };
                input.set_selection_range(caret, caret, SelectionDirection::Forward);
                return true;
            }
            if !event.shift_key {
                let caret = (start as isize + delta).clamp(0, len as isize) as usize;
                input.set_selection_range(caret, caret, SelectionDirection::Forward);
                return true;
            }
            let backward = input.selection_direction == SelectionDirection::Backward;
            let anchor = if backward { end } else { start };
            let focus = if backward { start } else { end };
            let next = (focus as isize + delta).clamp(0, len as isize) as usize;
            let dir = if next < anchor {
                SelectionDirection::Backward
            } else {
                SelectionDirection::Forward
            };
            input.set_selection_range(anchor.min(next), anchor.max(next), dir);
            true
        }
        SearchKeyAction::Home => {
            set_boundary_selection(input, start, 0, event.shift_key);
            true
        }
        SearchKeyAction::End => {
            set_boundary_selection(input, start, len, event.shift_key);
            true
        }
        SearchKeyAction::DeleteBackward => {
            if start != end {
                let value = format!("{}{}", char_slice(input_value, 0, start), char_slice(input_value, end, len));
                update_value(input, value, start, next_value)
            } else if start == 0 {
                true
            } else {
                let value = format!("{}{}", char_slice(input_value, 0, start - 1), char_slice(input_value, end, len));
                update_value(input, value, start - 1, next_value)
            }
        }
        SearchKeyAction::DeleteForward => {
            if start != end {
                let value = format!("{}{}", char_slice(input_value, 0, start), char_slice(input_value, end, len));
                update_value(input, value, start, next_value)
            } else if end == len {
                true
            } else {
                let value = format!("{}{}", char_slice(input_value, 0, start), char_slice(input_value, end + 1, len));
                update_value(input, value, start, next_value)
            }
        }
        SearchKeyAction::Insert(text) => {
            let added = text.chars().count();
            let value = format!(
                "{}{}{}",
                char_slice(input_value, 0, start),
                text,
                char_slice(input_value, end, len)
            );
            update_value(input, value, start + added, next_value)
        }
    }
}

fn set_boundary_selection(
    input: &mut SearchInputState,
    anchor: usize,
    focus: usize,
    extend: bool,
) {
    if !extend {
        input.set_selection_range(focus, focus, SelectionDirection::Forward);
        return;
    }
    let dir = if focus < anchor {
        SelectionDirection::Backward
    } else {
        SelectionDirection::Forward
    };
    input.set_selection_range(anchor.min(focus), anchor.max(focus), dir);
}

fn update_value(
    input: &mut SearchInputState,
    value: String,
    caret: usize,
    next_value: &mut Option<String>,
) -> bool {
    input.value = value.clone();
    *next_value = Some(value);
    input.set_selection_range(caret, caret, SelectionDirection::Forward);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noop_select() -> ProjectSelectFn {
        Arc::new(|_, _| {})
    }

    fn noop_add() -> ProjectAddFn {
        Arc::new(|_, _| {})
    }

    fn noop_done() -> DoneCallback {
        Arc::new(|| {})
    }

    #[test]
    fn shows_the_current_projects_appearance_before_its_worktree_inventory_loads() {
        let generic = PromptProject {
            id: Some("other".to_owned()),
            worktree: "/other".to_owned(),
            ..Default::default()
        };
        let current = PromptProject {
            id: Some("current".to_owned()),
            worktree: "/repo".to_owned(),
            name: Some("My custom name".to_owned()),
            icon: Some(PromptProjectIcon {
                r#override: Some("data:image/png;base64,AAAA".to_owned()),
                ..Default::default()
            }),
            ..Default::default()
        };

        let controls = PromptProjectControls {
            available: vec![generic, current.clone()],
            directory: "/repo/.opencode/worktree/feature".to_owned(),
            project_id: Some("current".to_owned()),
            server: None,
            select: noop_select(),
            add: noop_add(),
        };

        let controller = create_prompt_project_controller(PromptProjectControllerInput {
            controls: Arc::new(move || controls.clone()),
            on_done: noop_done(),
            language: None,
        });

        assert_eq!(controller.selected(), Some(current));
    }

    #[test]
    fn does_not_select_a_matching_project_id_from_another_server() {
        let remote = PromptProject {
            id: Some("shared".to_owned()),
            worktree: "/remote".to_owned(),
            server: Some(PromptProjectServer {
                key: "remote".to_owned(),
                name: "Remote".to_owned(),
            }),
            ..Default::default()
        };
        let local = PromptProject {
            id: Some("shared".to_owned()),
            worktree: "/local".to_owned(),
            server: Some(PromptProjectServer {
                key: "local".to_owned(),
                name: "Local".to_owned(),
            }),
            ..Default::default()
        };

        let controls = PromptProjectControls {
            available: vec![remote, local.clone()],
            directory: "/local/feature".to_owned(),
            project_id: Some("shared".to_owned()),
            server: Some("local".to_owned()),
            select: noop_select(),
            add: noop_add(),
        };

        let controller = create_prompt_project_controller(PromptProjectControllerInput {
            controls: Arc::new(move || controls.clone()),
            on_done: noop_done(),
            language: None,
        });

        assert_eq!(controller.selected(), Some(local));
    }

    #[test]
    fn supports_search_filtering_navigation_selection_and_snapshot_services() {
        let alpha = PromptProject {
            id: Some("a".to_owned()),
            worktree: "/repos/alpha".to_owned(),
            name: Some("Alpha".to_owned()),
            ..Default::default()
        };
        let beta = PromptProject {
            id: Some("b".to_owned()),
            worktree: "/repos/beta".to_owned(),
            name: Some("Beta".to_owned()),
            ..Default::default()
        };

        let selected_calls = Arc::new(Mutex::new(Vec::<(String, Option<String>)>::new()));
        let selected_ref = Arc::clone(&selected_calls);
        let done_calls = Arc::new(Mutex::new(0usize));
        let done_ref = Arc::clone(&done_calls);

        let controls = PromptProjectControls {
            available: vec![alpha.clone(), beta.clone()],
            directory: "/repos/alpha".to_owned(),
            project_id: Some("a".to_owned()),
            server: None,
            select: Arc::new(move |worktree, server| {
                selected_ref
                    .lock()
                    .unwrap()
                    .push((worktree.to_owned(), server.map(str::to_owned)));
            }),
            add: noop_add(),
        };

        let controller = create_prompt_project_controller(PromptProjectControllerInput {
            controls: Arc::new(move || controls.clone()),
            on_done: Arc::new(move || {
                *done_ref.lock().unwrap() += 1;
            }),
            language: None,
        });

        controller.set_open(true);
        assert!(controller.open());
        assert_eq!(controller.active_project(), Some(alpha.clone()));

        controller.move_active(1);
        assert_eq!(controller.active_project(), Some(beta.clone()));

        controller.move_active(1);
        assert!(controller.active_action());
        assert_eq!(controller.active_server(), None);

        controller.set_search("bet");
        assert_eq!(controller.projects(), vec![beta.clone()]);
        assert_eq!(controller.active_project(), Some(beta.clone()));

        let services = prompt_project_selector(ProjectSelectorProps {
            controller: controller.clone(),
            placement: Some(ProjectSelectorPlacement::BottomStart),
        });
        let snap = services.snapshot();
        assert_eq!(snap.align, ProjectSelectorAlign::Start);
        assert_eq!(snap.selected_name.as_deref(), Some("Alpha"));
        assert_eq!(snap.projects.len(), 1);
        assert_eq!(snap.projects[0].name, "Beta");

        controller.select(&beta);
        assert!(!controller.open());
        assert_eq!(
            *selected_calls.lock().unwrap(),
            vec![("/repos/beta".to_owned(), None)]
        );
        assert_eq!(*done_calls.lock().unwrap(), 1);
    }
}
