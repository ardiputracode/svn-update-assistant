/**
 * Purpose: Discovering SVN working copies exactly like `update-all-SVN.bat`.
 * Responsibility: Scanning the first level of each configured parent folder
 * for direct children that contain a `.svn` entry (file or folder), and
 * validating individually added folders as working copies themselves.
 * Missing/unreadable parents and folders without `.svn` are reported as
 * visible errors instead of silently skipping them.
 * Flow: Pure filesystem reads; `main.rs` merges the result with saved
 * enabled/label state from `config.rs`.
 */
use std::path::{Path, PathBuf};

/// Result of scanning one parent folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanOutcome {
    /// Working copies found under the parent, sorted by folder name.
    Ok {
        parent: PathBuf,
        projects: Vec<PathBuf>,
    },
    /// The parent folder is missing or could not be read.
    Error { parent: PathBuf, message: String },
}

/// Scans a single parent folder for first-level working copies.
///
/// A child folder counts as a working copy when it contains a `.svn`
/// entry, matching the `.bat` contract (`if exist "%%D\.svn"`). Nested
/// working copies below the first level are deliberately ignored.
pub fn scan_parent(parent: &Path) -> ScanOutcome {
    if !parent.exists() {
        return ScanOutcome::Error {
            parent: parent.to_path_buf(),
            message: format!("Parent folder does not exist: {}", parent.display()),
        };
    }
    if !parent.is_dir() {
        return ScanOutcome::Error {
            parent: parent.to_path_buf(),
            message: format!("Parent is not a folder: {}", parent.display()),
        };
    }

    let entries = match std::fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(err) => {
            return ScanOutcome::Error {
                parent: parent.to_path_buf(),
                message: format!("Cannot read {}: {err}", parent.display()),
            };
        }
    };

    let mut projects = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && path.join(".svn").exists() {
            projects.push(path);
        }
    }
    projects.sort_by(|a, b| {
        let name_a = a.file_name().unwrap_or_default();
        let name_b = b.file_name().unwrap_or_default();
        name_a.cmp(name_b)
    });

    ScanOutcome::Ok {
        parent: parent.to_path_buf(),
        projects,
    }
}

/// Validates one individually added folder as a working copy itself.
///
/// Unlike `scan_parent`, the folder is the project: it is included only
/// when it directly contains a `.svn` entry. Anything else (missing
/// folder, plain folder without `.svn`) becomes a visible error outcome
/// so the user sees why the folder did not produce a project row.
pub fn scan_standalone(folder: &Path) -> ScanOutcome {
    if !folder.exists() {
        return ScanOutcome::Error {
            parent: folder.to_path_buf(),
            message: format!("Folder does not exist: {}", folder.display()),
        };
    }
    if !folder.is_dir() {
        return ScanOutcome::Error {
            parent: folder.to_path_buf(),
            message: format!("Not a folder: {}", folder.display()),
        };
    }
    if folder.join(".svn").exists() {
        ScanOutcome::Ok {
            parent: folder.to_path_buf(),
            projects: vec![folder.to_path_buf()],
        }
    } else {
        ScanOutcome::Error {
            parent: folder.to_path_buf(),
            message: format!(
                "Not an SVN working copy (no .svn inside): {}",
                folder.display()
            ),
        }
    }
}

/// Scans every parent folder, then every individually added folder,
/// preserving the configured order within each group.
pub fn scan_all(parents: &[PathBuf], standalone: &[PathBuf]) -> Vec<ScanOutcome> {
    parents
        .iter()
        .map(|parent| scan_parent(parent))
        .chain(standalone.iter().map(|folder| scan_standalone(folder)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn make_svn_dir(parent: &Path, name: &str) -> PathBuf {
        let project = parent.join(name);
        fs::create_dir_all(project.join(".svn")).unwrap();
        project
    }

    #[test]
    fn finds_folders_with_svn_and_ignores_plain_folders() {
        let dir = tempfile::tempdir().unwrap();
        let alpha = make_svn_dir(dir.path(), "Alpha");
        make_svn_dir(dir.path(), "Beta");
        fs::create_dir_all(dir.path().join("Plain")).unwrap();

        match scan_parent(dir.path()) {
            ScanOutcome::Ok { projects, .. } => {
                assert_eq!(projects.len(), 2);
                assert!(projects.contains(&alpha));
                assert!(!projects.iter().any(|p| p.ends_with("Plain")));
            }
            ScanOutcome::Error { message, .. } => panic!("unexpected error: {message}"),
        }
    }

    #[test]
    fn svn_file_also_counts_as_working_copy() {
        // The .bat uses `if exist`, which matches files too (e.g. a `.svn`
        // file used by some tools), so the scanner must do the same.
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("GammaFile");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join(".svn"), "gitdir: elsewhere").unwrap();

        match scan_parent(dir.path()) {
            ScanOutcome::Ok { projects, .. } => assert_eq!(projects, vec![project]),
            ScanOutcome::Error { message, .. } => panic!("unexpected error: {message}"),
        }
    }

    #[test]
    fn nested_working_copies_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        // Outer is a plain folder; Inner (nested) has .svn and must be ignored.
        make_svn_dir(&dir.path().join("Outer"), "Inner");

        match scan_parent(dir.path()) {
            ScanOutcome::Ok { projects, .. } => assert!(projects.is_empty()),
            ScanOutcome::Error { message, .. } => panic!("unexpected error: {message}"),
        }
    }

    #[test]
    fn missing_parent_is_an_error_outcome() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("does-not-exist");

        match scan_parent(&missing) {
            ScanOutcome::Error { parent, message } => {
                assert_eq!(parent, missing);
                assert!(message.contains("does not exist"), "message: {message}");
            }
            ScanOutcome::Ok { .. } => panic!("missing parent must be an error"),
        }
    }

    #[test]
    fn file_as_parent_is_an_error_outcome() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("not-a-folder.txt");
        fs::write(&file, "x").unwrap();

        match scan_parent(&file) {
            ScanOutcome::Error { message, .. } => {
                assert!(message.contains("not a folder"), "message: {message}");
            }
            ScanOutcome::Ok { .. } => panic!("file parent must be an error"),
        }
    }

    #[test]
    fn results_are_sorted_by_folder_name() {
        let dir = tempfile::tempdir().unwrap();
        make_svn_dir(dir.path(), "Zeta");
        make_svn_dir(dir.path(), "Alpha");
        make_svn_dir(dir.path(), "Middle");

        match scan_parent(dir.path()) {
            ScanOutcome::Ok { projects, .. } => {
                let names: Vec<String> = projects
                    .iter()
                    .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                    .collect();
                assert_eq!(names, vec!["Alpha", "Middle", "Zeta"]);
            }
            ScanOutcome::Error { message, .. } => panic!("unexpected error: {message}"),
        }
    }

    #[test]
    fn scan_all_preserves_parent_order_and_errors() {
        let dir = tempfile::tempdir().unwrap();
        make_svn_dir(dir.path(), "Alpha");
        let missing = dir.path().join("missing");

        let outcomes = scan_all(&[dir.path().to_path_buf(), missing.clone()], &[]);
        assert_eq!(outcomes.len(), 2);
        assert!(matches!(outcomes[0], ScanOutcome::Ok { .. }));
        assert!(matches!(&outcomes[1], ScanOutcome::Error { parent, .. } if parent == &missing));
    }

    #[test]
    fn standalone_working_copy_folder_becomes_its_own_project() {
        let dir = tempfile::tempdir().unwrap();
        let single = make_svn_dir(dir.path(), "Single");

        match scan_standalone(&single) {
            ScanOutcome::Ok { parent, projects } => {
                assert_eq!(parent, single);
                assert_eq!(projects, vec![single]);
            }
            ScanOutcome::Error { message, .. } => panic!("unexpected error: {message}"),
        }
    }

    #[test]
    fn standalone_plain_folder_is_a_visible_error() {
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("Plain");
        fs::create_dir_all(&plain).unwrap();

        match scan_standalone(&plain) {
            ScanOutcome::Error { parent, message } => {
                assert_eq!(parent, plain);
                assert!(
                    message.contains("Not an SVN working copy"),
                    "message: {message}"
                );
            }
            ScanOutcome::Ok { .. } => panic!("plain folder must not become a project"),
        }
    }

    #[test]
    fn standalone_missing_folder_is_a_visible_error() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("gone");

        match scan_standalone(&missing) {
            ScanOutcome::Error { message, .. } => {
                assert!(message.contains("does not exist"), "message: {message}");
            }
            ScanOutcome::Ok { .. } => panic!("missing folder must be an error"),
        }
    }

    #[test]
    fn scan_all_includes_standalone_after_parents() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("parent");
        make_svn_dir(&parent, "Child");
        let single = make_svn_dir(dir.path(), "Single");

        let outcomes = scan_all(&[parent], std::slice::from_ref(&single));
        assert_eq!(outcomes.len(), 2);
        assert!(
            matches!(&outcomes[1], ScanOutcome::Ok { projects, .. } if *projects == vec![single])
        );
    }
}
