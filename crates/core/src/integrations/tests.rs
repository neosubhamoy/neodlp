use super::service::tests::FakeApp;
use super::*;
use crate::events::{channel, EventReceiver};
use reqwest::Client;
use serde_json::json;
use std::collections::BTreeSet;

struct Running {
    integrations: Integrations,
    events: EventReceiver,
    port: u16,
    dir: tempfile::TempDir,
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn create(path: PathBuf) -> (Integrations, EventReceiver) {
    let (sender, events) = channel();
    (
        Integrations::new(sender, Service::new(FakeApp::default()), path),
        events,
    )
}

async fn run(integration: Integration) -> Running {
    let dir = tempfile::tempdir().unwrap();
    let (integrations, events) = create(dir.path().join("integrations.json"));
    let port = free_port();
    integrations.set_port(integration, port).await.unwrap();
    integrations.start(integration).await.unwrap();
    Running {
        integrations,
        events,
        port,
        dir,
    }
}

impl Running {
    /// What the app last heard, as the token is only told there.
    fn heard(&mut self) -> Access {
        let mut last = None;
        while let Ok(event) = self.events.try_recv() {
            if let CoreEvent::Integration(access) = event {
                last = Some(access);
            }
        }
        last.expect("nothing was reported")
    }

    fn request(&self, method: &str, path: &str) -> reqwest::RequestBuilder {
        let url = format!("http://127.0.0.1:{}{path}", self.port);
        Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .request(method.parse().unwrap(), url)
    }
}

async fn read(request: reqwest::RequestBuilder) -> (u16, Value) {
    let response = request.send().await.unwrap();
    let status = response.status().as_u16();
    (
        status,
        serde_json::from_str(&response.text().await.unwrap()).unwrap_or_default(),
    )
}

#[tokio::test]
async fn the_api_serves_those_who_know_the_token() {
    let mut api = run(Integration::Api).await;
    let token = api.heard().token;
    let (status, answer) = read(api.request("GET", "/api/v1/status")).await;
    assert_eq!(
        (status, &answer["error"]["code"]),
        (401, &json!("unauthorized"))
    );
    for wrong in ["", "neodlp_", &token[1..], &format!("{token}x")] {
        assert_eq!(
            read(api.request("GET", "/api/v1/status").bearer_auth(wrong))
                .await
                .0,
            401,
            "{wrong}"
        );
    }
    let (status, answer) = read(api.request("GET", "/api/v1/status").bearer_auth(&token)).await;
    assert_eq!((status, &answer["name"]), (200, &json!("NeoDLP")));

    api.integrations
        .renew_token(Integration::Api)
        .await
        .unwrap();
    assert_eq!(
        read(api.request("GET", "/api/v1/status").bearer_auth(&token))
            .await
            .0,
        401,
        "locked out at once"
    );
    let new = api.heard().token;
    assert_eq!(
        read(api.request("GET", "/api/v1/status").bearer_auth(new))
            .await
            .0,
        200
    );
}

#[tokio::test]
async fn web_pages_are_kept_out_but_extensions_are_not() {
    let mut api = run(Integration::Api).await;
    let token = api.heard().token;
    let ask = |name: &'static str, value: &'static str| {
        api.request("GET", "/api/v1/status")
            .bearer_auth(&token)
            .header(name, value)
    };
    for origin in [
        "https://a.b",
        "http://localhost:3000",
        "null",
        "https://chrome-extension.a.b",
    ] {
        assert_eq!(read(ask("Origin", origin)).await.0, 403, "{origin}");
    }
    for host in ["a.b", "a.b:53512", "127.0.0.1.a.b", "localhost.a.b:80"] {
        assert_eq!(read(ask("Host", host)).await.0, 403, "{host}");
    }
    assert_eq!(read(ask("Host", "localhost:1")).await.0, 200);

    let origin = "chrome-extension://abc";
    let response = ask("Origin", origin).send().await.unwrap();
    assert_eq!(response.headers()["access-control-allow-origin"], origin);
    let asked_first = api
        .request("OPTIONS", "/api/v1/downloads")
        .header("Origin", origin)
        .send()
        .await
        .unwrap();
    assert_eq!(asked_first.status(), 204);
    assert!(asked_first.headers()["access-control-allow-headers"]
        .to_str()
        .unwrap()
        .contains("Authorization"));
}

/// Everything in the description exists, and everything that exists is described.
#[tokio::test]
async fn the_description_fits_the_api() {
    let mut api = run(Integration::Api).await;
    let token = api.heard().token;
    let (status, description) = read(api.request("GET", "/api/v1/openapi.json")).await;
    assert_eq!(
        (status, &description["info"]["version"]),
        (200, &json!(crate::app_version()))
    );
    let paths = description["paths"].as_object().unwrap();
    for (path, methods) in paths {
        for method in ["get", "post", "put", "delete"] {
            let path = format!("/api/v1{}", path.replace("{id}", "downloading"));
            let request = api
                .request(&method.to_uppercase(), &path)
                .bearer_auth(&token);
            let (_, answer) = read(
                request
                    .header("Content-Type", "application/json")
                    .body("{}"),
            )
            .await;
            let exists = !["wrong_method", "unknown_endpoint"]
                .contains(&answer["error"]["code"].as_str().unwrap_or(""));
            assert_eq!(
                exists,
                methods.get(method).is_some(),
                "{method} {path}: {answer}"
            );
        }
    }
    let described = |name: &str| -> BTreeSet<String> {
        let properties = &description["components"]["schemas"][name]["properties"];
        properties.as_object().unwrap().keys().cloned().collect()
    };
    let keys = |value: &Value| -> BTreeSet<String> {
        value.as_object().unwrap().keys().cloned().collect()
    };
    let get = |path: &str| read(api.request("GET", path).bearer_auth(&token));
    assert_eq!(
        keys(&get("/api/v1/downloads/paused").await.1),
        described("Download")
    );
    let lookup = api
        .request("POST", "/api/v1/lookup")
        .bearer_auth(&token)
        .body(r#"{"url":"https://a.b/video"}"#);
    let lookup = read(lookup).await.1;
    let mut lookup_keys = keys(&lookup);
    lookup_keys.insert("items".into());
    assert_eq!(lookup_keys, described("Lookup"));
    assert_eq!(keys(&lookup["formats"][0]), described("Format"));
    // The agents' tool takes the same.
    let agents = mcp_tool(run(Integration::Mcp).await, "start_download").await;
    assert_eq!(
        keys(&agents["inputSchema"]["properties"]),
        described("StartRequest")
    );
}

#[tokio::test]
async fn the_api_answers_with_fitting_statuses() {
    let mut api = run(Integration::Api).await;
    let token = api.heard().token;
    for (method, path, body, status) in [
        (
            "POST",
            "/api/v1/downloads",
            r#"{"url":"https://a.b/video"}"#,
            201,
        ),
        ("POST", "/api/v1/downloads", "{", 400),
        ("POST", "/api/v1/downloads/paused/resume", "", 202),
        ("POST", "/api/v1/downloads/completed/pause", "", 409),
        ("GET", "/api/v1/downloads?status=paused&limit=1", "", 200),
        ("GET", "/api/v1/downloads?limit=-1", "", 400),
        ("GET", "/api/v1/downloads?state=paused", "", 400),
        ("GET", "/api/v1/downloads/none", "", 404),
        (
            "DELETE",
            "/api/v1/downloads/completed?delete_files=true",
            "",
            200,
        ),
        (
            "DELETE",
            "/api/v1/downloads/completed?delete_files=yes",
            "",
            400,
        ),
        ("GET", "/api/v2/status", "", 404),
        ("GET", "/mcp", "", 404),
    ] {
        let answer = read(api.request(method, path).bearer_auth(&token).body(body)).await;
        assert_eq!(answer.0, status, "{method} {path}: {}", answer.1);
    }
    let large = api
        .request("POST", "/api/v1/lookup")
        .bearer_auth(&token)
        .body(vec![b' '; LARGEST_BODY + 1]);
    assert_eq!(read(large).await.0, 413);
}

#[tokio::test]
async fn what_the_user_chose_is_kept() {
    let mut mcp = run(Integration::Mcp).await;
    let token = mcp.heard().token;
    let path = mcp.dir.path().join("integrations.json");
    mcp.integrations.0.mcp.stop().await;
    let (again, mut events) = create(path.clone());
    assert!(
        !again.status(Integration::Mcp).await.running,
        "not before the launch"
    );
    again.apply().await;
    assert!(
        again.status(Integration::Mcp).await.running
            && !again.status(Integration::Api).await.running
    );
    let told: Vec<_> = std::iter::from_fn(|| events.try_recv().ok())
        .map(|event| format!("{event:?}"))
        .collect();
    assert!(
        told.len() == 2 && told.iter().all(|event| !event.contains("neodlp_")),
        "{told:?}"
    );

    again.reset().await.unwrap();
    let config = Config::load(&path);
    assert_eq!(
        (config.mcp.enabled, config.mcp.port, config.mcp.token),
        (false, 53513, token)
    );
}

/// It can be copied before a server runs for the first time.
#[tokio::test]
async fn a_token_that_was_shown_stays_valid() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i.json");
    let (first, _events) = create(path.clone());
    first.apply().await;
    let token = first.0.config.lock().await.api.token.clone();
    let (second, _events) = create(path);
    assert_eq!(second.0.config.lock().await.api.token, token);
}

#[tokio::test]
async fn a_port_in_use_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let (integrations, _events) = create(dir.path().join("i.json"));
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    integrations.set_port(Integration::Api, port).await.unwrap();
    assert!(integrations
        .start(Integration::Api)
        .await
        .unwrap_err()
        .contains(&port.to_string()));
}

const VERSION: &str = "io.modelcontextprotocol/protocolVersion";

/// A request of the current revision.
fn current(
    server: &Running,
    token: &str,
    method: &str,
    mut params: Value,
) -> reqwest::RequestBuilder {
    params["_meta"] =
        json!({ VERSION: "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {} });
    let mut request = server.request("POST", "/mcp").bearer_auth(token);
    request = request
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", method);
    if let Some(name) = params["name"].as_str() {
        request = request.header("Mcp-Name", name);
    }
    request
        .body(json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string())
}

/// One of the revisions with a handshake.
fn earlier(server: &Running, token: &str, message: Value) -> reqwest::RequestBuilder {
    let request = server
        .request("POST", "/mcp")
        .bearer_auth(token)
        .header("MCP-Protocol-Version", "2025-06-18");
    request.body(message.to_string())
}

async fn mcp_tool(mut server: Running, name: &str) -> Value {
    let token = server.heard().token;
    let (_, answer) = read(current(&server, &token, "tools/list", json!({}))).await;
    let tools = answer["result"]["tools"].as_array().unwrap().clone();
    tools.into_iter().find(|tool| tool["name"] == name).unwrap()
}

#[tokio::test]
async fn agents_of_the_current_revision_need_no_handshake() {
    let mut mcp = run(Integration::Mcp).await;
    let token = mcp.heard().token;
    let (status, answer) = read(current(&mcp, &token, "server/discover", json!({}))).await;
    let result = &answer["result"];
    assert_eq!(
        (
            status,
            &result["resultType"],
            &result["supportedVersions"][0]
        ),
        (200, &json!("complete"), &json!("2026-07-28"))
    );

    let call = |name: &str, arguments: Value| {
        read(current(
            &mcp,
            &token,
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        ))
    };
    let (_, answer) = call("start_download", json!({ "url": "https://a.b/video" })).await;
    let result = &answer["result"];
    assert_eq!(
        (&result["isError"], &result["structuredContent"]["id"]),
        (&json!(false), &json!("starting"))
    );
    let text: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text, result["structuredContent"]);

    let (status, answer) = call("pause_download", json!({ "id": "completed" })).await;
    assert_eq!((status, &answer["result"]["isError"]), (200, &json!(true)));
    for arguments in [
        json!({}),
        json!({ "id": 1 }),
        json!({ "id": "paused", "delete_files": true }),
    ] {
        assert_eq!(
            call("cancel_download", arguments).await.1["result"]["isError"],
            true
        );
    }
    let (status, answer) = call("format_disk", json!({})).await;
    assert_eq!((status, &answer["error"]["code"]), (400, &json!(-32602)));
    let (status, answer) = read(current(&mcp, &token, "resources/list", json!({}))).await;
    assert_eq!((status, &answer["error"]["code"]), (404, &json!(-32601)));
}

#[tokio::test]
async fn every_tool_that_is_listed_works() {
    let mut mcp = run(Integration::Mcp).await;
    let token = mcp.heard().token;
    let (_, answer) = read(current(&mcp, &token, "tools/list", json!({}))).await;
    let tools = answer["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 8);
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        let arguments = match name {
            "lookup" | "start_download" => json!({ "url": "https://a.b/video" }),
            "list_downloads" => json!({}),
            "remove_download" => json!({ "id": "completed" }),
            "resume_download" => json!({ "id": "paused" }),
            _ => json!({ "id": "downloading" }),
        };
        let params = json!({ "name": name, "arguments": arguments });
        let (_, answer) = read(current(&mcp, &token, "tools/call", params)).await;
        assert_eq!(answer["result"]["isError"], false, "{name}: {answer}");
    }
}

#[tokio::test]
async fn headers_must_repeat_the_body() {
    let mut mcp = run(Integration::Mcp).await;
    let token = mcp.heard().token;
    let ask = |headers: &[(&'static str, &'static str)], version: &str| {
        let params = json!({ "name": "list_downloads", "_meta": { VERSION: version } });
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params })
            .to_string();
        let request = mcp.request("POST", "/mcp").bearer_auth(&token).body(body);
        read(headers.iter().fold(request, |request, (name, value)| {
            request.header(*name, *value)
        }))
    };
    let (version, method) = (
        ("MCP-Protocol-Version", "2026-07-28"),
        ("Mcp-Method", "tools/call"),
    );
    let encoded = ("Mcp-Name", "=?base64?bGlzdF9kb3dubG9hZHM=?=");
    assert_eq!(ask(&[version, method, encoded], "2026-07-28").await.0, 200);
    for headers in [
        vec![],
        vec![version, method],
        vec![method, encoded],
        vec![version, method, ("Mcp-Name", "lookup")],
    ] {
        let (status, answer) = ask(&headers, "2026-07-28").await;
        assert_eq!(
            (status, &answer["error"]["code"]),
            (400, &json!(-32020)),
            "{headers:?}"
        );
    }
    let (status, answer) = ask(&[], "1900-01-01").await;
    assert_eq!((status, &answer["error"]["code"]), (400, &json!(-32022)));
    assert_eq!(answer["error"]["data"]["requested"], "1900-01-01");
}

#[tokio::test]
async fn agents_of_earlier_revisions_are_served_too() {
    let mut mcp = run(Integration::Mcp).await;
    let token = mcp.heard().token;
    for (asked, given) in [("2025-06-18", "2025-06-18"), ("2024-11-05", "2025-11-25")] {
        let params = json!({ "protocolVersion": asked, "capabilities": {} });
        let hello = json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": params });
        let (status, answer) = read(earlier(&mcp, &token, hello)).await;
        assert_eq!(
            (status, &answer["result"]["protocolVersion"]),
            (200, &json!(given))
        );
    }
    let ready = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    assert_eq!(read(earlier(&mcp, &token, ready)).await.0, 202);
    let list = json!({ "jsonrpc": "2.0", "id": "a", "method": "tools/list" });
    let (_, answer) = read(earlier(&mcp, &token, list)).await;
    assert_eq!(
        (
            &answer["id"],
            answer["result"]["tools"].as_array().unwrap().len()
        ),
        (&json!("a"), 8)
    );
    let ping = json!({ "jsonrpc": "2.0", "id": 3, "method": "ping" });
    assert_eq!(
        read(earlier(&mcp, &token, ping)).await.1["result"],
        json!({})
    );

    assert_eq!(read(mcp.request("POST", "/mcp").body("{}")).await.0, 401);
    assert_eq!(
        read(mcp.request("GET", "/mcp").bearer_auth(&token)).await.0,
        405
    );
    assert_eq!(
        read(mcp.request("POST", "/mcp").bearer_auth(&token).body("[]"))
            .await
            .0,
        400
    );
}
