//! 1:1 port of `packages/gui-extensions/src/browser/link.ts`.

use crate::util::path::encode_file_path;

/// Workspace file source exposing its root directory, matching `Files.root` from `../sdk`.
pub trait WorkspaceRoot {
    fn root(&self) -> &str;
}

impl WorkspaceRoot for str {
    fn root(&self) -> &str {
        self
    }
}

impl WorkspaceRoot for String {
    fn root(&self) -> &str {
        self.as_str()
    }
}

impl<T: WorkspaceRoot + ?Sized> WorkspaceRoot for &T {
    fn root(&self) -> &str {
        (*self).root()
    }
}

/// The `file://` URL of a workspace-relative path.
pub fn workspace_file_url<F: WorkspaceRoot + ?Sized>(files: &F, path: &str) -> String {
    let root = files.root().replace('\\', "/");
    let trimmed = root.trim_end_matches('/');
    format!("file://{}", encode_file_path(&format!("{trimmed}/{path}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockFiles {
        root: String,
    }

    impl WorkspaceRoot for MockFiles {
        fn root(&self) -> &str {
            &self.root
        }
    }

    #[test]
    fn builds_file_urls_for_posix_and_windows_workspaces() {
        let posix = MockFiles {
            root: "/home/user/project/".to_owned(),
        };
        assert_eq!(
            workspace_file_url(&posix, "README.md"),
            "file:///home/user/project/README.md"
        );
        assert_eq!(
            workspace_file_url("/home/user/project///", "docs/guide #1.html"),
            "file:///home/user/project/docs/guide%20%231.html"
        );
        assert_eq!(workspace_file_url("/", "index.html"), "file:///index.html");

        let windows = MockFiles {
            root: "C:\\Users\\dev\\My Repo\\".to_owned(),
        };
        assert_eq!(
            workspace_file_url(&windows, "preview/page?v=1&x=2.html"),
            "file:///C:/Users/dev/My%20Repo/preview/page%3Fv%3D1%26x%3D2.html"
        );
        assert_eq!(
            workspace_file_url("C:\\", "index.html"),
            "file:///C:/index.html"
        );
    }
}
