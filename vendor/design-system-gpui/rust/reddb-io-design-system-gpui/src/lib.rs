//! RedDB tokens, brand assets and application components for GPUI.

/// Scoped observation and input for opted-in GPUI windows.
#[cfg(feature = "test-support")]
pub mod automation;
/// Semantic controls and typography used by the App and Data kits.
pub mod base;
mod design_system;
include!("kits.rs");
/// Generated renderer-agnostic Component Specs (ADR 0063).
pub mod specs;
mod tokens;

pub use design_system::{
    BrandAssets, DESIGN_SYSTEM_SCHEMA_VERSION, DesignSystemBundle, DesignSystemError,
    DesignSystemSource, WorkspaceColors,
};
/// GPUI and GPUI Kit types at the version used by this crate.
pub use gpui_kit as gpui;
pub use tokens::{Color, Density, MotionLevel, MotionSpec, Palette, Scheme, SeriesRole, Spacing, SpatialRoles};

use self::{design_system::WorkspaceRoles, tokens::Tokens};
use gpui_kit::component::{
    Icon, Selectable, Sizable, Size, WindowExt,
    button::{Button, ButtonRounded, ButtonVariants},
    input::{Editor, EditorState, GutterStyle, Input, InputState},
    theme::{Theme, ThemeConfig},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Div, ElementId, Entity, Focusable, FontWeight, Global, Image,
    InteractiveElement, IntoElement, ObjectFit, ParentElement, Pixels, SharedString, Styled,
    StyledImage, TestSupportExt, Window, div, img, px, relative, transparent_black,
};
use std::{cell::Cell, rc::Rc, sync::Arc};

/// Runs a desktop application with the bundled Design System and GPUI Kit assets.
///
/// The launch callback receives the installed appearance before opening windows.
/// Use [Appearance::initialize] with a custom GPUI application builder when the
/// application supplies its own asset source or platform configuration.
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub fn run(initial_scheme: Scheme, launch: impl FnOnce(&mut App, Appearance) + 'static) {
    gpui::application()
        .with_assets(gpui::assets::Assets)
        .run(move |cx| {
            let appearance = Appearance::initialize(cx, initial_scheme);
            launch(cx, appearance);
        });
}

struct DesignSystem {
    scheme: Cell<Scheme>,
    source: DesignSystemSource,
    tokens: Tokens,
    workspace: WorkspaceRoles,
    light: Rc<ThemeConfig>,
    dark: Rc<ThemeConfig>,
    marks: [Arc<Image>; 2],
}

struct InstalledAppearance(Appearance);

impl Global for InstalledAppearance {}

/// Region chrome treatment for composed children (ADR 0061).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Chrome {
    /// Standalone component with its default outer boundary and inset.
    #[default]
    Default,
    /// Embedded inside a parent container (popover, card, toolbar) without duplicate outer chrome.
    Bare,
}

/// Surrounding elevation surface declared by an enclosing region (ADR 0061).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Surface {
    #[default]
    Base,
    Raised,
    Sunken,
    Overlay,
}

/// Inheritable control height step for controls composed inside a group or toolbar (ADR 0026, ADR 0061).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ControlSize {
    Sm,
    #[default]
    Md,
    Lg,
}

/// An application-wide color scheme paired with density and composition context
/// scoped to the surface.
///
/// Clone it for another window, or use [Self::region] to override density for a
/// subtree. Every clone observes changes to the application color scheme.
#[derive(Clone)]
pub struct Appearance {
    system: Rc<DesignSystem>,
    density: Density,
    motion: MotionLevel,
    chrome: Chrome,
    surface: Surface,
    control_size: ControlSize,
}

#[derive(Clone, Copy)]
pub enum TextRole {
    Body,
    Caption,
    Code,
    Heading,
    Title,
}

#[derive(Clone, Copy)]
pub enum ButtonStyle {
    Primary,
    Outline,
    Segment { selected: bool },
}

/// Bundled Lucide icons used by the RedDB components.
#[derive(Clone, Copy)]
pub enum IconName {
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    Code,
    Database,
    Play,
    Plug,
}

impl IconName {
    fn check(size: Pixels) -> Icon {
        Icon::default()
            .data(include_bytes!("../assets/icons/check.svg"))
            .with_size(size)
    }

    pub fn render(self, size: Pixels) -> Icon {
        let data: &[u8] = match self {
            Self::ChevronDown => include_bytes!("../assets/icons/chevron-down.svg"),
            Self::ChevronLeft => include_bytes!("../assets/icons/chevron-left.svg"),
            Self::ChevronRight => include_bytes!("../assets/icons/chevron-right.svg"),
            Self::ChevronUp => include_bytes!("../assets/icons/chevron-up.svg"),
            Self::Code => include_bytes!("../assets/icons/code.svg"),
            Self::Database => include_bytes!("../assets/icons/database.svg"),
            Self::Play => include_bytes!("../assets/icons/play.svg"),
            Self::Plug => include_bytes!("../assets/icons/plug.svg"),
        };
        Icon::default().data(data).with_size(size)
    }
}

impl Appearance {
    /// Installs GPUI Kit and the bundled Brand fonts before the first window.
    /// Subsequent calls return the existing application appearance.
    pub fn initialize(cx: &mut App, initial_scheme: Scheme) -> Self {
        if let Some(installed) = cx.try_global::<InstalledAppearance>() {
            return installed.0.clone();
        }
        Self::install(cx, initial_scheme, DesignSystemBundle::bundled())
            .expect("install embedded RedDB Design System")
    }

    /// Installs a selected export, GPUI Kit and the corresponding Brand assets.
    /// Call once before opening the first window. Use [Self::set_scheme] to change
    /// schemes and [Self::region] to change density while the app is running.
    pub fn install(
        cx: &mut App,
        initial_scheme: Scheme,
        bundle: DesignSystemBundle,
    ) -> Result<Self, DesignSystemError> {
        if cx.try_global::<InstalledAppearance>().is_some() {
            return Err(DesignSystemError::AlreadyInstalled);
        }
        let DesignSystemBundle {
            source,
            tokens,
            themes: [light, dark],
            workspace,
            brand,
        } = bundle;
        let marks = brand.install(cx)?;
        gpui_kit::init(cx);
        let system = Rc::new(DesignSystem {
            scheme: Cell::new(initial_scheme),
            source,
            tokens,
            workspace,
            light: Rc::new(light),
            dark: Rc::new(dark),
            marks,
        });
        let appearance = Self {
            system,
            density: Density::Comfortable,
            motion: MotionLevel::Tactile,
            chrome: Chrome::Default,
            surface: Surface::Base,
            control_size: ControlSize::Md,
        };
        appearance.apply_theme(cx);
        cx.set_global(InstalledAppearance(appearance.clone()));
        Ok(appearance)
    }

    pub fn source(&self) -> &DesignSystemSource {
        &self.system.source
    }

    /// Updates the color scheme of the application and its GPUI Kit controls.
    pub fn set_scheme(&self, scheme: Scheme, cx: &mut App) {
        if self.system.scheme.replace(scheme) != scheme {
            self.apply_theme(cx);
        }
    }

    fn apply_theme(&self, cx: &mut App) {
        Theme::update(cx, |theme| theme.apply_config(self.config()));
    }

    fn config(&self) -> &Rc<ThemeConfig> {
        match self.scheme() {
            Scheme::Light => &self.system.light,
            Scheme::Dark => &self.system.dark,
        }
    }

    pub fn scheme(&self) -> Scheme {
        self.system.scheme.get()
    }

    pub fn density(&self) -> Density {
        self.density
    }

    /// Pass this appearance to a child region. `None` inherits the current density.
    pub fn region(&self, density: Option<Density>) -> Self {
        Self {
            density: density.unwrap_or(self.density),
            ..self.clone()
        }
    }

    /// Declares whether children are rendered standalone or embedded without outer chrome (ADR 0061).
    pub fn with_chrome(&self, chrome: Chrome) -> Self {
        Self {
            chrome,
            ..self.clone()
        }
    }

    /// Shorthand for `with_chrome(Chrome::Bare)` when embedding controls or charts inside a container.
    pub fn embedded(&self) -> Self {
        self.with_chrome(Chrome::Bare)
    }

    pub fn chrome(&self) -> Chrome {
        self.chrome
    }

    /// Declares the surrounding elevation surface for composed children (ADR 0061).
    pub fn with_surface(&self, surface: Surface) -> Self {
        Self {
            surface,
            ..self.clone()
        }
    }

    pub fn surface(&self) -> Surface {
        self.surface
    }

    /// Declares the inherited control size for controls inside a toolbar or group (ADR 0026, ADR 0061).
    pub fn with_control_size(&self, control_size: ControlSize) -> Self {
        Self {
            control_size,
            ..self.clone()
        }
    }

    pub fn control_size(&self) -> ControlSize {
        self.control_size
    }

    /// Declares the global motion expressiveness level for a window or subtree (ADR 0064).
    pub fn with_motion(&self, motion: MotionLevel) -> Self {
        Self {
            motion,
            ..self.clone()
        }
    }

    pub fn motion(&self) -> MotionLevel {
        self.motion
    }

    pub fn motion_spec(&self) -> MotionSpec {
        self.system.tokens.motion_spec(self.motion)
    }

    /// Compatibility shim preserved from pre-ADR 0061 callers.
    /// Under the unified global contract (ADR 0003, ADR 0061), Density affects spatial roles only.
    pub fn with_density_typography(&self) -> Self {
        self.clone()
    }

    pub fn palette(&self) -> &Palette {
        self.system.tokens.palette(self.scheme())
    }

    /// Resolves a categorical series role against this appearance's Color Scheme.
    pub fn series_color(&self, role: SeriesRole) -> Color {
        self.system.tokens.series_color(self.scheme(), role)
    }

    pub fn workspace_colors(&self) -> &WorkspaceColors {
        match self.scheme() {
            Scheme::Light => &self.system.workspace.light,
            Scheme::Dark => &self.system.workspace.dark,
        }
    }

    pub fn spacing(&self) -> Spacing {
        self.system.tokens.spacing(self.density)
    }

    /// All 20 canonical Density spatial roles, 1:1 with Web CSS (ADR 0061).
    pub fn spatial(&self) -> SpatialRoles {
        self.system.tokens.spatial_roles(self.density)
    }

    /// Control height resolved for `size` (or the inherited `control_size()` when `None`).
    pub fn control_height(&self, size: Option<ControlSize>) -> Pixels {
        let s = self.spatial();
        match size.unwrap_or(self.control_size) {
            ControlSize::Sm => s.control_height_sm(),
            ControlSize::Md => s.control_height_md(),
            ControlSize::Lg => s.control_height_lg(),
        }
    }

    /// Horizontal inset resolved for `size` (or the inherited `control_size()` when `None`).
    pub fn inset_for(&self, size: Option<ControlSize>) -> Pixels {
        let s = self.spatial();
        match size.unwrap_or(self.control_size) {
            ControlSize::Sm => s.inset_sm(),
            ControlSize::Md => s.inset_md(),
            ControlSize::Lg => s.inset_lg(),
        }
    }

    /// Horizontal inset for a control in this region.
    pub fn control_inset(&self) -> Pixels {
        self.system.tokens.control_inset(self.density)
    }

    /// The small gap role for this region.
    pub fn small_gap(&self) -> Pixels {
        px(self.system.tokens.choice_spacing(self.density).gap)
    }

    pub fn radius(&self) -> Pixels {
        px(self.system.tokens.typography().radius)
    }

    pub fn panel_radius(&self) -> Pixels {
        px(self.system.tokens.typography().panel_radius)
    }

    pub fn text_size(&self, role: TextRole) -> Pixels {
        let typography = self.system.tokens.typography();
        let size = match role {
            TextRole::Body => typography.body,
            TextRole::Caption => typography.caption,
            TextRole::Code => typography.code,
            TextRole::Heading => typography.heading,
            TextRole::Title => typography.title,
        };
        px(size * self.density_type_scale())
    }

    fn density_type_scale(&self) -> f32 {
        1.
    }

    /// Resolves the Theme's line-height ratio against the current size of the text role.
    pub fn text_line_height(&self, role: TextRole) -> Pixels {
        let heights = self.system.tokens.typography().line_heights;
        let ratio = match role {
            TextRole::Body => heights.map_or(1.5, |heights| heights.body),
            TextRole::Caption => heights.map_or(1.5, |heights| heights.caption),
            TextRole::Code => heights.map_or(1.5, |heights| heights.code),
            TextRole::Heading => heights.map_or(1.25, |heights| heights.heading),
            TextRole::Title => heights.map_or(1.25, |heights| heights.title),
        };
        self.text_size(role) * ratio
    }

    pub fn sans_family(&self) -> SharedString {
        self.config().font_family.clone().expect("RedDB sans font")
    }

    pub fn mono_family(&self) -> SharedString {
        self.config()
            .mono_font_family
            .clone()
            .expect("RedDB mono font")
    }

    pub fn text(&self, role: TextRole) -> Div {
        let text = div()
            .text_size(self.text_size(role))
            .line_height(self.text_line_height(role));
        match role {
            TextRole::Code => text.font_family(self.mono_family()),
            TextRole::Heading | TextRole::Title => text.font_weight(FontWeight::BOLD),
            _ => text,
        }
    }

    pub fn canvas(&self) -> Div {
        self.text(TextRole::Body)
            .tab_group()
            .bg(self.palette().canvas.gpui())
            .text_color(self.palette().ink.gpui())
            .font_family(self.sans_family())
    }

    /// Renders the horizontal mark for the active scheme at its standard 64 × 16 size.
    pub fn brand_mark(&self) -> impl IntoElement {
        self.brand_mark_at(px(16.))
    }

    pub(crate) fn brand_mark_at(&self, symbol: Pixels) -> impl IntoElement {
        let mark = self.system.marks[usize::from(self.scheme() == Scheme::Dark)].clone();
        img(mark)
            .w(symbol * 4.)
            .h(symbol)
            .object_fit(ObjectFit::Contain)
    }

    pub fn panel(&self) -> Div {
        div()
            .flex()
            .flex_col()
            .overflow_hidden()
            .border_1()
            .border_color(self.palette().border.gpui())
            .rounded(self.panel_radius())
            .bg(self.palette().raised.gpui())
    }

    pub fn segments(&self) -> Div {
        div()
            .mt(px(1.))
            .flex()
            .items_center()
            .overflow_hidden()
            .border_1()
            .border_color(self.workspace_colors().edge.gpui())
            .rounded(self.panel_radius())
            .bg(self.palette().canvas.gpui())
    }

    pub fn button(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        variant: ButtonStyle,
        icon: Option<Icon>,
    ) -> Button {
        let palette = self.palette();
        let label = label.into();
        let size = self.text_size(TextRole::Caption);
        let strong = matches!(
            variant,
            ButtonStyle::Primary | ButtonStyle::Segment { selected: true }
        );
        // Supply one content row so GPUI Kit's default label and icon sizing
        // cannot override the workspace control's typography and geometry.
        let content = div()
            .id("workspace-button-content")
            .test_support()
            .flex()
            .flex_none()
            .items_center()
            .gap(self.spacing().gap())
            .when(matches!(variant, ButtonStyle::Primary), |row| row.w_full())
            .when_some(icon, |row, icon| {
                row.child(
                    div()
                        .id("workspace-button-icon")
                        .test_support()
                        .flex_none()
                        .child(icon),
                )
            })
            .child(
                div()
                    .font_family(self.sans_family())
                    .text_size(size)
                    .line_height(self.text_line_height(TextRole::Caption))
                    .font_weight(if strong {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .child(label.clone()),
            );
        let height = self.spacing().row();
        let inset = self.control_inset();
        let button = Button::new(id)
            .accessibility_label(label)
            .with_size(Size::Size(height))
            .h(height)
            .px(inset)
            .child(content);
        match variant {
            ButtonStyle::Primary => button
                .primary()
                .mt(px(1.))
                .border_1()
                .border_color(palette.primary.gpui()),
            ButtonStyle::Outline => button
                .outline()
                .mt(px(1.))
                .bg(palette.canvas.gpui())
                .border_color(self.workspace_colors().edge.gpui()),
            ButtonStyle::Segment { selected } => button
                .ghost()
                .selected(selected)
                .toggled(selected)
                .rounded(ButtonRounded::None)
                .px(inset - self.spacing().gap() / 2.)
                .border_b_2()
                .border_color(if selected {
                    palette.ink.gpui()
                } else {
                    transparent_black()
                })
                .when(selected, |button| button.bg(palette.selected.gpui())),
        }
    }

    pub fn field(
        &self,
        id: impl Into<ElementId>,
        state: &Entity<InputState>,
        label: impl Into<SharedString>,
    ) -> Input {
        let height = self.spacing().row();
        let field = Input::new(state)
            .id(id)
            .aria_label(label)
            .with_size(Size::Size(height))
            .w_full()
            .px(self.control_inset())
            .py_0()
            .font_family(self.mono_family())
            .text_size(self.text_size(TextRole::Caption))
            .line_height(relative(1.4))
            .bg(self.palette().canvas.gpui())
            .border_color(self.workspace_colors().edge.gpui())
            .rounded(self.radius());
        // The Input builder's own h() only sets height on multiline fields.
        Styled::h(field, height)
    }

    pub fn code_editor(
        &self,
        id: impl Into<ElementId>,
        state: &Entity<EditorState>,
        label: impl Into<SharedString>,
        height: Pixels,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let palette = self.palette();
        let focused = state.read(cx).focus_handle(cx).is_focused(window);
        let outline = if focused {
            self.workspace_colors().focus.gpui()
        } else {
            self.workspace_colors().edge.gpui()
        };
        div()
            .id(id)
            .test_support()
            .overflow_hidden()
            .rounded(self.radius())
            .border_1()
            .border_color(outline)
            .bg(palette.canvas.gpui())
            .child(
                Editor::new(state)
                    .with_size(Size::Small)
                    .pl(px(3.))
                    .pr(px(1.))
                    .py(px(5.))
                    .aria_label(label)
                    .h(height)
                    .appearance(false)
                    .bordered(false)
                    .font_family(self.mono_family())
                    .text_size(self.text_size(TextRole::Code))
                    .text_color(palette.ink.gpui())
                    .gutter_style(
                        GutterStyle::default()
                            .with_gap(px(0.))
                            .with_line_number_color(palette.muted.gpui())
                            .with_active_line_number_color(palette.ink.gpui()),
                    ),
            )
            .into_any_element()
    }

    pub fn open_dialog<E: IntoElement>(
        &self,
        window: &mut Window,
        cx: &mut App,
        title: impl Into<SharedString>,
        content: impl Fn(&Appearance) -> E + 'static,
    ) {
        let appearance = self.clone();
        let title = title.into();
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .p(appearance.spacing().section_inset())
                .rounded(appearance.panel_radius())
                .title(appearance.text(TextRole::Heading).child(title.clone()))
                .child(content(&appearance))
        });
    }
}
