//! The browser extension's connection to the app: owns the WebSocket server, its saved config and
//! the request/answer exchange. Each request becomes a [`CoreEvent::ExtensionRequest`]; the UI
//! answers with [`Extension::answer`].

use crate::config::{self, Config};
use crate::events::{CoreEvent, EventSender};
use crate::websocket::{WsHost, WsServer, WsStatus};
use futures_util::future::BoxFuture;
use futures_util::stream::SplitSink;
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::net::TcpStream;
use tokio::sync::{oneshot, Mutex};
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::{header::ORIGIN, StatusCode};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

type Sink = Arc<Mutex<SplitSink<WebSocketStream<TcpStream>, Message>>>;

#[derive(Default)]
struct Link {
    /// The newest connection, for messages the app sends on its own.
    connection: Option<(u64, Sink)>,
    /// The requests waiting for the UI's answer, oldest first.
    waiting: BTreeMap<u64, oneshot::Sender<String>>,
    last_request: u64,
}

struct Host {
    events: EventSender,
    link: Arc<Mutex<Link>>,
    next_id: AtomicU64,
}

impl WsHost for Host {
    fn name(&self) -> &'static str {
        "Extension WebSocket server"
    }

    fn status_changed(&self, status: &WsStatus) {
        self.events.send(CoreEvent::WsState(status.clone()));
    }

    fn serve(&self, stream: TcpStream) -> BoxFuture<'static, ()> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        Box::pin(serve(stream, id, self.events.clone(), self.link.clone()))
    }
}

/// Browsers let every website connect to this computer, but name it in `Origin`. The
/// native-messaging host, the only program meant to connect, doesn't send that header.
#[allow(clippy::result_large_err)] // tungstenite's signature
fn refuse_web_pages(request: &Request, response: Response) -> Result<Response, ErrorResponse> {
    let Some(origin) = request.headers().get(ORIGIN) else { return Ok(response) };
    log::warn!("Refused a web page's connection to the extension server: {origin:?}");
    let mut refusal = ErrorResponse::new(None);
    *refusal.status_mut() = StatusCode::FORBIDDEN;
    Err(refusal)
}

async fn serve(stream: TcpStream, id: u64, events: EventSender, link: Arc<Mutex<Link>>) {
    // Anything that isn't a WebSocket handshake (e.g. a port probe) is just dropped.
    let stream = match tokio_tungstenite::accept_hdr_async(stream, refuse_web_pages).await {
        Ok(stream) => stream,
        Err(e) => {
            log::warn!("Rejected a connection to the extension server: {e}");
            return;
        }
    };
    let (sink, mut messages) = stream.split();
    let sink: Sink = Arc::new(Mutex::new(sink));
    link.lock().await.connection = Some((id, sink.clone()));
    log::info!("The browser extension connected");

    let mut early = None;
    loop {
        let Some(message) = (match early.take() {
            Some(message) => Some(message),
            None => messages.next().await,
        }) else {
            break;
        };
        let Ok(message) = message else { continue };
        let Some(request) = message.to_text().ok().and_then(|t| serde_json::from_str::<Value>(t).ok()) else {
            continue;
        };
        let (answer, mut answered) = oneshot::channel();
        let request_id = {
            let mut link = link.lock().await;
            link.last_request += 1;
            let request_id = link.last_request;
            link.waiting.insert(request_id, answer);
            request_id
        };
        events.send(CoreEvent::ExtensionRequest { id: request_id, request });
        // Nobody waits any more once the connection is closed, e.g. because the tab was.
        let answer = tokio::select! {
            answer = &mut answered => Some(answer),
            next = messages.next() => match next {
                Some(Ok(next)) if !next.is_close() => {
                    early = Some(Ok(next));
                    Some(answered.await)
                }
                _ => None,
            },
        };
        let Some(answer) = answer else {
            link.lock().await.waiting.remove(&request_id);
            break;
        };
        let answer = answer.unwrap_or_else(|e| format!("Error receiving response: {e:?}"));
        let _ = sink.lock().await.send(Message::text(answer)).await;
    }

    log::info!("The browser extension disconnected");
    let mut link = link.lock().await;
    // A newer connection may have taken over in the meantime.
    if link.connection.as_ref().is_some_and(|(current, _)| *current == id) {
        link.connection = None;
    }
}

struct Inner {
    server: WsServer<Host>,
    link: Arc<Mutex<Link>>,
    config: Mutex<Config>,
    config_path: PathBuf,
}

#[derive(Clone)]
pub struct Extension(Arc<Inner>);

impl Extension {
    /// Reads the saved port and on/off choice from `config_path`. Nothing listens before
    /// [`apply`](Self::apply).
    pub fn new(events: EventSender, supported: bool, config_path: PathBuf) -> Self {
        let config = config::load_from(&config_path);
        let link = Arc::new(Mutex::new(Link::default()));
        let host = Host { events, link: link.clone(), next_id: AtomicU64::new(0) };
        Self(Arc::new(Inner {
            server: WsServer::new(host, supported, config.port, config.enabled),
            link,
            config: Mutex::new(config),
            config_path,
        }))
    }

    /// Starts the server at launch, unless the user had stopped it.
    pub async fn apply(&self) -> WsStatus {
        self.0.server.apply().await
    }

    pub async fn status(&self) -> WsStatus {
        self.0.server.status().await
    }

    pub async fn config(&self) -> Config {
        self.0.config.lock().await.clone()
    }

    pub async fn start(&self) -> Result<WsStatus, String> {
        let status = self.0.server.start().await;
        if !status.supported {
            return Err("The extension server isn't available in the Flatpak version".into());
        }
        self.save(&status).await?;
        if status.running {
            Ok(status)
        } else {
            Err(status.error.unwrap_or_else(|| "The extension server didn't start".into()))
        }
    }

    pub async fn stop(&self) -> Result<WsStatus, String> {
        let status = self.0.server.stop().await;
        self.forget_connection().await;
        if status.supported {
            self.save(&status).await?;
        }
        Ok(status)
    }

    /// Moves the server to `port` (restarting it there only if it should run) and saves the port.
    pub async fn set_port(&self, port: u16) -> Result<Config, String> {
        let status = self.0.server.set_port(port).await;
        self.forget_connection().await;
        let config = self.save(&status).await?;
        match status.error {
            Some(e) if !status.running => Err(e),
            _ => Ok(config),
        }
    }

    /// Resets the port to the default; a stopped server stays stopped.
    pub async fn reset(&self) -> Result<Config, String> {
        self.set_port(Config::default().port).await
    }

    /// Answers a request. Does nothing if nobody waits for it any more.
    pub async fn answer(&self, id: u64, answer: String) {
        if let Some(waiting) = self.0.link.lock().await.waiting.remove(&id) {
            let _ = waiting.send(answer);
        }
    }

    /// Answers the newest request that is waiting, if any.
    pub async fn respond(&self, answer: String) -> Result<(), String> {
        match self.0.link.lock().await.waiting.pop_last() {
            Some((_, waiting)) => waiting.send(answer).map_err(|e| format!("Failed to send response: {e:?}")),
            None => Ok(()),
        }
    }

    pub async fn send(&self, message: String) -> Result<(), String> {
        let sink = self.0.link.lock().await.connection.as_ref().map(|(_, sink)| sink.clone());
        let sink = sink.ok_or("No active WebSocket connection")?;
        let sent = sink.lock().await.send(Message::text(message)).await;
        sent.map_err(|e| format!("Failed to send message: {e}"))
    }

    async fn forget_connection(&self) {
        *self.0.link.lock().await = Link::default();
    }

    async fn save(&self, status: &WsStatus) -> Result<Config, String> {
        let mut config = self.0.config.lock().await;
        config.port = status.port;
        config.enabled = status.enabled;
        config::save_to(&self.0.config_path, &config)?;
        Ok(config.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{channel, EventReceiver};
    use futures_util::{SinkExt, StreamExt};
    use serde_json::json;
    use std::time::Duration;
    use tokio::net::TcpStream;
    use tokio::time::timeout;
    use tokio_tungstenite::tungstenite::Message;
    use tokio_tungstenite::{client_async, WebSocketStream};

    struct Fixture {
        extension: Extension,
        events: EventReceiver,
        dir: tempfile::TempDir,
        port: u16,
    }

    fn free_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    fn fixture(enabled: bool, supported: bool) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let port = free_port();
        let path = dir.path().join("sub/msghost-config.json");
        config::save_to(&path, &Config { port, enabled }).unwrap();
        let (sender, events) = channel();
        Fixture { extension: Extension::new(sender, supported, path), events, dir, port }
    }

    impl Fixture {
        fn saved(&self) -> Config {
            config::load_from(&self.dir.path().join("sub/msghost-config.json"))
        }

        async fn next_request(&mut self) -> serde_json::Value {
            timeout(Duration::from_secs(5), async {
                loop {
                    if let CoreEvent::ExtensionRequest { request: value, .. } = self.events.recv().await.unwrap() {
                        return value;
                    }
                }
            })
            .await
            .expect("no request arrived")
        }
    }

    async fn connect(port: u16) -> WebSocketStream<TcpStream> {
        let stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        client_async(format!("ws://127.0.0.1:{port}"), stream).await.unwrap().0
    }

    async fn read(client: &mut WebSocketStream<TcpStream>) -> String {
        let message = timeout(Duration::from_secs(5), client.next()).await.expect("no reply");
        message.unwrap().unwrap().into_text().unwrap().to_string()
    }

    #[tokio::test]
    async fn a_request_reaches_the_ui_and_its_answer_goes_back() {
        let mut f = fixture(true, true);
        f.extension.apply().await;
        let mut client = connect(f.port).await;
        client.send(Message::text(r#"{"command":"download","url":"https://x/日本"}"#)).await.unwrap();

        assert_eq!(f.next_request().await, json!({"command": "download", "url": "https://x/日本"}));
        f.extension.respond("done".into()).await.unwrap();
        assert_eq!(read(&mut client).await, "done");
    }

    #[tokio::test]
    async fn several_requests_on_one_connection_are_answered_in_turn() {
        let mut f = fixture(true, true);
        f.extension.apply().await;
        let mut client = connect(f.port).await;
        for n in 0..3 {
            client.send(Message::text(json!({ "n": n }).to_string())).await.unwrap();
            assert_eq!(f.next_request().await, json!({ "n": n }));
            f.extension.respond(format!("answer {n}")).await.unwrap();
            assert_eq!(read(&mut client).await, format!("answer {n}"));
        }
    }

    #[tokio::test]
    async fn text_that_is_not_json_is_skipped() {
        let mut f = fixture(true, true);
        f.extension.apply().await;
        let mut client = connect(f.port).await;
        client.send(Message::text("not json")).await.unwrap();
        client.send(Message::text(r#"{"ok":true}"#)).await.unwrap();
        assert_eq!(f.next_request().await, json!({"ok": true}));
    }

    #[tokio::test]
    async fn an_older_connection_closing_does_not_cut_off_the_newer_one() {
        let mut f = fixture(true, true);
        f.extension.apply().await;
        let mut old = connect(f.port).await;
        old.send(Message::text("{}")).await.unwrap();
        f.next_request().await;
        f.extension.respond("old".into()).await.unwrap();
        read(&mut old).await;

        let mut new = connect(f.port).await;
        new.send(Message::text(r#"{"from":"new"}"#)).await.unwrap();
        f.next_request().await;
        old.close(None).await.unwrap();
        while old.next().await.is_some() {}
        tokio::time::sleep(Duration::from_millis(50)).await;

        f.extension.respond("new".into()).await.unwrap();
        assert_eq!(read(&mut new).await, "new");
        f.extension.send("pushed".into()).await.unwrap();
        assert_eq!(read(&mut new).await, "pushed");
    }

    /// The native-messaging host opens a connection per request, and the UI may never answer.
    #[tokio::test]
    async fn an_unanswered_request_does_not_block_later_connections() {
        let mut f = fixture(true, true);
        f.extension.apply().await;
        let mut open = Vec::new();
        for n in 0..3 {
            let mut client = connect(f.port).await;
            client.send(Message::text(json!({ "n": n }).to_string())).await.unwrap();
            assert_eq!(f.next_request().await, json!({ "n": n }));
            open.push(client);
        }
        f.extension.respond("last".into()).await.unwrap();
        assert_eq!(read(&mut open[2]).await, "last");
    }

    /// Lookups take different times, so answers don't come in the order of the requests.
    #[tokio::test]
    async fn each_request_gets_its_own_answer() {
        let mut f = fixture(true, true);
        f.extension.apply().await;
        let (mut first, mut second) = (connect(f.port).await, connect(f.port).await);
        let mut ids = Vec::new();
        for client in [&mut first, &mut second] {
            client.send(Message::text("{}")).await.unwrap();
            ids.push(loop {
                let event = timeout(Duration::from_secs(5), f.events.recv()).await.unwrap().unwrap();
                if let CoreEvent::ExtensionRequest { id, .. } = event {
                    break id;
                }
            });
        }
        f.extension.answer(ids[1], "second".into()).await;
        assert_eq!(read(&mut second).await, "second");
        f.extension.answer(ids[0], "first".into()).await;
        assert_eq!(read(&mut first).await, "first");
    }

    #[tokio::test]
    async fn a_request_is_forgotten_when_its_connection_closes() {
        let mut f = fixture(true, true);
        f.extension.apply().await;
        let mut client = connect(f.port).await;
        client.send(Message::text("{}")).await.unwrap();
        f.next_request().await;
        client.close(None).await.unwrap();
        timeout(Duration::from_secs(5), async {
            while !f.extension.0.link.lock().await.waiting.is_empty() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("it still waits");
    }

    #[tokio::test]
    async fn sending_needs_a_connection() {
        let f = fixture(true, true);
        f.extension.apply().await;
        assert_eq!(f.extension.send("hi".into()).await, Err("No active WebSocket connection".into()));
        // An answer nobody waits for is not an error.
        f.extension.respond("late".into()).await.unwrap();
    }

    #[tokio::test]
    async fn a_plain_tcp_probe_does_no_harm() {
        use tokio::io::AsyncWriteExt;
        let mut f = fixture(true, true);
        f.extension.apply().await;
        let mut probe = TcpStream::connect(("127.0.0.1", f.port)).await.unwrap();
        probe.write_all(b"hello\r\n\r\n").await.unwrap();
        drop(probe);
        let mut client = connect(f.port).await;
        client.send(Message::text("{}")).await.unwrap();
        f.next_request().await;
    }

    /// Any website may open a connection to this computer. Browsers always name the page in
    /// `Origin`, which the native-messaging host never sends.
    #[tokio::test]
    async fn web_pages_are_refused_and_do_not_disturb_the_extension() {
        use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Error};
        let mut f = fixture(true, true);
        f.extension.apply().await;
        let mut client = connect(f.port).await;
        client.send(Message::text(r#"{"from":"host"}"#)).await.unwrap();
        f.next_request().await;

        for origin in ["https://evil.example", "http://localhost:3000", "null", ""] {
            let mut request = format!("ws://127.0.0.1:{}", f.port).into_client_request().unwrap();
            request.headers_mut().insert("Origin", origin.parse().unwrap());
            let stream = TcpStream::connect(("127.0.0.1", f.port)).await.unwrap();
            match client_async(request, stream).await {
                Err(Error::Http(response)) => assert_eq!(response.status(), 403, "{origin}"),
                other => panic!("{origin:?} wasn't refused: {other:?}"),
            }
        }

        f.extension.respond("answer".into()).await.unwrap();
        assert_eq!(read(&mut client).await, "answer");
        f.extension.send("pushed".into()).await.unwrap();
        assert_eq!(read(&mut client).await, "pushed");
    }

    #[tokio::test]
    async fn stopping_disconnects_and_is_remembered() {
        let f = fixture(true, true);
        f.extension.apply().await;
        let mut client = connect(f.port).await;
        let status = f.extension.stop().await.unwrap();
        assert!(!status.running);
        assert!(!f.saved().enabled);
        assert!(!matches!(timeout(Duration::from_secs(5), client.next()).await.unwrap(), Some(Ok(_))));
        assert!(f.extension.send("hi".into()).await.is_err());

        assert!(f.extension.start().await.unwrap().running);
        assert!(f.saved().enabled);
    }

    #[tokio::test]
    async fn status_changes_are_events() {
        let mut f = fixture(true, true);
        let status = f.extension.apply().await;
        assert!(status.running);
        assert!(matches!(f.events.recv().await, Some(CoreEvent::WsState(s)) if s == status));
    }

    #[tokio::test]
    async fn changing_and_resetting_the_port_are_saved_and_keep_a_stopped_server_stopped() {
        let f = fixture(false, true);
        f.extension.apply().await;
        let new = free_port();
        let config = f.extension.set_port(new).await.unwrap();
        assert_eq!((config.port, config.enabled), (new, false));
        assert_eq!(f.saved().port, new);
        assert_eq!(f.extension.config().await.port, new);

        assert_eq!(f.extension.reset().await.unwrap().port, Config::default().port);
        assert_eq!(f.saved().port, Config::default().port);
        assert!(!f.extension.status().await.running);
    }

    #[tokio::test]
    async fn a_busy_port_is_an_error_but_is_saved() {
        let f = fixture(true, true);
        f.extension.apply().await;
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        assert!(f.extension.set_port(port).await.unwrap_err().contains(&port.to_string()));
        assert_eq!(f.saved().port, port);
    }

    #[tokio::test]
    async fn flatpak_never_starts_it_or_saves_anything() {
        let f = fixture(true, false);
        assert!(!f.extension.apply().await.running);
        assert_eq!(
            f.extension.start().await,
            Err("The extension server isn't available in the Flatpak version".into())
        );
        f.extension.stop().await.unwrap();
        assert!(f.saved().enabled, "nothing may be saved");
    }
}
