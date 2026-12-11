//! 1:1 port of `packages/app/src/shell/commands/keys.ts`.
//!
//! Re-exports the canonical keybind types and parsing/matching/formatting helpers
//! shared with `crate::shell::commands::command` so all callers share one set of types.

pub use crate::shell::commands::command::{
    DEFAULT_PALETTE_KEYBIND, IS_MAC, KeyLabelTranslator, Keybind, KeybindConfig, KeyboardEvent,
    format_keybind, format_keybind_for_platform, format_keybind_parts,
    format_keybind_parts_for_platform, key_from_keyboard_event, match_keybind, parse_keybind,
    parse_keybind_for_platform,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_keybind_handles_aliases_multiple_combos_and_disabled_bindings() {
        let keybinds = parse_keybind("control+option+k, mod+shift+comma");

        assert_eq!(keybinds.len(), 2);
        assert_eq!(
            keybinds[0],
            Keybind {
                key: "k".to_owned(),
                ctrl: true,
                meta: false,
                shift: false,
                alt: true,
            }
        );
        assert!(keybinds[1].shift);
        assert_eq!(keybinds[1].key, "comma");
        assert!(keybinds[1].ctrl || keybinds[1].meta);
        assert_eq!(parse_keybind("none"), Vec::<Keybind>::new());
        assert_eq!(parse_keybind(""), Vec::<Keybind>::new());
    }

    #[test]
    fn match_keybind_handles_normalized_keys_modifiers_and_macos_alt_characters() {
        let cases = [
            (
                "ctrl+comma",
                KeyboardEvent {
                    key: ",".to_owned(),
                    ctrl_key: true,
                    ..KeyboardEvent::default()
                },
                true,
            ),
            (
                "shift+plus",
                KeyboardEvent {
                    key: "+".to_owned(),
                    shift_key: true,
                    ..KeyboardEvent::default()
                },
                true,
            ),
            (
                "meta+space",
                KeyboardEvent {
                    key: " ".to_owned(),
                    meta_key: true,
                    ..KeyboardEvent::default()
                },
                true,
            ),
            (
                "ctrl+comma",
                KeyboardEvent {
                    key: ",".to_owned(),
                    ctrl_key: true,
                    alt_key: true,
                    ..KeyboardEvent::default()
                },
                false,
            ),
            (
                "mod+alt+[",
                KeyboardEvent {
                    key: "[".to_owned(),
                    ctrl_key: true,
                    alt_key: true,
                    ..KeyboardEvent::default()
                },
                true,
            ),
            (
                "mod+alt+]",
                KeyboardEvent {
                    key: "]".to_owned(),
                    ctrl_key: true,
                    alt_key: true,
                    ..KeyboardEvent::default()
                },
                true,
            ),
            (
                "mod+alt+[",
                KeyboardEvent {
                    key: "[".to_owned(),
                    meta_key: true,
                    alt_key: true,
                    ..KeyboardEvent::default()
                },
                false,
            ),
            // macOS Option turns L into ¬; the physical key still matches.
            (
                "meta+alt+l",
                KeyboardEvent {
                    key: "¬".to_owned(),
                    code: "KeyL".to_owned(),
                    meta_key: true,
                    alt_key: true,
                    ..KeyboardEvent::default()
                },
                true,
            ),
        ];

        for (config, event, expected) in cases {
            // Mirror happy-dom non-Mac platform where `mod` maps to `ctrl`.
            let parsed = parse_keybind_for_platform(config, false);
            assert_eq!(
                match_keybind(&parsed, &event),
                expected,
                "config={config} key={}",
                event.key
            );
        }
    }

    #[test]
    fn key_from_keyboard_event_normalizes_special_and_alt_keys() {
        assert_eq!(key_from_keyboard_event(&KeyboardEvent::new(",")), "comma");
        assert_eq!(key_from_keyboard_event(&KeyboardEvent::new("+")), "plus");
        assert_eq!(key_from_keyboard_event(&KeyboardEvent::new(" ")), "space");
        assert_eq!(key_from_keyboard_event(&KeyboardEvent::new("K")), "k");
        assert_eq!(
            key_from_keyboard_event(&KeyboardEvent {
                key: "¬".to_owned(),
                code: "KeyL".to_owned(),
                alt_key: true,
                ..KeyboardEvent::default()
            }),
            "l"
        );
        assert_eq!(
            key_from_keyboard_event(&KeyboardEvent {
                key: "¬".to_owned(),
                code: "Digit1".to_owned(),
                alt_key: true,
                ..KeyboardEvent::default()
            }),
            "¬"
        );
    }

    #[test]
    fn format_keybind_returns_human_readable_output_for_the_first_combo() {
        let display = format_keybind("ctrl+alt+arrowup", None);
        assert!(display.contains('↑'));
        assert!(display.contains("Ctrl") || display.contains('⌃'));
        assert!(display.contains("Alt") || display.contains('⌥'));
        assert_eq!(format_keybind("none", None), "");
        assert!(format_keybind("mod+k,mod+p", None).contains('K'));
        assert!(!format_keybind("mod+k,mod+p", None).contains('P'));
        assert_eq!(DEFAULT_PALETTE_KEYBIND, "mod+k,mod+shift+p");
    }

    #[test]
    fn format_keybind_parts_supports_platform_symbols_and_custom_translator() {
        assert_eq!(
            format_keybind_parts_for_platform("mod+shift+escape", true, None),
            vec!["⇧", "⌘", "ESC"]
        );
        assert_eq!(
            format_keybind_for_platform("mod+shift+escape", true, None),
            "⇧⌘ESC"
        );
        assert_eq!(
            format_keybind_parts_for_platform("mod+shift+pageup", false, None),
            vec!["Ctrl", "Shift", "Page Up"]
        );
        assert_eq!(
            format_keybind_for_platform("mod+shift+pageup", false, None),
            "Ctrl+Shift+Page Up"
        );
        assert!(format_keybind_parts("none", None).is_empty());

        let translate = |key: &str| match key {
            "common.key.ctrl" => "Control".to_owned(),
            "common.key.space" => "Spacebar".to_owned(),
            other => other.to_owned(),
        };
        assert_eq!(
            format_keybind_for_platform("ctrl+space", false, Some(&translate)),
            "Control+Spacebar"
        );
    }
}
