use prism_ipc::protocol::{IpcCommand, IpcRequest, IpcResponse, PROTOCOL_VERSION};
use prism_ipc::{NamedPipeClient, NamedPipeServer};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn protocol_roundtrip_and_version_guard() {
    let req = IpcRequest::new(42, IpcCommand::PauseWallpaper);
    let encoded = req.encode_line().unwrap();
    let decoded = IpcRequest::decode_line(std::str::from_utf8(&encoded).unwrap()).unwrap();
    assert_eq!(decoded, req);

    let bad_ver = format!(
        r#"{{"version":{},"id":1,"command":{{"cmd":"ping"}}}}"#,
        PROTOCOL_VERSION + 9
    );
    assert!(IpcRequest::decode_line(&bad_ver).is_err());
    assert!(IpcRequest::decode_line("not json").is_err());
}

#[test]
fn named_pipe_client_server_roundtrip() {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let pipe = format!(r"\\.\pipe\PRISM.Test.{ts}");
    let srv_pipe = pipe.clone();

    let handle = std::thread::spawn(move || {
        let srv = NamedPipeServer::new(srv_pipe);
        srv.serve_loop(|req| match req.command {
            IpcCommand::Ping => (IpcResponse::ok(req.id, None), false),
            IpcCommand::Shutdown => (IpcResponse::ok(req.id, None), true),
            _ => (IpcResponse::err(req.id, "unexpected"), false),
        })
        .unwrap();
    });

    let client = NamedPipeClient::new(&pipe, 2000);
    let r1 = client.send(&IpcRequest::new(1, IpcCommand::Ping)).unwrap();
    assert!(r1.ok);
    let r2 = client
        .send(&IpcRequest::new(2, IpcCommand::Shutdown))
        .unwrap();
    assert!(r2.ok);
    handle.join().unwrap();
}
