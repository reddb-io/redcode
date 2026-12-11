//! 1:1 port of `packages/gui-extensions/src/terminal/runtime-adapters.ts`.

use serde_json::Value;

/// Runtime resource that exposes a `.dispose()` cleanup method.
pub trait Disposable {
    fn dispose(&mut self);
}

/// Runtime terminal object that exposes a `.setOption(key, value)` method.
pub trait OptionSetter {
    fn set_option(&mut self, key: &str, next: Value);
}

/// Dynamic runtime object adapter checked for optional `dispose` and `setOption` capabilities.
pub trait RuntimeObject {
    fn as_disposable(&mut self) -> Option<&mut dyn Disposable> {
        None
    }

    fn as_option_setter(&mut self) -> Option<&mut dyn OptionSetter> {
        None
    }
}

/// Invokes `dispose()` on `value` when it implements [`Disposable`].
pub fn dispose_if_disposable(value: Option<&mut dyn RuntimeObject>) {
    if let Some(obj) = value
        && let Some(disposable) = obj.as_disposable()
    {
        disposable.dispose();
    }
}

/// Invokes `set_option(key, next)` on `value` when it implements [`OptionSetter`].
pub fn set_option_if_supported(value: Option<&mut dyn RuntimeObject>, key: &str, next: Value) {
    if let Some(obj) = value
        && let Some(setter) = obj.as_option_setter()
    {
        setter.set_option(key, next);
    }
}

/// Reads `value.currentHoveredLink.text` when `value` and `currentHoveredLink` are objects
/// and `text` is a string.
pub fn get_hovered_link_text(value: &Value) -> Option<&str> {
    let record = value.as_object()?;
    let link = record.get("currentHoveredLink")?.as_object()?;
    link.get("text")?.as_str()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[derive(Default)]
    struct FullRuntime {
        disposed: usize,
        options: Vec<(String, Value)>,
    }

    impl Disposable for FullRuntime {
        fn dispose(&mut self) {
            self.disposed += 1;
        }
    }

    impl OptionSetter for FullRuntime {
        fn set_option(&mut self, key: &str, next: Value) {
            self.options.push((key.to_string(), next));
        }
    }

    impl RuntimeObject for FullRuntime {
        fn as_disposable(&mut self) -> Option<&mut dyn Disposable> {
            Some(self)
        }

        fn as_option_setter(&mut self) -> Option<&mut dyn OptionSetter> {
            Some(self)
        }
    }

    struct PlainRuntime;
    impl RuntimeObject for PlainRuntime {}

    #[test]
    fn dispose_if_disposable_calls_dispose_only_when_supported() {
        let mut full = FullRuntime::default();
        dispose_if_disposable(Some(&mut full));
        assert_eq!(full.disposed, 1);

        let mut plain = PlainRuntime;
        dispose_if_disposable(Some(&mut plain));
        dispose_if_disposable(None);
    }

    #[test]
    fn set_option_if_supported_forwards_options_only_when_supported() {
        let mut full = FullRuntime::default();
        set_option_if_supported(Some(&mut full), "colorScheme", json!("dark"));
        set_option_if_supported(Some(&mut full), "fontFamily", json!("JetBrains Mono"));
        assert_eq!(
            full.options,
            vec![
                ("colorScheme".to_string(), json!("dark")),
                ("fontFamily".to_string(), json!("JetBrains Mono")),
            ]
        );

        let mut plain = PlainRuntime;
        set_option_if_supported(Some(&mut plain), "theme", json!({}));
        set_option_if_supported(None, "theme", json!({}));
    }

    #[test]
    fn get_hovered_link_text_extracts_valid_link_text_and_rejects_malformed_shapes() {
        assert_eq!(
            get_hovered_link_text(&json!({
                "currentHoveredLink": { "text": "https://example.com" }
            })),
            Some("https://example.com")
        );
        assert_eq!(
            get_hovered_link_text(&json!({
                "currentHoveredLink": { "text": "" }
            })),
            Some("")
        );

        for invalid in [
            json!(null),
            json!("string"),
            json!(42),
            json!([]),
            json!({}),
            json!({ "currentHoveredLink": null }),
            json!({ "currentHoveredLink": "https://example.com" }),
            json!({ "currentHoveredLink": [] }),
            json!({ "currentHoveredLink": {} }),
            json!({ "currentHoveredLink": { "text": 123 } }),
            json!({ "currentHoveredLink": { "text": null } }),
        ] {
            assert_eq!(get_hovered_link_text(&invalid), None, "invalid={invalid}");
        }
    }
}
