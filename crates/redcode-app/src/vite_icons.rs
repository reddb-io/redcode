//! 1:1 port of `packages/app/vite.icons.ts`.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformIconEntry {
    pub file: String,
    #[serde(default)]
    pub role: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformManifest {
    pub icons: Vec<PlatformIconEntry>,
    #[serde(default)]
    pub links: Vec<String>,
    pub manifest_icons: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconAsset {
    pub file_name: String,
    pub source: Vec<u8>,
    pub content_type: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconsPlugin {
    pub name: &'static str,
    pub files: Vec<IconAsset>,
}

impl IconsPlugin {
    pub fn generate_bundle(&self) -> &[IconAsset] {
        &self.files
    }

    pub fn serve_request(&self, request_url: &str) -> Option<&IconAsset> {
        let path = request_url.split('?').next().unwrap_or(request_url);
        self.files
            .iter()
            .find(|file| path.strip_prefix('/') == Some(file.file_name.as_str()))
    }
}

fn content_type_for_icon(file_name: &str) -> &'static str {
    if file_name.ends_with(".svg") {
        "image/svg+xml"
    } else if file_name.ends_with(".ico") {
        "image/x-icon"
    } else {
        "image/png"
    }
}

/// Builds the platform icons bundle from `manifest.json` and `design-system/platform/`.
pub fn icons_from_dirs(app_dir: &Path, design_system_platform_dir: &Path) -> Result<IconsPlugin> {
    let manifest_raw = fs::read_to_string(app_dir.join("manifest.json"))
        .context("failed to read manifest.json")?;
    let mut manifest_obj: Map<String, Value> =
        serde_json::from_str(&manifest_raw).context("failed to parse manifest.json")?;

    let platform_raw =
        fs::read_to_string(design_system_platform_dir.join("platform-manifest.json"))
            .context("failed to read platform-manifest.json")?;
    let platform: PlatformManifest =
        serde_json::from_str(&platform_raw).context("failed to parse platform-manifest.json")?;

    let mut files = Vec::with_capacity(platform.icons.len() + 1);
    for icon in &platform.icons {
        let source = fs::read(design_system_platform_dir.join(&icon.file))
            .with_context(|| format!("failed to read icon {}", icon.file))?;
        files.push(IconAsset {
            content_type: content_type_for_icon(&icon.file),
            file_name: icon.file.clone(),
            source,
        });
    }

    manifest_obj.insert("icons".to_owned(), Value::Array(platform.manifest_icons));
    let webmanifest = serde_json::to_vec(&Value::Object(manifest_obj))
        .context("failed to serialize site.webmanifest")?;
    files.push(IconAsset {
        file_name: "site.webmanifest".to_owned(),
        source: webmanifest,
        content_type: "application/manifest+json",
    });

    Ok(IconsPlugin {
        name: "opencode-app:icons",
        files,
    })
}

/// Default workspace entrypoint mirroring `icons()` in `packages/app/vite.icons.ts`.
pub fn icons() -> Result<IconsPlugin> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .unwrap_or(manifest_dir);
    icons_from_dirs(
        &repo_root.join("packages/app"),
        &repo_root.join("packages/design-system/platform"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap()
    }

    fn check<F>(read: F)
    where
        F: Fn(&str) -> (Vec<u8>, Option<&'static str>),
    {
        let root = repo_root();
        let html = fs::read_to_string(root.join("packages/app/index.html")).unwrap();
        let manifest_val: Map<String, Value> =
            serde_json::from_str(&fs::read_to_string(root.join("packages/app/manifest.json")).unwrap())
                .unwrap();
        let platform: PlatformManifest = serde_json::from_str(
            &fs::read_to_string(root.join("packages/design-system/platform/platform-manifest.json"))
                .unwrap(),
        )
        .unwrap();

        let (webmanifest_bytes, content_type) = read("/site.webmanifest");
        if let Some(ct) = content_type {
            assert_eq!(ct, "application/manifest+json");
        }
        let actual: Value = serde_json::from_slice(&webmanifest_bytes).unwrap();
        let mut expected = manifest_val;
        expected.insert("icons".to_owned(), Value::Array(platform.manifest_icons));
        assert_eq!(actual, Value::Object(expected));

        assert!(html.contains(r#"href="/favicon.svg""#));
        assert!(html.contains(r#"href="/favicon.ico""#));
        assert!(html.contains(r#"href="/apple-touch-icon-180.png""#));
        assert!(html.contains(r#"href="/site.webmanifest""#));

        for icon in &platform.icons {
            let path = format!("/{}", icon.file);
            let (bytes, ct) = read(&path);
            if path.ends_with(".png")
                && let Some(ct) = ct
            {
                assert_eq!(ct, "image/png");
            }
            let disk =
                fs::read(root.join("packages/design-system/platform").join(&icon.file)).unwrap();
            assert_eq!(bytes, disk, "mismatch for {}", icon.file);
        }
    }

    #[test]
    fn bundles_the_design_systems_platform_icons() {
        let plugin = icons().unwrap();
        assert_eq!(plugin.name, "opencode-app:icons");
        let bundle = plugin.generate_bundle();
        check(|path| {
            let asset = bundle
                .iter()
                .find(|file| path.strip_prefix('/') == Some(file.file_name.as_str()))
                .unwrap_or_else(|| panic!("Missing asset: {path}"));
            (asset.source.clone(), None)
        });
    }

    #[test]
    fn serves_the_design_systems_platform_icons() {
        let plugin = icons().unwrap();
        check(|path| {
            let asset = plugin
                .serve_request(&format!("{path}?v=1"))
                .unwrap_or_else(|| panic!("Missing served asset: {path}"));
            (asset.source.clone(), Some(asset.content_type))
        });
    }
}
