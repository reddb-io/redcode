//! 1:1 port of `packages/gui-extensions/src/browser/files.ts`.

use crate::plugin_browser::rpc::{File as BrowserFile, FileID, MAX_FILE_BYTES};
use crate::util::uuid::uuid;
use anyhow::{Error, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

type ResourceSourceFn = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileState {
    Pending,
    Completed,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetainedFile {
    pub id: FileID,
    pub name: String,
    pub mime: String,
    pub bytes: usize,
    pub state: FileState,
    pub path: PathBuf,
    pub resources: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListedFile {
    pub id: FileID,
    pub name: String,
    pub mime: String,
    pub bytes: usize,
    pub state: FileState,
}

fn create_dir_private(path: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

fn write_file_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    file.write_all(data)
}

fn sanitize_filename(name: &str) -> String {
    let replaced: String = name
        .chars()
        .map(|c| {
            if matches!(
                c,
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\u{0000}'..='\u{001f}'
            ) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = replaced.trim_end_matches(['.', ' ']);
    let chars: Vec<char> = trimmed.chars().collect();
    let start = chars.len().saturating_sub(120);
    let tail: String = chars[start..].iter().collect();
    if tail.is_empty() {
        "file".to_string()
    } else {
        tail
    }
}

fn unavailable_file(error: std::io::Error) -> Error {
    Error::new(error).context(
        "The retained file cannot be read on the desktop. Its temporary copy may have been removed. Use an already exported server-local path if available, or deliberately create a new capture.",
    )
}

/// Manages temporary retained browser files (downloads, captures, uploads, heap snapshots) for one tab.
#[derive(Clone)]
pub struct BrowserFiles {
    directory: PathBuf,
    files: Arc<Mutex<BTreeMap<FileID, RetainedFile>>>,
    source: ResourceSourceFn,
    ready_result: Arc<Mutex<Option<std::result::Result<(), String>>>>,
}

impl BrowserFiles {
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub async fn ready(&self) -> Result<()> {
        self.ensure_ready()
    }

    fn ensure_ready(&self) -> Result<()> {
        let mut guard = self.ready_result.lock().unwrap();
        if let Some(res) = guard.as_ref() {
            return res.clone().map_err(Error::msg);
        }
        let outcome = create_dir_private(&self.directory).map_err(|e| e.to_string());
        *guard = Some(outcome.clone());
        outcome.map_err(Error::msg)
    }

    pub fn list(&self) -> Vec<ListedFile> {
        self.files
            .lock()
            .unwrap()
            .values()
            .map(|file| ListedFile {
                id: file.id.clone(),
                name: file.name.clone(),
                mime: file.mime.clone(),
                bytes: file.bytes,
                state: file.state,
            })
            .collect()
    }

    pub fn add(
        &self,
        name: &str,
        mime: &str,
        resources: Option<Vec<String>>,
    ) -> Result<RetainedFile> {
        let id = FileID::make(format!("file_{}", uuid()));
        let target = self.directory.join(id.as_str());
        // setSavePath must run during the synchronous download callback.
        create_dir_private(&target)?;

        let unique_resources: Vec<String> = resources
            .unwrap_or_else(|| (self.source)())
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();

        let file = RetainedFile {
            id: id.clone(),
            name: name.chars().take(2_048).collect(),
            mime: mime.to_string(),
            bytes: 0,
            state: FileState::Pending,
            // A page receives this basename as the uploaded File.name, so spaces and non-ASCII stay;
            // only characters no supported filesystem accepts are replaced. Each file has its own
            // directory, so names never collide.
            path: target.join(sanitize_filename(name)),
            resources: unique_resources,
        };

        self.files.lock().unwrap().insert(id, file.clone());
        Ok(file)
    }

    pub fn set_state(&self, id: &FileID, state: FileState) {
        if let Some(entry) = self.files.lock().unwrap().get_mut(id) {
            entry.state = state;
        }
    }

    pub fn set_bytes(&self, id: &FileID, bytes: usize) {
        if let Some(entry) = self.files.lock().unwrap().get_mut(id) {
            entry.bytes = bytes;
        }
    }

    pub async fn save(
        &self,
        name: &str,
        mime: &str,
        data: &[u8],
        resources: Option<Vec<String>>,
    ) -> Result<FileID> {
        if data.len() > MAX_FILE_BYTES {
            bail!(
                "Capture exceeds the 5 MiB transfer limit. Reduce screenshot maxWidth/quality or trace duration; for a heap snapshot, use a smaller page/test case. Do not retry an identical capture."
            );
        }
        self.ready().await?;
        let file = self.add(name, mime, resources)?;
        if let Err(error) = write_file_private(&file.path, data) {
            self.set_state(&file.id, FileState::Failed);
            return Err(Error::new(error).context(
                "Cannot write the capture on the desktop. Ask the user to check desktop temporary-directory access and free space before retrying.",
            ));
        }
        {
            let mut guard = self.files.lock().unwrap();
            if let Some(entry) = guard.get_mut(&file.id) {
                entry.bytes = data.len();
                entry.state = FileState::Completed;
            }
        }
        Ok(file.id)
    }

    pub fn get(&self, id: &FileID) -> Result<RetainedFile> {
        let guard = self.files.lock().unwrap();
        let Some(file) = guard.get(id) else {
            bail!(
                "File ID is not retained in this tab. Call browser.files.list({{tabID}}) and use an exact returned fileID from the same tab, not a server path or request ID."
            );
        };

        if file.state == FileState::Pending {
            bail!(
                "File is still being downloaded or captured. Check browser.files.list({{tabID}}) again and wait for state completed; do not start a duplicate download."
            );
        }

        if file.state == FileState::Failed {
            bail!(
                "The download or capture failed, so this file cannot be read. Inspect browser.console and browser.network.list for the cause before deciding to start it again."
            );
        }

        Ok(file.clone())
    }

    pub async fn transfer(
        &self,
        id: &FileID,
        authorized: Option<&[String]>,
    ) -> Result<BrowserFile> {
        let file = self.get(id)?;

        if let Some(allowed) = authorized
            && file.resources.iter().any(|url| !allowed.contains(url))
        {
            bail!(
                "Capture source changed before export. Inspect the tab and request the file again to check its source permissions; no bytes were exported."
            );
        }

        let metadata = fs::metadata(&file.path).map_err(unavailable_file)?;
        if metadata.len() > MAX_FILE_BYTES as u64 {
            bail!(
                "File exceeds the 5 MiB transfer limit. Choose a smaller completed file; repeating browser.files.get for this file will not help."
            );
        }

        let data = fs::read(&file.path).map_err(unavailable_file)?;
        Ok(BrowserFile {
            id: id.clone(),
            name: file.name,
            mime: file.mime,
            data,
        })
    }

    pub async fn dispose(&self) -> Result<()> {
        let _ = self.ready().await;
        match fs::remove_dir_all(&self.directory) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err.into()),
        }
    }
}

pub fn create_browser_files(source: impl Fn() -> Vec<String> + Send + Sync + 'static) -> BrowserFiles {
    let directory = std::env::temp_dir().join(format!("opencode-browser-client-{}", uuid()));
    let files = BrowserFiles {
        directory,
        files: Arc::new(Mutex::new(BTreeMap::new())),
        source: Arc::new(source),
        ready_result: Arc::new(Mutex::new(None)),
    };
    // Captures, uploads, and heap snapshots sit in the shared temp directory; keep them owner-only.
    let _ = files.ensure_ready();
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn files_distinguish_pending_failed_unknown_and_missing_desktop_copies() {
        let files = create_browser_files(|| vec!["https://example.com".to_string()]);
        files.ready().await.unwrap();

        let pending = files.add("download.txt", "text/plain", None).unwrap();
        let pending_err = files.get(&pending.id).unwrap_err();
        assert!(
            pending_err
                .to_string()
                .contains("do not start a duplicate download")
        );

        files.set_state(&pending.id, FileState::Failed);
        let failed_err = files.get(&pending.id).unwrap_err();
        assert!(failed_err.to_string().contains("Inspect browser.console"));

        let unknown_err = files
            .get(&FileID::make(format!("file_{}", uuid())))
            .unwrap_err();
        assert!(
            unknown_err
                .to_string()
                .contains("not a server path or request ID")
        );

        let id = files
            .save("capture.json", "application/json", b"{}", None)
            .await
            .unwrap();
        fs::remove_file(files.get(&id).unwrap().path).unwrap();
        let missing_err = files.transfer(&id, None).await.unwrap_err();
        assert!(missing_err.to_string().contains("on the desktop"));

        let oversized = vec![0u8; MAX_FILE_BYTES + 1];
        let large_err = files
            .save("large.bin", "application/octet-stream", &oversized, None)
            .await
            .unwrap_err();
        assert!(
            large_err
                .to_string()
                .contains("Do not retry an identical capture")
        );

        // The page sees the temp basename as File.name: spaces and non-ASCII stay, only characters no
        // filesystem accepts change, and a bare dot or separator cannot leave the per-file directory.
        let unicode = files
            .add("Quarter 1 日本語.csv", "text/csv", None)
            .unwrap();
        assert_eq!(
            unicode.path.file_name().unwrap().to_str().unwrap(),
            "Quarter 1 日本語.csv"
        );
        let illegal = files.add("a/b:c?.txt", "text/plain", None).unwrap();
        assert_eq!(
            illegal.path.file_name().unwrap().to_str().unwrap(),
            "a_b_c_.txt"
        );
        let dotdot = files.add("..", "text/plain", None).unwrap();
        assert_eq!(dotdot.path.file_name().unwrap().to_str().unwrap(), "file");
        let dot = files.add(".", "text/plain", None).unwrap();
        assert!(dot.path.parent().unwrap().starts_with(files.directory()));

        files.dispose().await.unwrap();
    }
}
