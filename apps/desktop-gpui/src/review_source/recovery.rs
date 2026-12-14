//! Explicit local snapshots. Never put file contents into preferences or the worktree.
use super::{DraftKey, source_path, source_text};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Serialize, Deserialize)]
pub(super) struct Snapshot {
    scope: DraftKey,
    pub id: String,
    pub original: String,
    pub text: String,
}

impl Snapshot {
    fn valid(&self) -> bool {
        self.scope.2.is_some()
            && !self.scope.0.contains(['@', '?', '#'])
            && source_path(&self.scope.3).as_deref() == Some(&self.scope.3)
            && !self.text.contains('\r')
            && super::uniform_endings(&self.original)
            && source_text(self.original.as_bytes().to_vec()).is_some()
            && source_text(self.text.as_bytes().to_vec()).is_some()
    }
}

#[derive(Clone)]
pub(super) struct Store {
    scope: DraftKey,
    path: PathBuf,
}

impl Store {
    pub fn local(scope: &DraftKey, local: bool) -> Option<Self> {
        if !local || scope.2.is_none() || scope.0.contains(['@', '?', '#']) {
            return None;
        }
        #[cfg(not(test))]
        let root = crate::persistence::default_prefs_path()?.with_extension("review-drafts");
        #[cfg(test)]
        let root = std::env::temp_dir().join(format!("redcode-test-review-{}", std::process::id()));
        Some(Self::at(scope, root))
    }

    fn at(scope: &DraftKey, directory: PathBuf) -> Self {
        // The filename only indexes the record. Always check its full scope on read.
        let hash = serde_json::to_vec(scope)
            .unwrap_or_default()
            .into_iter()
            .fold(0xcbf29ce484222325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
            });
        Self {
            scope: scope.clone(),
            path: directory.join(format!("v1-{hash:016x}.json")),
        }
    }

    pub fn read(&self) -> Option<Snapshot> {
        let meta = fs::symlink_metadata(&self.path).ok()?;
        if !meta.is_file() || meta.len() > 26 * 1024 * 1024 {
            return None;
        }
        let snapshot: Snapshot = serde_json::from_slice(&fs::read(&self.path).ok()?).ok()?;
        (snapshot.scope == self.scope && snapshot.valid()).then_some(snapshot)
    }

    pub fn keep(
        &self,
        original: String,
        text: String,
        previous: Option<&str>,
    ) -> io::Result<String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let id = format!("{}-{now}", std::process::id());
        let snapshot = Snapshot {
            scope: self.scope.clone(),
            id: id.clone(),
            original,
            text,
        };
        if !snapshot.valid() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let parent = self.path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let mut directory = fs::DirBuilder::new();
        directory.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            directory.mode(0o700);
        }
        directory.create(parent)?;
        if !fs::symlink_metadata(parent)?.is_dir() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let tmp = self.path.with_extension(format!("{id}.tmp"));
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp)?;
        let result = (|| {
            file.write_all(&serde_json::to_vec(&snapshot)?)?;
            file.sync_all()?;
            drop(file);
            if self.path.try_exists()?
                && !self.read().is_some_and(|s| Some(s.id.as_str()) == previous)
            {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            fs::rename(&tmp, &self.path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result.map(|()| id)
    }

    pub fn remove(&self, id: &str) -> io::Result<()> {
        if !self.path.try_exists()? {
            return Ok(());
        }
        let current = self.read().ok_or(io::ErrorKind::InvalidData)?;
        if current.id == id {
            fs::remove_file(&self.path)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_is_local_scoped_and_never_removes_a_newer_copy() {
        let dir = std::env::temp_dir().join(format!(
            "redcode-review-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut key = (
            "http://127.0.0.1:4000".into(),
            "C:/repo".into(),
            Some("ses_one".into()),
            "file.rs".into(),
        );
        assert!(Store::local(&key, false).is_none());
        let store = Store::at(&key, dir.clone());
        let original = "\u{feff}old\r\n";
        let first = store.keep(original.into(), "🚀\n".into(), None).unwrap();
        let reopened = Store::at(&key, dir.clone()).read().unwrap();
        assert_eq!(reopened.text, "🚀\n");
        assert_eq!(reopened.original, original);
        key.2 = Some("ses_two".into());
        assert!(Store::at(&key, dir.clone()).read().is_none());
        assert!(
            store
                .keep(original.into(), "a\0b".into(), Some(&first))
                .is_err()
        );
        assert!(
            store
                .keep(
                    original.into(),
                    "-----BEGIN PRIVATE KEY-----\nvalue\n-----END PRIVATE KEY-----".into(),
                    Some(&first)
                )
                .is_err()
        );
        let next = store
            .keep(original.into(), "new\n".into(), Some(&first))
            .unwrap();
        store.remove(&first).unwrap();
        assert_eq!(store.read().unwrap().text, "new\n");
        store.remove(&next).unwrap();
        assert!(store.read().is_none());
        fs::remove_dir(dir).unwrap();
    }
}
