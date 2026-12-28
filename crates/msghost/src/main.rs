//! The program the browser starts for each message of the extension. It passes the message on to
//! the app and the app's answer back.

mod config;
mod launch;

use config::load_config;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::error::Error;
use std::io::{self, Read, Write};
use std::time::{Duration, Instant};
use tokio::net::TcpStream;
use tokio::time::sleep;
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message, MaybeTlsStream, WebSocketStream};

type Connection = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// A cold start from a slow disk takes a while.
const START_LIMIT: Duration = Duration::from_secs(25);
/// The app may be starting already.
const PATIENCE: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_millis(250);

fn read_message(input: &mut impl Read) -> Result<String, Box<dyn Error>> {
    let mut length = [0u8; 4];
    input.read_exact(&mut length)?;
    let mut message = vec![0u8; u32::from_ne_bytes(length) as usize];
    input.read_exact(&mut message)?;
    Ok(String::from_utf8(message)?)
}

fn write_message(output: &mut impl Write, message: &Value) -> io::Result<()> {
    let message = message.to_string();
    output.write_all(&(message.len() as u32).to_ne_bytes())?;
    output.write_all(message.as_bytes())?;
    output.flush()
}

/// `code` tells the extension what to say about it.
fn failure(code: &str, message: &str) -> Value {
    json!({ "status": "error", "code": code, "message": message })
}

async fn connect(port: u16, patience: Duration) -> Option<Connection> {
    // Not "localhost": Windows tries IPv6 first and takes seconds to give up.
    let url = format!("ws://127.0.0.1:{port}");
    let start = Instant::now();
    loop {
        match connect_async(&url).await {
            Ok((connection, _)) => return Some(connection),
            Err(e) if start.elapsed() >= patience => {
                eprintln!("Could not connect to NeoDLP: {e}");
                return None;
            }
            Err(_) => sleep(RETRY).await,
        }
    }
}

/// Connects to the app. If the message says so, the app is started first when it isn't running.
async fn reach_app(request: &Value) -> Result<Connection, Value> {
    let config = load_config();
    let may_start = request["launch"] == true;
    let patience = if may_start || request["command"] == "ping" { Duration::ZERO } else { PATIENCE };
    if let Some(connection) = connect(config.port, patience).await {
        return Ok(connection);
    }
    if !config.enabled {
        return Err(failure("server_off", "The extension server is turned off in NeoDLP's settings"));
    }
    if !may_start {
        return Err(failure("not_running", "NeoDLP is not running"));
    }
    let own_path = std::env::current_exe().ok();
    let Some(app) = own_path.and_then(|path| launch::find_app(&path)) else {
        return Err(failure("no_app", "NeoDLP was not found"));
    };
    if let Err(e) = launch::start(&app) {
        return Err(failure("not_running", &format!("NeoDLP could not be started: {e}")));
    }
    connect(config.port, START_LIMIT).await.ok_or_else(|| failure("not_running", "NeoDLP did not start in time"))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let input = read_message(&mut io::stdin())?;
    let mut output = io::stdout();
    write_message(&mut output, &json!({ "status": "received", "message": "Message received by native host" }))?;
    let request: Value = serde_json::from_str(&input)?;

    let mut connection = match reach_app(&request).await {
        Ok(connection) => connection,
        Err(failure) => {
            write_message(&mut output, &failure)?;
            return Ok(());
        }
    };
    connection.send(Message::Text(request.to_string().into())).await?;
    let answer = loop {
        match connection.next().await {
            Some(Ok(Message::Text(text))) => break json!({ "status": "success", "response": text.to_string() }),
            Some(Ok(Message::Close(_))) | Some(Err(_)) | None => {
                break failure("not_running", "NeoDLP closed the connection")
            }
            Some(Ok(_)) => {}
        }
    };
    write_message(&mut output, &answer)?;
    let _ = connection.close(None).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_keep_their_text() {
        let mut bytes = Vec::new();
        write_message(&mut bytes, &json!({ "title": "日本" })).unwrap();
        assert_eq!(read_message(&mut bytes.as_slice()).unwrap(), r#"{"title":"日本"}"#);
    }

    #[test]
    fn a_message_that_ends_early_is_an_error() {
        assert!(read_message(&mut [9u8, 0, 0, 0, b'x'].as_slice()).is_err());
    }
}
