#![cfg(target_os = "linux")]

use std::{io::ErrorKind, process::Command, sync::Arc, time::Duration};

use struo_core::{persistent_worker::Process, ResourceLimits, ResourcePool, ResourceRequest};
use tokio::time::Instant;

#[tokio::test]
async fn one_process_serves_two_private_stages() {
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
    let resources = ResourceRequest::new(1, 4096);
    let permit = pool.acquire_required(resources.clone()).await.unwrap();
    let mut command = Command::new("python3");
    command.args(["-c", r"
import json, os, pathlib, sys
for _ in range(2):
    size = int.from_bytes(sys.stdin.buffer.read(4), 'big')
    request = json.loads(sys.stdin.buffer.read(size))
    pathlib.Path(request['root'], request['outputs'][0]).write_text(request['arguments'][0])
    response = json.dumps(dict(version=1, request_id=request['request_id'], exit_code=0, diagnostics=str(os.getpid()))).encode()
    sys.stdout.buffer.write(len(response).to_bytes(4, 'big') + response)
    sys.stdout.buffer.flush()
sys.stdin.buffer.read(1)
"]);
    let mut process = Process::spawn(&mut command, permit).unwrap();
    let mut pid = None;
    for value in ["first result", "second result"] {
        let stage = tempfile::tempdir().unwrap();
        std::fs::create_dir(stage.path().join("root")).unwrap();
        std::fs::create_dir(stage.path().join("scratch")).unwrap();
        let (next, reply, stage) = process
            .exchange(
                stage,
                ".",
                &[value],
                &[],
                &["out"],
                Instant::now() + Duration::from_secs(3),
            )
            .await
            .unwrap();
        process = next;
        assert_eq!(reply.exit_code, 0);
        assert_eq!(
            std::fs::read_to_string(stage.path().join("root/out")).unwrap(),
            value
        );
        assert_eq!(
            pid.get_or_insert(reply.diagnostics.clone()),
            &reply.diagnostics
        );
        assert!(futures::poll!(Box::pin(pool.acquire_required(resources.clone()))).is_pending());
    }
    process.retire().unwrap();
    assert!(!std::path::Path::new("/proc").join(pid.unwrap()).exists());
    assert!(futures::poll!(Box::pin(pool.acquire_required(resources))).is_ready());
}

#[test]
fn dropping_worker_after_runtime_shutdown_reaps_leader() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
    let (worker, pid) = runtime.block_on(async {
        let saved = tempfile::tempdir().unwrap();
        let mut command = Command::new("/bin/sh");
        command
            .args([
                "-c",
                "printf '%s' \"$$\" > \"$1/pid\"; exec sleep 600",
                "worker",
            ])
            .arg(saved.path());
        let permit = pool
            .acquire_required(ResourceRequest::new(1, 4096))
            .await
            .unwrap();
        let worker = Process::spawn(&mut command, permit).unwrap();
        let pid = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Ok(pid) = tokio::fs::read_to_string(saved.path().join("pid")).await {
                    if pid.parse::<u32>().is_ok() {
                        break pid;
                    }
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap();
        (worker, pid)
    });
    drop(runtime);
    assert!(std::path::Path::new("/proc").join(&pid).exists());
    drop(worker);
    assert!(!std::path::Path::new("/proc").join(pid).exists());
}

#[tokio::test]
async fn failed_exchange_reaps_before_returning_admission() {
    assert_failed_exchange(
        "printf '%s' \"$$\" > \"$1/pid\"; printf '\\000\\000\\000\\000'; exec sleep 600",
        ErrorKind::InvalidData,
    )
    .await;
}

#[tokio::test]
async fn partial_response_timeout_reaps_before_returning_admission() {
    assert_failed_exchange(
        "printf '\\000\\000\\000\\040{'; printf '%s' \"$$\" > \"$1/pid\"; exec sleep 600",
        ErrorKind::TimedOut,
    )
    .await;
}

async fn assert_failed_exchange(script: &str, expected: ErrorKind) {
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
    let permit = pool
        .acquire_required(ResourceRequest::new(1, 4096))
        .await
        .unwrap();
    let stage = tempfile::tempdir().unwrap();
    let path = stage.path().to_owned();
    let mut command = Command::new("/bin/sh");
    command.args(["-c", script, "worker"]);
    let saved = tempfile::tempdir().unwrap();
    command.arg(saved.path());
    let process = Process::spawn(&mut command, permit).unwrap();
    let result = process
        .exchange(
            stage,
            ".",
            &[],
            &[],
            &[],
            Instant::now() + Duration::from_secs(2),
        )
        .await;
    assert!(matches!(result, Err(error) if error.kind() == expected));
    let pid = std::fs::read_to_string(saved.path().join("pid")).unwrap();
    assert!(!std::path::Path::new("/proc").join(pid).exists());
    assert!(!path.exists());
    tokio::time::timeout(
        Duration::from_secs(1),
        pool.acquire_required(ResourceRequest::new(1, 4096)),
    )
    .await
    .unwrap()
    .unwrap();
}

#[tokio::test]
async fn cancelled_exchange_keeps_stage_and_admission_until_reap() {
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
    let permit = pool
        .acquire_required(ResourceRequest::new(1, 4096))
        .await
        .unwrap();
    let stage = tempfile::tempdir().unwrap();
    let path = stage.path().to_owned();
    let saved = tempfile::tempdir().unwrap();
    let mut command = Command::new("/bin/sh");
    command
        .args([
            "-c",
            "printf '%s' \"$$\" > \"$1/pid\"; exec sleep 600",
            "worker",
        ])
        .arg(saved.path());
    let process = Process::spawn(&mut command, permit).unwrap();
    let mut request = Box::pin(process.exchange(
        stage,
        ".",
        &[],
        &[],
        &[],
        Instant::now() + Duration::from_secs(30),
    ));
    assert!(futures::poll!(&mut request).is_pending());
    let pid = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Ok(pid) = tokio::fs::read_to_string(saved.path().join("pid")).await {
                if !pid.is_empty() {
                    break pid;
                }
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(futures::poll!(Box::pin(
        pool.acquire_required(ResourceRequest::new(1, 4096))
    ))
    .is_pending());
    drop(request);
    let _permit = tokio::time::timeout(
        Duration::from_secs(2),
        pool.acquire_required(ResourceRequest::new(1, 4096)),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(!std::path::Path::new("/proc").join(pid).exists());
    assert!(!path.exists());
}
