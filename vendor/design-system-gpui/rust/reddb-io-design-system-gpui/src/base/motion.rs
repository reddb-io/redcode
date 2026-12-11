use crate::Appearance;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, BoxShadow, ElementId, InteractiveElement,
    IntoElement, Pixels, StatefulInteractiveElement, Styled, px,
};
use std::time::Duration;

/// Applies subtle tactile press feedback (`top(+1px)` while active) when the
/// current `MotionLevel` enables tactile press (`press_scale < 1.0`).
/// Collapses to a no-op under `MotionLevel::Calm` or when disabled.
pub(crate) fn with_tactile_press<E: Styled + InteractiveElement + StatefulInteractiveElement>(
    el: E,
    appearance: &Appearance,
    disabled: bool,
) -> E {
    if disabled || appearance.motion_spec().press_scale >= 0.999 {
        el
    } else {
        el.relative().active(|style| style.top(px(1.)))
    }
}

/// Applies card/surface hover lift and ambient glow driven by `Appearance::motion_spec()`.
/// - `Calm`: static (no lift, no glow)
/// - `Tactile`: subtle ambient hover shadow (`glow_opacity: 0.08`)
/// - `Expressive` / `Playful`: `-2px` / `-3px` lift + stronger ambient shadow
pub(crate) fn with_hover_lift<E: Styled + InteractiveElement>(
    el: E,
    appearance: &Appearance,
    disabled: bool,
) -> E {
    if disabled {
        return el;
    }
    let motion = appearance.motion_spec();
    let lift = motion.hover_lift_px;
    let glow_alpha = (motion.glow_opacity * 0.65).min(0.35);
    if lift <= 0.0 && glow_alpha <= 0.0 {
        return el;
    }
    let shadow_color = appearance.palette().ink.gpui().opacity(glow_alpha);
    el.relative().hover(move |style| {
        let style = if lift > 0.0 {
            style.top(px(-lift))
        } else {
            style
        };
        if glow_alpha > 0.0 {
            style.shadow(vec![
                BoxShadow::new(px(0.), px(6.), shadow_color).blur_radius(px(16.)),
            ])
        } else {
            style
        }
    })
}

/// Animates a floating overlay surface (Popover, Tooltip, LinkPreview, Menu)
/// popping into place over `press_duration_ms` with cubic ease-out (`0ms` static on `Calm`).
pub(crate) fn surface_pop<E: Styled + IntoElement + 'static>(
    el: E,
    id: impl Into<ElementId>,
    appearance: &Appearance,
) -> AnyElement {
    let ms = appearance.motion_spec().press_duration_ms;
    if ms == 0 {
        return el.into_any_element();
    }
    el.with_animation(
        id,
        Animation::new(Duration::from_millis(u64::from(ms))),
        move |el, progress| {
            let remaining = (1.0 - progress).powi(3);
            el.relative()
                .top(px(-4.) * remaining)
                .opacity((1.0 - remaining).clamp(0.0, 1.0))
        },
    )
    .into_any_element()
}

/// Animates a panel, notification, disclosure, accordion, or tab reveal gliding in
/// from `(dx, dy)` over `slide_duration_ms` with cubic ease-out (`0ms` static on `Calm`).
pub(crate) fn slide_reveal<E: Styled + IntoElement + 'static>(
    el: E,
    id: impl Into<ElementId>,
    appearance: &Appearance,
    dx: Pixels,
    dy: Pixels,
) -> AnyElement {
    let ms = appearance.motion_spec().slide_duration_ms;
    if ms == 0 {
        return el.into_any_element();
    }
    el.with_animation(
        id,
        Animation::new(Duration::from_millis(u64::from(ms))),
        move |el, progress| {
            let remaining = (1.0 - progress).powi(3);
            el.relative()
                .left(dx * remaining)
                .top(dy * remaining)
                .opacity((1.0 - remaining).clamp(0.0, 1.0))
        },
    )
    .into_any_element()
}
