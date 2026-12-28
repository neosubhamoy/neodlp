//! The HTTP API. `openapi.json` describes it; every change needs one there and in the website's
//! documentation. What exists stays as it is within `v1`.

use super::service::{Refusal, Service};
use super::{Asked, Reply};
use hyper::{Method, StatusCode};
use serde_json::{Map, Value};

const DESCRIPTION: &str = include_str!("openapi.json");

/// What needs no token, because it says nothing about the user.
pub fn is_public(path: &str) -> bool {
    path == "/api/v1/openapi.json"
}

pub async fn answer(service: &Service, asked: &Asked) -> Reply {
    match route(service, asked).await {
        Ok(reply) => reply,
        Err(refusal) => refusal.into(),
    }
}

async fn route(service: &Service, asked: &Asked) -> Result<Reply, Refusal> {
    let unknown = || Refusal::new(404, "unknown_endpoint", "There is no such endpoint");
    let path = asked.path.strip_prefix("/api/v1/").ok_or_else(unknown)?;
    let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
    let (get, post) = (asked.method == Method::GET, asked.method == Method::POST);
    let ok = |body| Reply::new(StatusCode::OK, body);
    let accepted = |body| Reply::new(StatusCode::ACCEPTED, body);
    Ok(match parts.as_slice() {
        ["openapi.json"] if get => ok(description()),
        ["status"] if get => ok(service.status().await?),
        ["lookup"] if post => ok(service.lookup(body(asked)?).await?),
        ["downloads"] if get => ok(service.list(filter(asked)?).await?),
        ["downloads"] if post => {
            Reply::new(StatusCode::CREATED, service.start(body(asked)?).await?)
        }
        ["downloads", id] if get => ok(service.get(id).await?),
        ["downloads", id] if asked.method == Method::DELETE => {
            ok(service.remove(id, deletes_files(asked)?).await?)
        }
        ["downloads", id, "pause"] if post => accepted(service.pause(id).await?),
        ["downloads", id, "resume"] if post => accepted(service.resume(id).await?),
        ["downloads", id, "cancel"] if post => accepted(service.cancel(id).await?),
        ["openapi.json" | "status" | "lookup" | "downloads"]
        | ["downloads", _]
        | ["downloads", _, "pause" | "resume" | "cancel"] => {
            return Err(Refusal::new(
                405,
                "wrong_method",
                "This endpoint has no such method",
            ))
        }
        _ => return Err(unknown()),
    })
}

fn description() -> Value {
    let mut description: Value = serde_json::from_str(DESCRIPTION).expect("it is tested");
    description["info"]["version"] = crate::app_version().into();
    description
}

fn invalid(message: impl Into<String>) -> Refusal {
    Refusal::new(400, "invalid_request", message)
}

fn body(asked: &Asked) -> Result<Value, Refusal> {
    serde_json::from_slice(&asked.body).map_err(|e| invalid(format!("The body must be JSON: {e}")))
}

fn filter(asked: &Asked) -> Result<Value, Refusal> {
    let mut filter = Map::new();
    for (key, value) in &asked.query {
        let value = match key.as_str() {
            "limit" | "offset" => value
                .parse::<u32>()
                .map_err(|_| invalid(format!("{key} must be a whole number")))?
                .into(),
            _ => value.clone().into(),
        };
        filter.insert(key.clone(), value);
    }
    Ok(filter.into())
}

fn deletes_files(asked: &Asked) -> Result<bool, Refusal> {
    match asked.query.as_slice() {
        [] => Ok(false),
        [(key, value)] if key == "delete_files" && value == "true" => Ok(true),
        [(key, value)] if key == "delete_files" && value == "false" => Ok(false),
        _ => Err(invalid(
            "The only option is delete_files, which is true or false",
        )),
    }
}
