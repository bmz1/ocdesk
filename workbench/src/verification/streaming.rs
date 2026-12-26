use super::*;
use crate::{connection::Server, turn::Phase};
use std::path::PathBuf;

fn work() -> PathBuf {
    std::env::var("WORKBENCH_M2").unwrap().into()
}
fn wait(host: &mut Workbench, label: &str, done: impl Fn(&Sessions, &Option<Transcript>) -> bool) {
    let until = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        host.update();
        let live = host.live.as_ref().unwrap();
        if done(live, &host.talk) {
            println!("verified {label}");
            return;
        }
        assert!(
            std::time::Instant::now() < until,
            "timeout {label}, online {}, {}, phase {:?}",
            live.online,
            live.status,
            live.turn().map(|t| &t.phase)
        );
        std::thread::sleep(Duration::from_millis(15));
    }
}
fn open() -> Workbench {
    let (mut host, _) = connect(std::env::var("WORKBENCH_SERVER").unwrap());
    wait(&mut host, "connected", |l, t| {
        l.online && t.is_some() && l.status == "Connected"
    });
    host
}
fn answer(t: &Transcript) -> String {
    t.messages
        .iter()
        .filter_map(|m| {
            if let Message::Assistant(a) = m {
                Some(a)
            } else {
                None
            }
        })
        .flat_map(|a| a.parts.iter())
        .filter_map(|p| {
            if let Part::Text { text } = p {
                Some(text.as_cow())
            } else {
                None
            }
        })
        .collect()
}
fn compare(host: &Workbench) {
    let t = host.talk.as_ref().unwrap();
    let (server, _) = Server::connect(&std::env::var("WORKBENCH_SERVER").unwrap()).unwrap();
    let original = server.history(&t.session).unwrap();
    assert!(
        t.messages
            .iter()
            .map(Message::id)
            .eq(original.messages.iter().map(Message::id))
    );
    assert!(answer(t) == answer(&original));
    println!(
        "matched {} ordered messages and {} bytes of answer",
        t.messages.len(),
        answer(t).len()
    );
}

#[test]
#[ignore = "run via dev/m3-protocol-test.py --workbench --stream"]
fn live_turns() {
    let mut host = open();
    let prior = host.active_session_id().unwrap().to_owned();
    let project = host.live.as_ref().unwrap().project().to_owned();
    host.live.as_mut().unwrap().create();
    wait(&mut host, "created", |l, t| {
        l.session() != prior && t.is_some()
    });
    let sid = host.active_session_id().unwrap().to_owned();
    let live = host.live.as_mut().unwrap();
    let catalog = &live.turn().unwrap().catalog;
    assert_eq!(catalog.available().unwrap().id, "mock-1");
    assert!(catalog.choices.iter().all(|m| m.provider == "mock"));
    let alias = catalog
        .choices
        .iter()
        .find(|m| m.id == "fixture-chat")
        .unwrap()
        .clone();
    live.select_model(alias.clone());
    wait(&mut host, "session model changed", |l, _| {
        let turn = l.turn().unwrap();
        !turn.switching && l.status == "Connected" && turn.catalog.available() == Some(&alias)
    });
    use session_view::composer::ComposerHost;
    let mut rt = rune::Runtime::new(host, render, (1080., 720.), rune::Env::new(true, 1.));
    for frame in 0..10 {
        rt.frame(frame as f64 / 60.);
    }
    for y in (560..700).step_by(10) {
        rt.pointer_down(570., y as f32);
        rt.pointer_up(570., y as f32);
        rt.frame(y as f64 / 600.);
        if rt.state.composer_edit().focused {
            break;
        }
    }
    assert!(rt.state.composer_edit().focused);
    let enter = |shift| rune::KeyEvent {
        key: Key::Enter,
        mods: rune::Mods {
            shift,
            ..Default::default()
        },
    };
    rt.ime(rune::Ime::Preedit("か".into(), Some((0, 3)), vec![]));
    rt.frame(1.0 / 60.);
    assert!(rt.state.composer_edit().is_composing());
    rt.key(enter(false));
    rt.frame(1.0 / 60.);
    assert_eq!(
        rt.state.live.as_ref().unwrap().turn().unwrap().phase,
        Phase::Idle
    );
    rt.ime(rune::Ime::Commit("slow".into()));
    rt.frame(1.0 / 60.);
    rt.key(enter(true));
    rt.frame(1.0 / 60.);
    assert!(rt.state.composer_edit().text.contains('\n'));
    rt.ime(rune::Ime::Commit("interrupt".into()));
    rt.frame(1.0 / 60.);
    rt.key(enter(false));
    rt.frame(1.0 / 60.);
    assert_eq!(
        rt.state.live.as_ref().unwrap().turn().unwrap().phase,
        Phase::Sending
    );
    let mut host = std::mem::replace(&mut rt.state, workbench());
    wait(&mut host, "partial text", |l, t| {
        l.turn().unwrap().phase == Phase::Running && !answer(t.as_ref().unwrap()).is_empty()
    });
    host.live.as_mut().unwrap().stop();
    assert_eq!(
        host.live.as_ref().unwrap().turn().unwrap().phase,
        Phase::Stopping
    );
    wait(&mut host, "stopped", |l, _| {
        l.turn().unwrap().phase == Phase::Stopped && l.status == "Connected"
    });
    compare(&host);
    host.select(Some((&project, Some(&prior))));
    wait(&mut host, "other session", |_, t| {
        t.as_ref().is_some_and(|t| t.session == prior)
    });
    compare(&host);
    assert_eq!(
        host.live
            .as_ref()
            .unwrap()
            .turn()
            .unwrap()
            .catalog
            .available()
            .unwrap()
            .id,
        "mock-1"
    );
    host.select(Some((&project, Some(&sid))));
    wait(&mut host, "returned", |_, t| t.is_some());
    assert_eq!(
        host.live
            .as_ref()
            .unwrap()
            .turn()
            .unwrap()
            .catalog
            .available(),
        Some(&alias)
    );
    let before = answer(host.talk.as_ref().unwrap()).len();
    assert!(host.live.as_mut().unwrap().send("slow reconnect".into()));
    wait(&mut host, "second stream", |_, t| {
        answer(t.as_ref().unwrap()).len() > before
    });
    std::fs::write(work().join("cut-stream"), "").unwrap();
    wait(&mut host, "stream disconnected", |l, _| !l.online);
    wait(&mut host, "stream recovered", |l, _| {
        l.online && l.status == "Connected"
    });
    wait(&mut host, "completed", |l, _| {
        l.turn().unwrap().phase == Phase::Completed && l.status == "Connected"
    });
    compare(&host);
    assert_eq!(
        host.talk
            .as_ref()
            .unwrap()
            .messages
            .iter()
            .filter(|m| matches!(m, Message::User { .. }))
            .count(),
        2
    );
    std::fs::write(work().join("session-id"), sid).unwrap();
}

#[test]
#[ignore = "second process in M2 check"]
fn live_restart() {
    let host = open();
    let sid = std::fs::read_to_string(work().join("session-id")).unwrap();
    assert_eq!(host.active_session_id(), Some(sid.as_str()));
    compare(&host);
    let mut rt = rune::Runtime::new(host, render, (1080., 720.), rune::Env::new(true, 1.));
    for frame in 0..10 {
        rt.frame(frame as f64 / 60.);
    }
}

#[test]
#[ignore = "run via dev/m3-protocol-test.py --workbench --stream"]
fn live_inference_errors() {
    let mut host = open();
    let model = host
        .live
        .as_ref()
        .unwrap()
        .turn()
        .unwrap()
        .catalog
        .available()
        .cloned()
        .unwrap();
    assert_eq!(model.id, "fixture-chat");
    for (prompt, expected, retries) in [
        (
            "simulate:401",
            "Authentication expired · Sign in through OpenCode",
            false,
        ),
        ("simulate:403", "Model unavailable · Check access", false),
        ("simulate:429", "Rate limited · Try again later", true),
        ("simulate:503", "Inference service unavailable", true),
    ] {
        let prior = host.live.as_ref().unwrap().session().to_owned();
        host.live.as_mut().unwrap().create();
        wait(&mut host, "error session created", |l, t| {
            l.session() != prior && t.is_some()
        });
        host.live.as_mut().unwrap().select_model(model.clone());
        wait(&mut host, "error session model ready", |l, _| {
            l.turn().is_some_and(|t| {
                !t.switching && l.status == "Connected" && t.catalog.available() == Some(&model)
            })
        });
        assert!(host.live.as_mut().unwrap().send(prompt.into()));
        let want_phase = if retries {
            Phase::Running
        } else {
            Phase::Failed
        };
        wait(&mut host, prompt, |l, _| {
            l.turn()
                .is_some_and(|t| t.phase == want_phase && t.model_error == Some(expected))
        });
        let turn = host.live.as_ref().unwrap().turn().unwrap();
        assert_eq!(turn.catalog.available(), Some(&model));
        assert!(!turn.model_error.unwrap().contains("private"));
        if retries {
            host.live.as_mut().unwrap().stop();
            wait(&mut host, "retry stopped", |l, _| {
                l.turn().is_some_and(|t| t.phase == Phase::Stopped)
            });
        }
    }
}

use crate::connection::Snapshot;
use crate::stream::{Event, Projection};
use crate::turn::Turn;

fn event(kind: &str) -> Event {
    Event {
        kind: format!("session.{kind}"),
        data: json!({"sessionID":SESSION,"projectID":"alpha","assistantMessageID":"msg_live","ordinal":0,"delta":"new ","text":"new text"}),
    }
}

#[test]
fn delta_during_snapshot_then_gap_and_final_text() {
    let mut p = Projection::default();
    let mut talk = None;
    p.begin();
    for kind in ["step.started", "text.started", "text.delta"] {
        let e = event(kind);
        assert!(e.matches(SESSION, "alpha"));
        assert!(!e.matches("other", "alpha"));
        assert!(!e.matches(SESSION, "beta"));
        p.event(e, &mut talk, NOW);
    }
    let mut t = p.install(Transcript::new(SESSION.into(), vec![]), NOW);
    assert_eq!(answer(&t), "new ");
    p.gaps = t.open_steps();
    event("text.delta").apply(&mut t, &mut p.gaps, NOW);
    assert_eq!(answer(&t), "new ");
    event("text.ended").apply(&mut t, &mut p.gaps, NOW);
    assert_eq!(answer(&t), "new text");
}

#[test]
fn no_retry_until_authoritative_admission_check() {
    let check = || Turn {
        phase: Phase::Checking,
        pending: Some(("msg_sent".into(), "draft".into())),
        ..Default::default()
    };
    let mut snapshot = Snapshot {
        catalog: Ok(Default::default()),
        talk: Transcript::new(SESSION.into(), vec![]),
        tools: vec![],
        active: false,
        active_sessions: Default::default(),
        permissions: vec![json!({"id":"permission"})],
        inbox: vec![],
    };
    let mut missing = check();
    missing.reconcile(&snapshot);
    assert_eq!(missing.phase, Phase::Retry);
    assert_eq!(missing.permissions.len(), 1);
    snapshot.inbox.push(json!({"id":"msg_sent"}));
    let mut admitted = check();
    admitted.reconcile(&snapshot);
    assert!(admitted.pending.is_none());
    assert_ne!(admitted.phase, Phase::Retry);
    snapshot.inbox.clear();
    snapshot.talk.messages.push(Message::User {
        id: "msg_sent".into(),
        text: "draft".into(),
    });
    let mut delivered = check();
    delivered.reconcile(&snapshot);
    assert!(delivered.pending.is_none());
    delivered.event("session.execution.failed", &json!({}));
    assert_eq!(delivered.phase, Phase::Failed);
}

#[test]
fn drafts_follow_both_keys() {
    use session_view::composer::ComposerHost;
    let mut h = workbench();
    h.drafts.select("a", "one");
    *h.composer_edit_mut() = rune::TextEdit::new("one\ntwo");
    h.drafts.select("b", "one");
    assert!(h.composer_edit().text.is_empty());
    *h.composer_edit_mut() = rune::TextEdit::new("other");
    h.drafts.select("a", "two");
    assert!(h.composer_edit().text.is_empty());
    h.drafts.select("a", "one");
    assert_eq!(h.composer_edit().text.as_str(), "one\ntwo");
}

#[test]
fn streaming_below_viewport_does_not_drag_reader() {
    let mut rt = rune::Runtime::new(workbench(), render, (1080., 720.), rune::Env::new(true, 1.));
    rt.state.view.setup(Arc::new(|| {}), true);
    for _ in 0..10 {
        rt.frame(1. / 60.);
    }
    rt.wheel(650., 360., 300.);
    for _ in 0..120 {
        rt.frame(1. / 60.);
    }
    let key = format!("scroll-{SESSION}");
    let before = rt.scroll_offset_f64(&key).unwrap().1;
    assert!(before < rt.scroll_max_f64(&key).unwrap().1 - 100.);
    let mut gaps = Default::default();
    for kind in ["step.started", "text.started"]
        .into_iter()
        .chain(std::iter::repeat_n("text.delta", 100))
    {
        event(kind).apply(rt.state.talk.as_mut().unwrap(), &mut gaps, NOW);
        rt.frame(1. / 60.);
    }
    let after = rt.scroll_offset_f64(&key).unwrap().1;
    assert!((before - after).abs() < 2., "{before} -> {after}");
}

#[test]
fn lost_post_response_requires_query_then_explicit_retry() {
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
    assert!(live.send("fixture".into()));
    let id = live.turn().unwrap().pending.as_ref().unwrap().0.clone();
    let prompt = "/api/session/ses_a/prompt";
    drop(receive(&listener, "POST", prompt));
    step(&mut host, &rx);
    assert_eq!(
        host.live.as_ref().unwrap().turn().unwrap().phase,
        Phase::Checking
    );
    host.live.as_mut().unwrap().retry_prompt();
    snapshot();
    step(&mut host, &rx);
    let live = host.live.as_mut().unwrap();
    assert_eq!(live.turn().unwrap().phase, Phase::Retry);
    assert!(listener.accept().is_err());
    live.retry_prompt();
    reply(
        receive(&listener, "POST", prompt),
        200,
        json!({"data":{"id":id}}),
    );
    step(&mut host, &rx);
    assert!(
        host.live
            .as_ref()
            .unwrap()
            .turn()
            .unwrap()
            .pending
            .is_none()
    );
}
