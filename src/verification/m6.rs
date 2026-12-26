use super::*;
use crate::plan_view::{Plans, SubmitState};
use std::path::PathBuf;

fn plan_fence(value: serde_json::Value) -> String {
    format!("Here is the plan:\n\n```workbench-plan\n{value}\n```\n")
}

fn transcript_with(session: &str, texts: Vec<(&str, String)>) -> Transcript {
    let mut data = Vec::new();
    for (i, (role, body)) in texts.into_iter().enumerate() {
        if role == "user" {
            data.push(json!({"id": format!("u_{i}"), "type": "user", "text": body}));
        } else {
            data.push(json!({
                "id": format!("a_{i}"),
                "type": "assistant",
                "content": [{"type": "text", "text": body}]
            }));
        }
    }
    Transcript::new(session.into(), parse_messages(&json!({"data": data})))
}

#[test]
fn validates_size_schema_version_and_ownership() {
    let bad_blocks = vec![
        // Unsupported version
        plan_fence(json!({"version": 2, "view_id": "v1", "session_id": "ses_a"})),
        // Wrong session owner
        plan_fence(json!({
            "version": 1, "view_id": "v2", "session_id": "ses_other", "revision": 1,
            "allowed_actions": ["reorder", "submit"],
            "tasks": [{"id": "t1", "title": "First"}]
        })),
        // Disallowed action
        plan_fence(json!({
            "version": 1, "view_id": "v3", "session_id": "ses_a", "revision": 1,
            "allowed_actions": ["exec_shell"],
            "tasks": [{"id": "t1", "title": "First"}]
        })),
        // Duplicate task ID
        plan_fence(json!({
            "version": 1, "view_id": "v4", "session_id": "ses_a", "revision": 1,
            "allowed_actions": ["reorder"],
            "tasks": [{"id": "t1", "title": "First"}, {"id": "t1", "title": "Dup"}]
        })),
        // Oversized (> 16 KiB)
        plan_fence(json!({
            "version": 1, "view_id": "v5", "session_id": "ses_a", "revision": 1,
            "allowed_actions": ["submit"],
            "tasks": [{"id": "t1", "title": "x".repeat(17000)}]
        })),
        // Invalid JSON
        "```workbench-plan\n{not json\n```\n".into(),
    ];
    let talk = transcript_with(
        "ses_a",
        bad_blocks.into_iter().map(|b| ("assistant", b)).collect(),
    );
    let mut plans = Plans::default();
    plans.reconcile(&talk);
    assert_eq!(plans.active().count(), 0);
    assert_eq!(plans.fallbacks.len(), 6);
    assert!(
        plans.fallbacks[0]
            .reason
            .contains("Unsupported plan version: 2")
    );
    assert!(plans.fallbacks[1].reason.contains("different session"));
    assert!(
        plans.fallbacks[2]
            .reason
            .contains("Unsupported plan action")
    );
    assert!(plans.fallbacks[3].reason.contains("Duplicate task id"));
    assert!(plans.fallbacks[4].reason.contains("byte limit"));
    assert!(plans.fallbacks[5].reason.contains("Invalid plan JSON"));
    // Nested workbench-plan inside a markdown code fence must be ignored.
    let nested = transcript_with(
        "ses_a",
        vec![(
            "assistant",
            "````markdown\n```workbench-plan\n{\"version\":2}\n```\n````\n".into(),
        )],
    );
    plans.reconcile(&nested);
    assert!(!plans.has_any());
}

#[test]
fn unsent_edits_stay_local_and_stale_or_duplicate_submits_rejected() {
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
    let snapshot = |msgs: serde_json::Value| {
        reply(
            request(&listener, "/api/session/ses_a/message?limit=100&order=asc"),
            200,
            json!({"data": msgs}),
        );
        snapshot_tail(&listener, "ses_a");
    };
    let rev1 = plan_fence(json!({
        "version": 1, "view_id": "plan_mig", "session_id": "ses_a", "revision": 1,
        "title": "Migration plan", "allowed_actions": ["reorder", "submit"],
        "tasks": [
            {"id": "t1", "title": "Backup"},
            {"id": "t2", "title": "Migrate"},
            {"id": "t3", "title": "Verify"}
        ]
    }));
    snapshot(json!([{"id":"a1","type":"assistant","content":[{"type":"text","text":rev1}]}]));
    step(&mut host, &rx);
    let live = host.live.as_mut().unwrap();
    live.online = true;
    // Reorder locally: must stay unsent (no HTTP request emitted).
    assert!(live.move_plan_task("plan_mig", 1, -1));
    assert_eq!(
        live.turn().unwrap().plans.get("plan_mig").unwrap().tasks[0].id,
        "t2"
    );
    assert!(live.turn().unwrap().plans.get("plan_mig").unwrap().dirty);
    assert!(listener.accept().is_err());
    // Refresh same revision: unsent local edit survives.
    let rev2 = plan_fence(json!({
        "version": 1, "view_id": "plan_mig", "session_id": "ses_a", "revision": 2,
        "title": "Migration plan", "allowed_actions": ["reorder", "submit"],
        "tasks": [{"id": "t1", "title": "Backup"}, {"id": "t2", "title": "Switch"}]
    }));
    let same = transcript_with("ses_a", vec![("assistant", rev1.clone())]);
    host.live
        .as_mut()
        .unwrap()
        .turns
        .get_mut("ses_a")
        .unwrap()
        .plans
        .reconcile(&same);
    assert_eq!(
        host.live
            .as_ref()
            .unwrap()
            .turn()
            .unwrap()
            .plans
            .get("plan_mig")
            .unwrap()
            .tasks[0]
            .id,
        "t2"
    );
    // Newer revision arrives: rev 1 becomes stale and cannot be submitted.
    let newer = transcript_with("ses_a", vec![("assistant", rev1), ("assistant", rev2)]);
    host.live
        .as_mut()
        .unwrap()
        .turns
        .get_mut("ses_a")
        .unwrap()
        .plans
        .reconcile(&newer);
    assert!(!host.live.as_mut().unwrap().submit_plan("plan_mig", 1));
    assert!(listener.accept().is_err());
    // Submit rev 2 once; duplicate submit is rejected while in flight.
    assert!(host.live.as_mut().unwrap().submit_plan("plan_mig", 2));
    assert!(!host.live.as_mut().unwrap().submit_plan("plan_mig", 2));
    let id = host
        .live
        .as_ref()
        .unwrap()
        .turn()
        .unwrap()
        .pending
        .as_ref()
        .unwrap()
        .0
        .clone();
    reply(
        receive(&listener, "POST", "/api/session/ses_a/prompt"),
        200,
        json!({"data":{"id": id}}),
    );
    step(&mut host, &rx);
    assert!(matches!(
        host.live
            .as_ref()
            .unwrap()
            .turn()
            .unwrap()
            .plans
            .get("plan_mig")
            .unwrap()
            .submit,
        SubmitState::Submitting(_)
    ));
}

#[test]
fn reconcile_restores_submitted_order_and_renders_ui_fence_read_only() {
    let plan = plan_fence(json!({
        "version": 1, "view_id": "plan_1", "session_id": "ses_ui", "revision": 1,
        "title": "Plan", "allowed_actions": ["reorder", "submit"],
        "tasks": [
            {"id": "t1", "title": "First"},
            {"id": "t2", "title": "Second"},
            {"id": "t3", "title": "Third"}
        ]
    }));
    let ui_fence = "```ui\nbox Preview\n  toggle {off} Auto-apply\n  button {primary} Run\n  field Notes\n```\n";
    let submission =
        "Reviewed plan (view_id=plan_1, revision=1):\n1. [t3] Third\n2. [t1] First\n3. [t2] Second";
    let talk = transcript_with(
        "ses_ui",
        vec![
            ("assistant", format!("{ui_fence}\n{plan}")),
            ("user", submission.into()),
        ],
    );
    let mut plans = Plans::default();
    plans.reconcile(&talk);
    let entry = plans.get("plan_1").unwrap();
    assert_eq!(entry.submit, SubmitState::Submitted);
    assert_eq!(
        entry
            .tasks
            .iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>(),
        vec!["t3", "t1", "t2"]
    );
    assert!(!plans.move_task("plan_1", 0, 1));
    assert!(plans.begin_submit("plan_1", 1).is_none());

    // Render the UI fence + fixed plan editor in headless Rune to confirm it renders cleanly.
    let mut host = workbench();
    host.view.setup(Arc::new(|| {}), true);
    host.talk = Some(talk);
    let mut live = Sessions::new("http://127.0.0.1:1".into(), Arc::new(|| {}));
    live.set_fixture_selection("p1", "ses_ui");
    live.turns.entry("ses_ui".into()).or_default().plans = plans;
    host.live = Some(live);
    let mut rt = rune::Runtime::new(host, render, (1080., 720.), rune::Env::new(true, 1.0));
    for frame in 0..8 {
        rt.frame(frame as f64 / 60.0);
    }
    // Duplicate ID in a forged submission must not panic or lock the plan.
    let forged = transcript_with(
        "ses_ui",
        vec![
            ("assistant", plan),
            (
                "user",
                "Reviewed plan (view_id=plan_1, revision=1):\n1. [t1] A\n2. [t1] B\n3. [t1] C"
                    .into(),
            ),
        ],
    );
    let mut check = Plans::default();
    check.reconcile(&forged);
    assert_eq!(check.get("plan_1").unwrap().submit, SubmitState::Draft);
}

#[test]
#[ignore = "run via dev/m6-protocol-test.py"]
fn live_plan_edit_submit_and_reopen() {
    let work: PathBuf = std::env::var("WORKBENCH_M6").unwrap().into();
    let mcp_log = work.join("mcp.log");
    let wait = |host: &mut Workbench,
                label: &str,
                done: &dyn Fn(&Sessions, &Option<Transcript>) -> bool| {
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
                "timeout {label}, online {}, {}, phase {:?}, perms {}",
                live.online,
                live.status,
                live.turn().map(|t| &t.phase),
                live.turn().map_or(0, |t| t.permissions.len())
            );
            std::thread::sleep(Duration::from_millis(15));
        }
    };
    let server_url = std::env::var("WORKBENCH_SERVER").unwrap();
    let (mut host, _) = connect(server_url.clone());
    wait(&mut host, "connected", &|l, t| {
        l.online && t.is_some() && matches!(l.status, "Connected" | "No messages")
    });
    let sid = host.live.as_ref().unwrap().session().to_owned();
    assert!(
        host.live
            .as_mut()
            .unwrap()
            .send(format!("plan:migration session:{sid}"))
    );
    wait(&mut host, "plan received", &|l, _| {
        matches!(l.status, "Connected" | "No messages")
            && l.turn().is_some_and(|t| {
                t.phase == turn::Phase::Completed && t.plans.get("plan_mig").is_some()
            })
    });
    // Edit locally: move t1 down twice -> [t2, t3, t1].
    assert!(host.live.as_mut().unwrap().move_plan_task("plan_mig", 0, 1));
    assert!(host.live.as_mut().unwrap().move_plan_task("plan_mig", 1, 1));
    assert_eq!(
        host.live
            .as_ref()
            .unwrap()
            .turn()
            .unwrap()
            .plans
            .get("plan_mig")
            .unwrap()
            .tasks
            .iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>(),
        vec!["t2", "t3", "t1"]
    );
    // Submit once; duplicate submit is rejected.
    assert!(host.live.as_mut().unwrap().submit_plan("plan_mig", 1));
    assert!(!host.live.as_mut().unwrap().submit_plan("plan_mig", 1));
    // Follow-up action routes through the ordinary permission card.
    wait(&mut host, "follow-up permission asked", &|l, _| {
        l.turn().is_some_and(|t| !t.permissions.is_empty())
    });
    let req = host
        .live
        .as_ref()
        .unwrap()
        .turn()
        .unwrap()
        .permissions
        .current()
        .unwrap()
        .clone();
    assert_eq!(req.action, "devmcp_confirm_action");
    assert!(
        host.live
            .as_mut()
            .unwrap()
            .decide_permission(req.id.clone(), "once")
    );
    wait(&mut host, "agent responded to edited order", &|l, t| {
        matches!(l.status, "Connected" | "No messages")
            && l.turn()
                .is_some_and(|tn| tn.phase == turn::Phase::Completed && tn.permissions.is_empty())
            && t.as_ref().is_some_and(|talk| {
                talk.messages.iter().any(|m| match m {
                    Message::Assistant(a) => a.parts.iter().any(|p| match p {
                        Part::Text { text } => {
                            text.as_cow().contains("[t2]") && text.as_cow().contains("[t3]")
                        }
                        _ => false,
                    }),
                    _ => false,
                })
            })
    });
    let log = std::fs::read_to_string(&mcp_log).unwrap();
    assert_eq!(
        log.lines()
            .filter(|l| l.contains("CALL confirm_action"))
            .count(),
        1
    );

    // Reopen session in a fresh Workbench instance: reviewed order persists and stays locked.
    drop(host);
    let (mut reopened, _) = connect(server_url);
    wait(&mut reopened, "reopened session", &|l, t| {
        l.online && t.is_some() && matches!(l.status, "Connected" | "No messages")
    });
    let entry = reopened
        .live
        .as_ref()
        .unwrap()
        .turn()
        .unwrap()
        .plans
        .get("plan_mig")
        .unwrap();
    assert_eq!(entry.submit, SubmitState::Submitted);
    assert_eq!(
        entry
            .tasks
            .iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>(),
        vec!["t2", "t3", "t1"]
    );
    assert!(!reopened.live.as_mut().unwrap().submit_plan("plan_mig", 1));
}
