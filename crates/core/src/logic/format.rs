//! Numbers, dates and names as the UI shows them.

/// Like JavaScript's `toFixed`: an exact half rounds up, where Rust would round it to even.
fn to_fixed(value: f64, digits: usize) -> String {
    let scale = 10f64.powi(digits as i32);
    // Only values with this few binary places can lie exactly halfway.
    let may_be_halfway = (value * 2f64.powi(digits as i32 + 1)).fract() == 0.0;
    let scaled = value * scale;
    if may_be_halfway && scaled.fract() == 0.5 {
        return format!("{:.digits$}", scaled.ceil() / scale);
    }
    format!("{value:.digits$}")
}

/// Divides by `step` until the value fits, then adds the matching unit.
fn with_unit(mut value: f64, step: f64, digits: usize, units: &[&str]) -> String {
    let mut unit = 0;
    while value >= step && unit + 1 < units.len() {
        value /= step;
        unit += 1;
    }
    format!("{} {}", to_fixed(value, digits), units[unit])
}

pub fn speed(bytes_per_second: f64) -> String {
    if bytes_per_second > 0.0 {
        with_unit(bytes_per_second, 1024.0, 2, &["B/s", "KB/s", "MB/s", "GB/s", "TB/s"])
    } else {
        "0 B/s".into()
    }
}

pub fn file_size(bytes: f64) -> String {
    if bytes > 0.0 {
        with_unit(bytes, 1024.0, 2, &["B", "KB", "MB", "GB", "TB"])
    } else {
        "Unknown".into()
    }
}

/// Views and likes, e.g. `1.5 K`.
pub fn count(count: i64) -> String {
    if count < 1000 {
        return count.to_string();
    }
    with_unit(count as f64, 1000.0, 1, &["", "K", "M", "B", "T"])
}

/// yt-dlp's `duration_string`, which has no minutes for clips under a minute.
pub fn duration_string(duration: &str) -> String {
    if duration.contains(':') {
        duration.into()
    } else {
        format!("00:{duration}")
    }
}

/// `m:ss` or `h:mm:ss`. A fraction of a second is kept.
pub fn duration(seconds: f64) -> String {
    let hours = (seconds / 3600.0).floor();
    let minutes = (seconds % 3600.0 / 60.0).floor();
    let rest = seconds % 60.0;
    let hours = if hours > 0.0 { format!("{hours}:") } else { String::new() };
    let pad = if rest < 10.0 { "0" } else { "" };
    format!("{hours}{minutes:02}:{pad}{rest}")
}

/// `20240305` becomes `05 Mar 2024`.
pub fn release_date(date: &str) -> String {
    const MONTHS: [&str; 12] =
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let part = |from: usize, len: usize| date.chars().skip(from).take(len).collect::<String>();
    let month = part(4, 2)
        .parse::<usize>()
        .ok()
        .and_then(|month| MONTHS.get(month.checked_sub(1)?))
        .unwrap_or(&"Unknown");
    format!("{} {month} {}", part(6, 2), part(0, 4))
}

pub fn bitrate(kbps: f64) -> String {
    if kbps < 1000.0 {
        format!("{} Kbps", to_fixed(kbps, 1))
    } else {
        format!("{} Mbps", to_fixed(kbps / 1000.0, 1))
    }
}

/// `avc1.64001F` becomes `AVC1`.
pub fn codec(codec: &str) -> String {
    codec.split('.').next().unwrap_or_default().to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speeds() {
        assert_eq!(speed(0.0), "0 B/s");
        assert_eq!(speed(1024.0), "1.00 KB/s");
        assert_eq!(speed(5.0 * 1024.0 * 1024.0), "5.00 MB/s");
        assert_eq!(speed(0.5), "0.50 B/s");
    }

    #[test]
    fn file_sizes() {
        assert_eq!(file_size(0.0), "Unknown");
        assert_eq!(file_size(1536.0), "1.50 KB");
        assert_eq!(file_size(1024f64.powi(3)), "1.00 GB");
    }

    /// The old app printed "1.00 undefined" here.
    #[test]
    fn terabytes_and_beyond_have_a_unit() {
        assert_eq!(file_size(1024f64.powi(4)), "1.00 TB");
        assert_eq!(file_size(5000.0 * 1024f64.powi(4)), "5000.00 TB");
        assert_eq!(speed(1024f64.powi(4)), "1.00 TB/s");
    }

    #[test]
    fn nonsense_sizes_are_unknown() {
        assert_eq!(file_size(-5.0), "Unknown");
        assert_eq!(file_size(f64::NAN), "Unknown");
        assert_eq!(speed(f64::NAN), "0 B/s");
        assert_eq!(speed(-1.0), "0 B/s");
    }

    /// JavaScript rounds an exact half up; Rust's formatter rounds it to even.
    #[test]
    fn exact_halves_round_up_and_near_halves_do_not() {
        assert_eq!(file_size(1152.0), "1.13 KB"); // exactly 1.125
        assert_eq!(bitrate(0.25), "0.3 Kbps");
        assert_eq!(bitrate(1.45), "1.4 Kbps"); // really 1.4499999...
    }

    #[test]
    fn counts() {
        assert_eq!(count(0), "0");
        assert_eq!(count(999), "999");
        assert_eq!(count(1500), "1.5 K");
        assert_eq!(count(1_000_000), "1.0 M");
        assert_eq!(count(2_500_000), "2.5 M");
        assert_eq!(count(3_000_000_000_000_000), "3000.0 T");
    }

    #[test]
    fn duration_strings_are_padded_when_only_seconds_are_given() {
        assert_eq!(duration_string("1:02:03"), "1:02:03");
        assert_eq!(duration_string("12:34"), "12:34");
        assert_eq!(duration_string("45"), "00:45");
    }

    #[test]
    fn durations() {
        assert_eq!(duration(0.0), "00:00");
        assert_eq!(duration(65.0), "01:05");
        assert_eq!(duration(3661.0), "1:01:01");
        assert_eq!(duration(5.5), "00:05.5");
    }

    #[test]
    fn release_dates() {
        assert_eq!(release_date("20240305"), "05 Mar 2024");
        assert_eq!(release_date("20241305"), "05 Unknown 2024");
        assert_eq!(release_date("2024"), " Unknown 2024");
        assert_eq!(release_date("日本"), " Unknown 日本", "must not split a character");
    }

    #[test]
    fn bitrates() {
        assert_eq!(bitrate(128.0), "128.0 Kbps");
        assert_eq!(bitrate(2500.0), "2.5 Mbps");
    }

    #[test]
    fn codecs_keep_only_the_family_name() {
        assert_eq!(codec("avc1.64001F"), "AVC1");
        assert_eq!(codec("opus"), "OPUS");
    }
}
