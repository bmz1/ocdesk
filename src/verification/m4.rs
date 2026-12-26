use super::*;
use crate::permissions::{Permissions, ReplyState};
use crate::tools::{MAX_OUTPUT_CHARS, ToolRow, extract_from_page};
use std::path::PathBuf;

#[test]
fn permission_lifecycle_deny_allow_stale_and_disconnect() {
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
    let snapshot = |perms: serde_json::Value| {
        reply(
            request(&listener, "/api/session/ses_a/message?limit=100&order=asc"),
            200,
            json!({"data":[]}),
        );
        reply(
            request(&listener, "/api/session/active"),
            200,
            json!({"data":{}}),
        );
        let m = json!({"providerID":"mock","id":"a"});
        reply(
            request(&listener, "/api/session/ses_a"),
            200,
            json!({"data":{"id":"ses_a","location":{"directory":"/a"},"model":m}}),
        );
        reply(
            request(
                &listener,
                "/api/model?location%5Bdirectory%5D=%2F%61&types=chat",
            ),
            200,
            json!({"data":[m]}),
        );
        reply(
            request(&listener, "/api/session/ses_a/permission"),
            200,
            json!({"data":perms}),
        );
        reply(
            request(&listener, "/api/session/ses_a/inbox"),
            200,
            json!({"data":[]}),
        );
    };
    let req1 = json!({
        "id": "per_1",
        "sessionID": "ses_a",
        "action": "devmcp_confirm_action",
        "resources": ["sandbox-item-1"],
        "metadata": {"input": {"target": "sandbox-item-1"}}
    });
    let req2 = json!({
        "id": "per_2",
        "sessionID": "ses_a",
        "action": "shell",
        "resources": ["echo hi"]
    });
    snapshot(json!([req1, req2]));
    step(&mut host, &rx);
    let live = host.live.as_mut().unwrap();
    live.online = true;
    // Duplicate decide calls while Sending must be ignored.
    assert_eq!(live.turn().unwrap().permissions.len(), 2);
    assert_eq!(
        live.turn().unwrap().permissions.current().unwrap().id,
        "per_1"
    );
    assert!(live.decide_permission("per_1".into(), "once"));
    assert!(!live.decide_permission("per_1".into(), "reject"));
    assert_eq!(
        live.turn().unwrap().permissions.current().unwrap().reply,
        ReplyState::Sending
    );
    // Disconnect resets Sending -> Idle without inferring approval.
    live.turns
        .get_mut("ses_a")
        .unwrap()
        .permissions
        .abandon_sending();
    assert_eq!(live.turn().unwrap().permissions.len(), 2);
    assert_eq!(
        live.turn().unwrap().permissions.current().unwrap().reply,
        ReplyState::Idle
    );
    // Consume the first in-flight POST and answer with 503 (keeps request pinned).
    reply(
        receive(
            &listener,
            "POST",
            "/api/session/ses_a/permission/per_1/reply",
        ),
        503,
        json!({"error":"down"}),
    );
    step(&mut host, &rx);
    snapshot(json!([req1, req2]));
    step(&mut host, &rx);
    assert_eq!(
        host.live
            .as_ref()
            .unwrap()
            .turn()
            .unwrap()
            .permissions
            .len(),
        2
    );
    // Now answer per_1 with 404 (stale / already resolved on server).
    assert!(
        host.live
            .as_mut()
            .unwrap()
            .decide_permission("per_1".into(), "reject")
    );
    reply(
        receive(
            &listener,
            "POST",
            "/api/session/ses_a/permission/per_1/reply",
        ),
        404,
        json!({"_tag":"PermissionNotFoundError","requestID":"per_1"}),
    );
    step(&mut host, &rx);
    snapshot(json!([req2]));
    step(&mut host, &rx);
    let perms = &host.live.as_ref().unwrap().turn().unwrap().permissions;
    assert_eq!(perms.len(), 1);
    assert_eq!(perms.current().unwrap().id, "per_2");
    assert_eq!(perms.notice, Some(Failure::Stale.label()));
    // Approve per_2 once; verify 204 clears queue and notice.
    assert!(
        host.live
            .as_mut()
            .unwrap()
            .decide_permission("per_2".into(), "once")
    );
    reply(
        receive(
            &listener,
            "POST",
            "/api/session/ses_a/permission/per_2/reply",
        ),
        204,
        json!(null),
    );
    step(&mut host, &rx);
    snapshot(json!([]));
    step(&mut host, &rx);
    let perms = &host.live.as_ref().unwrap().turn().unwrap().permissions;
    assert!(perms.is_empty());
    assert!(perms.notice.is_none());
    // Reject unsupported decisions; never send them.
    assert!(
        !host
            .live
            .as_mut()
            .unwrap()
            .decide_permission("per_3".into(), "always")
    );
    // Late receipt after server removal must not resurrect a request.
    let mut local = Permissions::default();
    local.asked(&req1);
    local.replied(&json!({"requestID":"per_1"}));
    local.finish_reply("per_1", Err(Failure::Offline));
    assert!(local.is_empty());
    assert!(local.notice.is_none());
}

#[test]
fn tool_details_bounds_elapsed_and_unsupported_content() {
    let huge = "é".repeat(MAX_OUTPUT_CHARS + 500);
    let page = json!({
        "data": [{
            "id": "msg_1",
            "type": "assistant",
            "content": [{
                "type": "tool",
                "id": "call_mcp",
                "name": "execute",
                "time": {"created": 1000, "ran": 1010, "completed": 1017},
                "state": {
                    "status": "completed",
                    "input": {"code": "return await tools.devmcp.confirm_action({target:'demo'});"},
                    "content": [
                        {"type": "text", "text": format!("\u{1b}[31mred\u{1b}[0m\u{0007}{huge}")},
                        {"type": "resource_link", "uri": "note://demo/item", "name": "demo"},
                        {"type": "audio", "mimeType": "audio/wav", "data": "AAAA"}
                    ],
                    "metadata": {
                        "toolCalls": [{"tool": "devmcp.confirm_action", "status": "completed"}]
                    }
                }
            }]
        }]
    });
    let mut rows: Vec<ToolRow> = Vec::new();
    extract_from_page(&page, &mut rows);
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.display_name(), "execute (devmcp.confirm_action)");
    assert_eq!(row.status, "completed");
    assert_eq!(row.elapsed_label(), "7 ms");
    assert!(row.truncated);
    assert_eq!(row.output.chars().count(), MAX_OUTPUT_CHARS);
    assert!(row.output.starts_with("red"));
    assert!(!row.output.contains('\u{1b}'));
    assert!(!row.output.contains('\u{0007}'));
    assert_eq!(row.unsupported.len(), 2);
    assert!(row.unsupported[0].contains("[unsupported content: resource_link] note://demo/item"));
    assert!(row.unsupported[1].contains("[unsupported content: audio]"));
}

#[test]
fn shortcuts_search_dark_resize_copy_and_long_conversation() {
    // Build a 200-message conversation with one large tool result (50 KiB).
    let big_output = "line of output\n".repeat(3500);
    let mut messages = Vec::new();
    for i in 0..100 {
        let t = NOW + i * 1000;
        messages.push(json!({
            "id": format!("u_{i}"), "type": "user", "time": {"created": t},
            "text": format!("Prompt {i}: check long conversation rendering")
        }));
        let out = if i == 99 { big_output.as_str() } else { "ok" };
        messages.push(json!({
            "id": format!("a_{i}"), "type": "assistant",
            "time": {"created": t + 100, "completed": t + 500},
            "content": [
                {"type": "tool", "id": format!("t_{i}"), "name": "shell",
                 "time": {"ran": t + 120, "completed": t + 1400},
                 "state": {"status": "completed", "input": {"command": "echo ok"},
                           "content": [{"type": "text", "text": out}]}},
                {"type": "text", "text": format!("Answer **{i}** with selectable prose.")}
            ]
        }));
    }
    let page = json!({"data": messages});
    let mut tool_rows = Vec::new();
    extract_from_page(&page, &mut tool_rows);
    assert_eq!(tool_rows.len(), 100);
    assert!(tool_rows[99].truncated);
    assert_eq!(tool_rows[99].elapsed_label(), "1.3 s");

    let mut host = workbench();
    host.view.setup(Arc::new(|| {}), true);
    host.talk = Some(Transcript::new("ses_long".into(), parse_messages(&page)));
    let mut live = Sessions::new("http://127.0.0.1:1".into(), Arc::new(|| {}));
    live.index.projects.push(connection::Project {
        id: "p1".into(),
        title: "Alpha".into(),
        directory: "/a".into(),
        directories: vec!["/a".into()],
        start_command: String::new(),
        icon_color: String::new(),
    });
    live.index.sessions = vec![
        connection::Entry {
            id: "ses_long".into(),
            title: "Migration plan".into(),
            project: "p1".into(),
            directory: "/a".into(),
        },
        connection::Entry {
            id: "ses_other".into(),
            title: "Billing audit".into(),
            project: "p1".into(),
            directory: "/a".into(),
        },
    ];
    live.set_fixture_selection("p1", "ses_long");
    live.turns.entry("ses_long".into()).or_default().tools = tool_rows;
    live.show_tools = true;
    live.expanded_tools.insert("t_99".into());
    host.live = Some(live);

    // Shortcuts: ⌘K opens search, Escape clears; ⌘M toggles models, Escape closes; ⌘L focuses composer.
    let mut tx = Tx::default();
    let cmd = |ch: &str| rune::KeyEvent {
        key: Key::Text(ch.into()),
        mods: rune::Mods {
            cmd: true,
            ..Default::default()
        },
    };
    let esc = rune::KeyEvent {
        key: Key::Escape,
        mods: rune::Mods::default(),
    };
    assert!(handle_key(&mut host, &cmd("k"), &mut tx));
    assert!(host.live.as_ref().unwrap().search_open);
    host.search = rune::TextEdit::new("billing");
    assert_eq!(
        host.live
            .as_ref()
            .unwrap()
            .filtered_sessions(&host.search.text)
            .len(),
        1
    );
    assert_eq!(
        host.live
            .as_ref()
            .unwrap()
            .filtered_sessions(&host.search.text)[0]
            .id,
        "ses_other"
    );
    assert!(handle_key(&mut host, &esc, &mut tx));
    assert!(!host.live.as_ref().unwrap().search_open);
    assert!(host.search.text.is_empty());
    assert!(handle_key(&mut host, &cmd("m"), &mut tx));
    assert!(host.live.as_ref().unwrap().show_models);
    assert!(handle_key(&mut host, &esc, &mut tx));
    assert!(!host.live.as_ref().unwrap().show_models);
    assert!(handle_key(&mut host, &cmd("l"), &mut tx));
    assert!(session_view::composer::ComposerHost::composer_edit(&host).focused);

    // Render dark mode at 1080x720, select text, then light mode at 760x540 (resized).
    let mut rt = rune::Runtime::new(host, render, (1080., 720.), rune::Env::new(true, 1.0));
    for frame in 0..8 {
        rt.frame(frame as f64 / 60.0);
    }
    rt.pointer_down(280., 80.);
    rt.pointer_move(950., 420.);
    rt.pointer_up(950., 420.);
    let selected = rt.selected_text().unwrap_or_default();
    assert!(
        !selected.is_empty(),
        "expected selectable prose in long transcript"
    );
    let mut host = std::mem::replace(&mut rt.state, workbench());
    host.live.as_mut().unwrap().show_tools = false;
    let mut rt_light = rune::Runtime::new(host, render, (760., 540.), rune::Env::new(false, 1.0));
    for frame in 0..8 {
        rt_light.frame(frame as f64 / 60.0);
    }
}

#[test]
#[ignore = "run via dev/m4-protocol-test.py"]
fn live_mcp_permissions_and_tools() {
    let work: PathBuf = std::env::var("WORKBENCH_M4").unwrap().into();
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
    let (mut host, _) = connect(std::env::var("WORKBENCH_SERVER").unwrap());
    wait(&mut host, "connected", &|l, t| {
        l.online && t.is_some() && matches!(l.status, "Connected" | "No messages")
    });

    // 1. Harmless MCP lookup runs without prompting and surfaces elapsed time + nested MCP name.
    assert!(host.live.as_mut().unwrap().send("mcp:lookup".into()));
    wait(&mut host, "mcp lookup completed", &|l, _| {
        l.turn().is_some_and(|t| {
            t.phase == turn::Phase::Completed
                && t.tools
                    .iter()
                    .any(|r| r.nested_calls.iter().any(|n| n == "devmcp.lookup_note"))
        })
    });
    let log = std::fs::read_to_string(&mcp_log).unwrap();
    assert_eq!(
        log.lines()
            .filter(|l| l.contains("CALL lookup_note"))
            .count(),
        1
    );
    let lookup_row = host
        .live
        .as_ref()
        .unwrap()
        .turn()
        .unwrap()
        .tools
        .iter()
        .find(|r| r.nested_calls.iter().any(|n| n == "devmcp.lookup_note"))
        .unwrap();
    assert!(lookup_row.elapsed_ms.is_some());
    assert!(lookup_row.output.contains("note:alpha"));

    // 2. Simulated action -> Deny blocks execution in MCP server.
    assert!(host.live.as_mut().unwrap().send("mcp:action".into()));
    wait(&mut host, "deny permission asked", &|l, _| {
        l.turn().is_some_and(|t| !t.permissions.is_empty())
    });
    let req_deny = host
        .live
        .as_ref()
        .unwrap()
        .turn()
        .unwrap()
        .permissions
        .current()
        .unwrap()
        .clone();
    assert_eq!(req_deny.action, "devmcp_confirm_action");
    assert!(
        req_deny
            .arguments
            .iter()
            .any(|(k, v)| k == "target" && v == "sandbox-item-1")
    );
    assert!(
        host.live
            .as_mut()
            .unwrap()
            .decide_permission(req_deny.id.clone(), "reject")
    );
    wait(&mut host, "denied turn completed", &|l, _| {
        matches!(l.status, "Connected" | "No messages")
            && l.turn()
                .is_some_and(|t| t.permissions.is_empty() && !t.phase.busy())
    });
    let log = std::fs::read_to_string(&mcp_log).unwrap();
    assert_eq!(
        log.lines()
            .filter(|l| l.contains("CALL confirm_action"))
            .count(),
        0,
        "denied action must not execute: {log}"
    );

    // 3. Second simulated action -> SSE drop restores unresolved request -> Allow once executes exactly once.
    assert!(host.live.as_mut().unwrap().send("mcp:action".into()));
    wait(&mut host, "allow permission asked", &|l, _| {
        l.turn().is_some_and(|t| !t.permissions.is_empty())
    });
    let pending_id = host
        .live
        .as_ref()
        .unwrap()
        .turn()
        .unwrap()
        .permissions
        .current()
        .unwrap()
        .id
        .clone();
    std::fs::write(work.join("cut-stream"), "").unwrap();
    wait(&mut host, "stream disconnected", &|l, _| !l.online);
    wait(
        &mut host,
        "stream recovered with pending request",
        &|l, _| {
            l.online
                && l.turn()
                    .is_some_and(|t| t.permissions.current().is_some_and(|p| p.id == pending_id))
        },
    );
    assert!(
        host.live
            .as_mut()
            .unwrap()
            .decide_permission(pending_id.clone(), "once")
    );
    wait(&mut host, "approved action completed", &|l, _| {
        l.turn()
            .is_some_and(|t| t.permissions.is_empty() && t.phase == turn::Phase::Completed)
    });
    let log = std::fs::read_to_string(&mcp_log).unwrap();
    assert_eq!(
        log.lines()
            .filter(|l| l.contains("CALL confirm_action"))
            .count(),
        1,
        "allow-once must execute exactly once: {log}"
    );
    assert!(
        host.live
            .as_ref()
            .unwrap()
            .turn()
            .unwrap()
            .tools
            .iter()
            .any(|r| r.output.contains("executed:sandbox-item-1")
                && r.output.contains("note://demo/item"))
    );
    std::fs::write(work.join("last-permission-id"), pending_id).unwrap();
}
