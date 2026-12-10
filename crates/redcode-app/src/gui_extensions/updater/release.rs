//! 1:1 port of `packages/gui-extensions/src/updater/release.ts`.

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::sync::LazyLock;

/// The Redcode GitHub releases: What's New reads their highlights and the update check their newest version.
pub const RELEASES_URL: &str = "https://api.github.com/repos/reddb-io/redcode/releases";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum ReleaseStatus {
    Current,
    Newer { version: String },
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Version {
    parts: [u64; 3],
    prerelease: bool,
}

static SEMVER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d+)\.(\d+)\.(\d+)(-[0-9A-Za-z.-]+)?$").unwrap());

fn parse(text: &str) -> Option<Version> {
    let caps = SEMVER_RE.captures(text)?;
    let major: u64 = caps.get(1)?.as_str().parse().ok()?;
    let minor: u64 = caps.get(2)?.as_str().parse().ok()?;
    let patch: u64 = caps.get(3)?.as_str().parse().ok()?;
    Some(Version {
        parts: [major, minor, patch],
        prerelease: caps.get(4).is_some(),
    })
}

/// Orders by major, minor and patch; a prerelease comes before the release of the same version.
fn compare(a: Version, b: Version) -> Ordering {
    a.parts
        .cmp(&b.parts)
        .then_with(|| b.prerelease.cmp(&a.prerelease))
}

#[derive(Deserialize)]
struct RawRelease {
    tag_name: String,
    #[serde(default)]
    prerelease: Option<bool>,
}

/// Whether the releases hold a stable Redcode version newer than `current`. Only `vX.Y.Z` tags count: the release list
/// also carries the retired `desktop-v*` and `design-v*` tags. A prerelease of a version is older than the version.
/// `Unknown` when the list does not read, holds no stable version, or there is no current version.
pub fn newer_release(json: &Value, current: Option<&str>) -> ReleaseStatus {
    let installed = current.and_then(|c| {
        let stripped = c
            .strip_prefix('v')
            .or_else(|| c.strip_prefix('V'))
            .unwrap_or(c);
        parse(stripped)
    });

    let releases: Vec<RawRelease> = serde_json::from_value(json.clone()).unwrap_or_default();
    let mut latest: Option<Version> = None;

    for release in releases {
        if release.prerelease == Some(true) {
            continue;
        }
        let Some(rest) = release.tag_name.strip_prefix('v') else {
            continue;
        };
        let Some(version) = parse(rest) else {
            continue;
        };
        if version.prerelease {
            continue;
        }
        latest = match latest {
            Some(newest) if compare(newest, version) != Ordering::Less => Some(newest),
            _ => Some(version),
        };
    }

    let (Some(installed), Some(latest)) = (installed, latest) else {
        return ReleaseStatus::Unknown;
    };

    if compare(latest, installed) != Ordering::Greater {
        return ReleaseStatus::Current;
    }

    ReleaseStatus::Newer {
        version: format!("{}.{}.{}", latest.parts[0], latest.parts[1], latest.parts[2]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(tag_name: &str, prerelease: bool) -> Value {
        json!({
            "tag_name": tag_name,
            "prerelease": prerelease,
            "name": tag_name,
            "assets": []
        })
    }

    #[test]
    fn evaluates_github_release_lists_against_current_version() {
        let cases = [
            (
                "a newer stable release",
                json!([
                    release("desktop-v9.0.0", false),
                    release("design-v8.0.0", false),
                    release("v1.3.0", false),
                    release("v1.2.0", false),
                ]),
                Some("1.2.0"),
                ReleaseStatus::Newer {
                    version: "1.3.0".to_string(),
                },
            ),
            (
                "the current version is the newest",
                json!([release("desktop-v9.0.0", false), release("v1.2.0", false)]),
                Some("1.2.0"),
                ReleaseStatus::Current,
            ),
            (
                "a prerelease never counts as newer",
                json!([
                    release("v1.3.0-beta.1", true),
                    release("v1.4.0", true),
                    release("v1.2.0", false),
                ]),
                Some("1.2.0"),
                ReleaseStatus::Current,
            ),
            (
                "the newest version wins over list order",
                json!([
                    release("v1.2.9", false),
                    release("v1.10.0", false),
                    release("v1.9.0", false),
                ]),
                Some("1.2.0"),
                ReleaseStatus::Newer {
                    version: "1.10.0".to_string(),
                },
            ),
            (
                "a prerelease of the newest version is older than it",
                json!([release("v1.3.0", false)]),
                Some("1.3.0-beta.2"),
                ReleaseStatus::Newer {
                    version: "1.3.0".to_string(),
                },
            ),
            (
                "a build newer than every release is current",
                json!([release("v1.3.0", false)]),
                Some("1.4.0-dev"),
                ReleaseStatus::Current,
            ),
            (
                "no CLI release",
                json!([release("desktop-v9.0.0", false)]),
                Some("1.2.0"),
                ReleaseStatus::Unknown,
            ),
            (
                "an unreadable list",
                json!({ "message": "rate limited" }),
                Some("1.2.0"),
                ReleaseStatus::Unknown,
            ),
            (
                "no current version",
                json!([release("v1.3.0", false)]),
                None,
                ReleaseStatus::Unknown,
            ),
        ];

        for (name, releases, current, expected) in cases {
            assert_eq!(newer_release(&releases, current), expected, "case: {name}");
        }
    }
}
