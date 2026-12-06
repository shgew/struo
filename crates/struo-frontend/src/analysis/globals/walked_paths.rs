use std::path::{Path, PathBuf};

/// Where the entries of one directory walk resolve to on disk.
///
/// A walk that follows no links only descends real directories, so an entry
/// that is not itself a link resolves to its path below wherever the walk
/// root resolves. The root is resolved once instead of every entry walking
/// its whole path through the filesystem.
pub(super) struct WalkedPaths<'a> {
    root: &'a Path,
    resolved_root: Option<PathBuf>,
}

impl<'a> WalkedPaths<'a> {
    pub(super) fn below(root: &'a Path) -> Self {
        Self {
            root,
            resolved_root: None,
        }
    }

    /// What `std::fs::canonicalize(path)` returns for an entry the walk
    /// yielded, where `is_link` says whether the entry is a symlink.
    pub(super) fn resolve(&mut self, path: &Path, is_link: bool) -> std::io::Result<PathBuf> {
        let below_root = path
            .strip_prefix(self.root)
            .ok()
            .filter(|relative| !is_link && !relative.as_os_str().is_empty());
        let Some(relative) = below_root else {
            return std::fs::canonicalize(path);
        };
        if self.resolved_root.is_none() {
            self.resolved_root = Some(std::fs::canonicalize(self.root)?);
        }
        Ok(self
            .resolved_root
            .as_ref()
            .expect("the walk root was just resolved")
            .join(relative))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn walked_entries_resolve_as_the_filesystem_resolves_them() {
        let temp = tempfile::tempdir().unwrap();
        let real = temp.path().join("real");
        std::fs::create_dir_all(real.join("nested/deeper")).unwrap();
        std::fs::write(real.join("nested/deeper/file.txt"), "x").unwrap();
        std::fs::write(real.join("target.txt"), "x").unwrap();
        std::os::unix::fs::symlink("../target.txt", real.join("nested/link.txt")).unwrap();
        std::os::unix::fs::symlink("missing", real.join("nested/dangling")).unwrap();
        // The walk root is reached through a link, and so is every entry.
        let root = temp.path().join("alias");
        std::os::unix::fs::symlink("real", &root).unwrap();

        let mut walked = WalkedPaths::below(&root);
        let mut resolved = 0;
        for entry in walkdir::WalkDir::new(&root).follow_links(false) {
            let entry = entry.unwrap();
            let is_link = entry.path_is_symlink();
            let expected = std::fs::canonicalize(entry.path());
            let actual = walked.resolve(entry.path(), is_link);
            assert_eq!(
                actual.as_ref().ok(),
                expected.as_ref().ok(),
                "{}",
                entry.path().display()
            );
            assert_eq!(
                actual.err().map(|error| error.kind()),
                expected.err().map(|error| error.kind())
            );
            resolved += 1;
        }
        // The root, two directories, two files, and two links.
        assert_eq!(resolved, 7);
        assert!(walked
            .resolve(&root.join("nested/link.txt"), true)
            .unwrap()
            .ends_with("real/target.txt"));
    }
}
