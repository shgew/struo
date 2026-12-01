use super::*;

fn candidate(value: i32) -> ActionResult {
    ActionResult {
        exit_code: value,
        stdout: Some(Digest::of_bytes(b"unavailable content")),
        stderr: None,
        outputs: std::collections::BTreeMap::default(),
    }
}

#[tokio::test]
async fn retained_result_wins_even_without_referenced_blobs() {
    let root = tempfile::tempdir().unwrap();
    let cas = Cas::open(root.path());
    let key = Digest::of_bytes(b"observation");
    assert_eq!(
        cas.establish_action_result(&key, &candidate(1))
            .await
            .unwrap(),
        candidate(1)
    );
    assert_eq!(
        Cas::open(root.path())
            .establish_action_result(&key, &candidate(2))
            .await
            .unwrap(),
        candidate(1)
    );
    assert_eq!(
        cas.get_action_result(&key).await.unwrap(),
        Some(candidate(1))
    );
}

#[tokio::test]
async fn corrupt_retained_result_is_not_replaced() {
    let root = tempfile::tempdir().unwrap();
    let cas = Cas::open(root.path());
    let key = Digest::of_bytes(b"observation");
    let path = cas.action_path(&key);
    fs::create_dir_all(path.parent().unwrap()).await.unwrap();
    fs::write(&path, b"broken").await.unwrap();
    assert!(matches!(
        cas.establish_action_result(&key, &candidate(2)).await,
        Err(Error::Corrupt(..))
    ));
    assert_eq!(fs::read(path).await.unwrap(), b"broken");
}

#[test]
fn establishment_child() {
    let Some(root) = std::env::var_os("STRUO_CAS_ESTABLISHMENT_CHILD") else {
        return;
    };
    let value: i32 = std::env::var("STRUO_CAS_ESTABLISHMENT_VALUE")
        .unwrap()
        .parse()
        .unwrap();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let cas = Cas::open(&root);
            let winner = cas
                .establish_action_result(&Digest::of_bytes(b"observation"), &candidate(value))
                .await
                .unwrap();
            fs::write(
                Path::new(&root).join(format!("winner-{value}")),
                serde_json::to_vec(&winner).unwrap(),
            )
            .await
            .unwrap();
        });
}

#[test]
fn independent_processes_establish_the_same_winner() {
    let root = tempfile::tempdir().unwrap();
    let children: Vec<_> = (0..4)
        .map(|value| {
            std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "store::establishment_tests::establishment_child",
                    "--nocapture",
                ])
                .env("STRUO_CAS_ESTABLISHMENT_CHILD", root.path())
                .env("STRUO_CAS_ESTABLISHMENT_VALUE", value.to_string())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    let winner = std::fs::read(root.path().join("winner-0")).unwrap();
    for value in 1..4 {
        assert_eq!(
            std::fs::read(root.path().join(format!("winner-{value}"))).unwrap(),
            winner
        );
    }
}
