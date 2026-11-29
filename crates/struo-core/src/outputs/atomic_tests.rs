use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

use super::*;
use crate::directory_blob::digest_directory_blob;

async fn snapshot(root: &Path, cache: &CacheProvider) -> ActionResult {
    let outputs = capture_atomic_directories_admitted(
        &[WorkspacePath::try_from("source").unwrap()],
        root,
        cache,
        None,
    )
    .await
    .unwrap();
    ActionResult {
        exit_code: 0,
        stdout: None,
        stderr: None,
        outputs,
    }
}

#[tokio::test]
async fn atomic_matching_restores_an_empty_root_after_an_empty_subtree_is_injected() {
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let cache = CacheProvider::open_local(storage.path());
    let source = workspace.path().join("source");
    std::fs::create_dir(&source).unwrap();
    std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o755)).unwrap();
    let original = snapshot(workspace.path(), &cache).await;
    let legacy = digest_directory_blob(&source, OutputSymlinkMode::Preserve).unwrap();
    std::fs::create_dir(source.join("injected-empty")).unwrap();
    assert_eq!(
        digest_directory_blob(&source, OutputSymlinkMode::Preserve).unwrap(),
        legacy
    );
    assert!(!existing_output_matches_digest(
        &source,
        original.outputs["source"]
    ));
    let previous = std::fs::File::open(&source).unwrap();
    crate::materialize_outputs(&original, workspace.path(), &cache)
        .await
        .unwrap();
    assert_ne!(
        previous.metadata().unwrap().ino(),
        std::fs::metadata(&source).unwrap().ino()
    );
    assert!(std::fs::read_dir(&source).unwrap().next().is_none());
    assert!(existing_output_matches_digest(
        &source,
        original.outputs["source"]
    ));
}

#[tokio::test]
async fn atomic_matching_restores_normalized_root_and_nested_directory_modes() {
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let cache = CacheProvider::open_local(storage.path());
    let source = workspace.path().join("source");
    let nested = source.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    for path in [&source, &nested] {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::fs::write(nested.join("data"), b"preserved bytes").unwrap();
    let original = snapshot(workspace.path(), &cache).await;
    let legacy = digest_directory_blob(&source, OutputSymlinkMode::Preserve).unwrap();
    for changed in [&source, &nested] {
        std::fs::set_permissions(changed, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            digest_directory_blob(&source, OutputSymlinkMode::Preserve).unwrap(),
            legacy
        );
        assert!(!existing_output_matches_digest(
            &source,
            original.outputs["source"]
        ));
        let previous = std::fs::File::open(&source).unwrap();
        crate::materialize_outputs(&original, workspace.path(), &cache)
            .await
            .unwrap();
        assert_ne!(
            previous.metadata().unwrap().ino(),
            std::fs::metadata(&source).unwrap().ino()
        );
        for path in [&source, &nested] {
            assert_eq!(
                std::fs::metadata(path).unwrap().permissions().mode() & 0o7777,
                0o755
            );
        }
        assert_eq!(
            std::fs::read(nested.join("data")).unwrap(),
            b"preserved bytes"
        );
        assert!(existing_output_matches_digest(
            &source,
            original.outputs["source"]
        ));
    }
}

#[tokio::test]
async fn retained_atomic_outputs_reject_noncanonical_symlinked_roots() {
    let workspace = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let cache = CacheProvider::open_local(storage.path());
    let source = workspace.path().join("source");
    std::fs::create_dir(&source).unwrap();
    for path in [source.as_path(), external.path()] {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(path.join("sentinel"), b"external original").unwrap();
    }
    let original = snapshot(workspace.path(), &cache).await;
    std::fs::remove_dir_all(&source).unwrap();
    std::os::unix::fs::symlink(external.path(), &source).unwrap();
    let previous = std::fs::metadata(external.path()).unwrap().ino();
    for spelling in ["source/.", "source/"] {
        let mut aliased = original.clone();
        let digest = aliased.outputs.remove("source").unwrap();
        aliased.outputs.insert(spelling.to_string(), digest);
        let error = crate::materialize_outputs(&aliased, workspace.path(), &cache)
            .await
            .unwrap_err();
        assert!(
            error.to_string().contains("canonical"),
            "{spelling}: {error}"
        );
        assert_eq!(std::fs::metadata(external.path()).unwrap().ino(), previous);
        assert_eq!(
            std::fs::read(external.path().join("sentinel")).unwrap(),
            b"external original"
        );
        assert!(std::fs::symlink_metadata(&source)
            .unwrap()
            .file_type()
            .is_symlink());
    }
}

#[tokio::test]
async fn atomic_matching_restores_executable_files_with_injected_special_bits() {
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let cache = CacheProvider::open_local(storage.path());
    let source = workspace.path().join("source");
    std::fs::create_dir(&source).unwrap();
    std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o755)).unwrap();
    let tool = source.join("tool");
    std::fs::write(&tool, b"executable bytes").unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let original = snapshot(workspace.path(), &cache).await;
    let legacy = digest_directory_blob(&source, OutputSymlinkMode::Preserve).unwrap();
    for mode in [0o4755, 0o2755, 0o1755] {
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(mode)).unwrap();
        assert_eq!(
            std::fs::metadata(&tool).unwrap().permissions().mode() & 0o7777,
            mode
        );
        assert_eq!(
            digest_directory_blob(&source, OutputSymlinkMode::Preserve).unwrap(),
            legacy
        );
        assert!(!existing_output_matches_digest(
            &source,
            original.outputs["source"]
        ));
        assert!(capture_atomic_directories_admitted(
            &[WorkspacePath::try_from("source").unwrap()],
            workspace.path(),
            &cache,
            None,
        )
        .await
        .is_err());
        crate::materialize_outputs(&original, workspace.path(), &cache)
            .await
            .unwrap();
        assert_eq!(
            std::fs::metadata(&tool).unwrap().permissions().mode() & 0o7777,
            0o755
        );
        assert_eq!(std::fs::read(&tool).unwrap(), b"executable bytes");
        assert!(existing_output_matches_digest(
            &source,
            original.outputs["source"]
        ));
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn atomic_restore_does_not_open_external_symlink_targets() {
    use rustix::fs::inotify::{self, CreateFlags, WatchFlags};
    use std::io::Read as _;

    let workspace = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let cache = CacheProvider::open_local(storage.path());
    let source = workspace.path().join("source");
    std::fs::create_dir(&source).unwrap();
    std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(source.join("data"), b"original source").unwrap();
    let original = snapshot(workspace.path(), &cache).await;
    let external_file = external.path().join("host-data");
    std::fs::write(&external_file, b"host-only sentinel").unwrap();
    let descriptor = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC).unwrap();
    inotify::add_watch(
        &descriptor,
        &external_file,
        WatchFlags::OPEN | WatchFlags::ACCESS,
    )
    .unwrap();
    let mut events = std::fs::File::from(descriptor);
    for admitted in [false, true] {
        std::fs::remove_file(source.join("data")).unwrap();
        std::os::unix::fs::symlink(&external_file, source.join("data")).unwrap();
        if admitted {
            let pool = std::sync::Arc::new(crate::ResourcePool::new(crate::ResourceLimits::new(
                1,
                1024 * 1024 * 1024,
            )));
            let permit = pool.acquire(crate::ResourceRequest::default()).await;
            crate::with_resource_permit(
                permit,
                crate::materialize_outputs(&original, workspace.path(), &cache),
            )
            .await
            .unwrap();
        } else {
            crate::materialize_outputs(&original, workspace.path(), &cache)
                .await
                .unwrap();
        }
        let error = events.read(&mut [0_u8; 4096]).unwrap_err();
        assert_eq!(
            error.kind(),
            std::io::ErrorKind::WouldBlock,
            "external data was opened during restore"
        );
        assert_eq!(
            std::fs::read(source.join("data")).unwrap(),
            b"original source"
        );
    }
}
