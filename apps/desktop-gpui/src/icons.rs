//! Official RedCode SVG icon catalog for GPUI (1:1 artwork from `packages/ui/src/icons/`),
//! rendered through `gpui_kit::component::Icon` and tinted strictly via `@reddb-io/design-system`
//! `Appearance::palette()` tokens (zero hardcoded colors).

use reddb_design_system_gpui::{
    Appearance,
    gpui::{
        component::{
            Disableable as _, Icon, Selectable as _, Sizable, Size,
            button::{Button as KitButton, ButtonVariants as _},
            menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
        },
        prelude::FluentBuilder as _,
        *,
    },
};
use std::borrow::Cow;
use std::rc::Rc;

/// Official RedCode UI icon identifiers matching `packages/ui/src/icons/catalog.ts`
/// and `packages/ui/src/icons/icon/additional-icons.ts`.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RcIcon {
    Home,
    Server,
    Activity,
    Settings,
    Help,
    LayoutLeft,
    LayoutLeftFull,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDownToLine,
    Plus,
    Close,
    Search,
    Folder,
    FolderAdd,
    Monitor,
    BranchOut,
    Copy,
    Terminal,
    TerminalActive,
    Review,
    ReviewActive,
    Globe,
    FileTree,
    FileTreeActive,
    SidebarRight,
    LayoutRightFull,
    LayoutRightPartial,
    LayoutBottom,
    Stop,
    Microphone,
    Shield,
    Models,
    Refresh,
    Theme,
    ChevronDown,
    ChevronRight,
    GridPlus,
    Extensions,
    Sliders,
    Check,
    Brain,
    Worktree,
    Star,
    StarFilled,
    Undo,
    Trash,
    Lock,
    Warning,
    CircleCheck,
    ArrowUndoDown,
    Console,
    Sparkles,
    MoreHorizontal,
    DiffSplit,
    DiffUnified,
    Layers,
    Clock,
    FileCode,
    Wrench,
    Bell,
    Keyboard,
    Info,
    Cpu,
    Flask,
    WrapText,
    ChevronsUpDown,
}

impl RcIcon {
    pub fn svg_bytes(self) -> &'static [u8] {
        match self {
            Self::Home => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square" stroke-linejoin="miter"><path d="M2.5 7.25L8 2.5L13.5 7.25V13.5H9.75V9.5H6.25V13.5H2.5V7.25Z"/></svg>"#,
            Self::Server => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke-width="1.4"><rect x="3.35" y="1.93" width="13.3" height="16.14" stroke="currentColor"/><rect x="3.35" y="11.93" width="13.3" height="6.14" stroke="currentColor"/><rect x="12.85" y="14.28" width="1.43" height="1.43" fill="currentColor"/><rect x="10" y="14.28" width="1.43" height="1.43" fill="currentColor"/></svg>"#,
            Self::Activity => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square" stroke-linejoin="miter"><path d="M1.5 8H4.2L6.2 3L9.6 13L11.8 8H14.5"/></svg>"#,
            Self::Settings => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35"><path d="M8 1.33L14 4.67V11.33L8 14.67L2 11.33V4.67L8 1.33Z"/><circle cx="8" cy="8" r="2"/></svg>"#,
            Self::Help => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><path d="M6.33 6.33V5H9.67V7L8 8V9.67M8.27 11.68H7.72"/><circle cx="8" cy="8" r="6.44"/></svg>"#,
            Self::LayoutLeft => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="square"><rect x="2.9" y="2.9" width="14.2" height="14.2"/><path d="M7.9 2.9V17.1"/></svg>"#,
            Self::LayoutLeftFull => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke-width="1.4" stroke-linecap="square"><rect x="2.9" y="2.9" width="5" height="14.2" fill="currentColor" fill-opacity="0.35"/><rect x="2.9" y="2.9" width="14.2" height="14.2" stroke="currentColor"/><path d="M7.9 2.9V17.1" stroke="currentColor"/></svg>"#,
            Self::ArrowLeft => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><path d="M2.44 8H13.56M6.22 4.22L2.44 8L6.22 11.78"/></svg>"#,
            Self::ArrowRight => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><path d="M13.56 8H2.44M9.78 11.78L13.56 8L9.78 4.22"/></svg>"#,
            Self::ArrowUp => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none"><path fill-rule="evenodd" clip-rule="evenodd" d="M10 2.24L16.09 8.33L15.21 9.22L10.62 4.63V17.5H9.38V4.63L4.79 9.22L3.91 8.33L10 2.24Z" fill="currentColor"/></svg>"#,
            Self::ArrowDownToLine => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="square"><path d="M15.2 11.67L10 16.87L4.8 11.67M10 16.25V3.12"/></svg>"#,
            Self::Plus => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="square"><path d="M8 2.89V13.11M2.89 8H13.11"/></svg>"#,
            Self::Close => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="square"><path d="M4.25 11.75L11.75 4.25M11.75 11.75L4.25 4.25"/></svg>"#,
            Self::Search => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><path d="M14 14L10.35 10.35"/><circle cx="6.89" cy="6.89" r="4.89"/></svg>"#,
            Self::Folder => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><path d="M1.33 2V13.33H14.67V4H8.67L6.67 2H1.33Z"/></svg>"#,
            Self::FolderAdd => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><path d="M7.5 13.33H1.5V2H6.83L8.83 4H14.83V6M10.17 11.33H15.5M12.83 8.67V14"/></svg>"#,
            Self::Monitor => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><rect x="1.5" y="2.4" width="13" height="8.9"/><path d="M5.1 11.3V13.6H10.9V11.3"/></svg>"#,
            Self::BranchOut => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"><path d="M10.42 3.35L12.9 5.83L10.42 8.31"/><path d="M1.5 12.28H4.23C4.9 12.28 5.52 11.95 5.89 11.39L8.9 6.72C9.3 6.17 9.95 5.83 10.67 5.83H12.9"/><path d="M8.5 12.28H14"/></svg>"#,
            Self::Copy => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><path d="M4.15 11.01H1.76V1.52H9.1V2.56"/><rect x="6.75" y="5" width="7.47" height="9.49"/></svg>"#,
            Self::Terminal => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="square"><path d="M6.5 8L8.64 10L6.5 12M10.93 12H13.5"/><rect x="2.5" y="2.5" width="15" height="15"/></svg>"#,
            Self::TerminalActive => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke-width="1.4" stroke-linecap="square"><rect x="2.5" y="2.5" width="15" height="15" fill="currentColor" fill-opacity="0.16" stroke="currentColor"/><path d="M6.5 8L8.64 10L6.5 12M10.93 12H13.5" stroke="currentColor"/></svg>"#,
            Self::Review => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="square"><rect x="2.5" y="2.5" width="15" height="15"/><path d="M7 14.5H13M7 8H13M10 5V11"/></svg>"#,
            Self::ReviewActive => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke-width="1.4" stroke-linecap="square"><rect x="2.5" y="2.5" width="15" height="15" fill="currentColor" fill-opacity="0.16" stroke="currentColor"/><path d="M7 14.5H13M7 8H13M10 5V11" stroke="currentColor"/></svg>"#,
            Self::Globe => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3"><circle cx="8" cy="8" r="6.2"/><ellipse cx="8" cy="8" rx="2.6" ry="6.2"/><path d="M2 6H14M2 10H14"/></svg>"#,
            Self::FileTree => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="square"><path d="M17.5 17.5V5.5H9.5L7.5 2.5H2.5V17.5H17.5ZM5.5 17.5V9H17.5"/></svg>"#,
            Self::FileTreeActive => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke-width="1.4" stroke-linecap="square"><path d="M2.5 2.5V17.5H5.5L6.8 9H17.5V5.5H9.5L7.5 2.5H2.5Z" fill="currentColor" fill-opacity="0.18"/><path d="M17.5 17.5V5.5H9.5L7.5 2.5H2.5V17.5H17.5ZM5.5 17.5V9H17.5" stroke="currentColor"/></svg>"#,
            Self::SidebarRight => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="square"><rect x="2.9" y="2.9" width="14.2" height="14.2"/><path d="M12.1 2.9V17.1"/></svg>"#,
            Self::LayoutRightFull => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke-width="1.4" stroke-linecap="square"><rect x="7" y="2.9" width="10.1" height="14.2" fill="currentColor" fill-opacity="0.35"/><rect x="2.9" y="2.9" width="14.2" height="14.2" stroke="currentColor"/><path d="M7 2.9V17.1" stroke="currentColor"/></svg>"#,
            Self::LayoutRightPartial => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke-width="1.4" stroke-linecap="square"><rect x="12.1" y="2.9" width="5" height="14.2" fill="currentColor" fill-opacity="0.22"/><rect x="2.9" y="2.9" width="14.2" height="14.2" stroke="currentColor"/><path d="M12.1 2.9V17.1" stroke="currentColor"/></svg>"#,
            Self::LayoutBottom => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="square"><rect x="2.9" y="2.9" width="14.2" height="14.2"/><path d="M2.9 12.1H17.1"/></svg>"#,
            Self::Stop => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="currentColor"><rect x="5" y="5" width="10" height="10" rx="1"/></svg>"#,
            Self::Microphone => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"><rect x="5.5" y="1.5" width="5" height="8" rx="2.5"/><path d="M3.5 7.5A4.5 4.5 0 0 0 12.5 7.5M8 12V14.5M5.5 14.5H10.5"/></svg>"#,
            Self::Shield => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="square"><path d="M7.5 9.37L9.17 11.04L12.5 7.71M10 2.08L17.08 4.37V9.93C17.08 14.07 13.33 16.25 10 18.05C6.67 16.25 2.92 14.07 2.92 9.93V4.37L10 2.08Z"/></svg>"#,
            Self::Models => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35"><path d="M14 8C9.83 8 8 9.83 8 14C8 9.83 6.17 8 2 8C6.17 8 8 6.17 8 2C8 6.17 9.83 8 14 8Z"/></svg>"#,
            Self::Refresh => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square" stroke-linejoin="round"><path d="M14 8A6 6 0 1 1 12.4 3.9L14 5.3M10.8 5.3H14V2.1"/></svg>"#,
            Self::Theme => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><path d="M2 14L14 2M2 8.35L8.35 2M7.65 14L14 7.65"/></svg>"#,
            Self::ChevronDown => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="square"><path d="M5 6.5L8 9.5L11 6.5"/></svg>"#,
            Self::ChevronRight => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="square"><path d="M6.5 5L9.5 8L6.5 11"/></svg>"#,
            Self::GridPlus => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><path d="M14 11.67H9.33M11.66 9.33V14"/><rect x="2" y="9.33" width="4.67" height="4.67"/><rect x="2" y="2" width="4.67" height="4.67"/><rect x="9.33" y="2" width="4.67" height="4.67"/></svg>"#,
            Self::Extensions => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><rect x="1.5" y="2.5" width="13" height="11"/><path d="M5.33 6.75V9.25M8 6.75V9.25M10.67 6.75V9.25"/></svg>"#,
            Self::Sliders => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35"><path d="M11.8 4.67H14.4M1.56 4.67H7.78M4.22 11.33H1.56M14.44 11.33H8.22"/><circle cx="9.78" cy="4.67" r="2"/><circle cx="6.22" cy="11.33" r="2"/></svg>"#,
            Self::Check => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="square"><path d="M3.5 8.2L6.4 11.75L12.5 4.25"/></svg>"#,
            Self::Brain => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.35"><path d="M10 2.8V17.1M16 15C17.1 14.6 17.9 13.5 17.9 12.2C17.9 11.3 17.6 10.6 17 10C17.6 9.4 17.9 8.7 17.9 7.8C17.9 6.2 16.7 4.9 15.2 4.7C14.8 3.2 13.4 2.1 11.8 2.1C11.1 2.1 10.5 2.3 10 2.6C9.5 2.3 8.9 2.1 8.2 2.1C6.6 2.1 5.2 3.2 4.8 4.7C3.3 4.9 2.1 6.2 2.1 7.8C2.1 8.7 2.4 9.4 3 10C2.4 10.6 2.1 11.3 2.1 12.2C2.1 13.5 2.9 14.6 4 15C4.5 16.7 6 17.9 7.8 17.9C8.6 17.9 9.4 17.7 10 17.2C10.6 17.7 11.4 17.9 12.2 17.9C14 17.9 15.5 16.7 16 15Z"/></svg>"#,
            Self::Worktree => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35"><path d="M12 3.1L14.4 5.5L12 7.9M14.5 5.5H10.1L5.1 11.8M14.5 11.7H8.5M5.5 11.7H1.5"/></svg>"#,
            Self::Star => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"><path d="M10 2.2L12.29 7.24L17.8 7.87L13.71 11.61L14.82 17.03L10 14.3L5.18 17.03L6.29 11.61L2.2 7.87L7.71 7.24Z"/></svg>"#,
            Self::StarFilled => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="currentColor" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"><path d="M10 2.2L12.29 7.24L17.8 7.87L13.71 11.61L14.82 17.03L10 14.3L5.18 17.03L6.29 11.61L2.2 7.87L7.71 7.24Z"/></svg>"#,
            Self::Undo => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><path d="M2 10L4.25 7.77C7.29 4.76 12.41 5.77 14.07 9.72M2 6V10H6"/></svg>"#,
            Self::Trash => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35"><path d="M2.44 4.22H13.56M6 4.22V2.44H10V4.22M6.56 7.78L6.75 11.78M9.44 7.78L9.25 11.78M12.18 6.89L11.77 14.44H4.23L3.83 6.89"/></svg>"#,
            Self::Lock => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35"><rect x="3.5" y="7" width="9" height="7" rx="1"/><path d="M5 7V5A3 3 0 0 1 11 5V7M8 10V11" stroke-linecap="round"/></svg>"#,
            Self::Warning => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="square"><path d="M10 7.9V11.7M10 13.7V13.8M10 2.5L1.88 16.25H18.12L10 2.5Z"/></svg>"#,
            Self::CircleCheck => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="square"><path d="M12.5 7.9L8.75 12.5L7.08 10.8"/><circle cx="10" cy="10" r="7.9"/></svg>"#,
            Self::ArrowUndoDown => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="square"><path d="M4.08 11.09L1.75 8.75L4.08 6.42M2.33 8.75H12.54V3.21H7"/></svg>"#,
            Self::Console => br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="square"><path d="M3.75 5.42L8.33 10L3.75 14.58M10.42 14.58H16.25"/></svg>"#,
            Self::Sparkles => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35"><path d="M8 1.5L9.5 6.5L14.5 8L9.5 9.5L8 14.5L6.5 9.5L1.5 8L6.5 6.5L8 1.5Z"/></svg>"#,
            Self::MoreHorizontal => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="currentColor"><circle cx="3.5" cy="8" r="1.25"/><circle cx="8" cy="8" r="1.25"/><circle cx="12.5" cy="8" r="1.25"/></svg>"#,
            Self::DiffSplit => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><rect x="2" y="2.5" width="12" height="11"/><path d="M8 2.5V13.5"/></svg>"#,
            Self::DiffUnified => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><rect x="2" y="2.5" width="12" height="11"/><path d="M4.5 6H11.5M4.5 9.5H9.5"/></svg>"#,
            Self::Layers => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"><path d="M8 2L14 5.2L8 8.4L2 5.2L8 2Z"/><path d="M2 8.2L8 11.4L14 8.2"/><path d="M2 11.2L8 14.4L14 11.2"/></svg>"#,
            Self::Clock => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><circle cx="8" cy="8" r="6"/><path d="M8 4.8V8.2L10.4 9.8"/></svg>"#,
            Self::FileCode => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><path d="M3 1.75H9.5L13 5.25V14.25H3V1.75Z"/><path d="M6.5 8.5L5 10L6.5 11.5M9.5 8.5L11 10L9.5 11.5"/></svg>"#,
            Self::Wrench => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"><path d="M10.4 2.6A3.4 3.4 0 0 0 6.5 6.8L2.5 10.8L5.2 13.5L9.2 9.5A3.4 3.4 0 0 0 13.4 5.6L11.2 7.8L8.2 4.8L10.4 2.6Z"/></svg>"#,
            Self::Bell => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"><path d="M4 6.5A4 4 0 0 1 12 6.5V10L13.5 11.8H2.5L4 10V6.5Z"/><path d="M6.5 13.3A1.5 1.5 0 0 0 9.5 13.3"/></svg>"#,
            Self::Keyboard => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><rect x="1.5" y="3.5" width="13" height="9"/><path d="M4 6.5H5M7 6.5H8M10 6.5H11M4.5 9.5H11.5"/></svg>"#,
            Self::Info => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><circle cx="8" cy="8" r="6.2"/><path d="M8 7.2V11.2M8 5H8.01"/></svg>"#,
            Self::Cpu => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><rect x="4" y="4" width="8" height="8"/><path d="M6.5 1.5V4M9.5 1.5V4M6.5 12V14.5M9.5 12V14.5M1.5 6.5H4M1.5 9.5H4M12 6.5H14.5M12 9.5H14.5"/></svg>"#,
            Self::Flask => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><path d="M6 2H10M6.8 2V6L3 13.2H13L9.2 6V2"/></svg>"#,
            Self::WrapText => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><path d="M2 4H14M2 8H11.5A2 2 0 0 1 11.5 12H8.5M10 10.5L8.5 12L10 13.5M2 12H6"/></svg>"#,
            Self::ChevronsUpDown => br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="square"><path d="M5 6L8 3L11 6M5 10L8 13L11 10"/></svg>"#,
        }
    }

    pub const ALL: [Self; 68] = [
        Self::Home,
        Self::Server,
        Self::Activity,
        Self::Settings,
        Self::Help,
        Self::LayoutLeft,
        Self::LayoutLeftFull,
        Self::ArrowLeft,
        Self::ArrowRight,
        Self::ArrowUp,
        Self::ArrowDownToLine,
        Self::Plus,
        Self::Close,
        Self::Search,
        Self::Folder,
        Self::FolderAdd,
        Self::Monitor,
        Self::BranchOut,
        Self::Copy,
        Self::Terminal,
        Self::TerminalActive,
        Self::Review,
        Self::ReviewActive,
        Self::Globe,
        Self::FileTree,
        Self::FileTreeActive,
        Self::SidebarRight,
        Self::LayoutRightFull,
        Self::LayoutRightPartial,
        Self::LayoutBottom,
        Self::Stop,
        Self::Microphone,
        Self::Shield,
        Self::Models,
        Self::Refresh,
        Self::Theme,
        Self::ChevronDown,
        Self::ChevronRight,
        Self::GridPlus,
        Self::Extensions,
        Self::Sliders,
        Self::Check,
        Self::Brain,
        Self::Worktree,
        Self::Star,
        Self::StarFilled,
        Self::Undo,
        Self::Trash,
        Self::Lock,
        Self::Warning,
        Self::CircleCheck,
        Self::ArrowUndoDown,
        Self::Console,
        Self::Sparkles,
        Self::MoreHorizontal,
        Self::DiffSplit,
        Self::DiffUnified,
        Self::Layers,
        Self::Clock,
        Self::FileCode,
        Self::Wrench,
        Self::Bell,
        Self::Keyboard,
        Self::Info,
        Self::Cpu,
        Self::Flask,
        Self::WrapText,
        Self::ChevronsUpDown,
    ];

    pub const fn asset_path(self) -> &'static str {
        match self {
            Self::Home => "redcode/icons/home.svg",
            Self::Server => "redcode/icons/server.svg",
            Self::Activity => "redcode/icons/activity.svg",
            Self::Settings => "redcode/icons/settings.svg",
            Self::Help => "redcode/icons/help.svg",
            Self::LayoutLeft => "redcode/icons/layout-left.svg",
            Self::LayoutLeftFull => "redcode/icons/layout-left-full.svg",
            Self::ArrowLeft => "redcode/icons/arrow-left.svg",
            Self::ArrowRight => "redcode/icons/arrow-right.svg",
            Self::ArrowUp => "redcode/icons/arrow-up.svg",
            Self::ArrowDownToLine => "redcode/icons/arrow-down-to-line.svg",
            Self::Plus => "redcode/icons/plus.svg",
            Self::Close => "redcode/icons/close.svg",
            Self::Search => "redcode/icons/search.svg",
            Self::Folder => "redcode/icons/folder.svg",
            Self::FolderAdd => "redcode/icons/folder-add.svg",
            Self::Monitor => "redcode/icons/monitor.svg",
            Self::BranchOut => "redcode/icons/branch-out.svg",
            Self::Copy => "redcode/icons/copy.svg",
            Self::Terminal => "redcode/icons/terminal.svg",
            Self::TerminalActive => "redcode/icons/terminal-active.svg",
            Self::Review => "redcode/icons/review.svg",
            Self::ReviewActive => "redcode/icons/review-active.svg",
            Self::Globe => "redcode/icons/globe.svg",
            Self::FileTree => "redcode/icons/file-tree.svg",
            Self::FileTreeActive => "redcode/icons/file-tree-active.svg",
            Self::SidebarRight => "redcode/icons/sidebar-right.svg",
            Self::LayoutRightFull => "redcode/icons/layout-right-full.svg",
            Self::LayoutRightPartial => "redcode/icons/layout-right-partial.svg",
            Self::LayoutBottom => "redcode/icons/layout-bottom.svg",
            Self::Stop => "redcode/icons/stop.svg",
            Self::Microphone => "redcode/icons/microphone.svg",
            Self::Shield => "redcode/icons/shield.svg",
            Self::Models => "redcode/icons/models.svg",
            Self::Refresh => "redcode/icons/refresh.svg",
            Self::Theme => "redcode/icons/theme.svg",
            Self::ChevronDown => "redcode/icons/chevron-down.svg",
            Self::ChevronRight => "redcode/icons/chevron-right.svg",
            Self::GridPlus => "redcode/icons/grid-plus.svg",
            Self::Extensions => "redcode/icons/extensions.svg",
            Self::Sliders => "redcode/icons/sliders.svg",
            Self::Check => "redcode/icons/check.svg",
            Self::Brain => "redcode/icons/brain.svg",
            Self::Worktree => "redcode/icons/worktree.svg",
            Self::Star => "redcode/icons/star.svg",
            Self::StarFilled => "redcode/icons/star-filled.svg",
            Self::Undo => "redcode/icons/undo.svg",
            Self::Trash => "redcode/icons/trash.svg",
            Self::Lock => "redcode/icons/lock.svg",
            Self::Warning => "redcode/icons/warning.svg",
            Self::CircleCheck => "redcode/icons/circle-check.svg",
            Self::ArrowUndoDown => "redcode/icons/arrow-undo-down.svg",
            Self::Console => "redcode/icons/console.svg",
            Self::Sparkles => "redcode/icons/sparkles.svg",
            Self::MoreHorizontal => "redcode/icons/more-horizontal.svg",
            Self::DiffSplit => "redcode/icons/diff-split.svg",
            Self::DiffUnified => "redcode/icons/diff-unified.svg",
            Self::Layers => "redcode/icons/layers.svg",
            Self::Clock => "redcode/icons/clock.svg",
            Self::FileCode => "redcode/icons/file-code.svg",
            Self::Wrench => "redcode/icons/wrench.svg",
            Self::Bell => "redcode/icons/bell.svg",
            Self::Keyboard => "redcode/icons/keyboard.svg",
            Self::Info => "redcode/icons/info.svg",
            Self::Cpu => "redcode/icons/cpu.svg",
            Self::Flask => "redcode/icons/flask.svg",
            Self::WrapText => "redcode/icons/wrap-text.svg",
            Self::ChevronsUpDown => "redcode/icons/chevrons-up-down.svg",
        }
    }

    pub fn from_asset_path(path: &str) -> Option<Self> {
        let name = path.strip_prefix("redcode/icons/")?;
        Some(match name {
            "home.svg" => Self::Home,
            "server.svg" => Self::Server,
            "activity.svg" => Self::Activity,
            "settings.svg" => Self::Settings,
            "help.svg" => Self::Help,
            "layout-left.svg" => Self::LayoutLeft,
            "layout-left-full.svg" => Self::LayoutLeftFull,
            "arrow-left.svg" => Self::ArrowLeft,
            "arrow-right.svg" => Self::ArrowRight,
            "arrow-up.svg" => Self::ArrowUp,
            "arrow-down-to-line.svg" => Self::ArrowDownToLine,
            "plus.svg" => Self::Plus,
            "close.svg" => Self::Close,
            "search.svg" => Self::Search,
            "folder.svg" => Self::Folder,
            "folder-add.svg" => Self::FolderAdd,
            "monitor.svg" => Self::Monitor,
            "branch-out.svg" => Self::BranchOut,
            "copy.svg" => Self::Copy,
            "terminal.svg" => Self::Terminal,
            "terminal-active.svg" => Self::TerminalActive,
            "review.svg" => Self::Review,
            "review-active.svg" => Self::ReviewActive,
            "globe.svg" => Self::Globe,
            "file-tree.svg" => Self::FileTree,
            "file-tree-active.svg" => Self::FileTreeActive,
            "sidebar-right.svg" => Self::SidebarRight,
            "layout-right-full.svg" => Self::LayoutRightFull,
            "layout-right-partial.svg" => Self::LayoutRightPartial,
            "layout-bottom.svg" => Self::LayoutBottom,
            "stop.svg" => Self::Stop,
            "microphone.svg" => Self::Microphone,
            "shield.svg" => Self::Shield,
            "models.svg" => Self::Models,
            "refresh.svg" => Self::Refresh,
            "theme.svg" => Self::Theme,
            "chevron-down.svg" => Self::ChevronDown,
            "chevron-right.svg" => Self::ChevronRight,
            "grid-plus.svg" => Self::GridPlus,
            "extensions.svg" => Self::Extensions,
            "sliders.svg" => Self::Sliders,
            "check.svg" => Self::Check,
            "brain.svg" => Self::Brain,
            "worktree.svg" => Self::Worktree,
            "star.svg" => Self::Star,
            "star-filled.svg" => Self::StarFilled,
            "undo.svg" => Self::Undo,
            "trash.svg" => Self::Trash,
            "lock.svg" => Self::Lock,
            "warning.svg" => Self::Warning,
            "circle-check.svg" => Self::CircleCheck,
            "arrow-undo-down.svg" => Self::ArrowUndoDown,
            "console.svg" => Self::Console,
            "sparkles.svg" => Self::Sparkles,
            "more-horizontal.svg" => Self::MoreHorizontal,
            "diff-split.svg" => Self::DiffSplit,
            "diff-unified.svg" => Self::DiffUnified,
            "layers.svg" => Self::Layers,
            "clock.svg" => Self::Clock,
            "file-code.svg" => Self::FileCode,
            "wrench.svg" => Self::Wrench,
            "bell.svg" => Self::Bell,
            "keyboard.svg" => Self::Keyboard,
            "info.svg" => Self::Info,
            "cpu.svg" => Self::Cpu,
            "flask.svg" => Self::Flask,
            "wrap-text.svg" => Self::WrapText,
            "chevrons-up-down.svg" => Self::ChevronsUpDown,
            _ => return None,
        })
    }

    pub fn render(self, size: Pixels) -> Icon {
        Icon::default().path(self.asset_path()).with_size(size)
    }
}

/// Zero-allocation static `AssetSource` serving all RedCode SVG icons (`redcode/icons/*.svg`)
/// plus cached pairing QR SVGs (`redcode/qr/*.svg`). Composed ahead of `reddb_design_system_gpui::Assets`
/// via `reddb_design_system_gpui::Assets::with_custom(RedcodeAssets)`.
#[derive(Clone, Copy, Debug, Default)]
pub struct RedcodeAssets;

impl AssetSource for RedcodeAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(icon) = RcIcon::from_asset_path(path) {
            return Ok(Some(Cow::Borrowed(icon.svg_bytes())));
        }
        if let Some(bytes) = crate::qrcode::load_qr_svg_asset(path) {
            return Ok(Some(Cow::Owned(bytes)));
        }
        Ok(None)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(RcIcon::ALL
            .iter()
            .map(|icon| icon.asset_path())
            .filter(|p| p.starts_with(path))
            .map(SharedString::from)
            .collect())
    }
}

/// Crisp borderless `28×28` icon-only toolbar button built strictly on the DS
/// `KitButton::ghost().compact()` control (100% DS palette tokens, native tooltip,
/// active/toggled state, disabled state, zero hand-rolled clickable divs).
pub fn icon_button(
    a: &Appearance,
    id: impl Into<ElementId>,
    icon: RcIcon,
    tooltip: impl Into<SharedString>,
    active: bool,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let p = a.palette();
    let tip = tooltip.into();
    let fg = if active { p.ink.gpui() } else { p.muted.gpui() };
    KitButton::new(id)
        .ghost()
        .compact()
        .with_size(Size::XSmall)
        .accessibility_label(tip.clone())
        .tooltip(tip)
        .selected(active)
        .toggled(active)
        .disabled(disabled)
        .w(px(28.))
        .h(px(28.))
        .min_w(px(28.))
        .p_0()
        .flex_none()
        .rounded(a.radius())
        .text_color(fg)
        .when(active, |btn| btn.bg(p.selected.gpui()))
        .on_click(on_click)
        .child(icon.render(px(15.)))
        .into_any_element()
}

/// Same crisp `28×28` DS ghost `KitButton` with an optional tiny count indicator (e.g. diff count on Review).
#[allow(clippy::too_many_arguments)]
pub fn icon_button_with_count(
    a: &Appearance,
    id: impl Into<ElementId>,
    icon: RcIcon,
    tooltip: impl Into<SharedString>,
    count: usize,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let p = a.palette();
    let tip = tooltip.into();
    let fg = if active { p.ink.gpui() } else { p.muted.gpui() };
    let content = div()
        .relative()
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .child(icon.render(px(15.)))
        .when(count > 0, |el| {
            let label = if count > 99 {
                "99+".to_owned()
            } else {
                count.to_string()
            };
            el.child(
                div()
                    .absolute()
                    .top(px(1.))
                    .right(px(1.))
                    .px(px(3.))
                    .h(px(12.))
                    .rounded_full()
                    .bg(p.primary.gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_size(px(9.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.on_primary.gpui())
                            .child(label),
                    ),
            )
        });

    KitButton::new(id)
        .ghost()
        .compact()
        .with_size(Size::XSmall)
        .accessibility_label(tip.clone())
        .tooltip(tip)
        .selected(active)
        .toggled(active)
        .w(px(28.))
        .h(px(28.))
        .min_w(px(28.))
        .p_0()
        .flex_none()
        .rounded(a.radius())
        .text_color(fg)
        .when(active, |btn| btn.bg(p.selected.gpui()))
        .on_click(on_click)
        .child(content)
        .into_any_element()
}

pub type GhostMenuCallback = Rc<dyn Fn(&mut Window, &mut App)>;

/// Action entry for borderless ghost dropdown menus (`ghost_icon_dropdown` / `ghost_chip_dropdown`).
#[derive(Clone)]
pub struct GhostMenuItem {
    pub label: SharedString,
    pub disabled: bool,
    pub invoke: GhostMenuCallback,
}

impl GhostMenuItem {
    pub fn new(
        label: impl Into<SharedString>,
        invoke: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            disabled: false,
            invoke: Rc::new(invoke),
        }
    }
}

fn populate_ghost_menu(mut menu: PopupMenu, items: &[GhostMenuItem]) -> PopupMenu {
    for item in items {
        let invoke = item.invoke.clone();
        menu = menu.item(
            PopupMenuItem::new(item.label.clone())
                .disabled(item.disabled)
                .on_click(move |_, w, cx| invoke(w, cx)),
        );
    }
    menu
}

/// Capitalizes the first character of a mode/variant identifier (`creator` -> `Creator`, `high` -> `High`).
pub fn capitalize_first(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
    }
}

/// Borderless `24×24` ghost icon button that opens a GPUI popup menu (used for composer `+`,
/// S1/S2 brain icon, session header `•••`, and workbench Open-in-App split trigger).
pub fn ghost_icon_dropdown(
    a: &Appearance,
    id: impl Into<ElementId>,
    icon: RcIcon,
    tooltip: impl Into<SharedString>,
    anchor: Anchor,
    items: Vec<GhostMenuItem>,
) -> AnyElement {
    let p = a.palette();
    KitButton::new(id)
        .ghost()
        .compact()
        .with_size(Size::XSmall)
        .h(px(24.))
        .min_w(px(24.))
        .px(px(4.))
        .rounded(a.radius())
        .text_color(p.muted.gpui())
        .tooltip(tooltip)
        .child(icon.render(px(14.)))
        .dropdown_menu_with_anchor(anchor, move |menu, _, _| populate_ghost_menu(menu, &items))
        .into_any_element()
}

/// Borderless inline ghost trigger (`● Creator ⌄`, `✦ GPT-6.2-Sol High ⌄`, `Last turn ⌄`)
/// with optional secondary muted suffix (e.g. effort level beside model name).
#[allow(clippy::too_many_arguments)]
pub fn ghost_chip_dropdown_with_suffix(
    a: &Appearance,
    id: impl Into<ElementId>,
    dot_color: Option<Hsla>,
    icon: Option<(RcIcon, Option<Hsla>)>,
    label: impl Into<SharedString>,
    suffix: Option<SharedString>,
    show_chevron: bool,
    emphasized: bool,
    tooltip: impl Into<SharedString>,
    anchor: Anchor,
    items: Vec<GhostMenuItem>,
) -> AnyElement {
    let p = a.palette();
    let label_str: SharedString = label.into();
    let fg = if emphasized {
        p.ink.gpui()
    } else {
        p.muted.gpui()
    };
    KitButton::new(id)
        .ghost()
        .compact()
        .with_size(Size::XSmall)
        .h(px(24.))
        .px(px(5.))
        .rounded(a.radius())
        .text_color(fg)
        .tooltip(tooltip)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .when_some(dot_color, |row, color| {
                    row.child(div().size(px(6.)).flex_none().rounded_full().bg(color))
                })
                .when_some(icon, |row, (ic, tint)| {
                    row.child(
                        div()
                            .flex_none()
                            .text_color(tint.unwrap_or(fg))
                            .child(ic.render(px(13.))),
                    )
                })
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(if emphasized {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .whitespace_nowrap()
                        .child(label_str),
                )
                .when_some(suffix, |row, suf| {
                    row.child(
                        div()
                            .text_size(px(12.))
                            .text_color(p.muted.gpui())
                            .whitespace_nowrap()
                            .child(suf),
                    )
                })
                .when(show_chevron, |row| {
                    row.child(
                        div()
                            .text_color(p.muted.gpui())
                            .child(RcIcon::ChevronDown.render(px(10.))),
                    )
                }),
        )
        .dropdown_menu_with_anchor(anchor, move |menu, _, _| populate_ghost_menu(menu, &items))
        .into_any_element()
}

/// Borderless `24×24` ghost icon button that builds its popup items lazily only when opened.
pub fn ghost_icon_dropdown_lazy(
    a: &Appearance,
    id: impl Into<ElementId>,
    icon: RcIcon,
    tooltip: impl Into<SharedString>,
    anchor: Anchor,
    build_items: impl Fn(&mut Window, &mut App) -> Vec<GhostMenuItem> + 'static,
) -> AnyElement {
    let p = a.palette();
    KitButton::new(id)
        .ghost()
        .compact()
        .with_size(Size::XSmall)
        .h(px(24.))
        .min_w(px(24.))
        .px(px(4.))
        .rounded(a.radius())
        .text_color(p.muted.gpui())
        .tooltip(tooltip)
        .child(icon.render(px(14.)))
        .dropdown_menu_with_anchor(anchor, move |menu, window, cx| {
            let items = build_items(window, cx);
            populate_ghost_menu(menu, &items)
        })
        .into_any_element()
}

/// Borderless inline ghost trigger (`● Creator ⌄`, `✦ GPT-6.2-Sol High ⌄`, `Last turn ⌄`)
/// that builds its popup items lazily only when the user actually opens the menu.
#[allow(clippy::too_many_arguments)]
pub fn ghost_chip_dropdown_with_suffix_lazy(
    a: &Appearance,
    id: impl Into<ElementId>,
    dot_color: Option<Hsla>,
    icon: Option<(RcIcon, Option<Hsla>)>,
    label: impl Into<SharedString>,
    suffix: Option<SharedString>,
    show_chevron: bool,
    emphasized: bool,
    tooltip: impl Into<SharedString>,
    anchor: Anchor,
    build_items: impl Fn(&mut Window, &mut App) -> Vec<GhostMenuItem> + 'static,
) -> AnyElement {
    let p = a.palette();
    let label_str: SharedString = label.into();
    let fg = if emphasized {
        p.ink.gpui()
    } else {
        p.muted.gpui()
    };
    KitButton::new(id)
        .ghost()
        .compact()
        .with_size(Size::XSmall)
        .h(px(24.))
        .px(px(5.))
        .rounded(a.radius())
        .text_color(fg)
        .tooltip(tooltip)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .when_some(dot_color, |row, color| {
                    row.child(div().size(px(6.)).flex_none().rounded_full().bg(color))
                })
                .when_some(icon, |row, (ic, tint)| {
                    row.child(
                        div()
                            .flex_none()
                            .text_color(tint.unwrap_or(fg))
                            .child(ic.render(px(13.))),
                    )
                })
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(if emphasized {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .whitespace_nowrap()
                        .child(label_str),
                )
                .when_some(suffix, |row, suf| {
                    row.child(
                        div()
                            .text_size(px(12.))
                            .text_color(p.muted.gpui())
                            .whitespace_nowrap()
                            .child(suf),
                    )
                })
                .when(show_chevron, |row| {
                    row.child(
                        div()
                            .text_color(p.muted.gpui())
                            .child(RcIcon::ChevronDown.render(px(10.))),
                    )
                }),
        )
        .dropdown_menu_with_anchor(anchor, move |menu, window, cx| {
            let items = build_items(window, cx);
            populate_ghost_menu(menu, &items)
        })
        .into_any_element()
}

/// Borderless inline ghost trigger without suffix whose items are constructed lazily on open.
#[allow(clippy::too_many_arguments)]
pub fn ghost_chip_dropdown_lazy(
    a: &Appearance,
    id: impl Into<ElementId>,
    dot_color: Option<Hsla>,
    icon: Option<RcIcon>,
    label: impl Into<SharedString>,
    show_chevron: bool,
    emphasized: bool,
    tooltip: impl Into<SharedString>,
    anchor: Anchor,
    build_items: impl Fn(&mut Window, &mut App) -> Vec<GhostMenuItem> + 'static,
) -> AnyElement {
    ghost_chip_dropdown_with_suffix_lazy(
        a,
        id,
        dot_color,
        icon.map(|ic| (ic, None)),
        label,
        None,
        show_chevron,
        emphasized,
        tooltip,
        anchor,
        build_items,
    )
}

/// Borderless inline ghost trigger without suffix.
#[allow(clippy::too_many_arguments)]
pub fn ghost_chip_dropdown(
    a: &Appearance,
    id: impl Into<ElementId>,
    dot_color: Option<Hsla>,
    icon: Option<RcIcon>,
    label: impl Into<SharedString>,
    show_chevron: bool,
    emphasized: bool,
    tooltip: impl Into<SharedString>,
    anchor: Anchor,
    items: Vec<GhostMenuItem>,
) -> AnyElement {
    ghost_chip_dropdown_with_suffix(
        a,
        id,
        dot_color,
        icon.map(|ic| (ic, None)),
        label,
        None,
        show_chevron,
        emphasized,
        tooltip,
        anchor,
        items,
    )
}
