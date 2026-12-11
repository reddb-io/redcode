//! 1:1 port of `packages/app/src/settings/keybinds/migration.ts`.

use crate::settings::model::SettingsModel;

/// Stored custom keybinds of commands that built-in GUI extensions now publish under another id.
/// Each old id maps to the current one, and a newer old id comes first, so its override wins over an older one.
pub const KEYBIND_RENAMES: &[(&str, &str)] = &[
    ("app.checkForUpdates", "updater.check"),
    ("server.pair", "pairing.open"),
    ("server.ssh.add", "ssh.add"),
    ("debugBar.toggle", "debug.toggle"),
    ("session.btw", "btw.ask"),
    ("session.design", "design.open"),
    // The details extension's earlier id, then the command before extensions.
    ("summary.toggle", "details.toggle"),
    ("session.summary.toggle", "details.toggle"),
];

/// Settings contract consumed by [`migrate_keybinds`] and [`KeybindMigrationRunner`].
/// Mirrors `Pick<ReturnType<typeof useSettings>, "ready" | "keybinds">`.
pub trait KeybindMigrationTarget {
    fn ready(&self) -> bool;
    fn get_keybind(&self, id: &str) -> Option<String>;
    fn set_keybind(&self, id: &str, value: &str);
    fn reset_keybind(&self, id: &str);
}

impl KeybindMigrationTarget for SettingsModel {
    fn ready(&self) -> bool {
        SettingsModel::ready(self)
    }

    fn get_keybind(&self, id: &str) -> Option<String> {
        self.keybinds().get(id)
    }

    fn set_keybind(&self, id: &str, value: &str) {
        self.keybinds().set(id, value);
    }

    fn reset_keybind(&self, id: &str) {
        self.keybinds().reset(id);
    }
}

fn apply_keybind_renames(settings: &impl KeybindMigrationTarget) {
    for &(from, to) in KEYBIND_RENAMES {
        let Some(value) = settings.get_keybind(from) else {
            continue;
        };

        if settings.get_keybind(to).is_none() {
            settings.set_keybind(to, &value);
        }
        settings.reset_keybind(from);
    }
}

/// One-shot migration guard mirroring `const state = { done: false }` inside `migrateKeybinds`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeybindMigrationRunner {
    done: bool,
}

impl KeybindMigrationRunner {
    pub fn new() -> Self {
        Self { done: false }
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Runs the keybind rename migration at most once, as soon as `settings.ready()` returns `true`.
    /// Returns `true` when the migration executed on this invocation.
    pub fn run(&mut self, settings: &impl KeybindMigrationTarget) -> bool {
        if self.done || !settings.ready() {
            return false;
        }
        self.done = true;
        apply_keybind_renames(settings);
        true
    }
}

/// Moves renamed overrides once settings load. An override already stored under the new id wins.
/// Returns `true` if settings were ready and the migration ran.
pub fn migrate_keybinds(settings: &impl KeybindMigrationTarget) -> bool {
    let mut runner = KeybindMigrationRunner::new();
    runner.run(settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::persistence::storage::MemoryKvStorage;
    use crate::settings::model::SettingsProviderProps;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    struct MockSettings {
        ready: RefCell<bool>,
        keybinds: RefCell<BTreeMap<String, String>>,
    }

    impl MockSettings {
        fn new(ready: bool, stored: &[(&str, &str)]) -> Self {
            let map = stored
                .iter()
                .map(|&(k, v)| (k.to_owned(), v.to_owned()))
                .collect();
            Self {
                ready: RefCell::new(ready),
                keybinds: RefCell::new(map),
            }
        }

        fn snapshot(&self) -> BTreeMap<String, String> {
            self.keybinds.borrow().clone()
        }
    }

    impl KeybindMigrationTarget for MockSettings {
        fn ready(&self) -> bool {
            *self.ready.borrow()
        }

        fn get_keybind(&self, id: &str) -> Option<String> {
            self.keybinds.borrow().get(id).cloned()
        }

        fn set_keybind(&self, id: &str, value: &str) {
            self.keybinds
                .borrow_mut()
                .insert(id.to_owned(), value.to_owned());
        }

        fn reset_keybind(&self, id: &str) {
            self.keybinds.borrow_mut().remove(id);
        }
    }

    fn renamed(stored: &[(&str, &str)]) -> BTreeMap<String, String> {
        let settings = MockSettings::new(true, stored);
        assert!(migrate_keybinds(&settings));
        settings.snapshot()
    }

    #[test]
    fn migrates_summary_toggle_and_legacy_session_summary_toggle_to_details_toggle() {
        assert_eq!(
            renamed(&[("summary.toggle", "f9")]),
            BTreeMap::from([("details.toggle".to_owned(), "f9".to_owned())])
        );
        assert_eq!(
            renamed(&[("session.summary.toggle", "f8")]),
            BTreeMap::from([("details.toggle".to_owned(), "f8".to_owned())])
        );
    }

    #[test]
    fn prefers_existing_new_id_and_newer_old_id_over_older_legacy_ids() {
        // Newer old id (`summary.toggle`) wins over older id (`session.summary.toggle`), and both are cleared.
        assert_eq!(
            renamed(&[("session.summary.toggle", "f8"), ("summary.toggle", "f9")]),
            BTreeMap::from([("details.toggle".to_owned(), "f9".to_owned())])
        );

        // Existing override under the target id wins over any old id.
        assert_eq!(
            renamed(&[
                ("details.toggle", "f10"),
                ("summary.toggle", "f9"),
                ("session.summary.toggle", "f8"),
            ]),
            BTreeMap::from([("details.toggle".to_owned(), "f10".to_owned())])
        );
    }

    #[test]
    fn migrates_all_registered_keybind_renames() {
        let input = [
            ("app.checkForUpdates", "mod+u"),
            ("server.pair", "mod+p"),
            ("server.ssh.add", "mod+s"),
            ("debugBar.toggle", "mod+d"),
            ("session.btw", "mod+b"),
            ("session.design", "mod+g"),
            ("summary.toggle", "f9"),
            ("unrelated.command", "mod+k"),
        ];

        assert_eq!(
            renamed(&input),
            BTreeMap::from([
                ("btw.ask".to_owned(), "mod+b".to_owned()),
                ("debug.toggle".to_owned(), "mod+d".to_owned()),
                ("design.open".to_owned(), "mod+g".to_owned()),
                ("details.toggle".to_owned(), "f9".to_owned()),
                ("pairing.open".to_owned(), "mod+p".to_owned()),
                ("ssh.add".to_owned(), "mod+s".to_owned()),
                ("unrelated.command".to_owned(), "mod+k".to_owned()),
                ("updater.check".to_owned(), "mod+u".to_owned()),
            ])
        );
    }

    #[test]
    fn runner_waits_for_ready_and_runs_only_once() {
        let settings = MockSettings::new(false, &[("server.pair", "mod+1")]);
        let mut runner = KeybindMigrationRunner::new();

        assert!(!runner.run(&settings));
        assert!(!runner.is_done());
        assert_eq!(
            settings.snapshot(),
            BTreeMap::from([("server.pair".to_owned(), "mod+1".to_owned())])
        );

        *settings.ready.borrow_mut() = true;
        assert!(runner.run(&settings));
        assert!(runner.is_done());
        assert_eq!(
            settings.snapshot(),
            BTreeMap::from([("pairing.open".to_owned(), "mod+1".to_owned())])
        );

        // Even if an old key is re-inserted later, the one-shot runner does not run again.
        settings.set_keybind("server.pair", "mod+2");
        assert!(!runner.run(&settings));
        assert_eq!(settings.get_keybind("server.pair").as_deref(), Some("mod+2"));
    }

    #[test]
    fn migrates_directly_against_settings_model() {
        let storage = Arc::new(MemoryKvStorage::new());
        let model = SettingsModel::new(SettingsProviderProps {
            storage: Some(storage),
            initial: None,
        });
        model.set_ready(false);
        model.keybinds().set("debugBar.toggle", "ctrl+shift+d");

        let mut runner = KeybindMigrationRunner::new();
        assert!(!runner.run(&model));
        assert_eq!(
            model.keybinds().get("debugBar.toggle").as_deref(),
            Some("ctrl+shift+d")
        );

        model.set_ready(true);
        assert!(runner.run(&model));
        assert_eq!(model.keybinds().get("debugBar.toggle"), None);
        assert_eq!(
            model.keybinds().get("debug.toggle").as_deref(),
            Some("ctrl+shift+d")
        );
    }
}
