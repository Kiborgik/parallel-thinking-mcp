mod support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use parallel_thinking::archive::{Archive, HistoryFilter};
use parallel_thinking::http::router;
use parallel_thinking::input::View;
use parallel_thinking::model::wire;
use parallel_thinking::rules;
use parallel_thinking::service::{Limits, Service};
use serde_json::{Value, json};
use tower::ServiceExt;

const LOOPBACK: &str = "127.0.0.1:9878";

async fn send(request: Request<Body>) -> (StatusCode, Vec<u8>) {
    send_to(&Arc::new(Service::new(Limits::default())), request).await
}

async fn send_to(service: &Arc<Service>, request: Request<Body>) -> (StatusCode, Vec<u8>) {
    let response = router(Arc::clone(service))
        .oneshot(request)
        .await
        .expect("router answers");
    let status = response.status();
    let body = response
        .into_body()
        .collect()
        .await
        .expect("body reads")
        .to_bytes()
        .to_vec();
    (status, body)
}

fn get(path: &str, host: &str, origin: Option<&str>) -> Request<Body> {
    let builder = Request::get(path).header(header::HOST, host);
    let builder = match origin {
        Some(origin) => builder.header(header::ORIGIN, origin),
        None => builder,
    };
    builder.body(Body::empty()).expect("request builds")
}

async fn rpc(method: &str, params: Value) -> Value {
    rpc_message(method, params).await["result"].clone()
}

async fn rpc_message(method: &str, params: Value) -> Value {
    rpc_to(&Arc::new(Service::new(Limits::default())), method, params).await
}

async fn rpc_to(service: &Arc<Service>, method: &str, params: Value) -> Value {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let request = Request::post("/mcp")
        .header(header::HOST, LOOPBACK)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ACCEPT, "application/json, text/event-stream")
        .body(Body::from(body.to_string()))
        .expect("request builds");
    let (status, bytes) = send_to(service, request).await;
    assert_eq!(status, StatusCode::OK);
    let text = String::from_utf8(bytes).expect("utf8 body");
    let payload = text
        .lines()
        .find_map(|line| line.strip_prefix("data:"))
        .unwrap_or(&text);
    serde_json::from_str::<Value>(payload.trim()).expect("json-rpc response")
}

fn names(list: &Value) -> Vec<String> {
    let mut names: Vec<String> = list
        .as_array()
        .expect("list is an array")
        .iter()
        .filter_map(|entry| entry["name"].as_str().map(str::to_string))
        .collect();
    names.sort();
    names
}

#[tokio::test]
async fn read_routes_answer_loopback_hosts_only() {
    let cases = [
        ("/healthz", LOOPBACK, StatusCode::OK),
        (rules::STATS_PATH, LOOPBACK, StatusCode::OK),
        ("/sessions/zzzz", LOOPBACK, StatusCode::NOT_FOUND),
        ("/healthz", "evil.example", StatusCode::FORBIDDEN),
    ];
    for (path, host, status) in cases {
        let answer = send(get(path, host, None)).await.0;
        assert_eq!(answer, status, "{host}{path}");
    }
}

#[tokio::test]
async fn a_foreign_origin_is_forbidden() {
    let request = get("/healthz", LOOPBACK, Some("http://evil.example"));
    assert_eq!(send(request).await.0, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn initialize_carries_the_server_name_and_instructions() {
    let params = json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}});
    let result = rpc("initialize", params).await;
    assert_eq!(result["serverInfo"]["name"], rules::SERVER_NAME);
    assert_eq!(result["instructions"], rules::INSTRUCTIONS);
}

#[tokio::test]
async fn tools_list_offers_the_six_tools() {
    let result = rpc("tools/list", json!({})).await;
    assert_eq!(
        names(&result["tools"]),
        ["add", "compare", "conclude", "drop", "show", "start"]
    );
}

#[tokio::test]
async fn prompts_list_offers_the_four_prompts() {
    let result = rpc("prompts/list", json!({})).await;
    assert_eq!(
        names(&result["prompts"]),
        ["debug", "decide", "findings", "review"]
    );
}

fn tool<'a>(tools: &'a Value, name: &str) -> &'a Value {
    tools
        .as_array()
        .expect("tools are an array")
        .iter()
        .find(|tool| tool["name"] == name)
        .expect("tool is listed")
}

#[tokio::test]
async fn tool_schemas_carry_no_references_or_alternatives() {
    let tools = rpc("tools/list", json!({})).await["tools"].clone();
    let schemas = tools.to_string();
    assert!(!schemas.contains("$ref"));
    assert!(!schemas.contains("$defs"));
    assert!(!schemas.contains("oneOf"));
}

#[tokio::test]
async fn tools_carry_read_and_destructive_hints() {
    let tools = rpc("tools/list", json!({})).await["tools"].clone();
    let hint = |name: &str, key: &str| tool(&tools, name)["annotations"][key].clone();
    assert_eq!(hint("compare", "readOnlyHint"), Value::Bool(false));
    assert_eq!(hint("compare", "destructiveHint"), Value::Bool(false));
    assert_eq!(hint("show", "readOnlyHint"), Value::Bool(true));
    assert_eq!(hint("drop", "destructiveHint"), Value::Bool(true));
    for name in ["start", "add", "conclude"] {
        assert_eq!(hint(name, "destructiveHint"), Value::Bool(false), "{name}");
    }
}

#[tokio::test]
async fn no_tool_reaches_outside_the_service() {
    let tools = rpc("tools/list", json!({})).await["tools"].clone();
    for name in names(&tools) {
        let hint = tool(&tools, &name)["annotations"]["openWorldHint"].clone();
        assert_eq!(hint, Value::Bool(false), "{name}");
    }
}

#[tokio::test]
async fn loopback_spellings_are_accepted() {
    for host in ["[::1]:9878", "localhost:9878", "localhost", "127.0.0.1"] {
        assert_eq!(
            send(get("/healthz", host, None)).await.0,
            StatusCode::OK,
            "{host}"
        );
    }
}

#[tokio::test]
async fn a_request_naming_loopback_only_in_its_uri_is_accepted() {
    let request = Request::get("http://127.0.0.1:9878/healthz")
        .body(Body::empty())
        .expect("request builds");
    assert_eq!(send(request).await.0, StatusCode::OK);
}

#[tokio::test]
async fn conclude_requires_its_session() {
    let tools = rpc("tools/list", json!({})).await["tools"].clone();
    let required = tool(&tools, "conclude")["inputSchema"]["required"].clone();
    assert!(
        required
            .as_array()
            .is_some_and(|fields| fields.contains(&json!("session")))
    );
}

#[tokio::test]
async fn live_schema_requires_handle_and_exposes_verification_fields() {
    let tools = rpc("tools/list", json!({})).await["tools"].clone();
    for name in ["show", "compare", "drop", "add", "conclude"] {
        assert!(
            tool(&tools, name)["inputSchema"]["required"]
                .as_array()
                .is_some_and(|fields| fields.contains(&json!("session"))),
            "{name}"
        );
    }
    let fields = |name: &str| &tool(&tools, name)["inputSchema"]["properties"];
    assert!(fields("start")["project"].is_object());
    assert!(fields("start")["milestone"].is_object());
    assert!(
        fields("start")["kind"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("verify"))
    );
    assert!(
        !fields("start")["kind"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("quick"))
    );
    for name in [
        "target_kind",
        "claim_type",
        "prediction",
        "observation",
        "answer_to",
    ] {
        assert!(
            fields("add")["items"]["items"]["properties"][name].is_object(),
            "{name}"
        );
    }
    assert!(fields("conclude")["inconclusive"].is_object());
    assert_eq!(fields("add")["preflight"]["default"], false);
    assert_eq!(fields("conclude")["require_resolved"]["default"], false);
    assert!(fields("conclude")["outcome"].is_null());
}

#[tokio::test]
async fn a_misspelled_tool_argument_is_refused() {
    let params = json!({"name": "show", "arguments": {"veiw": "full"}});
    let reply = rpc_message("tools/call", params).await;
    assert!(reply["error"].is_object() || reply["result"]["isError"] == Value::Bool(true));
}

#[tokio::test]
async fn the_show_tool_offers_no_markdown_view() {
    let tools = rpc("tools/list", json!({})).await["tools"].clone();
    let schema = tool(&tools, "show")["inputSchema"].to_string();
    assert!(!schema.contains(&wire(&View::Markdown)));
}

#[tokio::test]
async fn prompts_take_their_topic_from_the_conversation() {
    let prompts = rpc("prompts/list", json!({})).await["prompts"].clone();
    let with_arguments = prompts
        .as_array()
        .expect("prompts are an array")
        .iter()
        .filter(|prompt| {
            prompt["arguments"]
                .as_array()
                .is_some_and(|arguments| !arguments.is_empty())
        })
        .count();
    assert_eq!(with_arguments, 0);
    let reply = rpc_message("prompts/get", json!({"name": "decide"})).await;
    assert!(reply["result"]["messages"].is_array());
}

#[tokio::test]
async fn start_through_mcp_succeeds() {
    let service = Arc::new(Service::new(Limits::default()));
    let reply = call(
        &service,
        "start",
        json!({"problem":"pick one","kind":"verify"}),
    )
    .await;
    assert_eq!(reply["result"]["isError"], false);
    let listed = service.sessions().listed;
    assert_eq!(listed.len(), 1);
    assert!(
        reply["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains(&listed[0])
    );
}

fn open(service: &Service, kind: &str, alternatives: Value) -> String {
    let input = serde_json::from_value(
        json!({"problem":"case-47","kind":kind,"alternatives":alternatives}),
    )
    .unwrap();
    service
        .start(input, Some("client-one".into()))
        .session
        .unwrap()
}

async fn call(service: &Arc<Service>, name: &str, arguments: Value) -> Value {
    rpc_to(
        service,
        "tools/call",
        json!({"name":name,"arguments":arguments}),
    )
    .await
}

#[tokio::test]
async fn preflight_validates_ordered_items_without_consuming_state() {
    let service = Arc::new(Service::new(Limits::default()));
    let id = open(&service, "verify", json!([]));
    let items = json!([
        {"op":"node","key":"source","kind":"evidence","text":"current","refs":["file"],"basis":"read"},
        {"op":"node","kind":"rival","text":"cache","prediction":"old","observation":"new",
            "claim_type":"fact","basis":"derived","depends_on":["source"],"refs":["file"]}
    ]);
    let batch = json!({"session":id,"items":items,"preflight":true});
    let reply = call(&service, "add", batch.clone()).await;
    assert_eq!(reply["result"]["isError"], false);
    let uncommitted = service.show(Some(&id), View::Full, None);
    assert!(!uncommitted.text.contains("n1"));
    let attempt = call(
        &service,
        "conclude",
        json!({"session":id,"summary":"current","require_resolved":true}),
    )
    .await;
    assert_eq!(attempt["result"]["isError"], true);
    assert_eq!(
        service
            .stats_data()
            .refused
            .get(rules::RefusalCode::Unresolved),
        1
    );
    let mut invalid = batch.clone();
    invalid["items"][1]["depends_on"] = json!(["unknown"]);
    let failed = call(&service, "add", invalid).await;
    assert_eq!(failed["result"]["isError"], true);
    let committed = service.add(&id, serde_json::from_value(items).unwrap());
    assert_eq!(committed.created, ["n1", "n2"]);
    let mut changed = batch;
    changed["items"][0]["text"] = json!("stale");
    assert_eq!(
        call(&service, "add", changed).await["result"]["isError"],
        true
    );
}

#[tokio::test]
async fn guarded_close_keeps_unsupported_work_open_until_repaired() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::open(&dir.path().join("history.sqlite")).unwrap();
    let service = Arc::new(Service::with_archive(
        Limits {
            history_days: 7,
            ..Limits::default()
        },
        archive.clone(),
    ));
    let id = open(&service, "verify", json!([]));
    let finish = json!({"session":id,"summary":"enabled","require_resolved":true});
    let refused = call(&service, "conclude", finish.clone()).await;
    assert_eq!(refused["result"]["isError"], true);
    assert_eq!(service.sessions().open_count, 1);
    assert_eq!(support::completions(&archive, 0), 0);
    assert!(service.stats_data().metrics.counts.is_empty());
    let write = call(
        &service,
        "add",
        json!({"session":id,"items":[{
        "op":"node","kind":"rival","text":"disabled","prediction":"off","observation":"on",
        "claim_type":"fact","basis":"read","refs":["config"]}]}),
    )
    .await;
    assert_eq!(write["result"]["isError"], false);
    assert_eq!(
        call(&service, "conclude", finish).await["result"]["isError"],
        false
    );
    assert_eq!(service.sessions().open_count, 0);
    assert_eq!(support::completions(&archive, 0), 1);
    assert_eq!(
        service.stats_data().metrics.counts.get("outcome.resolved"),
        Some(&1)
    );
}

#[tokio::test]
async fn parameter_errors_identify_the_field_and_count_once() {
    let service = Arc::new(Service::new(Limits::default()));
    let id = open(&service, "verify", json!([]));
    let result = call(
        &service,
        "conclude",
        json!({"session":id,"summary":"ok","reasons":{"c1":"fast"}}),
    )
    .await;
    assert_eq!(result["result"]["isError"], true);
    let text = result["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("reasons"));
    assert!(!text.contains(&id));
    assert_eq!(
        service
            .stats_data()
            .refused
            .rows()
            .iter()
            .map(|(_, n)| *n)
            .sum::<usize>(),
        1
    );
    assert_eq!(service.sessions().open_count, 1);
}

#[tokio::test]
async fn model_read_requires_live_handle() {
    let service = Arc::new(Service::new(Limits::default()));
    let alternatives =
        json!([{"label":"left","hypothesis":"l"},{"label":"right","hypothesis":"r"}]);
    let first = open(&service, "decision", alternatives.clone());
    let second = open(&service, "decision", alternatives);
    assert_ne!(first, second);
    for args in [
        json!({}),
        json!({"session":""}),
        json!({"session":format!(" {first}")}),
        json!({"session":"not-a-handle"}),
        json!({"session":format!("h{first}")}),
    ] {
        let reply = call(&service, "show", args).await;
        assert_eq!(reply["result"]["isError"], true);
        assert!(!reply.to_string().contains(&second));
        assert!(!reply.to_string().contains("case-47"));
    }
    assert_eq!(first.len(), 32);
    assert!(
        first
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    let write = |branch: &str| {
        call(
            &service,
            "add",
            json!({"session":first,"items":[{"op":"node","kind":"note","branch":branch,"text":format!("point-{branch}")}]}),
        )
    };
    let (a, b) = tokio::join!(write("A"), write("B"));
    for reply in [a, b] {
        assert_eq!(reply["result"]["isError"], false);
        assert!(!reply.to_string().contains(&second));
    }
    for (tool, args, expected) in [
        (
            "show",
            json!({"session":first,"view":"brief"}),
            Some("case-47"),
        ),
        (
            "show",
            json!({"session":first,"view":"branch","branch":"A"}),
            Some("point-A"),
        ),
        ("compare", json!({"session":first}), None),
    ] {
        let reply = call(&service, tool, args).await;
        assert_eq!(reply["result"]["isError"], false);
        assert!(!reply.to_string().contains(&second));
        if let Some(data) = expected {
            assert!(reply.to_string().contains(data));
        }
    }
    let dropped = call(&service, "drop", json!({"session":first})).await;
    assert_eq!(dropped["result"]["isError"], false);
    for (name, args) in [
        ("show", json!({"session":first})),
        ("compare", json!({"session":first})),
        (
            "add",
            json!({"session":first,"items":[{"op":"note","text":"test"}]}),
        ),
        ("conclude", json!({"session":first,"summary":"done"})),
        ("drop", json!({"session":first})),
    ] {
        let reply = call(&service, name, args).await;
        assert_eq!(reply["result"]["isError"], true);
        assert!(!reply.to_string().contains(&second));
        assert!(!reply.to_string().contains("case-47"));
    }
    let prompt = rpc_to(&service, "prompts/get", json!({"name":"decide"})).await;
    assert!(prompt["result"]["messages"].is_array());
    assert!(!prompt.to_string().contains(&second));
    assert_eq!(service.sweep(Instant::now() + Duration::from_secs(1801)), 1);
    let expired = call(&service, "show", json!({"session":second})).await;
    assert_eq!(expired["result"]["isError"], true);
    assert!(!expired.to_string().contains("case-47"));
}

#[tokio::test]
async fn history_filters_do_not_expose_other_scopes() {
    let temp = tempfile::tempdir().unwrap();
    let archive = Archive::open(&temp.path().join("history.sqlite")).unwrap();
    let limits = Limits {
        history_days: rules::HISTORY_DAYS,
        ..Limits::default()
    };
    let service = Arc::new(Service::with_archive(limits, archive.clone()));
    let mut ids = Vec::new();
    for project in ["scope-5", "scope-51"] {
        let input = serde_json::from_value(
            json!({"problem":"mémoire-12","kind":"verify","project":project,"milestone":"m1"}),
        )
        .unwrap();
        let id = service.start(input, None).session.unwrap();
        let input = serde_json::from_value(json!({"summary":"close","session":id})).unwrap();
        assert_eq!(service.conclude(&id, input).refused, None);
        ids.push(id);
    }
    assert_eq!(service.sweep(Instant::now() + Duration::from_secs(1801)), 2);
    let page = archive
        .page(
            &HistoryFilter {
                project: Some("scope-5".into()),
                ..Default::default()
            },
            0,
            10,
            None,
        )
        .unwrap();
    assert_eq!(page.rows.len(), 1);
    let archive_id = &page.rows[0].id;
    assert!(!rules::is_session_id(archive_id));
    ids.push(archive_id.clone());
    for id in &ids {
        let reply = call(&service, "show", json!({"session":id})).await;
        assert_eq!(reply["result"]["isError"], true);
        assert!(!reply.to_string().contains("mémoire-12"));
        let (status, _) = send_to(&service, get(&format!("/sessions/{id}"), LOOPBACK, None)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    for path in ["/sessions?project=scope-5", "/stats?project=scope-5"] {
        let (status, body) = send_to(&service, get(path, LOOPBACK, None)).await;
        assert_eq!(status, StatusCode::OK);
        let text = String::from_utf8(body).unwrap();
        assert!(!text.contains("mémoire-12"));
        assert!(!text.contains("scope-5"));
        assert!(!ids.iter().any(|id| text.contains(id)));
    }
    for path in ["/history".to_string(), format!("/history/{archive_id}")] {
        assert_eq!(
            send_to(&service, get(&path, LOOPBACK, None)).await.0,
            StatusCode::NOT_FOUND
        );
    }
}

#[tokio::test]
async fn live_pages_bound_owner_discovery() {
    let service = Arc::new(Service::new(Limits::default()));
    let first = open(&service, "verify", json!([]));
    let mut closed = Vec::new();
    for _ in 0..51 {
        let id = open(&service, "verify", json!([]));
        let input = serde_json::from_value(json!({"session":id,"summary":"complete"})).unwrap();
        assert_eq!(service.conclude(&id, input).refused, None);
        closed.push(id);
    }
    for (query, count, includes_open) in [
        ("", 10, false),
        ("?limit=100", 50, false),
        ("?offset=50", 1, true),
        ("?open_only=true", 0, true),
        ("?offset=52", 0, false),
    ] {
        let path = format!("/sessions{query}");
        let (status, bytes) = send_to(&service, get(&path, LOOPBACK, None)).await;
        assert_eq!(status, StatusCode::OK);
        let text = String::from_utf8(bytes).unwrap();
        assert_eq!(text.contains(&first), includes_open);
        assert_eq!(
            closed
                .iter()
                .filter(|id| text.contains(id.as_str()))
                .count(),
            count
        );
    }
}

#[tokio::test]
async fn owner_listing_defaults_to_ten_open_handles() {
    let service = Arc::new(Service::new(Limits::default()));
    let ids: Vec<_> = (0..11)
        .map(|_| open(&service, "decision", json!([])))
        .collect();
    let (status, bytes) = send_to(&service, get("/sessions", LOOPBACK, None)).await;
    assert_eq!(status, StatusCode::OK);
    let page = String::from_utf8(bytes).unwrap();
    assert_eq!(
        ids.iter().filter(|id| page.contains(id.as_str())).count(),
        10
    );
    assert!(!page.contains(&ids[0]));
}

#[tokio::test]
async fn verification_requires_a_decisive_fact() {
    let service = Arc::new(Service::new(Limits::default()));
    let id = open(&service, "verify", json!([]));
    let result = call(
        &service,
        "add",
        json!({"session":id,"items":[{
            "op":"node","kind":"rival","claim_type":"fact","text":"disabled",
            "prediction":"false","observation":"true","refs":["config:1"],"basis":"read"
        }]}),
    )
    .await;
    assert_eq!(result["result"]["isError"], false);
    assert!(
        result["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .len()
            <= rules::WRITE_REPLY_BUDGET
    );
    let result = call(
        &service,
        "conclude",
        json!({"session":id,"summary":"enabled"}),
    )
    .await;
    assert_eq!(result["result"]["isError"], false);
}

#[tokio::test]
async fn promotion_preserves_existing_work() {
    let service = Arc::new(Service::new(Limits::default()));
    let id = open(&service, "verify", json!([]));
    let before = call(
        &service,
        "add",
        json!({"session":id,"items":[{"op":"node","kind":"note","text":"case-31"}]}),
    )
    .await;
    assert_eq!(before["result"]["isError"], false);
    let promoted = call(
        &service,
        "add",
        json!({"session":id,"items":[
            {"op":"promote","target_kind":"decision"},
            {"op":"branch","label":"one","hypothesis":"one"},
            {"op":"branch","label":"two","hypothesis":"two"},
            {"op":"criterion","text":"cost"}
        ]}),
    )
    .await;
    assert_eq!(promoted["result"]["isError"], false);
    let full = call(&service, "show", json!({"session":id,"view":"full"})).await;
    assert_eq!(full["result"]["isError"], false);
    assert!(full.to_string().contains("case-31"));
}

#[tokio::test]
async fn start_returns_the_handle_and_its_text_as_structured_content() {
    let service = Arc::new(Service::new(Limits::default()));
    let opening = json!({"problem":"same","kind":"verify"});
    let first = call(&service, "start", opening.clone()).await;
    let second = call(&service, "start", opening).await;
    let structured = &first["result"]["structuredContent"];
    let handle = structured[rules::STRUCTURED_SESSION]
        .as_str()
        .expect("structured handle");
    assert_eq!(
        structured[rules::STRUCTURED_TEXT],
        first["result"]["content"][0]["text"]
    );
    assert!(service.sessions().listed.contains(&handle.to_string()));
    assert_ne!(
        second["result"]["structuredContent"][rules::STRUCTURED_SESSION],
        structured[rules::STRUCTURED_SESSION]
    );
    let note = json!([{"op":"node","kind":"note","text":"x"}]);
    for (tool, arguments) in [
        ("add", json!({"session":handle,"items":note})),
        ("compare", json!({"session":handle})),
        ("show", json!({"session":handle})),
        ("conclude", json!({"session":handle,"summary":"s"})),
        ("drop", json!({"session":handle})),
    ] {
        let reply = call(&service, tool, arguments).await;
        assert_eq!(reply["result"]["isError"], false);
        assert!(reply["result"]["structuredContent"].is_null());
    }
    let refused = call(&service, "start", json!({"problem":" ","kind":"verify"})).await;
    assert_eq!(refused["result"]["isError"], true);
    assert!(refused["result"]["structuredContent"].is_null());
}
