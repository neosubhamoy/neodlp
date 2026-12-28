//! Lets other programs on this computer use NeoDLP: an HTTP API ([`api`]) and an MCP server for AI
//! agents ([`mcp`]). Both are off until the user starts them, only listen on this computer and
//! want a token. Web pages are kept out in any case.

pub mod api;
pub mod config;
pub mod mcp;
pub mod service;

use crate::events::{CoreEvent, EventSender};
use crate::websocket::{WsHost, WsServer, WsStatus};
use config::Config;
use futures_util::future::BoxFuture;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{self, HeaderMap, HeaderName, HeaderValue};
use hyper::service::service_fn;
use hyper::{Method, Request, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde_json::Value;
use service::{Refusal, Service};
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::Mutex;

/// No request has a reason to be larger.
const LARGEST_BODY: usize = 256 * 1024;
const HEADER_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Integration {
    Api,
    Mcp,
}

impl Integration {
    pub const ALL: [Self; 2] = [Self::Api, Self::Mcp];

    pub const fn default_port(self) -> u16 {
        match self {
            Self::Api => 53512,
            Self::Mcp => 53513,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Api => "HTTP API",
            Self::Mcp => "MCP server",
        }
    }

    /// What to give to a program that wants to connect.
    pub fn address(self, port: u16) -> String {
        match self {
            Self::Api => format!("http://127.0.0.1:{port}/api/v1"),
            Self::Mcp => format!("http://127.0.0.1:{port}/mcp"),
        }
    }
}

/// How one of the servers is doing and what is needed to use it.
#[derive(Clone, PartialEq)]
pub struct Access {
    pub integration: Integration,
    pub status: WsStatus,
    pub token: String,
}

/// Without the token, which has no place in a log.
impl std::fmt::Debug for Access {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Access")
            .field("integration", &self.integration)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

type Token = Arc<RwLock<String>>;

struct Host {
    integration: Integration,
    events: EventSender,
    token: Token,
    service: Arc<Service>,
}

impl WsHost for Host {
    fn name(&self) -> &'static str {
        self.integration.name()
    }

    fn status_changed(&self, status: &WsStatus) {
        self.events.send(CoreEvent::Integration(Access {
            integration: self.integration,
            status: status.clone(),
            token: self.token.read().unwrap().clone(),
        }));
    }

    fn serve(&self, stream: TcpStream) -> BoxFuture<'static, ()> {
        let (integration, token, service) =
            (self.integration, self.token.clone(), self.service.clone());
        Box::pin(async move {
            let answer = service_fn(move |request| {
                let (token, service) = (token.clone(), service.clone());
                async move { Ok::<_, Infallible>(receive(integration, token, service, request).await) }
            });
            let mut server = hyper::server::conn::http1::Builder::new();
            server
                .timer(TokioTimer::new())
                .header_read_timeout(HEADER_TIMEOUT);
            // Fails when the other side goes away, which is its business.
            let _ = server.serve_connection(TokioIo::new(stream), answer).await;
        })
    }
}

/// A request that may be answered, without its connection.
pub struct Asked {
    pub method: Method,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: HeaderMap,
    pub body: Bytes,
}

pub struct Reply {
    pub status: StatusCode,
    pub body: Option<Value>,
}

impl Reply {
    pub fn new(status: StatusCode, body: Value) -> Self {
        Self {
            status,
            body: Some(body),
        }
    }
}

impl From<Refusal> for Reply {
    fn from(refusal: Refusal) -> Self {
        let status =
            StatusCode::from_u16(refusal.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        Self::new(status, refusal.to_json())
    }
}

type Response = hyper::Response<Full<Bytes>>;

async fn receive(
    integration: Integration,
    token: Token,
    service: Arc<Service>,
    request: Request<Incoming>,
) -> Response {
    let (parts, body) = request.into_parts();
    let origin = match allowed_origin(&parts.headers) {
        Ok(origin) => origin,
        Err(refusal) => return respond(refusal.into(), None),
    };
    // Browsers ask this first, without the token.
    if parts.method == Method::OPTIONS {
        return respond(
            Reply {
                status: StatusCode::NO_CONTENT,
                body: None,
            },
            origin,
        );
    }
    let public = integration == Integration::Api && api::is_public(parts.uri.path());
    if !public && !knows_token(&parts.headers, &token.read().unwrap()) {
        let text = "Send the token from NeoDLP's settings as \"Authorization: Bearer <token>\"";
        return respond(Refusal::new(401, "unauthorized", text).into(), origin);
    }
    let Ok(body) = Limited::new(body, LARGEST_BODY).collect().await else {
        return respond(
            Refusal::new(413, "too_large", "The request is too large").into(),
            origin,
        );
    };
    let query = parts.uri.query().unwrap_or_default();
    let asked = Asked {
        method: parts.method,
        path: parts.uri.path().to_owned(),
        query: url::form_urlencoded::parse(query.as_bytes())
            .into_owned()
            .collect(),
        headers: parts.headers,
        body: body.to_bytes(),
    };
    // On its own, because it would be dropped halfway if the other side hung up.
    let answering = tokio::spawn(async move {
        match integration {
            Integration::Api => api::answer(&service, &asked).await,
            Integration::Mcp => mcp::answer(&service, &asked).await,
        }
    });
    let reply = answering.await.unwrap_or_else(|e| {
        log::error!("A request to the {} failed: {e}", integration.name());
        Refusal::new(500, "internal", "Something went wrong in NeoDLP").into()
    });
    respond(reply, origin)
}

/// Every website can send requests to this computer. A browser names it in `Origin`, and a website
/// that got its own name to lead here is given away by `Host`. Extensions are fine: users install
/// those on purpose.
fn allowed_origin(headers: &HeaderMap) -> Result<Option<HeaderValue>, Refusal> {
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
        .unwrap_or_default();
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    if !["127.0.0.1", "localhost"].contains(&name) {
        return Err(Refusal::new(
            403,
            "forbidden_host",
            "Use 127.0.0.1 or localhost as the host",
        ));
    }
    let Some(origin) = headers.get(header::ORIGIN) else {
        return Ok(None);
    };
    let extension = [
        "chrome-extension://",
        "moz-extension://",
        "safari-web-extension://",
    ];
    if origin
        .to_str()
        .is_ok_and(|origin| extension.iter().any(|scheme| origin.starts_with(scheme)))
    {
        return Ok(Some(origin.clone()));
    }
    log::warn!("Refused a web page's request to an integration: {origin:?}");
    Err(Refusal::new(
        403,
        "forbidden_origin",
        "Web pages can't use NeoDLP",
    ))
}

fn knows_token(headers: &HeaderMap, token: &str) -> bool {
    let sent = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok());
    let Some((scheme, sent)) = sent.and_then(|sent| sent.split_once(' ')) else {
        return false;
    };
    let (sent, token) = (sent.trim().as_bytes(), token.as_bytes());
    // Takes equally long wherever they differ.
    let differs = sent.iter().zip(token).fold(0, |all, (a, b)| all | (a ^ b));
    scheme.eq_ignore_ascii_case("bearer")
        && !token.is_empty()
        && sent.len() == token.len()
        && differs == 0
}

fn respond(reply: Reply, origin: Option<HeaderValue>) -> Response {
    let body = reply
        .body
        .map(|body| Bytes::from(body.to_string()))
        .unwrap_or_default();
    let mut response = Response::new(Full::new(body));
    *response.status_mut() = reply.status;
    let headers = response.headers_mut();
    let mut set = |name: HeaderName, value: &'static str| {
        headers.insert(name, HeaderValue::from_static(value))
    };
    set(header::CONTENT_TYPE, "application/json");
    set(header::CACHE_CONTROL, "no-store");
    set(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    match reply.status {
        StatusCode::UNAUTHORIZED => {
            set(header::WWW_AUTHENTICATE, "Bearer");
        }
        StatusCode::METHOD_NOT_ALLOWED => {
            set(header::ALLOW, "GET, POST, DELETE");
        }
        _ => {}
    }
    if let Some(origin) = origin {
        set(header::ACCESS_CONTROL_ALLOW_METHODS, "GET, POST, DELETE");
        set(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            "Authorization, Content-Type, MCP-Protocol-Version, Mcp-Method, Mcp-Name",
        );
        set(header::VARY, "Origin");
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    }
    response
}

struct Inner {
    api: WsServer<Host>,
    mcp: WsServer<Host>,
    tokens: [Token; 2],
    config: Mutex<Config>,
    path: PathBuf,
}

/// The servers with their saved configuration.
#[derive(Clone)]
pub struct Integrations(Arc<Inner>);

impl Integrations {
    /// Nothing listens before [`apply`](Self::apply).
    pub fn new(events: EventSender, service: Service, path: PathBuf) -> Self {
        let config = Config::load(&path);
        let service = Arc::new(service);
        let tokens = Integration::ALL.map(|of| Arc::new(RwLock::new(config.of(of).token.clone())));
        let server = |integration: Integration| {
            let saved = config.of(integration);
            let host = Host {
                integration,
                events: events.clone(),
                token: tokens[integration as usize].clone(),
                service: service.clone(),
            };
            WsServer::new(host, true, saved.port, saved.enabled)
        };
        let (api, mcp) = (server(Integration::Api), server(Integration::Mcp));
        Self(Arc::new(Inner {
            api,
            mcp,
            tokens,
            config: Mutex::new(config),
            path,
        }))
    }

    fn server(&self, integration: Integration) -> &WsServer<Host> {
        match integration {
            Integration::Api => &self.0.api,
            Integration::Mcp => &self.0.mcp,
        }
    }

    /// Starts those that the user has turned on.
    pub async fn apply(&self) {
        let config = self.0.config.lock().await;
        // The tokens are shown from now on, so they may not be others the next time.
        if Config::load(&self.0.path) != *config {
            if let Err(e) = config.save(&self.0.path) {
                log::warn!("The tokens of the integrations will change: {e}");
            }
        }
        drop(config);
        tokio::join!(self.0.api.apply(), self.0.mcp.apply());
    }

    pub async fn status(&self, integration: Integration) -> WsStatus {
        self.server(integration).status().await
    }

    pub async fn start(&self, integration: Integration) -> Result<WsStatus, String> {
        let status = self.server(integration).start().await;
        self.save(integration, &status).await?;
        if status.running {
            Ok(status)
        } else {
            Err(status
                .error
                .unwrap_or_else(|| format!("The {} didn't start", integration.name())))
        }
    }

    pub async fn stop(&self, integration: Integration) -> Result<(), String> {
        let status = self.server(integration).stop().await;
        self.save(integration, &status).await
    }

    /// Moves it to `port`, where it only starts if it should run.
    pub async fn set_port(&self, integration: Integration, port: u16) -> Result<(), String> {
        let status = self.server(integration).set_port(port).await;
        self.save(integration, &status).await?;
        match status.error {
            Some(e) if !status.running => Err(e),
            _ => Ok(()),
        }
    }

    /// Whoever has the old token is locked out at once.
    pub async fn renew_token(&self, integration: Integration) -> Result<(), String> {
        let token = config::new_token();
        let mut config = self.0.config.lock().await;
        config.of_mut(integration).token = token.clone();
        // Even if it can't be saved: the old one may have been leaked.
        let saved = config.save(&self.0.path);
        *self.0.tokens[integration as usize].write().unwrap() = token;
        drop(config);
        self.server(integration).report().await;
        saved
    }

    /// Off, as by default. The tokens stay, so that programs needn't be set up again.
    pub async fn reset(&self) -> Result<(), String> {
        let mut result = Ok(());
        for integration in Integration::ALL {
            let stopped = self.stop(integration).await;
            let moved = self.set_port(integration, integration.default_port()).await;
            result = result.and(stopped).and(moved);
        }
        result
    }

    async fn save(&self, integration: Integration, status: &WsStatus) -> Result<(), String> {
        let mut config = self.0.config.lock().await;
        let server = config.of_mut(integration);
        (server.port, server.enabled) = (status.port, status.enabled);
        config.save(&self.0.path)
    }
}

#[cfg(test)]
mod tests;
