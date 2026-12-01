use super::*;
use crate::{
    ActionResult, CacheProvider, Digest, HttpCacheAuth, HttpCacheRemote, RemoteAccess, RemoteStore,
};

#[tokio::test]
async fn batch_availability_preserves_order_and_rechecks_eviction() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::start(root.path(), 1024 * 1024).await;
    let remote = Arc::new(
        HttpCacheRemote::new(
            &format!("http://{}", server.address),
            None,
            HttpCacheAuth::Bearer("test-secret".into()),
        )
        .unwrap(),
    );
    let writer_root = tempfile::tempdir().unwrap();
    let writer = CacheProvider::remote(writer_root.path(), remote.clone(), RemoteAccess::ReadWrite);
    let short = writer.put_blob(b"short").await.unwrap();
    let long = writer.put_blob(b"longer output").await.unwrap();
    let missing = Digest::of_bytes(b"missing");
    let keys = [missing, long, short, long].map(|digest| crate::remote::blob_key(&digest));
    assert_eq!(
        remote.head_many(&keys).await.unwrap(),
        [None, Some(13), Some(5), Some(13)]
    );
    assert_eq!(
        remote
            .head_many(&keys.iter().cycle().take(80).cloned().collect::<Vec<_>>())
            .await
            .unwrap(),
        [None, Some(13), Some(5), Some(13)].repeat(20)
    );
    let action = Digest::of_bytes(b"action");
    let result = ActionResult {
        exit_code: 0,
        stdout: Some(short),
        stderr: Some(short),
        outputs: [("out".to_owned(), long)].into(),
    };
    writer.put_action_result(&action, &result).await.unwrap();
    let fresh = tempfile::tempdir().unwrap();
    let reader = CacheProvider::remote(fresh.path(), remote.clone(), RemoteAccess::ReadOnly);
    assert!(reader
        .lookup_action_result(&action)
        .await
        .unwrap()
        .is_some());
    // A successful earlier check must not become a positive existence memo.
    std::fs::remove_file(root.path().join(format!("v1.cas.{}", long.to_hex()))).unwrap();
    assert_eq!(
        remote.head_many(&keys).await.unwrap(),
        [None, None, Some(5), None]
    );
    let fresh = tempfile::tempdir().unwrap();
    let reader = CacheProvider::remote(fresh.path(), remote, RemoteAccess::ReadOnly);
    assert!(reader
        .lookup_action_result(&action)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn batch_headers_are_bounded_authenticated_and_validated() {
    let root = tempfile::tempdir().unwrap();
    let server = Server::start(root.path(), 1024 * 1024).await;
    let wire_key = &key(1)[1..];
    let client = reqwest::Client::new();
    let url = format!("http://{}{}", server.address, key(1));
    for (keys, status) in [
        (
            vec![wire_key; crate::remote::MAX_HEAD_BATCH_KEYS].join(","),
            200,
        ),
        (
            vec![wire_key; crate::remote::MAX_HEAD_BATCH_KEYS + 1].join(","),
            400,
        ),
        ("../secret".into(), 400),
        (format!("{wire_key},"), 400),
        (String::new(), 400),
    ] {
        let response = client
            .head(&url)
            .bearer_auth("test-secret")
            .header("x-struo-head-keys", keys)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), status);
        if status == 200 {
            assert_eq!(
                response.headers()["x-struo-head-sizes"]
                    .to_str()
                    .unwrap()
                    .split(',')
                    .count(),
                crate::remote::MAX_HEAD_BATCH_KEYS
            );
            assert_eq!(response.headers()["cache-control"], "no-store");
        }
    }
    for (method, auth, status) in [
        ("HEAD", "Bearer wrong", 401),
        ("GET", AUTH, 400),
        ("PUT", AUTH, 400),
    ] {
        let response = server
            .raw(
                method,
                &key(1),
                auth,
                &format!("Content-Length: 0\r\nX-Struo-Head-Keys: {wire_key}\r\n"),
                b"",
            )
            .await;
        assert_eq!(response.status, status);
    }
    let response = server
        .raw(
            "HEAD",
            &key(1),
            AUTH,
            &format!("X-Struo-Head-Keys: {wire_key}\r\nX-Struo-Head-Keys: {wire_key}\r\n"),
            b"",
        )
        .await;
    assert_eq!(response.status, 400);
}
