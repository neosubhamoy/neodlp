//! Tells NeoDLP's website once a day that someone uses the app, for `crates/app` only and unless the
//! user turned it off. There is no ID: the app remembers itself on which day it was counted last.

use crate::website::{Api, IS_TEST};
use serde_json::json;

#[derive(Clone)]
pub struct Activity(Api);

impl Default for Activity {
    fn default() -> Self {
        Self(Api::new("/api/active"))
    }
}

impl Activity {
    /// Returns the day it was counted for, such as `2026-12-30`. `last` is the previous one, by
    /// which the website knows whether this month is new as well.
    pub async fn report(&self, last: Option<&str>) -> Result<String, String> {
        // Whoever works on the app isn't one of its users.
        if cfg!(all(debug_assertions, not(test))) && !IS_TEST {
            return Err("Development builds aren't counted".into());
        }
        let answer = self.0.ask(&json!({ "last": last })).await?;
        answer["day"].as_str().map(Into::into).ok_or_else(|| "The answer has no day".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::website::testing::serve;
    use serde_json::Value;

    #[tokio::test]
    async fn only_the_last_day_is_sent() {
        let (api, mut requests) = serve("/api/active", "200 OK", json!({ "day": "2026-12-30" }).to_string()).await;
        let activity = Activity(api);
        for last in [None, Some("2026-12-29")] {
            assert_eq!(activity.report(last).await.unwrap(), "2026-12-30");
            let request = requests.recv().await.unwrap();
            assert!(request.starts_with("POST /api/active HTTP"));
            let (head, body) = request.split_once("\r\n\r\n").unwrap();
            assert_eq!(serde_json::from_str::<Value>(body).unwrap(), json!({ "last": last }));
            assert!(!head.to_lowercase().contains("user-agent"), "{head}");
        }
    }

    #[tokio::test]
    async fn other_answers_are_errors() {
        for (status, body) in [("429 Too Many Requests", ""), ("200 OK", "{}"), ("200 OK", "<html>")] {
            let (api, _requests) = serve("/api/active", status, body.into()).await;
            assert!(Activity(api).report(None).await.is_err(), "{status} {body}");
        }
    }
}
