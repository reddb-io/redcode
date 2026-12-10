//! 1:1 port of `packages/ui/src/feedback/toast/description.ts`.

/// A toast shows a few lines; the rest of a long description would only be retained (in the dedupe
/// key, the active-toast registry and the toaster's store) for as long as the toast lives. Server
/// errors have carried a whole data URL here.
pub const TOAST_DESCRIPTION_LIMIT: usize = 2000;

pub trait HasDescription {
    fn description(&self) -> Option<&str>;
    fn set_description(&mut self, description: Option<String>);
}

pub fn bound_toast_description<T: HasDescription>(mut options: T) -> T {
    let Some(desc) = options.description() else {
        return options;
    };
    let utf16_len = desc.encode_utf16().count();
    if utf16_len <= TOAST_DESCRIPTION_LIMIT {
        return options;
    }

    let mut units = 0usize;
    let mut byte_end = desc.len();
    for (byte_idx, ch) in desc.char_indices() {
        if units >= TOAST_DESCRIPTION_LIMIT {
            byte_end = byte_idx;
            break;
        }
        units += ch.len_utf16();
    }
    let truncated = format!("{}…", &desc[..byte_end]);
    options.set_description(Some(truncated));
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct ToastOptions {
        title: Option<String>,
        description: Option<String>,
    }

    impl HasDescription for ToastOptions {
        fn description(&self) -> Option<&str> {
            self.description.as_deref()
        }

        fn set_description(&mut self, description: Option<String>) {
            self.description = description;
        }
    }

    #[test]
    fn keeps_ordinary_descriptions_and_the_options_object() {
        let options = ToastOptions {
            title: Some("Failed".to_string()),
            description: Some("Attachment exceeds the limit".to_string()),
        };
        assert_eq!(bound_toast_description(options.clone()), options);

        let empty = ToastOptions {
            title: None,
            description: None,
        };
        assert_eq!(bound_toast_description(empty.clone()), empty);
    }

    #[test]
    fn cuts_a_description_that_embeds_a_whole_data_url() {
        let mut description =
            String::from("Attachment exceeds the limit: data:text/plain;base64,");
        description.push_str(&"Q".repeat(50 * 1024 * 1024));
        let bounded = bound_toast_description(ToastOptions {
            title: Some("Failed to send prompt".to_string()),
            description: Some(description),
        });
        let desc = bounded.description.as_deref().unwrap();
        assert_eq!(desc.encode_utf16().count(), TOAST_DESCRIPTION_LIMIT + 1);
        assert!(desc.ends_with('…'));
        assert!(desc.starts_with("Attachment exceeds the limit: data:text/plain;base64,"));
        assert_eq!(bounded.title.as_deref(), Some("Failed to send prompt"));
    }
}
