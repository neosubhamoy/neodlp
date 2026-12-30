//! What the app loads from NeoDLP's website, for `crates/app` only.

use serde_json::Value;
use std::time::Duration;

/// Set while building, for trying it with a website on this computer, such as
/// `http://localhost:4321`. `cargo xtask bundle` never passes it on.
const TEST_WEBSITE: Option<&str> = option_env!("NEODLP_TEST_WEBSITE");
const WEBSITE: &str = match TEST_WEBSITE {
    Some(address) => address,
    None => "https://neodlp.neosubhamoy.com",
};
pub(crate) const IS_TEST: bool = TEST_WEBSITE.is_some();
const TIMEOUT: Duration = Duration::from_secs(20);
/// Far more than there will ever be.
pub(crate) const MAX_BYTES: usize = 256 * 1024;

/// One of the website's addresses.
#[derive(Clone)]
pub(crate) struct Api {
    client: reqwest::Client,
    address: String,
}

impl Api {
    pub fn new(path: &str) -> Self {
        Self::at(format!("{WEBSITE}{path}"))
    }

    pub fn at(address: String) -> Self {
        let client = reqwest::Client::builder()
            .https_only(!cfg!(test) && !IS_TEST)
            .timeout(TIMEOUT)
            .build()
            .expect("the HTTP client can't be set up");
        Self { client, address }
    }

    /// Whether `url` is on a website on this computer, which has no HTTPS.
    pub fn is_test_server(&self, url: &str) -> bool {
        let origin = |url: &str| url::Url::parse(url).ok().map(|url| url.origin());
        IS_TEST && origin(url).is_some_and(|it| Some(it) == origin(&self.address))
    }

    /// From an answer such as `{"items": [..]}`.
    pub async fn items(&self) -> Result<Vec<Value>, String> {
        match read(self.client.get(&self.address)).await?["items"].take() {
            Value::Array(items) => Ok(items),
            _ => Err("The list has no items".into()),
        }
    }

    /// Posts `body` and returns the answer.
    pub async fn ask(&self, body: &Value) -> Result<Value, String> {
        read(self.client.post(&self.address).header("Content-Type", "application/json").body(body.to_string())).await
    }

    pub async fn post(&self, path: &str, body: &Value) -> Result<(), String> {
        let request = self.client.post(format!("{}{path}", self.address)).header("Content-Type", "application/json");
        let response = request.body(body.to_string()).send().await;
        response.and_then(|r| r.error_for_status()).map(|_| ()).map_err(|e| e.to_string())
    }
}

async fn read(request: reqwest::RequestBuilder) -> Result<Value, String> {
    let response = request.send().await;
    let mut response = response.and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Err("The answer is too large".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

    /// Answers every request with `status` and `body` and passes the request on.
    pub async fn serve(path: &str, status: &'static str, body: String) -> (Api, UnboundedReceiver<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = Api::at(format!("http://{}{path}", listener.local_addr().unwrap()));
        let (sender, requests) = unbounded_channel();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut request = String::new();
                let mut buffer = [0; 4096];
                // The body can come after the head.
                while !request.contains("\r\n\r\n") || (request.starts_with("POST") && !request.ends_with('}')) {
                    let Ok(read @ 1..) = socket.read(&mut buffer).await else { break };
                    request.push_str(&String::from_utf8_lossy(&buffer[..read]));
                }
                let _ = sender.send(request);
                let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = socket.write_all((head + &body).as_bytes()).await;
            }
        });
        (api, requests)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn failures_are_errors() {
        for (status, body) in [("500 Internal Server Error", "{\"items\":[]}".into()), ("200 OK", "<html>".into()), ("200 OK", "{}".into()), ("200 OK", " ".repeat(MAX_BYTES + 1))] {
            let (api, _requests) = testing::serve("/", status, body).await;
            assert!(api.items().await.is_err(), "{status}");
        }
    }
}
