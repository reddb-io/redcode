//! 1:1 port of `packages/gui-extensions/src/file/path.ts`.

pub use crate::gui_extensions::sdk::Files;
use crate::util::path::encode_file_path;

pub fn path_to_file_url(filepath: &str) -> String {
    format!("file://{}", encode_file_path(filepath))
}

/// A file tab id is `//` and the encoded path, so its stored key stays the `file://<path>` it was before extensions.
pub fn file_tab_id<F: Files>(file: &F, path: &str) -> String {
    format!("//{}", encode_file_path(&file.resolve(path)))
}

pub fn file_tab_path<F: Files>(file: &F, id: &str) -> String {
    file.resolve(&format!("file:{id}"))
}

pub fn is_file_tab(id: &str) -> bool {
    id.starts_with("//")
}

/// The `file://` URL the browser pane loads for a workspace file.
pub fn workspace_file_url(root: &str, path: &str) -> String {
    let normalized = root.replace('\\', "/");
    let trimmed = normalized.trim_end_matches('/');
    path_to_file_url(&format!("{trimmed}/{path}"))
}

fn is_windows_drive_path(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
}

pub fn resolve_open_in_app_path(root: &str, path: &str) -> String {
    if path.is_empty() {
        return root.to_string();
    }

    if path.starts_with("skill://") {
        return path.to_string();
    }

    let windows_root = root.starts_with("\\\\") || is_windows_drive_path(root);

    if path.starts_with('/')
        || (windows_root && path.starts_with('\\'))
        || is_windows_drive_path(path)
    {
        return path.to_string();
    }

    if root.is_empty() {
        return path.to_string();
    }

    let separator = if root.contains('\\') { '\\' } else { '/' };
    let relative = if windows_root {
        path.trim_start_matches(['\\', '/'])
    } else {
        path
    };
    let joined_rel = if windows_root {
        let from = if separator == '\\' { '/' } else { '\\' };
        relative.replace(from, &separator.to_string())
    } else {
        relative.to_string()
    };

    format!(
        "{}{separator}{joined_rel}",
        root.trim_end_matches(['\\', '/'])
    )
}

pub fn open_in_app_parent_path(path: &str) -> String {
    let value = path.trim_end_matches(['\\', '/']);
    let index = value.rfind(['/', '\\']);

    let Some(idx) = index else {
        return path.to_string();
    };

    if idx == 0 {
        return value[..1].to_string();
    }

    let b = value.as_bytes();
    if idx == 2 && b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return value[..3].to_string();
    }

    value[..idx].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_open_in_app_path_joins_relative_paths_using_workspace_separator() {
        assert_eq!(
            resolve_open_in_app_path("/workspace/project", "src/file.ts"),
            "/workspace/project/src/file.ts"
        );
        assert_eq!(
            resolve_open_in_app_path("C:\\workspace\\project", "src/file.ts"),
            "C:\\workspace\\project\\src\\file.ts"
        );
    }

    #[test]
    fn resolve_open_in_app_path_preserves_absolute_posix_windows_and_unc_paths() {
        assert_eq!(
            resolve_open_in_app_path("/workspace", "/tmp/file.ts"),
            "/tmp/file.ts"
        );
        assert_eq!(
            resolve_open_in_app_path("C:/workspace", "D:\\src\\file.ts"),
            "D:\\src\\file.ts"
        );
        assert_eq!(
            resolve_open_in_app_path("C:/workspace", "\\\\server\\share\\file.ts"),
            "\\\\server\\share\\file.ts"
        );
        assert_eq!(
            resolve_open_in_app_path("C:/workspace", "\\src\\file.ts"),
            "\\src\\file.ts"
        );
        assert_eq!(
            resolve_open_in_app_path("C:/workspace", "skill://review/SKILL.md"),
            "skill://review/SKILL.md"
        );
    }

    #[test]
    fn open_in_app_parent_path_preserves_posix_and_windows_roots() {
        assert_eq!(open_in_app_parent_path("/file.ts"), "/");
        assert_eq!(open_in_app_parent_path("/workspace/file.ts"), "/workspace");
        assert_eq!(open_in_app_parent_path("C:\\file.ts"), "C:\\");
        assert_eq!(
            open_in_app_parent_path("C:\\workspace\\file.ts"),
            "C:\\workspace"
        );
        assert_eq!(
            open_in_app_parent_path("\\\\server\\share\\file.ts"),
            "\\\\server\\share"
        );
    }
}
