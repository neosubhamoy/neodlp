//! The rules for what can be typed into a form. An error is the message shown under the field.

use url::Url;

fn checked_url(input: &str, name: &str) -> Result<String, String> {
    if input.is_empty() {
        return Err(format!("{name} is required"));
    }
    let url = input.trim();
    Url::parse(url).map_err(|_| "Invalid URL format")?;
    Ok(url.into())
}

pub fn search_url(input: &str) -> Result<String, String> {
    checked_url(input, "URL")
}

pub fn proxy_url(input: &str) -> Result<String, String> {
    checked_url(input, "Proxy URL")
}

/// A text field that must be filled in.
pub struct Text {
    required: &'static str,
}

pub const FILENAME_TEMPLATE: Text = Text { required: "Filename Template is required" };
pub const COMMAND_LABEL: Text = Text { required: "Label is required" };
pub const COMMAND_ARGS: Text = Text { required: "Arguments are required" };

impl Text {
    pub fn check(&self, input: &str) -> Result<String, String> {
        if input.is_empty() { Err(self.required.into()) } else { Ok(input.into()) }
    }
}

/// A whole number within limits.
pub struct Number {
    pub name: &'static str,
    pub min: u32,
    pub max: u32,
    /// What the limits are called in messages.
    limits: [&'static str; 2],
}

const SECONDS: [&str; 2] = ["1 second", "3600 seconds (1 hour)"];

/// In bytes per second.
pub const RATE_LIMIT: Number = Number {
    name: "Rate Limit",
    min: 1024,
    max: 104_857_600,
    limits: ["1024 bytes/s (1 KB/s)", "104857600 bytes/s (100 MB/s)"],
};
pub const MIN_SLEEP_INTERVAL: Number = Number {
    name: "Minimum Sleep Interval",
    min: 1,
    max: 3600,
    limits: SECONDS,
};
pub const MAX_SLEEP_INTERVAL: Number = Number {
    name: "Maximum Sleep Interval",
    min: 1,
    max: 3600,
    limits: SECONDS,
};
pub const REQUEST_SLEEP_INTERVAL: Number = Number {
    name: "Request Sleep Interval",
    min: 1,
    max: 3600,
    limits: SECONDS,
};
pub const POT_SERVER_PORT: Number = Number {
    name: "POT Server Port",
    min: 4000,
    max: 5000,
    limits: ["4000", "5000"],
};
pub const WEBSOCKET_PORT: Number = Number {
    name: "Websocket Port",
    min: 50000,
    max: 60000,
    limits: ["50000", "60000"],
};
/// Of the HTTP API.
pub const API_PORT: Number = Number {
    name: "API Port",
    ..WEBSOCKET_PORT
};
/// Of the MCP server.
pub const MCP_PORT: Number = Number {
    name: "MCP Port",
    ..WEBSOCKET_PORT
};

impl Number {
    pub fn check(&self, input: &str) -> Result<u32, String> {
        let Self { name, limits: [lowest, highest], .. } = self;
        let input = input.trim();
        // An empty field counts as 0, as it did in the old form.
        let number = if input.is_empty() { Some(0.0) } else { input.parse::<f64>().ok() };
        // Rust also reads "inf" and "nan", and turns numbers that are too large into infinity.
        let Some(number) = number.filter(|number| number.is_finite()) else {
            return Err(format!("{name} must be a valid number"));
        };
        if number.fract() != 0.0 {
            Err(format!("{name} must be an integer"))
        } else if number < f64::from(self.min) {
            Err(format!("{name} must be at least {lowest}"))
        } else if number > f64::from(self.max) {
            Err(format!("{name} must be at most {highest}"))
        } else {
            Ok(number as u32)
        }
    }
}

/// The messages under the two sleep interval fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SleepIntervalErrors {
    pub min: Option<String>,
    pub max: Option<String>,
}

/// The sleep between downloads is a random time between the two.
pub fn sleep_intervals(min: &str, max: &str) -> Result<(u32, u32), SleepIntervalErrors> {
    match (MIN_SLEEP_INTERVAL.check(min), MAX_SLEEP_INTERVAL.check(max)) {
        (Ok(min), Ok(max)) if min <= max => Ok((min, max)),
        (Ok(_), Ok(_)) => Err(SleepIntervalErrors {
            min: None,
            max: Some("Maximum Sleep Interval must not be less than the minimum".into()),
        }),
        (min, max) => Err(SleepIntervalErrors { min: min.err(), max: max.err() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_trimmed_and_need_a_scheme() {
        assert_eq!(search_url(" https://youtube.com/watch?v=1 ").unwrap(), "https://youtube.com/watch?v=1");
        assert_eq!(search_url(""), Err("URL is required".into()));
        for bad in [" ", "example.com", "//a.com", "http://", "http://a b.com", "http://a.com:99999", "http://%zz"] {
            assert_eq!(search_url(bad), Err("Invalid URL format".into()), "{bad}");
        }
        for good in ["HTTP://A.com", "https://日本.jp/パス", "https://a.com/a b", "http://[::1]:80", "ytsearch:cats"] {
            assert_eq!(search_url(good).unwrap(), good);
        }
    }

    #[test]
    fn proxies_accept_any_scheme() {
        assert_eq!(proxy_url("socks5://127.0.0.1:1080").unwrap(), "socks5://127.0.0.1:1080");
        assert_eq!(proxy_url("http://user:p@h:80").unwrap(), "http://user:p@h:80");
        assert_eq!(proxy_url(""), Err("Proxy URL is required".into()));
        assert_eq!(proxy_url("127.0.0.1"), Err("Invalid URL format".into()));
    }

    #[test]
    fn text_must_not_be_empty() {
        assert_eq!(FILENAME_TEMPLATE.check("%(title)s").unwrap(), "%(title)s");
        assert_eq!(FILENAME_TEMPLATE.check(""), Err("Filename Template is required".into()));
        assert_eq!(COMMAND_LABEL.check(""), Err("Label is required".into()));
        assert_eq!(COMMAND_ARGS.check(""), Err("Arguments are required".into()));
        assert_eq!(COMMAND_LABEL.check(" ").unwrap(), " ", "spaces have always been allowed");
    }

    #[test]
    fn numbers_have_the_documented_limits() {
        let limits = |n: &Number| (n.check(&n.min.to_string()), n.check(&n.max.to_string()));
        for (field, min, max, low, high) in [
            (&RATE_LIMIT, 1024, 104_857_600,
                "Rate Limit must be at least 1024 bytes/s (1 KB/s)", "Rate Limit must be at most 104857600 bytes/s (100 MB/s)"),
            (&MIN_SLEEP_INTERVAL, 1, 3600,
                "Minimum Sleep Interval must be at least 1 second", "Minimum Sleep Interval must be at most 3600 seconds (1 hour)"),
            (&MAX_SLEEP_INTERVAL, 1, 3600,
                "Maximum Sleep Interval must be at least 1 second", "Maximum Sleep Interval must be at most 3600 seconds (1 hour)"),
            (&REQUEST_SLEEP_INTERVAL, 1, 3600,
                "Request Sleep Interval must be at least 1 second", "Request Sleep Interval must be at most 3600 seconds (1 hour)"),
            (&POT_SERVER_PORT, 4000, 5000, "POT Server Port must be at least 4000", "POT Server Port must be at most 5000"),
            (&WEBSOCKET_PORT, 50000, 60000, "Websocket Port must be at least 50000", "Websocket Port must be at most 60000"),
        ] {
            assert_eq!(limits(field), (Ok(min), Ok(max)));
            assert_eq!(field.check(&(min - 1).to_string()), Err(low.into()));
            assert_eq!(field.check(&(max + 1).to_string()), Err(high.into()));
        }
    }

    /// Checked against the old form's zod schema.
    #[test]
    fn numbers_are_read_like_the_old_form_did() {
        assert_eq!(RATE_LIMIT.check(" 2048 "), Ok(2048));
        assert_eq!(RATE_LIMIT.check("1e5"), Ok(100_000));
        assert_eq!(RATE_LIMIT.check("2048.0"), Ok(2048));
        assert_eq!(RATE_LIMIT.check("1024.5"), Err("Rate Limit must be an integer".into()));
        for bad in ["abc", "1_000", "NaN", "Infinity", "infinity", "inf", "1e400"] {
            assert_eq!(RATE_LIMIT.check(bad), Err("Rate Limit must be a valid number".into()), "{bad}");
        }
        for low in ["", " ", "-5"] {
            assert_eq!(RATE_LIMIT.check(low), Err("Rate Limit must be at least 1024 bytes/s (1 KB/s)".into()));
        }
    }

    /// yt-dlp refuses to run with these the wrong way round.
    #[test]
    fn the_shortest_sleep_may_not_exceed_the_longest() {
        assert_eq!(sleep_intervals("10", "20"), Ok((10, 20)));
        assert_eq!(sleep_intervals("10", "10"), Ok((10, 10)));
        let error = |min, max| sleep_intervals(min, max).unwrap_err();
        let reversed = error("20", "10");
        assert_eq!(reversed.min, None);
        assert_eq!(reversed.max.as_deref(), Some("Maximum Sleep Interval must not be less than the minimum"));
        let both = error("0", "abc");
        assert_eq!(both.min.as_deref(), Some("Minimum Sleep Interval must be at least 1 second"));
        assert_eq!(both.max.as_deref(), Some("Maximum Sleep Interval must be a valid number"));
        assert_eq!(error("5000", "10").max, None, "the maximum is fine; the minimum has its own message");
    }
}
