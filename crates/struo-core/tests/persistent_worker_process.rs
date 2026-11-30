#![cfg(target_os = "linux")]

use std::{io::ErrorKind, process::Command, sync::Arc, time::Duration};

use struo_cas::Digest;
use struo_core::{
    persistent_worker::{IdleWorkers, Process},
    ResourceLimits, ResourcePool, ResourceRequest,
};
use tokio::time::Instant;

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
