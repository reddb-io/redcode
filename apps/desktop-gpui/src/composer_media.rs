//! Milestone 4 — Composer media chips, image thumbnail previews, upload progress pills,
//! external file drag-and-drop banner, and live voice capture control.
//!
//! Built exclusively with `@reddb-io/design-system` (`reddb_design_system_gpui`) primitives
//! and palette tokens (strictly Design System controls, zero hardcoded colors).

use crate::app::RedcodeDesktop;
use crate::icons::RcIcon;
use crate::state::truncate_chars;
use crate::voice::{VoiceCaptureState, format_recording_elapsed};
use redcode_app::composer::attachments::uploads::{Upload, upload_percent};
use redcode_client::PromptAttachment;
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    base::{Alert, Badge, Button, ButtonVariant, Card, CardPadding, Text, Tone},
    gpui::{
        component::{
            Disableable as _, Sizable as _, Size,
            button::{Button as KitButton, ButtonVariants as _},
        },
        prelude::FluentBuilder as _,
        *,
    },
};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Tracks an in-flight attachment upload surfaced in the composer attachment strip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentUploadStatus {
    pub id: String,
    pub filename: String,
    pub size: u64,
    pub loaded: u64,
    pub error: Option<String>,
}

impl AttachmentUploadStatus {
    /// Computes integer completion percentage (`0..=100`) via `redcode_app`'s `upload_percent`.
    pub fn percent(&self) -> u32 {
        let probe = Upload {
            id: self.id.clone(),
            filename: self.filename.clone(),
            mime: String::new(),
            size: self.size,
            loaded: self.loaded,
            cancel: Arc::new(|| {}),
        };
        upload_percent(&probe)
    }
}

/// Returns `true` when `att` has an `image/*` MIME type or a recognized image file extension.
pub fn is_image_attachment(att: &PromptAttachment) -> bool {
    if let Some(mime) = att.mime.as_deref()
        && mime.trim().to_ascii_lowercase().starts_with("image/")
    {
        return true;
    }
    let has_image_ext = |candidate: &str| {
        Path::new(candidate)
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg"
                )
            })
    };
    has_image_ext(&att.path) || has_image_ext(&att.name)
}

/// Formats a byte count into a human-readable English size label (`"512 B"`, `"12.4 KB"`, `"3.2 MB"`).
pub fn format_byte_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if (bytes as f64) < MB {
        format!("{:.1} KB", bytes as f64 / KB)
    } else if (bytes as f64) < GB {
        format!("{:.1} MB", bytes as f64 / MB)
    } else {
        format!("{:.1} GB", bytes as f64 / GB)
    }
}

/// Renders the wrapped composer strip for inline `@mentions`, comment chips, active upload
/// progress pills, and attached files/image thumbnails. Returns `None` when empty.
pub fn render_composer_attachment_chips(
    app: &RedcodeDesktop,
    a: &Appearance,
    draft_mentions: &[String],
    cx: &mut Context<RedcodeDesktop>,
) -> Option<AnyElement> {
    if app.composer_attachments.is_empty() {
        app.attachment_previews.borrow_mut().clear();
    }
    if draft_mentions.is_empty()
        && app.composer_comments.is_empty()
        && app.composer_attachments.is_empty()
        && app.uploading_attachments.is_empty()
    {
        return None;
    }

    let p = a.palette();
    // Constrain the strip to a single row, even with an open workbench on a small screen.
    let card_width = a.spatial().control_height_md() * 5. + a.spatial().inset_sm() * 2.;
    let mut chips = div()
        .id("composer-context-strip")
        .flex()
        .flex_none()
        .w_full()
        .min_w_0()
        .overflow_x_scroll()
        .items_center()
        .gap(a.spatial().gap_md());

    for (idx, tok) in draft_mentions.iter().enumerate() {
        let tok_rm = tok.clone();
        chips = chips.child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .h(px(22.))
                .px(px(8.))
                .rounded_full()
                .bg(p.sunken.gpui())
                .child(
                    Text::new(a, format!("@{}", truncate_chars(tok, 36)))
                        .role(TextRole::Caption)
                        .medium(true),
                )
                .child(
                    KitButton::new(SharedString::from(format!("mention-chip-{idx}")))
                        .ghost()
                        .compact()
                        .with_size(Size::XSmall)
                        .size(px(16.))
                        .p_0()
                        .rounded_full()
                        .text_color(p.muted.gpui())
                        .accessibility_label(format!("Remove @{tok}"))
                        .tooltip(format!("Remove @{tok}"))
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.remove_draft_mention(tok_rm.clone(), window, cx);
                        }))
                        .child(RcIcon::Close.render(px(10.))),
                ),
        );
    }

    for (idx, chip) in app.composer_comments.iter().enumerate() {
        let cid = chip.id.clone();
        let card = div()
            .flex()
            .items_center()
            .gap(a.spatial().gap_md())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .flex_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(
                        Text::new(a, truncate_chars(&chip.comment, 30))
                            .role(TextRole::Caption)
                            .medium(true),
                    )
                    .child(
                        Text::new(a, truncate_chars(&chip.label, 30))
                            .role(TextRole::Caption)
                            .muted(true),
                    ),
            )
            .child(
                KitButton::new(SharedString::from(format!("cmt-chip-{idx}")))
                    .ghost()
                    .compact()
                    .with_size(Size::XSmall)
                    .accessibility_label(format!("Remove comment {}", chip.label))
                    .tooltip(format!("Remove comment {}", chip.label))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.remove_composer_comment(&cid, cx);
                    }))
                    .child(RcIcon::Close.render(a.spatial().icon_size_sm())),
            );
        chips = chips.child(
            div()
                .flex_1()
                .min_w(a.spatial().control_height_md() * 3.)
                .max_w(card_width)
                .child(
                    Card::new(a).padding(CardPadding::None).child(
                        card.p(a.spatial().gap_md())
                            .overflow_hidden()
                            .whitespace_nowrap(),
                    ),
                ),
        );
    }

    for (idx, upload) in app.uploading_attachments.iter().enumerate() {
        let pct = upload.percent();
        let upload_id = upload.id.clone();
        let short_name = truncate_chars(&upload.filename, 24);
        let (badge_label, badge_tone) = if upload.error.is_some() {
            (format!("Upload failed · {short_name}"), Tone::Danger)
        } else {
            (format!("Uploading {short_name} · {pct}%"), Tone::Info)
        };

        let mut pill = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(6.))
            .py(px(3.))
            .rounded(a.radius())
            .bg(p.sunken.gpui())
            .border_1()
            .border_color(p.border.gpui())
            .child(
                Badge::new(
                    a,
                    SharedString::from(format!("upload-status-{idx}")),
                    badge_label,
                )
                .tone(badge_tone),
            );

        if let Some(err) = upload.error.as_deref() {
            pill = pill.child(
                Text::new(a, truncate_chars(err, 36))
                    .role(TextRole::Caption)
                    .muted(true),
            );
        } else if upload.size > 0 {
            pill = pill.child(
                Text::new(a, format_byte_size(upload.size))
                    .role(TextRole::Caption)
                    .muted(true),
            );
        }

        pill = pill.child(
            Button::new(
                a,
                SharedString::from(format!("upload-cancel-{idx}")),
                "Cancel",
            )
            .variant(ButtonVariant::Ghost)
            .size(ControlSize::Sm)
            .on_click(cx.listener(move |app, _, _, cx| {
                app.cancel_attachment_upload(upload_id.clone(), cx);
            })),
        );

        chips = chips.child(pill);
    }

    // Keep decoded previews only while their cards are on screen.
    let mut previews = app.attachment_previews.borrow_mut();
    let mut active = std::collections::BTreeSet::new();
    for (idx, att) in app.composer_attachments.iter().enumerate() {
        let path_rm = att.path.clone();
        let (exists_cached, size_cached) = app
            .attachment_meta
            .get(&att.path)
            .copied()
            .unwrap_or_default();
        let is_reference = app.composer_context.is_path_reference(&att.path);
        let thumb = if is_image_attachment(att) && att.path.starts_with("data:image/") {
            use std::hash::{Hash, Hasher};
            let mut hash = std::hash::DefaultHasher::new();
            att.path.hash(&mut hash);
            let key = hash.finish();
            active.insert(key);
            let cached = previews.entry(key).or_insert_with(|| {
                let bytes = redcode_client::RedcodeClient::inline_image(&att.path)?;
                let format = match att.path.split(';').next()? {
                    "data:image/jpeg" => ImageFormat::Jpeg,
                    "data:image/webp" => ImageFormat::Webp,
                    "data:image/gif" => ImageFormat::Gif,
                    _ => ImageFormat::Png,
                };
                Some(Arc::new(Image::from_bytes(format, bytes)))
            });
            cached.as_ref().map(|image| img(image.clone()))
        } else if is_image_attachment(att) && exists_cached && !is_reference {
            Some(img(PathBuf::from(&att.path)))
        } else {
            None
        };
        let caption = if is_reference {
            "Path reference".into()
        } else {
            size_cached.map(format_byte_size).unwrap_or_else(|| {
                att.mime
                    .as_deref()
                    .or_else(|| att.path.strip_prefix("data:")?.split_once(';').map(|p| p.0))
                    .unwrap_or("File")
                    .to_owned()
            })
        };
        let remove = KitButton::new(SharedString::from(format!("att-rm-{idx}")))
            .ghost()
            .compact()
            .with_size(Size::XSmall)
            .accessibility_label(format!("Remove {}", att.name))
            .tooltip(format!("Remove {}", att.name))
            .on_click(
                cx.listener(move |app, _, _, cx| app.remove_composer_attachment(&path_rm, cx)),
            )
            .child(RcIcon::Close.render(a.spatial().icon_size_sm()));
        let icon = match thumb {
            Some(thumb) => thumb
                .size(a.spatial().control_height_lg())
                .rounded(a.radius())
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => div()
                .flex_none()
                .text_color(p.muted.gpui())
                .child(RcIcon::FileCode.render(a.spatial().icon_size_md()))
                .into_any_element(),
        };
        let card = div()
            .flex()
            .items_center()
            .gap(a.spatial().gap_md())
            .child(icon)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .flex_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(
                        Text::new(a, truncate_chars(&att.name, 24))
                            .role(TextRole::Caption)
                            .medium(true),
                    )
                    .child(
                        Text::new(a, truncate_chars(&caption, 24))
                            .role(TextRole::Caption)
                            .muted(true),
                    ),
            )
            .child(remove);
        chips = chips.child(
            div()
                .flex_1()
                .min_w(a.spatial().control_height_md() * 3.)
                .max_w(card_width)
                .child(
                    Card::new(a).padding(CardPadding::None).child(
                        card.p(a.spatial().gap_md())
                            .overflow_hidden()
                            .whitespace_nowrap(),
                    ),
                ),
        );
    }
    previews.retain(|id, _| active.contains(id));

    Some(chips.into_any_element())
}

/// Compact DS info banner displayed while dragging external files over the composer.
pub fn render_drop_zone_banner(a: &Appearance) -> AnyElement {
    Alert::new(
        a,
        "composer-drop-hint",
        "Drop images or files here to attach to your prompt",
    )
    .tone(Tone::Info)
    .into_any_element()
}

/// Renders the live voice dictation button in the composer action strip.
pub fn render_voice_capture_control(
    app: &RedcodeDesktop,
    a: &Appearance,
    now_ms: u64,
    cx: &mut Context<RedcodeDesktop>,
) -> AnyElement {
    let p = a.palette();
    match &app.voice_state {
        VoiceCaptureState::Idle => KitButton::new("composer-voice-btn")
            .ghost()
            .compact()
            .with_size(Size::XSmall)
            .size(px(24.))
            .p_0()
            .rounded(a.radius())
            .text_color(p.muted.gpui())
            .accessibility_label("Dictate prompt (click to record)")
            .tooltip("Dictate prompt (click to record)")
            .on_click(cx.listener(|app, _, window, cx| {
                app.toggle_voice_recording(window, cx);
            }))
            .child(RcIcon::Microphone.render(px(14.)))
            .into_any_element(),

        VoiceCaptureState::Recording { started_epoch_ms } => {
            let elapsed = format_recording_elapsed(*started_epoch_ms, now_ms);
            div()
                .flex()
                .items_center()
                .gap(px(3.))
                .child(
                    KitButton::new("composer-voice-btn")
                        .danger()
                        .compact()
                        .with_size(Size::XSmall)
                        .h(px(24.))
                        .px(px(6.))
                        .rounded(a.radius())
                        .bg(p.danger.gpui())
                        .border_color(p.danger.gpui())
                        .text_color(p.on_primary.gpui())
                        .accessibility_label("Stop recording & transcribe")
                        .tooltip("Stop recording & transcribe")
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.toggle_voice_recording(window, cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .child(RcIcon::Stop.render(px(12.)))
                                .child(
                                    div()
                                        .text_size(a.text_size(TextRole::Caption))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.on_primary.gpui())
                                        .child(elapsed),
                                ),
                        ),
                )
                .child(
                    KitButton::new("composer-voice-cancel")
                        .ghost()
                        .compact()
                        .with_size(Size::XSmall)
                        .size(px(22.))
                        .p_0()
                        .rounded(a.radius())
                        .text_color(p.muted.gpui())
                        .accessibility_label("Cancel recording")
                        .tooltip("Cancel recording without transcribing")
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.cancel_voice_recording(cx);
                        }))
                        .child(RcIcon::Close.render(px(12.))),
                )
                .into_any_element()
        }

        VoiceCaptureState::Transcribing => KitButton::new("composer-voice-btn")
            .ghost()
            .compact()
            .with_size(Size::XSmall)
            .h(px(24.))
            .px(px(6.))
            .rounded(a.radius())
            .disabled(true)
            .text_color(p.muted.gpui())
            .accessibility_label("Transcribing…")
            .tooltip("Transcribing…")
            .child(Text::new(a, "…").role(TextRole::Caption).muted(true))
            .into_any_element(),

        VoiceCaptureState::Error(msg) => {
            let tip = SharedString::from(msg.clone());
            let can_retry = app.last_voice_wav_b64.is_some();
            div()
                .flex()
                .items_center()
                .gap(px(3.))
                .child(
                    KitButton::new("composer-voice-btn")
                        .ghost()
                        .compact()
                        .with_size(Size::XSmall)
                        .size(px(24.))
                        .p_0()
                        .rounded(a.radius())
                        .text_color(p.danger.gpui())
                        .accessibility_label(tip.clone())
                        .tooltip(tip)
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.toggle_voice_recording(window, cx);
                        }))
                        .child(RcIcon::Microphone.render(px(14.))),
                )
                .when(can_retry, |row| {
                    row.child(
                        Button::new(a, "composer-voice-retry", "Retry")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.retry_voice_transcription(window, cx);
                            })),
                    )
                })
                .into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn detects_image_attachments_by_mime_and_extension() {
        let by_mime = PromptAttachment {
            path: "/tmp/blob".into(),
            name: "blob".into(),
            mime: Some("image/png".into()),
        };
        assert!(is_image_attachment(&by_mime));

        for ext in [
            "png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "PNG", "JPG",
        ] {
            let att = PromptAttachment {
                path: format!("/workspace/assets/diagram.{ext}"),
                name: format!("diagram.{ext}"),
                mime: None,
            };
            assert!(
                is_image_attachment(&att),
                "expected .{ext} to be recognized as image"
            );
        }

        let pdf = PromptAttachment {
            path: "/workspace/docs/spec.pdf".into(),
            name: "spec.pdf".into(),
            mime: Some("application/pdf".into()),
        };
        assert!(!is_image_attachment(&pdf));

        let rust_src = PromptAttachment {
            path: "/workspace/src/main.rs".into(),
            name: "main.rs".into(),
            mime: Some("text/plain".into()),
        };
        assert!(!is_image_attachment(&rust_src));
    }

    #[::core::prelude::v1::test]
    fn formats_byte_sizes_cleanly() {
        assert_eq!(format_byte_size(0), "0 B");
        assert_eq!(format_byte_size(512), "512 B");
        assert_eq!(format_byte_size(1023), "1023 B");
        assert_eq!(format_byte_size(12_698), "12.4 KB");
        assert_eq!(format_byte_size(3_355_443), "3.2 MB");
    }

    #[::core::prelude::v1::test]
    fn computes_attachment_upload_percent_via_redcode_app() {
        let half = AttachmentUploadStatus {
            id: "up-1".into(),
            filename: "shot.png".into(),
            size: 200,
            loaded: 100,
            error: None,
        };
        assert_eq!(half.percent(), 50);

        let empty = AttachmentUploadStatus {
            id: "up-2".into(),
            filename: "empty.txt".into(),
            size: 0,
            loaded: 0,
            error: None,
        };
        assert_eq!(empty.percent(), 100);

        let overflow = AttachmentUploadStatus {
            id: "up-3".into(),
            filename: "full.bin".into(),
            size: 100,
            loaded: 250,
            error: None,
        };
        assert_eq!(overflow.percent(), 100);
    }
}
