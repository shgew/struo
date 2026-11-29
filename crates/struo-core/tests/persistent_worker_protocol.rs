use std::io::ErrorKind;

use struo_core::persistent_worker::{read_response, write_request, Connection, Input, Request};
use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt};

#[tokio::test]
async fn cancelled_exchange_cannot_reuse_connection() {
    let (client, mut adapter) = duplex(4096);
    let mut connection = Connection::new(client);
    let req = Request {
        root: "/stage",
        cwd: ".",
        scratch: "/scratch",
        arguments: &[],
        inputs: &[],
        outputs: &[],
    };
    {
        let exchange = connection.exchange(&req);
        tokio::pin!(exchange);
        assert!(futures::poll!(&mut exchange).is_pending());
        let size = adapter.read_u32().await.unwrap();
        let mut request = vec![0; size as usize];
        adapter.read_exact(&mut request).await.unwrap();
        adapter.write_u32(40).await.unwrap();
        adapter.write_all(b"{").await.unwrap();
        assert!(futures::poll!(&mut exchange).is_pending());
    }
    assert_eq!(
        futures::poll!(Box::pin(adapter.read_u8())).map(|result| result.unwrap_err().kind()),
        std::task::Poll::Ready(ErrorKind::UnexpectedEof)
    );
    assert_eq!(
        connection.exchange(&req).await.unwrap_err().kind(),
        ErrorKind::BrokenPipe
    );
}

#[tokio::test]
async fn cancelled_partial_write_closes_connection() {
    let (client, mut adapter) = duplex(5);
    let mut connection = Connection::new(client);
    let req = Request {
        root: "/stage",
        cwd: ".",
        scratch: "/scratch",
        arguments: &[],
        inputs: &[],
        outputs: &[],
    };
    assert!(futures::poll!(Box::pin(connection.exchange(&req))).is_pending());
    assert!(adapter.read_u32().await.unwrap() > 1);
    assert_eq!(adapter.read_u8().await.unwrap(), b'{');
    assert_eq!(
        futures::poll!(Box::pin(adapter.read_u8())).map(|result| result.unwrap_err().kind()),
        std::task::Poll::Ready(ErrorKind::UnexpectedEof)
    );
    assert_eq!(
        connection.exchange(&req).await.unwrap_err().kind(),
        ErrorKind::BrokenPipe
    );
}

#[tokio::test]
async fn reuses_channel_but_does_not_reuse_request_ids() {
    let (client, mut adapter) = duplex(4096);
    let mut connection = Connection::new(client);
    let serve = async {
        for (id, root, reply_id, status) in
            [(1, "/one", 1, 7), (2, "/two", 2, 0), (3, "/three", 2, 0)]
        {
            let size = adapter.read_u32().await.unwrap();
            let mut bytes = vec![0; size as usize];
            adapter.read_exact(&mut bytes).await.unwrap();
            let frame: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(frame["request_id"], id);
            assert_eq!(frame["root"], root);
            let response = format!(
                r#"{{"version":1,"request_id":{reply_id},"exit_code":{status},"diagnostics":""}}"#
            );
            adapter
                .write_u32(response.len().try_into().unwrap())
                .await
                .unwrap();
            adapter.write_all(response.as_bytes()).await.unwrap();
        }
        assert_eq!(
            adapter.read_u8().await.unwrap_err().kind(),
            ErrorKind::UnexpectedEof
        );
    };
    let compile = async {
        let mut req = Request {
            root: "/one",
            cwd: ".",
            scratch: "/scratch",
            arguments: &[],
            inputs: &[],
            outputs: &[],
        };
        assert_eq!(connection.exchange(&req).await.unwrap().exit_code, 7);
        req.root = "/two";
        assert_eq!(connection.exchange(&req).await.unwrap().exit_code, 0);
        req.root = "/three";
        assert_eq!(
            connection.exchange(&req).await.unwrap_err().kind(),
            ErrorKind::InvalidData
        );
        assert_eq!(
            connection.exchange(&req).await.unwrap_err().kind(),
            ErrorKind::BrokenPipe
        );
    };
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        tokio::join!(serve, compile);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn sends_workspace_view_with_a_version_and_id() {
    let (mut client, mut adapter) = duplex(4096);
    write_request(
        &mut client,
        19.try_into().unwrap(),
        &Request {
            root: "/stage/request-19",
            cwd: "lib",
            scratch: "/stage/request-19-scratch",
            arguments: &["@options"],
            inputs: &[Input {
                path: "lib/options",
                digest: "opaque-digest",
            }],
            outputs: &["lib/result"],
        },
    )
    .await
    .unwrap();
    let size = adapter.read_u32().await.unwrap();
    let mut frame = vec![0; size as usize];
    adapter.read_exact(&mut frame).await.unwrap();
    let actual: serde_json::Value = serde_json::from_slice(&frame).unwrap();
    assert_eq!(
        actual,
        serde_json::json!({
            "version": 1, "request_id": 19, "root": "/stage/request-19", "cwd": "lib",
            "scratch": "/stage/request-19-scratch", "arguments": ["@options"],
            "inputs": [{"path": "lib/options", "digest": "opaque-digest"}],
            "outputs": ["lib/result"]
        })
    );
}

#[tokio::test]
async fn oversized_request_does_not_write_a_partial_frame() {
    let (mut client, mut adapter) = duplex(4);
    let argument = "\n".repeat(5 * 1024 * 1024);
    let arguments = [argument.as_str()];
    let request = Request {
        root: "/stage/request-19",
        cwd: "lib",
        scratch: "/stage/request-19-scratch",
        arguments: &arguments,
        inputs: &[],
        outputs: &[],
    };
    let error = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        write_request(&mut client, 19.try_into().unwrap(), &request),
    )
    .await
    .expect("request must be rejected before writing")
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidInput);
    drop(client);
    assert_eq!(
        adapter.read_u8().await.unwrap_err().kind(),
        ErrorKind::UnexpectedEof
    );
}

#[tokio::test]
async fn receives_tool_failure_then_a_distinct_success() {
    let (mut client, mut adapter) = duplex(256);
    for frame in [
        br#"{"version":1,"request_id":17,"exit_code":7,"diagnostics":"failed"}"#.as_slice(),
        br#"{"version":1,"request_id":18,"exit_code":0,"diagnostics":""}"#,
    ] {
        adapter
            .write_u32(frame.len().try_into().unwrap())
            .await
            .unwrap();
        adapter.write_all(frame).await.unwrap();
    }
    let first = read_response(&mut client, 17.try_into().unwrap())
        .await
        .unwrap();
    assert_eq!(first.exit_code, 7);
    assert_eq!(first.diagnostics, "failed");
    let second = read_response(&mut client, 18.try_into().unwrap())
        .await
        .unwrap();
    assert_eq!(second.exit_code, 0);
}

#[tokio::test]
async fn rejects_oversize_before_waiting_for_payload() {
    let (mut client, mut adapter) = duplex(4);
    adapter.write_u32(u32::MAX).await.unwrap();
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(1),
        read_response(&mut client, 17.try_into().unwrap()),
    )
    .await
    .expect("oversized prefix must not wait for its payload");
    assert_eq!(result.unwrap_err().kind(), ErrorKind::InvalidData);
}

#[tokio::test]
async fn rejects_stale_ids_bad_versions_and_malformed_frames() {
    for (frame, extra, expected) in [
        (br#"[1,17,0,""]"#.as_slice(), 0, ErrorKind::InvalidData),
        (
            br#"{"version":1,"request_id":16,"exit_code":0,"diagnostics":""}"#.as_slice(),
            0,
            ErrorKind::InvalidData,
        ),
        (
            br#"{"version":2,"request_id":17,"exit_code":0,"diagnostics":""}"#,
            0,
            ErrorKind::InvalidData,
        ),
        (
            br#"{"version":1,"request_id":17,"exit_code":0,"diagnostics":""}"#,
            1,
            ErrorKind::UnexpectedEof,
        ),
    ] {
        let (mut client, mut adapter) = duplex(256);
        adapter
            .write_u32(u32::try_from(frame.len()).unwrap() + extra)
            .await
            .unwrap();
        adapter.write_all(frame).await.unwrap();
        drop(adapter);
        assert_eq!(
            read_response(&mut client, 17.try_into().unwrap())
                .await
                .unwrap_err()
                .kind(),
            expected
        );
    }
}
