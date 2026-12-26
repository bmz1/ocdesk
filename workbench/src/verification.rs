use super::*;
use opencode_kit::model::{Message, Part};
use std::sync::{Arc, mpsc};
use std::time::Duration;

fn connect(base: String) -> (Workbench, mpsc::Receiver<()>) {
    let (tx, rx) = mpsc::channel();
    let wake: rune::Waker = Arc::new(move || {
        let _ = tx.send(());
    });
    let mut host = workbench();
    host.setup(wake, true, Some(base));
    (host, rx)
}

fn step(host: &mut Workbench, rx: &mpsc::Receiver<()>) {
    rx.recv_timeout(Duration::from_secs(15)).unwrap();
    let live = host.live.as_mut().unwrap();
    assert!(live.poll(&mut host.talk));
    println!("state {}", live.status);
}

#[test]
#[ignore = "run via dev/m3-protocol-test.py with --workbench"]
fn live_history() {
    let original: Vec<serde_json::Value> = serde_json::from_slice(
        &std::fs::read(std::env::var("WORKBENCH_EXPECTED").unwrap()).unwrap(),
    )
    .unwrap();
    let (mut host, rx) = connect(std::env::var("WORKBENCH_SERVER").unwrap());
    for _ in 0..3 {
        step(&mut host, &rx);
    }
    assert_eq!(host.live.as_ref().unwrap().version, "2.2.6");
    let talk = host.talk.as_ref().unwrap();
    let ids: Vec<_> = talk.messages.iter().map(Message::id).collect();
    assert_eq!(
        ids,
        original
            .iter()
            .map(|m| m["id"].as_str().unwrap())
            .collect::<Vec<_>>()
    );
    let tool = original
        .iter()
        .flat_map(|m| m["content"].as_array().into_iter().flatten())
        .find(|p| p["type"] == "tool")
        .unwrap();
    let parsed = talk
        .messages
        .iter()
        .find_map(|m| match m {
            Message::Assistant(a) => a.parts.iter().find_map(|p| match p {
                Part::Tool(t) => Some(t),
                _ => None,
            }),
            _ => None,
        })
        .unwrap();
    assert_eq!(parsed.id.as_ref(), tool["id"].as_str().unwrap());
    let output = parsed.payload.output(&parsed.status).unwrap();
    assert!(output.contains("hello-from-bash"));
    assert_eq!(
        Some(output.as_ref()),
        tool.pointer("/state/content/0/text")
            .and_then(|v| v.as_str())
    );
    println!("{} ordered messages, tool ID and output matched", ids.len());
    let mut rt = rune::Runtime::new(host, render, (1080., 720.), rune::Env::new(true, 1.));
    for frame in 0..10 {
        rt.frame(frame as f64 / 60.);
    }
    rt.pointer_down(275., 60.);
    rt.pointer_move(1020., 600.);
    rt.pointer_up(1020., 600.);
    assert!(rt.selected_text().is_some_and(|s| s.contains("tool:bash")));
}

use connection::Failure;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

fn request(listener: &TcpListener, path: &str) -> TcpStream {
    receive(listener, "GET", path)
}
fn receive(listener: &TcpListener, method: &str, path: &str) -> TcpStream {
    listener.set_nonblocking(true).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let stream = loop {
        match listener.accept() {
            Ok((socket, _)) => break socket,
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    && std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(2))
            }
            Err(e) => panic!("missing fixture request for {path}: {e}"),
        }
    };
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut input = BufReader::new(&stream);
    let mut line = String::new();
    input.read_line(&mut line).unwrap();
    assert!(
        line.starts_with(&format!("{method} {path} ")),
        "unexpected route"
    );
    loop {
        line.clear();
        if input.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
            break;
        }
    }
    stream
}
fn reply(mut stream: TcpStream, status: u16, body: serde_json::Value) {
    let body = body.to_string();
    write!(stream,"HTTP/1.1 {status} Response\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
}

fn snapshot_tail(listener: &TcpListener, id: &str) {
    reply(
        request(listener, "/api/session/active"),
        200,
        json!({"data":{}}),
    );
    let m = json!({"providerID":"mock","id":"a"});
    reply(
        request(listener, &format!("/api/session/{id}")),
        200,
        json!({"data":{"id":id,"location":{"directory":"/a"},"model":m}}),
    );
    reply(
        request(
            listener,
            "/api/model?location%5Bdirectory%5D=%2F%61&types=chat",
        ),
        200,
        json!({"data":[m]}),
    );
    for kind in ["permission", "inbox"] {
        reply(
            request(listener, &format!("/api/session/{id}/{kind}")),
            200,
            json!({"data":[]}),
        );
    }
}
#[test]
fn delayed_project_and_same_session_reselection() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (mut host, rx) = connect(format!("http://{}", listener.local_addr().unwrap()));
    reply(
        request(&listener, "/api/info"),
        200,
        json!({"version":"2.2.6"}),
    );
    step(&mut host, &rx);
    reply(
        request(&listener, "/api/project"),
        200,
        json!([{"id":"a","name":"Alpha"},{"id":"b","name":"Beta"},{"id":"c","name":"Empty"}]),
    );
    reply(
        request(
            &listener,
            "/api/session?limit=100&parentID=null&archived=false&order=desc",
        ),
        200,
        json!({"data":[{"projectID":"a","id":"ses_a","title":"Shared"}],"cursor":{"next":"+"}}),
    );
    reply(
        request(&listener, "/api/session?limit=100&cursor=%2B"),
        200,
        json!({"data":[{"projectID":"b","id":"ses_b","title":"Shared"}]}),
    );
    step(&mut host, &rx);
    let a = "/api/session/ses_a/message?limit=100&order=asc";
    let b = "/api/session/ses_b/message?limit=100&order=asc";
    let delayed = request(&listener, a);
    host.select(Some(("b", None)));
    let history = |id: &str| json!({"data":[{"id":id,"type":"user","text":"fixture"}]});
    reply(request(&listener, b), 200, history("msg_b"));
    snapshot_tail(&listener, "ses_b");
    step(&mut host, &rx);
    assert_eq!(host.active_session_id(), Some("ses_b"));
    reply(delayed, 200, history("msg_old"));
    snapshot_tail(&listener, "ses_a");
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(!host.live.as_mut().unwrap().poll(&mut host.talk));
    assert_eq!(host.talk.as_ref().unwrap().messages[0].id(), "msg_b");

    host.select(Some(("a", None)));
    let old = request(&listener, a);
    host.select(Some(("c", None)));
    assert_eq!(host.live.as_ref().unwrap().status, "No sessions");
    assert!(host.talk.is_none());
    host.select(Some(("a", None)));
    reply(request(&listener, a), 200, history("msg_new"));
    snapshot_tail(&listener, "ses_a");
    step(&mut host, &rx);
    reply(old, 401, json!({}));
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(!host.live.as_mut().unwrap().poll(&mut host.talk));
    assert_eq!(host.talk.as_ref().unwrap().messages[0].id(), "msg_new");
}

#[test]
fn connection_failures_and_retry() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (mut host, rx) = connect(format!("http://{}", listener.local_addr().unwrap()));
    for (status, expected) in [(401, Failure::Unauthorized), (200, Failure::Incompatible)] {
        reply(
            request(&listener, "/api/info"),
            status,
            json!({"version":"1.0.0"}),
        );
        step(&mut host, &rx);
        assert_eq!(host.live.as_ref().unwrap().status, expected.label());
        host.select(None);
    }
    reply(
        request(&listener, "/api/info"),
        200,
        json!({"version":"2.2.6"}),
    );
    step(&mut host, &rx);
    reply(request(&listener, "/api/project"), 200, json!([]));
    reply(
        request(
            &listener,
            "/api/session?limit=100&parentID=null&archived=false&order=desc",
        ),
        200,
        json!({"data":[]}),
    );
    step(&mut host, &rx);
    assert_eq!(host.live.as_ref().unwrap().status, "No projects");
    drop(listener);
    host.select(None);
    step(&mut host, &rx);
    assert_eq!(host.live.as_ref().unwrap().status, Failure::Offline.label());
}

#[test]
fn reject_non_loopback_and_embedded_credentials() {
    for url in [
        "http://192.0.2.1:4096",
        "http://user@127.0.0.1:1234",
        "http://127.0.0.1:1234/path",
    ] {
        assert!(matches!(
            connection::Server::connect(url),
            Err(Failure::InvalidAddress)
        ));
    }
}

mod m4;
mod m6;
mod streaming;

#[test]
fn rejected_switch_never_submits_on_the_old_model() {
    for (code, failure) in [
        (401, Failure::Unauthorized),
        (403, Failure::Denied),
        (429, Failure::RateLimited),
        (503, Failure::Unavailable),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (mut host, rx) = connect(format!("http://{}", listener.local_addr().unwrap()));
        reply(
            request(&listener, "/api/info"),
            200,
            json!({"version":"2.2.6"}),
        );
        step(&mut host, &rx);
        reply(
            request(&listener, "/api/project"),
            200,
            json!([{"id":"a","name":"Alpha"}]),
        );
        reply(
            request(
                &listener,
                "/api/session?limit=100&parentID=null&archived=false&order=desc",
            ),
            200,
            json!({"data":[{"projectID":"a","id":"ses_a"}]}),
        );
        step(&mut host, &rx);
        let snapshot = || {
            reply(
                request(&listener, "/api/session/ses_a/message?limit=100&order=asc"),
                200,
                json!({"data":[]}),
            );
            snapshot_tail(&listener, "ses_a");
        };
        snapshot();
        step(&mut host, &rx);
        let live = host.live.as_mut().unwrap();
        live.online = true;
        let wanted = models::Model {
            provider: "mock".into(),
            id: "removed".into(),
        };
        live.turns
            .get_mut("ses_a")
            .unwrap()
            .catalog
            .choices
            .push(wanted.clone());
        live.select_model(wanted);
        assert!(!live.send("blocked while changing".into()));
        reply(
            receive(&listener, "POST", "/api/session/ses_a/model"),
            code,
            json!({"error":"private diagnostic"}),
        );
        step(&mut host, &rx);
        snapshot();
        step(&mut host, &rx);
        let live = host.live.as_mut().unwrap();
        assert_eq!(live.turn().unwrap().model_error, Some(failure.label()));
        assert!(!live.send("must not fall back".into()));
        assert!(listener.accept().is_err());
    }
}
