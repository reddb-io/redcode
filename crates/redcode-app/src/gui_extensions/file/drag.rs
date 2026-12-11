//! 1:1 port of `packages/gui-extensions/src/file/drag.ts`.

use crate::gui_extensions::file::path::path_to_file_url;
use std::collections::BTreeMap;

/// Tailwind utility classes applied to the ephemeral file drag preview element.
pub const DRAG_IMAGE_CLASS: &str = "flex items-center gap-x-2 px-2 py-1 bg-surface-raised-base rounded-md border border-border-base text-12-regular text-text-strong";

/// Default pointer offset `(x, y)` passed to `DataTransfer::setDragImage`.
pub const DRAG_IMAGE_OFFSET: (i32, i32) = (0, 12);

/// Headless representation of the drag image created for a workspace file row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DragImagePreview {
    pub class_name: String,
    pub inner_html: String,
    pub offset_x: i32,
    pub offset_y: i32,
}

/// Snapshot of the dragged row's child markup used to construct a drag image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DragSourceElement {
    /// Markup matching `[data-component="file-icon"]`.
    pub file_icon_html: Option<String>,
    /// Fallback markup matching `svg`.
    pub svg_html: Option<String>,
    /// Label markup matching `span`.
    pub label_span_html: Option<String>,
}

/// Headless `DataTransfer` payload populated during a file drag start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DragDataTransfer {
    pub data: BTreeMap<String, String>,
    pub effect_allowed: Option<String>,
    pub drag_image: Option<DragImagePreview>,
}

impl DragDataTransfer {
    pub fn set_data(&mut self, format: &str, value: String) {
        self.data.insert(format.to_string(), value);
    }

    pub fn get_data(&self, format: &str) -> Option<&str> {
        self.data.get(format).map(String::as_str)
    }

    pub fn set_drag_image(&mut self, image: DragImagePreview) {
        self.drag_image = Some(image);
    }
}

/// Headless drag event passed to [`start_file_drag`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileDragEvent {
    pub data_transfer: Option<DragDataTransfer>,
    pub current_target: Option<DragSourceElement>,
}

/// Builds the drag preview image from a file row's icon and label markup.
pub fn build_drag_image(target: &DragSourceElement) -> Option<DragImagePreview> {
    let icon = target
        .file_icon_html
        .as_deref()
        .or(target.svg_html.as_deref())?;
    let text = target.label_span_html.as_deref()?;

    Some(DragImagePreview {
        class_name: DRAG_IMAGE_CLASS.to_string(),
        inner_html: format!("{icon}{text}"),
        offset_x: DRAG_IMAGE_OFFSET.0,
        offset_y: DRAG_IMAGE_OFFSET.1,
    })
}

/// Drag data for a workspace file row, so it drops as a file reference.
pub fn start_file_drag(event: &mut FileDragEvent, path: &str) {
    let Some(data_transfer) = event.data_transfer.as_mut() else {
        return;
    };

    data_transfer.set_data("text/plain", format!("file:{path}"));
    data_transfer.set_data("text/uri-list", path_to_file_url(path));
    data_transfer.effect_allowed = Some("copy".to_string());

    if let Some(target) = event.current_target.as_ref()
        && let Some(image) = build_drag_image(target)
    {
        data_transfer.set_drag_image(image);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_file_drag_sets_plain_text_uri_list_effect_and_preview() {
        let mut event = FileDragEvent {
            data_transfer: Some(DragDataTransfer::default()),
            current_target: Some(DragSourceElement {
                file_icon_html: Some(r#"<svg data-component="file-icon"></svg>"#.to_string()),
                svg_html: Some("<svg>fallback</svg>".to_string()),
                label_span_html: Some("<span>README.md</span>".to_string()),
            }),
        };

        start_file_drag(&mut event, "/workspace/my file#1.md");

        let dt = event.data_transfer.as_ref().unwrap();
        assert_eq!(dt.get_data("text/plain"), Some("file:/workspace/my file#1.md"));
        assert_eq!(
            dt.get_data("text/uri-list"),
            Some("file:///workspace/my%20file%231.md")
        );
        assert_eq!(dt.effect_allowed.as_deref(), Some("copy"));
        assert_eq!(
            dt.drag_image,
            Some(DragImagePreview {
                class_name: DRAG_IMAGE_CLASS.to_string(),
                inner_html: r#"<svg data-component="file-icon"></svg><span>README.md</span>"#
                    .to_string(),
                offset_x: 0,
                offset_y: 12,
            })
        );
    }

    #[test]
    fn build_drag_image_falls_back_to_svg_and_requires_icon_and_label() {
        let with_svg = DragSourceElement {
            file_icon_html: None,
            svg_html: Some("<svg/>".to_string()),
            label_span_html: Some("<span>main.rs</span>".to_string()),
        };
        assert_eq!(
            build_drag_image(&with_svg).map(|img| img.inner_html),
            Some("<svg/><span>main.rs</span>".to_string())
        );

        let missing_icon = DragSourceElement {
            file_icon_html: None,
            svg_html: None,
            label_span_html: Some("<span>main.rs</span>".to_string()),
        };
        assert_eq!(build_drag_image(&missing_icon), None);

        let missing_label = DragSourceElement {
            file_icon_html: Some("<svg/>".to_string()),
            svg_html: None,
            label_span_html: None,
        };
        assert_eq!(build_drag_image(&missing_label), None);
    }

    #[test]
    fn start_file_drag_handles_missing_data_transfer_and_windows_paths() {
        let mut empty = FileDragEvent::default();
        start_file_drag(&mut empty, "src/lib.rs");
        assert_eq!(empty.data_transfer, None);

        let mut win_event = FileDragEvent {
            data_transfer: Some(DragDataTransfer::default()),
            current_target: None,
        };
        start_file_drag(&mut win_event, r"C:\Users\dev\My File.ts");
        let dt = win_event.data_transfer.as_ref().unwrap();
        assert_eq!(
            dt.get_data("text/plain"),
            Some(r"file:C:\Users\dev\My File.ts")
        );
        assert_eq!(
            dt.get_data("text/uri-list"),
            Some("file:///C:/Users/dev/My%20File.ts")
        );
        assert_eq!(dt.drag_image, None);
    }
}
