use super::*;

fn context(limits: RemoteIoLimits) -> Git {
    Git::new(
        Arc::new(tempfile::tempdir().unwrap()),
        limits,
        CancellationToken::new(),
        None,
    )
}

fn fixture(mode: &str, marker: &Path) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "execute::git::process::tests::git_process_fixture",
            "--nocapture",
        ])
        .env("STRUO_GIT_PROCESS_FIXTURE", mode)
        .env("STRUO_GIT_PROCESS_MARKER", marker)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

#[cfg(unix)]
fn assert_reaped(marker: &Path) {
    let pid = sysinfo::Pid::from_u32(std::fs::read_to_string(marker).unwrap().parse().unwrap());
    let mut system = sysinfo::System::new().unwrap();
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[pid]),
        true,
        sysinfo::ProcessRefreshKind::nothing().without_tasks(),
    );
    assert!(
        system.process(pid).is_none(),
        "fixture process was not reaped"
    );
}

#[test]
fn git_process_fixture() {
    use std::io::Write as _;
    let Ok(mode) = std::env::var("STRUO_GIT_PROCESS_FIXTURE") else {
        return;
    };
    let marker = std::env::var_os("STRUO_GIT_PROCESS_MARKER").unwrap();
    std::fs::write(marker, std::process::id().to_string()).unwrap();
    match mode.as_str() {
        "stdout" => std::io::stdout()
            .write_all(&vec![b'x'; 1024 * 1024])
            .unwrap(),
        "stderr" => std::io::stderr()
            .write_all(&vec![b'x'; 1024 * 1024])
            .unwrap(),
        "secret" => {
            eprintln!("Bearer fixture-secret-not-for-diagnostics");
            std::process::exit(1);
        }
        "stall" => loop {
            std::thread::sleep(Duration::from_millis(10));
        },
        _ => panic!("unknown fixture mode"),
    }
}

#[tokio::test]
async fn git_stream_capture_is_bounded_and_errors_do_not_expose_stderr() {
    let git = context(RemoteIoLimits::default());
    for mode in ["stdout", "stderr", "secret"] {
        let marker = git.scratch.path().join(mode);
        let mut output = Vec::new();
        let error = git
            .run_command(fixture(mode, &marker), &mut output, 4096)
            .await
            .unwrap_err();
        assert!(!error.to_string().contains("fixture-secret"));
        assert!(output.len() <= 4096);
    }
}

#[tokio::test]
async fn git_deadline_kills_and_reaps_a_stalled_process() {
    let git = context(RemoteIoLimits {
        artifact_download_timeout: Duration::from_secs(5),
        ..RemoteIoLimits::default()
    });
    let marker = git.scratch.path().join("pid");
    let mut output = Vec::new();
    let error = git
        .run_command(fixture("stall", &marker), &mut output, 4096)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("deadline"), "{error}");
    #[cfg(unix)]
    assert_reaped(&marker);
}

#[tokio::test]
async fn git_cancellation_reaps_before_releasing_resource_admission() {
    use crate::{Executor, ExecutorResources, ResourceLimits, ResourcePool, ResourceRequest};
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 512 * 1024 * 1024)));
    let resources = ExecutorResources::new(Arc::clone(&pool));
    let lease = resources
        .acquire(Executor::Local, &ResourceRequest::default())
        .await;
    let scratch = Arc::new(tempfile::tempdir().unwrap());
    let marker = scratch.path().join("pid");
    let token = CancellationToken::new();
    let git = Git::new(
        Arc::clone(&scratch),
        RemoteIoLimits::default(),
        token.clone(),
        Some(lease),
    );
    let command = fixture("stall", &marker);
    let task = tokio::spawn(async move {
        let mut output = Vec::new();
        git.run_command(command, &mut output, 4096).await
    });
    tokio::time::timeout(Duration::from_secs(10), async {
        while !std::fs::read_to_string(&marker).is_ok_and(|value| value.parse::<u32>().is_ok()) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let waiting = pool.acquire(ResourceRequest::default());
    tokio::pin!(waiting);
    assert!(
        tokio::time::timeout(Duration::from_millis(25), &mut waiting)
            .await
            .is_err()
    );
    token.cancel();
    assert!(task
        .await
        .unwrap()
        .unwrap_err()
        .to_string()
        .contains("cancelled"));
    let _next = tokio::time::timeout(Duration::from_secs(5), waiting)
        .await
        .unwrap();
    #[cfg(unix)]
    assert_reaped(&marker);
}

#[tokio::test]
async fn git_ignores_home_credentials_and_configuration() {
    let git = context(RemoteIoLimits::default());
    std::fs::write(git.scratch.path().join(".gitconfig"), "[credential]\n helper = !untrusted-helper\n[http]\n extraHeader = Bearer fixture-secret\n[url \"ext::untrusted-helper\"]\n insteadOf = https://example.test/\n").unwrap();
    std::fs::write(
        git.scratch.path().join(".netrc"),
        "machine example.test login fixture password fixture-secret",
    )
    .unwrap();
    let repository = git.scratch.path().join("repository");
    std::fs::create_dir(&repository).unwrap();
    let output = git
        .capture(
            &repository,
            &["config", "--list", "--show-origin"],
            64 * 1024,
        )
        .await
        .unwrap();
    let output = String::from_utf8(output).unwrap();
    assert!(!output.contains("fixture-secret"));
    assert!(!output.contains("untrusted-helper"));
    let command = git.command(&repository);
    let environment = command
        .as_std()
        .get_envs()
        .collect::<std::collections::BTreeMap<_, _>>();
    assert!(!environment.contains_key(std::ffi::OsStr::new("GIT_ASKPASS")));
    assert!(!environment.contains_key(std::ffi::OsStr::new("SSH_AUTH_SOCK")));
    assert!(!environment.contains_key(std::ffi::OsStr::new("GIT_CONFIG_COUNT")));
}

#[test]
fn git_staging_bytes_are_bounded() {
    let git = context(RemoteIoLimits::default());
    std::fs::write(git.scratch.path().join("pack"), [0_u8; 4096]).unwrap();
    assert!(staged_size(
        git.scratch.path(),
        RemoteIoLimits {
            max_staging_bytes: 1024,
            ..RemoteIoLimits::default()
        }
    )
    .is_err());
}
