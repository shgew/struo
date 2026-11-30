#![cfg(target_os = "linux")]

use std::{fs::File, io::ErrorKind, path::Path, process::Command, sync::Arc, time::Duration};

use struo_cas::{CacheProvider, Digest};
use struo_core::{
    persistent_worker::{IdleWorkers, OutputExclusion, Process},
    ExecutorResources, RemoteIoLimits, ResourceLimits, ResourcePool, ResourceRequest,
    WorkspacePath,
};
use tokio::time::Instant;

async fn lock_outputs(workspace: &Path, outputs: &[WorkspacePath]) -> OutputExclusion {
    OutputExclusion::acquire(
        workspace,
        outputs.to_vec(),
        Instant::now() + Duration::from_secs(2),
    )
    .await
    .unwrap()
}

fn checked_adapter() -> Command {
    let mut command = Command::new("python3");
    command.args(["-c", r"
import json, pathlib, sys
size = int.from_bytes(sys.stdin.buffer.read(4), 'big')
request = json.loads(sys.stdin.buffer.read(size))
root = pathlib.Path(request['scratch'])
mode = request['arguments'][0]
first = root / request['outputs'][0]
if mode == 'directory':
    first.mkdir()
    (first / 'new').write_bytes(b'first')
else:
    first.write_bytes(b'first')
if mode == 'changed-input':
    (pathlib.Path(request['root']) / 'input').write_bytes(b'modified')
(root / request['outputs'][1]).write_bytes(b'x' * 32 if mode == 'too-large' else b'second')
response = json.dumps(dict(version=1, request_id=request['request_id'], exit_code=int(mode == 'failed'), diagnostics='x' * 1024 if mode == 'large-reply' else '')).encode()
frame = len(response).to_bytes(4, 'big') + response
sys.stdout.buffer.write(frame + (frame if mode == 'duplicate' else b'\0' if mode == 'trailer' else b''))
sys.stdout.buffer.flush()
sys.stdin.buffer.read(1)
"]);
    command
}

#[tokio::test]
async fn checked_handoff_keeps_old_outputs_until_every_output_is_valid() {
    const ACTIVE: u64 = 1024 * 1024;
    const RESIDENT: u64 = 2 * ACTIVE;
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, ACTIVE + RESIDENT)));
    let resources =
        ExecutorResources::new(Arc::clone(&pool)).with_remote_io_limits(RemoteIoLimits {
            max_archive_bytes: 16,
            max_response_bytes: 512,
            max_staging_bytes: 64 * 1024,
            ..RemoteIoLimits::default()
        });
    let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let cache = CacheProvider::open_local(storage.path());
    let outputs = ["first", "second"].map(|path| WorkspacePath::try_from(path).unwrap());
    let input = workspace.path().join("input");
    std::fs::write(&input, b"original").unwrap();
    for output in &outputs {
        std::fs::write(output.resolve(workspace.path()), b"old").unwrap();
    }
    for mode in [
        "too-large",
        "failed",
        "changed-input",
        "duplicate",
        "trailer",
        "large-reply",
        "ok",
    ] {
        let expected = mode == "ok";
        let exclusion = lock_outputs(workspace.path(), &outputs).await;
        let request = ResourceRequest::new(1, ACTIVE);
        let worker = workers
            .start(&mut checked_adapter(), RESIDENT, request)
            .await
            .unwrap();
        let source = input.clone();
        let deadline = Instant::now() + Duration::from_secs(3);
        let result = tokio::time::timeout_at(
            deadline,
            worker.exchange_checked(
                ".",
                &[mode],
                &[],
                deadline,
                move |stage| std::fs::copy(source, stage.join("root/input")).map(|_| ()),
                move |stage| {
                    if std::fs::read(stage.join("root/input"))? == b"original" {
                        Ok(())
                    } else {
                        Err(std::io::Error::other("staged input changed"))
                    }
                },
                &resources,
                &cache,
                exclusion,
            ),
        )
        .await
        .expect("handoff must use the existing grant without waiting for RAM");
        match mode {
            "failed" => assert_eq!(result.unwrap().exit_code, 1),
            "changed-input" => assert!(
                matches!(result, Err(struo_core::Error::FileAction { ref source, .. }) if source.to_string() == "staged input changed"),
                "{result:?}"
            ),
            _ => assert_eq!(result.is_ok(), expected, "{mode}: {result:?}"),
        }
        assert_eq!(std::fs::read(&input).unwrap(), b"original");
        for output in &outputs {
            let want = if expected {
                output.as_str().as_bytes()
            } else {
                b"old"
            };
            assert_eq!(
                std::fs::read(output.resolve(workspace.path())).unwrap(),
                want
            );
        }
        assert!(futures::poll!(Box::pin(
            pool.acquire_required(ResourceRequest::new(1, ACTIVE + RESIDENT))
        ))
        .is_ready());
    }
    workers.shutdown().unwrap();
}

#[tokio::test]
async fn checked_handoff_rejects_expiry_under_the_restore_lock() {
    const MIB: u64 = 1024 * 1024;
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 3 * MIB)));
    let resources = ExecutorResources::new(Arc::clone(&pool));
    let workers = IdleWorkers::new(pool).unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let cache = CacheProvider::open_local(storage.path());
    let outputs = ["first", "second"].map(|path| WorkspacePath::try_from(path).unwrap());
    for output in &outputs {
        std::fs::write(output.resolve(workspace.path()), b"previous bytes").unwrap();
    }
    let exclusion = lock_outputs(workspace.path(), &outputs).await;
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(workspace.path().join(".struo/locks/output-restore.lock"))
        .unwrap();
    let mut lock = fd_lock::RwLock::new(file);
    let guard = lock.write().unwrap();
    let worker = workers
        .start(
            &mut checked_adapter(),
            2 * MIB,
            ResourceRequest::new(1, MIB),
        )
        .await
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    let (started, validated) = tokio::sync::oneshot::channel();
    let mut handoff = Box::pin(worker.exchange_checked(
        ".",
        &["ok"],
        &[],
        deadline,
        |_| Ok(()),
        move |_| {
            started.send(()).unwrap();
            Ok(())
        },
        &resources,
        &cache,
        exclusion,
    ));
    tokio::select! {
        result = &mut handoff => panic!("handoff did not reach validation: {result:?}"),
        value = validated => value.unwrap(),
    }
    let result = tokio::time::timeout_at(deadline + Duration::from_secs(1), handoff)
        .await
        .expect("expired handoff must return while the restore lock is held");
    drop(guard);
    assert!(
        matches!(&result, Err(struo_core::Error::FileAction { action: "install_remote_outputs", source, .. }) if source.kind() == ErrorKind::TimedOut),
        "{result:?}"
    );
    for output in &outputs {
        assert_eq!(
            std::fs::read(output.resolve(workspace.path())).unwrap(),
            b"previous bytes"
        );
    }
    workers.shutdown().unwrap();
}

#[tokio::test]
async fn cancelling_handoff_retains_stage_admission_and_output_exclusion_until_validation_stops() {
    const MIB: u64 = 1024 * 1024;
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 3 * MIB)));
    let resources = ExecutorResources::new(Arc::clone(&pool));
    let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let cache = CacheProvider::open_local(storage.path());
    let outputs = ["first", "second"].map(|path| WorkspacePath::try_from(path).unwrap());
    let exclusion = lock_outputs(workspace.path(), &outputs).await;
    let observer =
        File::open(&struo_core::action_output_lock_paths(workspace.path(), &outputs)[0].0).unwrap();
    let worker = workers
        .start(
            &mut checked_adapter(),
            2 * MIB,
            ResourceRequest::new(1, MIB),
        )
        .await
        .unwrap();
    let (started, active) = tokio::sync::oneshot::channel();
    let (finish, wait) = std::sync::mpsc::channel();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut exchange = Box::pin(worker.exchange_checked(
        ".",
        &["ok"],
        &[],
        deadline,
        |_| Ok(()),
        move |stage| {
            started.send(stage.to_owned()).unwrap();
            wait.recv_timeout(Duration::from_secs(3)).unwrap();
            assert_eq!(std::fs::read(stage.join("scratch/first"))?, b"first");
            Ok(())
        },
        &resources,
        &cache,
        exclusion,
    ));
    let stage = tokio::select! {
        result = &mut exchange => panic!("handoff finished before validation gate: {result:?}"),
        active = tokio::time::timeout_at(deadline, active) => active.unwrap().unwrap(),
    };
    drop(exchange);
    assert!(matches!(
        observer.try_lock(),
        Err(std::fs::TryLockError::WouldBlock)
    ));
    assert!(stage.is_dir());
    assert!(pool.try_reserve_memory(1).is_none());
    finish.send(()).unwrap();
    workers.shutdown().unwrap();
    assert!(!stage.exists());
    assert!(matches!(
        futures::poll!(Box::pin(
            pool.acquire_required(ResourceRequest::new(1, 3 * MIB))
        )),
        std::task::Poll::Ready(Ok(_))
    ));
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match observer.try_lock() {
                Ok(()) => break,
                Err(std::fs::TryLockError::WouldBlock) => {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
                Err(error) => panic!("reacquiring output lock: {error}"),
            }
        }
    })
    .await
    .expect("output exclusion must be released after cleanup");
    assert!(!workspace.path().join("first").exists());
}

#[test]
fn expired_queued_validation_releases_worker_before_the_blocking_thread_is_available() {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap()
        .block_on(async {
            const MIB: u64 = 1024 * 1024;
            let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 3 * MIB)));
            let resources = ExecutorResources::new(Arc::clone(&pool));
            let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
            let workspace = tempfile::tempdir().unwrap();
            let storage = tempfile::tempdir().unwrap();
            let cache = CacheProvider::open_local(storage.path());
            let outputs = ["first", "second"].map(|path| WorkspacePath::try_from(path).unwrap());
            let exclusion = lock_outputs(workspace.path(), &outputs).await;
            let worker = workers
                .start(&mut checked_adapter(), 2 * MIB, ResourceRequest::new(1, MIB))
                .await
                .unwrap();
            let (blocked, occupied) = tokio::sync::oneshot::channel();
            let (release, held) = std::sync::mpsc::channel();
            let runtime = tokio::runtime::Handle::current();
            let deadline = Instant::now() + Duration::from_secs(1);
            let mut exchange = Box::pin(worker.exchange_checked(
                ".", &["ok"], &[], deadline,
                move |_| {
                    runtime.spawn_blocking(move || {
                        blocked.send(()).unwrap();
                        let _ = held.recv_timeout(Duration::from_secs(5));
                    });
                    Ok(())
                },
                |_| panic!("expired queued validator must not run"),
                &resources, &cache, exclusion,
            ));
            tokio::select! {
                result = &mut exchange => panic!("handoff finished before blocking thread was occupied: {result:?}"),
                result = occupied => result.unwrap(),
            }
            let result = tokio::time::timeout_at(deadline + Duration::from_secs(1), exchange)
                .await
                .expect("handoff should expire with its validator still queued");
            assert!(matches!(result, Err(struo_core::Error::FileAction { ref source, .. }) if source.kind() == ErrorKind::TimedOut), "{result:?}");
            assert!(matches!(
                futures::poll!(Box::pin(pool.acquire_required(ResourceRequest::new(1, 3 * MIB)))),
                std::task::Poll::Ready(Ok(_))
            ));
            let next = lock_outputs(workspace.path(), &outputs).await;
            workers.shutdown().unwrap();
            release.send(()).unwrap();
            drop(next);
        });
}

#[tokio::test]
async fn failed_staging_cleanup_quarantines_the_worker_without_pinching_shutdown() {
    use std::os::unix::fs::PermissionsExt;

    const MIB: u64 = 1024 * 1024;
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 3 * MIB)));
    let resources = ExecutorResources::new(Arc::clone(&pool));
    let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let storage = tempfile::tempdir().unwrap();
    let cache = CacheProvider::open_local(storage.path());
    let outputs = ["first", "second"].map(|path| WorkspacePath::try_from(path).unwrap());
    let old_output = outputs[0].resolve(workspace.path());
    let protected = old_output.join("protected");
    std::fs::create_dir_all(&protected).unwrap();
    std::fs::write(protected.join("old"), b"old output").unwrap();
    std::fs::write(protected.join("probe"), b"permission probe").unwrap();
    std::fs::set_permissions(&protected, std::fs::Permissions::from_mode(0o555)).unwrap();
    if std::fs::remove_file(protected.join("probe")).is_ok() {
        return;
    }
    let exclusion = lock_outputs(workspace.path(), &outputs).await;
    let observer =
        File::open(&struo_core::action_output_lock_paths(workspace.path(), &outputs)[0].0).unwrap();
    let worker = workers
        .start(
            &mut checked_adapter(),
            2 * MIB,
            ResourceRequest::new(1, MIB),
        )
        .await
        .unwrap();
    let result = worker
        .exchange_checked(
            ".",
            &["directory"],
            &[],
            Instant::now() + Duration::from_secs(3),
            |_| Ok(()),
            |_| Ok(()),
            &resources,
            &cache,
            exclusion,
        )
        .await;
    assert!(
        matches!(&result, Err(struo_core::Error::FileAction { source, .. }) if source.kind() == ErrorKind::PermissionDenied),
        "{result:?}"
    );
    assert_eq!(std::fs::read(old_output.join("new")).unwrap(), b"first");
    let staged = std::fs::read_dir(workspace.path().join(".struo/tmp"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path()
        .join("backup/first/protected");
    assert_eq!(std::fs::read(staged.join("old")).unwrap(), b"old output");
    assert!(pool.try_reserve_memory(1).is_none());
    assert!(matches!(
        observer.try_lock(),
        Err(std::fs::TryLockError::WouldBlock)
    ));
    let (done, drained) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = done.send(workers.shutdown());
    });
    let result = tokio::time::timeout(Duration::from_secs(3), drained)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(result, Err(error) if error.kind() == ErrorKind::PermissionDenied));
    std::fs::set_permissions(staged, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[tokio::test]
async fn cold_worker_admits_the_sum_and_releases_only_request_capacity_at_park() {
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
    let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
    let key = Digest::from_bytes([5; 32]);
    let request = ResourceRequest::new(1, 1536).with_slot("compiler", 1);
    let mut command = Command::new("sleep");
    command.arg("600");
    assert!(matches!(
        workers.start(&mut command, 3072, request.clone()).await,
        Err(struo_core::Error::ResourceRequirementUnsatisfied {
            requested: 4608,
            ..
        })
    ));
    let process = workers
        .start(&mut command, 2560, request.clone())
        .await
        .unwrap();
    assert!(pool.try_reserve_memory(1).is_none());
    workers.park(key, process);
    let std::task::Poll::Ready(Ok(gate)) =
        futures::poll!(Box::pin(pool.acquire_required(request.clone())))
    else {
        panic!("parking must release the CPU, slot, and request memory");
    };
    assert!(workers.try_take(key, request.clone()).unwrap().is_none());
    drop(gate);
    let process = workers
        .try_take(key, request)
        .unwrap()
        .expect("warm miss must leave the same worker parked");
    assert!(pool.try_reserve_memory(1).is_none());
    process.retire().unwrap();
    assert!(futures::poll!(Box::pin(
        pool.acquire_required(ResourceRequest::new(1, 4096))
    ))
    .is_ready());
}

#[tokio::test]
async fn cancelled_cold_admission_returns_an_unobserved_combined_grant() {
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
    let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
    let request = ResourceRequest::new(1, 1536).with_slot("compiler", 1);
    let gate = pool.acquire_required(request.clone()).await.unwrap();
    let mut command = Command::new("sleep");
    command.arg("600");
    let mut cold = Box::pin(workers.start(&mut command, 2560, request));
    assert!(futures::poll!(&mut cold).is_pending());
    drop(gate);
    drop(cold);
    let full = ResourceRequest::new(1, 4096).with_slot("compiler", 1);
    assert!(matches!(
        futures::poll!(Box::pin(pool.acquire_required(full))),
        std::task::Poll::Ready(Ok(_))
    ));
}

#[tokio::test]
async fn warm_checkout_does_not_bypass_older_queued_cpu_claim() {
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(2, 8192)));
    let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
    let key = Digest::from_bytes([6; 32]);
    workers.park(key, resident_worker(&pool, &workers));
    let gate = pool
        .acquire_required(ResourceRequest::new(1, 128).with_slot("gate", 1))
        .await
        .unwrap();
    let mut older =
        Box::pin(pool.acquire_required(ResourceRequest::new(1, 128).with_slot("gate", 1)));
    assert!(futures::poll!(&mut older).is_pending());
    let warm = ResourceRequest::new(1, 128);
    assert!(workers.try_take(key, warm.clone()).unwrap().is_none());
    drop(older);
    assert!(workers.try_take(key, warm).unwrap().is_some());
    drop(gate);
}

#[tokio::test]
async fn worker_requires_an_exclusive_reservation() {
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
    let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
    let permit = pool.try_reserve_memory(2048).unwrap();
    let result = Process::spawn(Command::new("sleep").arg("600"), permit.clone(), &workers);
    assert!(matches!(result, Err(error) if error.kind() == ErrorKind::InvalidInput));
    let worker = Process::spawn(Command::new("sleep").arg("600"), permit, &workers).unwrap();
    worker.retire().unwrap();
}

#[tokio::test]
async fn busy_worker_is_not_parked_if_memory_pressure_is_already_waiting() {
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
    let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
    let key = Digest::from_bytes([1; 32]);
    let worker = resident_worker(&pool, &workers);
    workers.park(key, worker);
    let worker = workers
        .try_take(key, ResourceRequest::new(1, 1024))
        .unwrap()
        .unwrap();
    let mut action = Box::pin(pool.acquire_required(ResourceRequest::new(1, 4096)));
    assert!(futures::poll!(&mut action).is_pending());

    workers.park(key, worker);

    tokio::time::timeout(Duration::from_secs(2), action)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn parked_worker_leaves_cpu_available_and_is_evicted_for_memory() {
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
    let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
    let key = Digest::from_bytes([2; 32]);
    workers.park(key, resident_worker(&pool, &workers));
    assert!(workers
        .try_take(Digest::from_bytes([3; 32]), ResourceRequest::new(1, 1024))
        .unwrap()
        .is_none());
    let mut small = Box::pin(pool.acquire_required(ResourceRequest::new(1, 1024)));
    let std::task::Poll::Ready(Ok(small)) = futures::poll!(&mut small) else {
        panic!("idle worker blocked CPU-only contention");
    };
    assert!(!pool.has_queued_memory_pressure());
    drop(small);

    tokio::time::timeout(
        Duration::from_secs(2),
        pool.acquire_required(ResourceRequest::new(1, 4096)),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(workers
        .try_take(key, ResourceRequest::new(1, 1024))
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn shutdown_racing_memory_pressure_reaps_the_parked_child() {
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
    let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
    let saved = tempfile::tempdir().unwrap();
    let process = Process::spawn(
        Command::new("/bin/sh")
            .args([
                "-c",
                "printf '%s' \"$$\" > \"$1/pid\"; exec sleep 600",
                "worker",
            ])
            .arg(saved.path()),
        pool.try_reserve_memory(2048).unwrap(),
        &workers,
    )
    .unwrap();
    let pid = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Ok(pid) = std::fs::read_to_string(saved.path().join("pid")) {
                if pid.parse::<u32>().is_ok() {
                    break pid;
                }
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap();
    workers.park(Digest::from_bytes([4; 32]), process);
    let barrier = Arc::new(std::sync::Barrier::new(2));
    let shutdown = std::thread::spawn({
        let barrier = Arc::clone(&barrier);
        move || {
            barrier.wait();
            drop(workers);
        }
    });
    barrier.wait();
    tokio::time::timeout(
        Duration::from_secs(2),
        pool.acquire_required(ResourceRequest::new(1, 4096)),
    )
    .await
    .unwrap()
    .unwrap();
    shutdown.join().unwrap();
    assert!(!std::path::Path::new("/proc").join(pid).exists());
}

fn resident_worker(pool: &Arc<ResourcePool>, workers: &IdleWorkers) -> Process {
    Process::spawn(
        Command::new("sleep").arg("600"),
        pool.try_reserve_memory(2048).unwrap(),
        workers,
    )
    .unwrap()
}

#[tokio::test]
async fn one_process_serves_two_private_stages() {
    assert_private_stage_handoff(false).await;
}

#[tokio::test]
async fn handoff_reaps_an_adapter_still_waiting_for_work() {
    assert_private_stage_handoff(true).await;
}

async fn assert_private_stage_handoff(keep_alive: bool) {
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
    let resources = ResourceRequest::new(1, 4096);
    let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
    let mut command = Command::new("python3");
    command.args(["-c", r"
import json, os, pathlib, sys
for _ in range(2):
    size = int.from_bytes(sys.stdin.buffer.read(4), 'big')
    request = json.loads(sys.stdin.buffer.read(size))
    value = pathlib.Path(request['root'], request['inputs'][0]['path']).read_text()
    pathlib.Path(request['root'], request['outputs'][0]).write_text(value + request['arguments'][0])
    response = json.dumps(dict(version=1, request_id=request['request_id'], exit_code=0, diagnostics=str(os.getpid()))).encode()
    sys.stdout.buffer.write(len(response).to_bytes(4, 'big') + response)
    sys.stdout.buffer.flush()
if sys.argv[1] == 'true':
    sys.stdin.buffer.read(1)
"]).arg(keep_alive.to_string());
    let mut process = workers
        .start(&mut command, 2560, ResourceRequest::new(1, 1536))
        .await
        .unwrap();
    let mut pid = None;
    for (index, value) in ["first result", "second result"].into_iter().enumerate() {
        let digest = Digest::of_bytes(value.as_bytes()).to_string();
        let completed = process
            .exchange_staged(
                ".",
                &["!"],
                &[struo_core::persistent_worker::Input {
                    path: "input",
                    digest: &digest,
                }],
                &["out"],
                Instant::now() + Duration::from_secs(3),
                move |stage| std::fs::write(stage.join("root/input"), value),
            )
            .await
            .unwrap();
        let reply = completed.response();
        assert_eq!(reply.exit_code, 0);
        assert_eq!(
            std::fs::read_to_string(completed.stage().join("root/out")).unwrap(),
            format!("{value}!")
        );
        assert_eq!(
            pid.get_or_insert(reply.diagnostics.clone()),
            &reply.diagnostics
        );
        assert!(futures::poll!(Box::pin(pool.acquire_required(resources.clone()))).is_pending());
        let stage_path = completed.stage().to_owned();
        if index == 1 {
            let proc = std::path::Path::new("/proc").join(pid.unwrap());
            if keep_alive {
                let stat = std::fs::read_to_string(proc.join("stat")).unwrap();
                assert!(!stat.rsplit_once(") ").unwrap().1.starts_with("Z "));
            } else {
                tokio::time::timeout(Duration::from_secs(2), async {
                    loop {
                        if std::fs::read_to_string(proc.join("stat")).is_ok_and(|stat| {
                            stat.rsplit_once(") ")
                                .is_some_and(|(_, rest)| rest.starts_with("Z "))
                        }) {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(1)).await;
                    }
                })
                .await
                .unwrap();
            }
            let stopped = completed.stop().unwrap();
            assert!(!proc.exists());
            assert_eq!(
                std::fs::read_to_string(stopped.stage().join("root/out")).unwrap(),
                format!("{value}!")
            );
            assert!(
                futures::poll!(Box::pin(pool.acquire_required(ResourceRequest::new(1, 0))))
                    .is_pending()
            );
            assert!(pool.try_reserve_memory(1).is_none());
            drop(stopped);
            assert!(!stage_path.exists());
            assert!(futures::poll!(Box::pin(pool.acquire_required(resources))).is_ready());
            return;
        }
        process = completed.finish().unwrap();
        assert!(!stage_path.exists());
    }
}

#[test]
fn dropping_worker_after_runtime_shutdown_reaps_leader() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let pool = Arc::new(ResourcePool::new(ResourceLimits::new(1, 4096)));
    let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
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
        let worker = Process::spawn(&mut command, permit, &workers).unwrap();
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
    let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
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
    let process = Process::spawn(&mut command, permit, &workers).unwrap();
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
    let workers = IdleWorkers::new(Arc::clone(&pool)).unwrap();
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
    let process = workers
        .start(&mut command, 2560, ResourceRequest::new(1, 1536))
        .await
        .unwrap();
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
