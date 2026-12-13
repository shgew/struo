use std::time::Duration;

use tempfile::TempDir;

use super::*;

fn provider(name: &str, executor: &str) -> RemoteExecution {
    let mut remote = RemoteExecution::provider(name);
    remote.executor = Some(executor.into());
    remote
}

struct Fixture {
    root: TempDir,
    cache: Cache,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let cache = Cache::local(root.path().join("cas"));
        Self { root, cache }
    }

    fn compute(&self, pool: impl IntoIterator<Item = RemoteExecution>) -> Compute {
        Compute::new(pool).with_state_root(self.root.path().join("state"))
    }

    async fn uppercase(&self, text: &str) -> RemoteAction {
        let source = self.root.path().join("src");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("input.txt"), text).unwrap();
        RemoteAction::new([
            "/bin/sh",
            "-c",
            "mkdir -p out && tr a-z A-Z < src/input.txt > out/result.txt",
        ])
        .env("PATH", "/usr/bin:/bin")
        .input("src", self.cache.put_tree(&source).await.unwrap())
        .output("out/result.txt")
    }

    async fn output(&self, run: &Run) -> String {
        let restored = self
            .root
            .path()
            .join("restored")
            .join(run.action_digest.to_string());
        let file = restored.join("result.txt");
        self.cache
            .get_tree(run.result.outputs["out/result.txt"], &file)
            .await
            .unwrap();
        let left: Vec<_> = std::fs::read_dir(&restored)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, ["result.txt"], "restoring left files behind");
        std::fs::read_to_string(file).unwrap()
    }
}

#[tokio::test]
async fn runs_from_input_digests_then_reuses_the_cached_result() {
    let fixture = Fixture::new();
    let compute = fixture.compute([provider("here", "local")]);

    let first = compute
        .run(&fixture.cache, fixture.uppercase("hello\n").await)
        .await
        .unwrap();
    let second = compute
        .run(&fixture.cache, fixture.uppercase("hello\n").await)
        .await
        .unwrap();
    let changed = compute
        .run(&fixture.cache, fixture.uppercase("other\n").await)
        .await
        .unwrap();

    assert_eq!(first.result.exit_code, 0);
    assert_eq!(fixture.output(&first).await, "HELLO\n");
    assert_eq!(first.placement, "here");
    assert!(!first.cached);
    assert!(second.cached, "an unchanged action ran again");
    assert_eq!(second.action_digest, first.action_digest);
    assert!(!changed.cached, "a changed input reused the old result");
    assert_eq!(fixture.output(&changed).await, "OTHER\n");
}

#[tokio::test]
async fn skips_providers_whose_limits_are_too_small() {
    let fixture = Fixture::new();
    let action = fixture
        .uppercase("hello\n")
        .await
        .timeout(Duration::from_mins(20));

    let mut tuist = provider("ci", "tuist");
    tuist.environment = Some("sha-0123456".into());
    let misconfigured = provider("broken", "tuist");
    let placed = fixture
        .compute([tuist.clone(), misconfigured, provider("here", "local")])
        .run(&fixture.cache, action.clone())
        .await
        .unwrap();
    let refused = fixture
        .compute([tuist])
        .run(&fixture.cache, action)
        .await
        .unwrap_err();

    assert_eq!(placed.placement, "here");
    let Error::Unplaceable { rejections } = refused else {
        panic!("expected no placement, got {refused}");
    };
    assert_eq!(rejections.len(), 1);
    assert_eq!(rejections[0].0, "ci");
    assert!(rejections[0].1.contains("timeout"), "{}", rejections[0].1);
}

#[tokio::test]
async fn places_a_platform_request_only_on_a_provider_that_runs_it() {
    let fixture = Fixture::new();
    let host = Platform::host();
    let other = Platform::new(
        "linux",
        if host.arch == "riscv64" {
            "s390x"
        } else {
            "riscv64"
        },
    );
    let mut tuist = provider("ci", "tuist");
    tuist.environment = Some("sha-0123456".into());
    let compute = fixture.compute([provider("here", "local"), tuist]);

    let native = compute
        .run(
            &fixture.cache,
            fixture.uppercase("hello\n").await.platform(host.clone()),
        )
        .await
        .unwrap();
    let unplatformed = compute
        .run(&fixture.cache, fixture.uppercase("hello\n").await)
        .await
        .unwrap();
    let refused = compute
        .run(
            &fixture.cache,
            fixture.uppercase("hello\n").await.platform(other),
        )
        .await
        .unwrap_err();

    assert_eq!(native.placement, "here");
    assert_eq!(fixture.output(&native).await, "HELLO\n");
    assert_ne!(
        unplatformed.action_digest, native.action_digest,
        "a platform request shared a key with an unplatformed action"
    );
    let Error::Unplaceable { rejections } = refused else {
        panic!("expected no placement, got {refused}");
    };
    assert_eq!(rejections.len(), 2, "{rejections:?}");
    assert!(rejections
        .iter()
        .all(|(_, reason)| reason.contains("riscv64") || reason.contains("s390x")));
}

#[tokio::test]
async fn uncached_runs_neither_read_nor_write_the_cache() {
    let fixture = Fixture::new();
    let compute = fixture.compute([provider("here", "local")]);

    let off = compute
        .run(
            &fixture.cache,
            fixture
                .uppercase("hello\n")
                .await
                .cache_policy(CachePolicy::Off),
        )
        .await
        .unwrap();
    let after = compute
        .run(&fixture.cache, fixture.uppercase("hello\n").await)
        .await
        .unwrap();
    let off_again = compute
        .run(
            &fixture.cache,
            fixture
                .uppercase("hello\n")
                .await
                .cache_policy(CachePolicy::Off),
        )
        .await
        .unwrap();

    assert!(!off.cached);
    assert!(!after.cached, "an uncached run stored its result");
    assert!(!off_again.cached, "an uncached run read a stored result");
    assert_eq!(fixture.output(&off_again).await, "HELLO\n");
}

#[tokio::test]
async fn reruns_a_cached_action_whose_output_was_evicted() {
    let fixture = Fixture::new();
    let compute = fixture.compute([provider("here", "local")]);
    let first = compute
        .run(&fixture.cache, fixture.uppercase("hello\n").await)
        .await
        .unwrap();

    let hex = first.result.outputs["out/result.txt"].to_hex();
    let (prefix, rest) = hex.split_at(2);
    let evicted = walk(&fixture.root.path().join("cas"))
        .into_iter()
        .filter(|path| {
            path.file_name().is_some_and(|name| name == rest)
                && path
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|parent| parent == prefix)
        })
        .map(|path| std::fs::remove_file(path).unwrap())
        .count();
    assert_eq!(evicted, 1, "output blob not found in the store");

    let second = compute
        .run(&fixture.cache, fixture.uppercase("hello\n").await)
        .await
        .unwrap();
    assert!(!second.cached, "returned a result whose output is gone");
    assert_eq!(fixture.output(&second).await, "HELLO\n");
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|entry| {
            let path = entry.path();
            if path.is_dir() {
                walk(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

#[tokio::test]
async fn never_places_a_sized_request_on_a_provider_of_unknown_size() {
    let fixture = Fixture::new();
    let host_cpus = shared_resources().host().limits().cpu_slots;
    let compute = fixture.compute([provider("sandbox", "e2b"), provider("here", "local")]);

    let small = compute
        .run(&fixture.cache, fixture.uppercase("hello\n").await.cpus(2))
        .await;
    let refused = compute
        .run(
            &fixture.cache,
            fixture.uppercase("hello\n").await.cpus(host_cpus + 1),
        )
        .await
        .unwrap_err();

    if host_cpus >= 2 {
        assert_eq!(small.unwrap().placement, "here");
    }
    let Error::Unplaceable { rejections } = refused else {
        panic!("expected no placement, got {refused}");
    };
    assert_eq!(rejections.len(), 2, "{rejections:?}");
    assert!(rejections[0].1.contains("not declared"), "{rejections:?}");
    assert!(
        rejections[1].1.contains(&format!("at most {host_cpus}")),
        "{rejections:?}"
    );
}

#[tokio::test]
async fn write_only_runs_again_and_refreshes_the_cache() {
    let fixture = Fixture::new();
    let compute = fixture.compute([provider("here", "local")]);
    let write_only = |action: RemoteAction| action.cache_policy(CachePolicy::WriteOnly);

    let first = compute
        .run(
            &fixture.cache,
            write_only(fixture.uppercase("hello\n").await),
        )
        .await
        .unwrap();
    let again = compute
        .run(
            &fixture.cache,
            write_only(fixture.uppercase("hello\n").await),
        )
        .await
        .unwrap();
    let read = compute
        .run(&fixture.cache, fixture.uppercase("hello\n").await)
        .await
        .unwrap();

    assert!(!first.cached);
    assert!(!again.cached, "write-only read the cache");
    assert!(read.cached, "write-only did not store its result");
    assert_eq!(fixture.output(&read).await, "HELLO\n");
}

#[tokio::test]
async fn removes_scratch_left_by_old_runs_and_keeps_recent_ones() {
    let fixture = Fixture::new();
    let scratch = fixture.root.path().join("state").join("scratch");
    let old = scratch.join("old");
    let recent = scratch.join("recent");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(&recent).unwrap();
    std::fs::File::open(&old)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - Duration::from_hours(48))
        .unwrap();

    fixture
        .compute([provider("here", "local")])
        .run(&fixture.cache, fixture.uppercase("hello\n").await)
        .await
        .unwrap();

    assert!(!old.exists(), "a day-old scratch directory was kept");
    assert!(recent.exists(), "a scratch directory in use was removed");
}
