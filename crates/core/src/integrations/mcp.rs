//! The MCP server: tools for AI agents, over "Streamable HTTP". Since the revision of 2026-07-28
//! every request stands on its own; earlier ones begin with `initialize`. Clients of both kinds are
//! in use, and no request here needs to know an earlier one, so both are served side by side.

use super::service::{Refusal, Service};
use super::{Asked, Reply};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use hyper::{HeaderMap, Method, StatusCode};
use serde_json::{json, Map, Value};

const CURRENT: &str = "2026-07-28";
/// Those with a handshake, newest first.
const EARLIER: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const HEADER_MISMATCH: i64 = -32020;
const UNSUPPORTED_VERSION: i64 = -32022;
const INVALID_REQUEST: i64 = -32600;
const UNKNOWN_METHOD: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
/// The tools only change with the version of the app.
const VALID_MS: u32 = 5 * 60 * 1000;

const INSTRUCTIONS: &str = "NeoDLP downloads video and audio from websites to the user's computer. \
    To download something, call start_download with the page's address; use lookup first only if you need to \
    know the available formats, subtitles or playlist items. Downloads go on in the background: check them \
    with get_download, at most every few seconds. Files are saved in the folder chosen in NeoDLP.";

struct Problem {
    status: StatusCode,
    code: i64,
    message: String,
    data: Option<Value>,
}

impl Problem {
    fn new(status: StatusCode, code: i64, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            data: None,
        }
    }
}

pub async fn answer(service: &Service, asked: &Asked) -> Reply {
    if asked.path.trim_end_matches('/') != "/mcp" {
        return Refusal::new(404, "unknown_endpoint", "The MCP server is at /mcp").into();
    }
    if asked.method != Method::POST {
        return Refusal::new(405, "wrong_method", "Send a POST request").into();
    }
    let message = serde_json::from_slice::<Value>(&asked.body).unwrap_or_default();
    let Some(method) = message["method"]
        .as_str()
        .filter(|_| message["jsonrpc"] == "2.0")
    else {
        let problem = Problem::new(
            StatusCode::BAD_REQUEST,
            INVALID_REQUEST,
            "Send one JSON-RPC request",
        );
        return failure(Value::Null, problem);
    };
    // A notification, which nobody waits for an answer to.
    let Some(id) = message
        .get("id")
        .filter(|id| id.is_string() || id.is_number())
    else {
        return Reply {
            status: StatusCode::ACCEPTED,
            body: None,
        };
    };
    let params = &message["params"];
    let result = match is_current(&asked.headers, method, params) {
        Ok(current) => call(service, method, params, current).await,
        Err(problem) => Err(problem),
    };
    match result {
        Ok(result) => Reply::new(
            StatusCode::OK,
            json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        ),
        Err(problem) => failure(id.clone(), problem),
    }
}

fn failure(id: Value, problem: Problem) -> Reply {
    let mut error = json!({ "code": problem.code, "message": problem.message });
    if let Some(data) = problem.data {
        error["data"] = data;
    }
    Reply::new(
        problem.status,
        json!({ "jsonrpc": "2.0", "id": id, "error": error }),
    )
}

/// Whether a request follows the current revision, whose headers must repeat what the body says.
fn is_current(headers: &HeaderMap, method: &str, params: &Value) -> Result<bool, Problem> {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::trim)
    };
    let in_header = header("MCP-Protocol-Version");
    let in_body = params["_meta"][VERSION_KEY].as_str();
    let Some(version) = in_body.or(in_header) else {
        return Ok(false);
    };
    if method == "initialize" || (in_body.is_none() && EARLIER.contains(&version)) {
        return Ok(false);
    }
    let mismatch = |name: &str| {
        let message = format!("Header mismatch: {name} is missing or differs from the body");
        Problem::new(StatusCode::BAD_REQUEST, HEADER_MISMATCH, message)
    };
    if version != CURRENT {
        let mut problem = Problem::new(
            StatusCode::BAD_REQUEST,
            UNSUPPORTED_VERSION,
            "Unsupported protocol version",
        );
        problem.data = Some(json!({ "supported": supported(), "requested": version }));
        return Err(problem);
    }
    if in_header != in_body {
        return Err(mismatch("MCP-Protocol-Version"));
    }
    if header("Mcp-Method") != Some(method) {
        return Err(mismatch("Mcp-Method"));
    }
    if method == "tools/call"
        && header("Mcp-Name").and_then(decoded).as_deref() != params["name"].as_str()
    {
        return Err(mismatch("Mcp-Name"));
    }
    Ok(true)
}

/// Names that don't fit into a header are sent as `=?base64?...?=`.
fn decoded(value: &str) -> Option<String> {
    match value
        .strip_prefix("=?base64?")
        .and_then(|rest| rest.strip_suffix("?="))
    {
        Some(encoded) => String::from_utf8(STANDARD.decode(encoded).ok()?).ok(),
        None => Some(value.into()),
    }
}

fn supported() -> Vec<&'static str> {
    [CURRENT].into_iter().chain(EARLIER).collect()
}

async fn call(
    service: &Service,
    method: &str,
    params: &Value,
    current: bool,
) -> Result<Value, Problem> {
    let mut result = match method {
        "server/discover" => json!({
            "supportedVersions": supported(),
            "capabilities": { "tools": {} },
            "instructions": INSTRUCTIONS,
            "ttlMs": VALID_MS,
            "cacheScope": "private",
        }),
        "initialize" => {
            let wanted = params["protocolVersion"].as_str().unwrap_or_default();
            let version = EARLIER
                .into_iter()
                .find(|version| *version == wanted)
                .unwrap_or(EARLIER[0]);
            return Ok(json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": server_info(),
                "instructions": INSTRUCTIONS,
            }));
        }
        "ping" if !current => return Ok(json!({})),
        "tools/list" => {
            let mut result = json!({ "tools": tools() });
            if current {
                (result["ttlMs"], result["cacheScope"]) = (VALID_MS.into(), "private".into());
            }
            result
        }
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            let arguments = params
                .get("arguments")
                .filter(|a| !a.is_null())
                .cloned()
                .unwrap_or(json!({}));
            let answer = use_tool(service, name, arguments).await.ok_or_else(|| {
                let status = if current {
                    StatusCode::BAD_REQUEST
                } else {
                    StatusCode::OK
                };
                Problem::new(status, INVALID_PARAMS, format!("Unknown tool: {name}"))
            })?;
            match answer {
                Ok(value) => json!({
                    "content": [{ "type": "text", "text": value.to_string() }],
                    "structuredContent": value,
                    "isError": false,
                }),
                // Agents only see what is in here, and can then do better.
                Err(refusal) => json!({
                    "content": [{ "type": "text", "text": refusal.message }],
                    "isError": true,
                }),
            }
        }
        _ => {
            let status = if current {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::OK
            };
            return Err(Problem::new(status, UNKNOWN_METHOD, "Method not found"));
        }
    };
    if current {
        result["resultType"] = "complete".into();
        result["_meta"] = json!({ "io.modelcontextprotocol/serverInfo": server_info() });
    }
    Ok(result)
}

fn server_info() -> Value {
    json!({ "name": "neodlp", "title": "NeoDLP", "version": crate::app_version() })
}

/// `None` if there is no such tool.
async fn use_tool(
    service: &Service,
    name: &str,
    arguments: Value,
) -> Option<Result<Value, Refusal>> {
    Some(match name {
        "lookup" => service.lookup(arguments).await,
        "start_download" => service.start(arguments).await,
        "list_downloads" => service.list(arguments).await,
        "get_download" | "pause_download" | "resume_download" | "cancel_download"
        | "remove_download" => {
            let (id, delete_files) = match about(&arguments, name == "remove_download") {
                Ok(arguments) => arguments,
                Err(refusal) => return Some(Err(refusal)),
            };
            match name {
                "get_download" => service.get(id).await,
                "pause_download" => service.pause(id).await,
                "resume_download" => service.resume(id).await,
                "cancel_download" => service.cancel(id).await,
                _ => service.remove(id, delete_files).await,
            }
        }
        _ => return None,
    })
}

/// The download that is meant, and whether to delete its files.
fn about(arguments: &Value, removes: bool) -> Result<(&str, bool), Refusal> {
    let invalid = |message: &str| Refusal::new(400, "invalid_request", message);
    let empty = Map::new();
    let known = |key: &String| key == "id" || (removes && key == "delete_files");
    if let Some(other) = arguments
        .as_object()
        .unwrap_or(&empty)
        .keys()
        .find(|key| !known(key))
    {
        return Err(invalid(&format!("There is no argument {other}")));
    }
    let id = arguments["id"]
        .as_str()
        .ok_or_else(|| invalid("id must be the id of a download"))?;
    let delete_files = match &arguments["delete_files"] {
        Value::Null => false,
        Value::Bool(delete) => *delete,
        _ => return Err(invalid("delete_files must be true or false")),
    };
    Ok((id, delete_files))
}

fn tools() -> Value {
    let tool = |name: &str,
                title: &str,
                description: &str,
                properties: Value,
                required: &[&str],
                hints: Value| {
        json!({
            "name": name,
            "title": title,
            "description": description,
            "inputSchema": {
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false,
            },
            "annotations": hints,
        })
    };
    let reads = |web: bool| json!({ "readOnlyHint": true, "openWorldHint": web });
    let changes = |destroys: bool, repeatable: bool| {
        json!({
            "readOnlyHint": false,
            "destructiveHint": destroys,
            "idempotentHint": repeatable,
            "openWorldHint": false,
        })
    };
    let id = json!({ "id": { "type": "string", "description": "The id of the download" } });
    let mut removal = id.clone();
    removal["delete_files"] = json!({
        "type": "boolean",
        "default": false,
        "description": "Also deletes the downloaded files. This can't be undone, so ask the user first",
    });
    let mut starting = changes(false, false);
    starting["openWorldHint"] = true.into();
    json!([
        tool(
            "lookup",
            "Look up a video or playlist",
            "Shows what can be downloaded from a web page: title, length, formats and subtitles of a video, or the \
             items of a playlist. Takes some seconds, for a long playlist minutes. Downloads nothing.",
            json!({ "url": { "type": "string", "description": "The address of the page" } }),
            &["url"],
            reads(true),
        ),
        tool(
            "start_download",
            "Start a download",
            "Downloads a video, its sound or a playlist to the user's computer. Returns the download with its id \
             right after it was started or queued; it goes on in the background. Give url or lookup_id.",
            json!({
                "url": { "type": "string", "description": "The address of the page" },
                "lookup_id": {
                    "type": "string",
                    "description": "From a lookup in the last hour, instead of url. Faster",
                },
                "quality": {
                    "type": "string",
                    "default": "best",
                    "description": "best, audio for only the sound, or the largest height, such as 1080p",
                },
                "format_id": {
                    "type": "string",
                    "description": "An id from lookup, instead of quality. A video_only format can be joined with \
                                    audio formats, such as 137+140",
                },
                "output_format": {
                    "type": "string",
                    "enum": ["mp4", "webm", "mkv", "m4a", "opus", "mp3"],
                    "description": "Converts the file. The last three are for audio only. Leave it out unless the \
                                    user wants a certain type of file",
                },
                "subtitles": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Codes from lookup, such as en",
                },
                "playlist_items": {
                    "type": "array",
                    "items": { "type": "integer", "minimum": 1 },
                    "description": "Positions in the playlist. All of them if left out",
                },
                "embed_metadata": { "type": "boolean", "description": "Otherwise as in NeoDLP's settings" },
                "embed_thumbnail": { "type": "boolean", "description": "Otherwise as in NeoDLP's settings" },
                "trim": {
                    "type": "object",
                    "description": "Downloads only a part of a video. In seconds",
                    "properties": {
                        "start": { "type": "number", "minimum": 0 },
                        "end": { "type": "number", "minimum": 0 },
                        "precise": {
                            "type": "boolean",
                            "description": "Cuts exactly there instead of up to some seconds earlier. Much slower, as the part is encoded again",
                        },
                    },
                    "required": ["start", "end"],
                    "additionalProperties": false,
                },
            }),
            &[],
            starting,
        ),
        tool(
            "list_downloads",
            "List downloads",
            "Lists the downloads, newest first, with their progress and where the files are.",
            json!({
                "status": {
                    "type": "string",
                    "enum": ["queued", "starting", "downloading", "paused", "errored", "completed"],
                },
                "limit": { "type": "integer", "minimum": 0, "maximum": 500, "default": 50 },
                "offset": { "type": "integer", "minimum": 0, "default": 0 },
            }),
            &[],
            reads(false),
        ),
        tool(
            "get_download",
            "Check a download",
            "Shows the status and progress of one download. file_path is where the file is once the status is completed.",
            id.clone(),
            &["id"],
            reads(false),
        ),
        tool(
            "pause_download",
            "Pause a download",
            "Pauses a download that is running or queued.",
            id.clone(),
            &["id"],
            changes(false, true),
        ),
        tool(
            "resume_download",
            "Resume a download",
            "Goes on with a paused download, or tries one that failed again.",
            id.clone(),
            &["id"],
            changes(false, true),
        ),
        tool(
            "cancel_download",
            "Cancel a download",
            "Stops a download that isn't completed and takes it off the list.",
            id,
            &["id"],
            changes(true, true),
        ),
        tool(
            "remove_download",
            "Remove a completed download",
            "Takes a completed download off NeoDLP's list. The files stay unless delete_files is true.",
            removal,
            &["id"],
            changes(true, true),
        ),
    ])
}
