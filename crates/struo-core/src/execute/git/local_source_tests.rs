use super::*;

#[derive(Clone, Copy, Debug)]
enum Storage {
    Alternates,
    ObjectsLink,
    InfoLink,
    PackLink,
    ObjectFileLinks,
}

const STORAGE_FORMS: [Storage; 5] = [
    Storage::Alternates,
    Storage::ObjectsLink,
    Storage::InfoLink,
    Storage::PackLink,
    Storage::ObjectFileLinks,
];

fn redirect_storage(objects: &Path, origin: &Path, backing: &Path, storage: Storage) {
    match storage {
        Storage::Alternates => {}
        Storage::ObjectsLink => {
            std::fs::remove_dir_all(objects).unwrap();
            std::os::unix::fs::symlink(backing.join("objects"), objects).unwrap();
        }
        Storage::InfoLink => {
            let indirect = origin.join("indirect-object-info");
            std::fs::rename(objects.join("info"), &indirect).unwrap();
            std::os::unix::fs::symlink(indirect, objects.join("info")).unwrap();
        }
        Storage::PackLink => {
            std::fs::remove_file(objects.join("info/alternates")).unwrap();
            std::fs::remove_dir(objects.join("pack")).unwrap();
            std::os::unix::fs::symlink(backing.join("objects/pack"), objects.join("pack")).unwrap();
        }
        Storage::ObjectFileLinks => {
            std::fs::remove_file(objects.join("info/alternates")).unwrap();
            for entry in std::fs::read_dir(backing.join("objects/pack")).unwrap() {
                let entry = entry.unwrap();
                std::os::unix::fs::symlink(
                    entry.path(),
                    objects.join("pack").join(entry.file_name()),
                )
                .unwrap();
            }
        }
    }
}

async fn shared_source_is_preserved(cached: bool, bare: bool, storage_kind: Storage) {
    let seed = tempfile::tempdir().unwrap();
    let revision = repository(seed.path());
    let origin = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let runner = Runner::new(
        Cas::open(storage.path()),
        workspace.path(),
        RunOpts::default(),
    );
    let requested = action(origin.path(), &revision);
    let backing = workspace.path().join("out/source");
    if cached {
        git(
            seed.path(),
            &[
                "clone",
                "--quiet",
                "--no-local",
                seed.path().to_str().unwrap(),
                origin.path().to_str().unwrap(),
            ],
        );
        runner.run(&requested).await.unwrap();
        std::fs::remove_dir_all(&backing).unwrap();
        std::fs::remove_dir_all(origin.path()).unwrap();
    }
    std::fs::create_dir_all(backing.parent().unwrap()).unwrap();
    git(
        seed.path(),
        &[
            "clone",
            "--quiet",
            "--bare",
            "--no-local",
            seed.path().to_str().unwrap(),
            backing.to_str().unwrap(),
        ],
    );
    let mut arguments = vec!["clone", "--quiet", "--shared"];
    if bare {
        arguments.push("--bare");
    }
    arguments.extend([backing.to_str().unwrap(), origin.path().to_str().unwrap()]);
    git(seed.path(), &arguments);
    let metadata = if bare {
        origin.path().to_path_buf()
    } else {
        origin.path().join(".git")
    };
    let objects = metadata.join("objects");
    assert!(objects.join("info/alternates").is_file());
    redirect_storage(&objects, origin.path(), &backing, storage_kind);
    git(origin.path(), &["fsck", "--strict"]);
    git(&backing, &["fsck", "--strict"]);
    let head = std::fs::read(backing.join("HEAD")).unwrap();
    let error = runner.run(&requested).await.unwrap_err();
    assert!(
        error.to_string().contains("local Git"),
        "{bare}/{cached}/{storage_kind:?}: {error}"
    );
    assert_eq!(std::fs::read(backing.join("HEAD")).unwrap(), head);
    assert_eq!(git(origin.path(), &["rev-parse", "HEAD"]), revision);
    assert_eq!(git(&backing, &["rev-parse", "HEAD"]), revision);
    git(origin.path(), &["fsck", "--strict"]);
    git(&backing, &["fsck", "--strict"]);
}

#[tokio::test]
async fn git_acquire_rejects_shared_local_stores_without_destroying_origin_or_backing() {
    for bare in [false, true] {
        for storage in STORAGE_FORMS {
            shared_source_is_preserved(false, bare, storage).await;
        }
    }
}

#[tokio::test]
async fn git_acquire_cached_restore_rejects_shared_local_stores_preserving_both_repositories() {
    for bare in [false, true] {
        for storage in STORAGE_FORMS {
            shared_source_is_preserved(true, bare, storage).await;
        }
    }
}
