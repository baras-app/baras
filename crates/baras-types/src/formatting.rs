fn europeanize(s: &str) -> String {
    // Global swap is safe: formatted strings are purely numeric (optional K/M/% suffix)
    let mut result = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '.' => result.push(','),
            ',' => result.push('.'),
            _ => result.push(c),
        }
    }
    result
}

#[inline]
fn maybe_eu(s: String, european: bool) -> String {
    if european { europeanize(&s) } else { s }
}

pub fn format_compact(n: i64, european: bool) -> String {
    let s = if n >= 1_000_000 {
        format!("{:.2}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.2}K", n as f64 / 1_000.0)
    } else {
        format!("{}", n)
    };
    maybe_eu(s, european)
}

pub fn format_compact_f64(n: f64, european: bool) -> String {
    let n_abs = n.abs();
    let s = if n_abs >= 1_000_000.0 {
        format!("{:.2}M", n / 1_000_000.0)
    } else if n_abs >= 1_000.0 {
        format!("{:.2}K", n / 1_000.0)
    } else {
        // An empty sum is -0.0; adding 0.0 keeps that from printing as "-0"
        format!("{:.0}", n.round() + 0.0)
    };
    maybe_eu(s, european)
}

/// Empty for zero, as the combat log shows it
pub fn format_thousands(n: i32) -> String {
    if n == 0 {
        return String::new();
    }
    let s = n.abs().to_string();
    let mut result = String::new();
    for (i, c) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            result.insert(0, ',');
        }
        result.insert(0, c);
    }
    if n < 0 {
        result.insert(0, '-');
    }
    result
}

pub fn format_thousands_eu(s: &str, european: bool) -> String {
    if european {
        // Only `,` separators, so a plain replace is safe
        s.replace(',', ".")
    } else {
        s.to_string()
    }
}

pub fn format_pct(n: f64, european: bool) -> String {
    maybe_eu(format!("{:.1}%", n), european)
}

pub fn format_pct_ratio(count: i64, total: i64, european: bool) -> String {
    if total == 0 {
        return "0%".to_string();
    }
    format_pct(count as f64 / total as f64 * 100.0, european)
}

pub fn format_pct_f32(n: f32, european: bool) -> String {
    maybe_eu(format!("{:.1}%", n), european)
}

pub fn format_decimal(n: f32, precision: usize, european: bool) -> String {
    maybe_eu(format!("{:.prec$}", n, prec = precision), european)
}

pub fn format_decimal_f64(n: f64, precision: usize, european: bool) -> String {
    maybe_eu(format!("{:.prec$}", n, prec = precision), european)
}

pub fn format_f32_1(n: f32, european: bool) -> String {
    format_decimal(n, 1, european)
}

pub fn format_countdown(secs: f32, suffix: &str, zero_label: &str, european: bool) -> String {
    if secs <= 0.0 {
        return zero_label.to_string();
    }
    if secs >= 60.0 {
        let mins = (secs / 60.0).floor() as u32;
        let remaining_secs = (secs % 60.0).floor() as u32;
        format!("{}:{:02}", mins, remaining_secs)
    } else if secs >= 10.0 {
        format!("{:.0}{}", secs, suffix)
    } else {
        maybe_eu(format!("{:.1}{}", secs, suffix), european)
    }
}

pub fn format_countdown_compact(secs: f32, zero_label: &str, european: bool) -> String {
    if secs <= 0.0 {
        return zero_label.to_string();
    }
    if secs >= 60.0 {
        let mins = (secs / 60.0).floor() as u32;
        format!("{}m", mins)
    } else if secs >= 10.0 {
        format!("{:.0}", secs)
    } else {
        maybe_eu(format!("{:.1}", secs), european)
    }
}

pub fn format_duration(secs: i64) -> String {
    let (hours, mins, secs) = (secs / 3600, secs % 3600 / 60, secs % 60);
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins}:{secs:02}")
    }
}

pub fn format_duration_f32(secs: f32) -> String {
    let total_secs = secs.round() as i64;
    format_duration(total_secs)
}

pub fn format_duration_ms(secs: f32) -> String {
    let total_ms = (secs * 1000.0).round() as u64;
    let mins = total_ms / 60_000;
    let remaining_ms = total_ms % 60_000;
    let whole_secs = remaining_ms / 1000;
    let ms = remaining_ms % 1000;
    format!("{}:{:02}.{:03}", mins, whole_secs, ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_compact() {
        assert_eq!(format_compact(0, false), "0");
        assert_eq!(format_compact(500, false), "500");
        assert_eq!(format_compact(999, false), "999");
        assert_eq!(format_compact(1_000, false), "1.00K");
        assert_eq!(format_compact(1_500, false), "1.50K");
        assert_eq!(format_compact(9_990, false), "9.99K");
        assert_eq!(format_compact(10_000, false), "10.00K");
        assert_eq!(format_compact(15_000, false), "15.00K");
        assert_eq!(format_compact(999_990, false), "999.99K");
        assert_eq!(format_compact(1_000_000, false), "1.00M");
        assert_eq!(format_compact(1_500_000, false), "1.50M");
    }

    #[test]
    fn test_format_compact_european() {
        assert_eq!(format_compact(500, true), "500");
        assert_eq!(format_compact(1_500, true), "1,50K");
        assert_eq!(format_compact(15_000, true), "15,00K");
        assert_eq!(format_compact(1_500_000, true), "1,50M");
    }

    #[test]
    fn test_format_compact_f64() {
        assert_eq!(format_compact_f64(500.0, false), "500");
        assert_eq!(format_compact_f64(1_500.0, false), "1.50K");
        assert_eq!(format_compact_f64(1_500_000.0, false), "1.50M");
        assert_eq!(format_compact_f64(1_500.0, true), "1,50K");
    }

    #[test]
    fn test_format_thousands() {
        assert_eq!(format_thousands(0), "");
        assert_eq!(format_thousands(500), "500");
        assert_eq!(format_thousands(1_500), "1,500");
        assert_eq!(format_thousands(1_500_000), "1,500,000");
        assert_eq!(format_thousands(-1_500), "-1,500");
    }

    #[test]
    fn test_format_thousands_eu() {
        assert_eq!(format_thousands_eu("1,500,000", false), "1,500,000");
        assert_eq!(format_thousands_eu("1,500,000", true), "1.500.000");
        assert_eq!(format_thousands_eu("500", true), "500");
    }

    #[test]
    fn test_format_pct() {
        assert_eq!(format_pct(42.7, false), "42.7%");
        assert_eq!(format_pct(42.7, true), "42,7%");
        assert_eq!(format_pct(0.0, false), "0.0%");
        assert_eq!(format_pct(100.0, false), "100.0%");
    }

    #[test]
    fn test_format_pct_ratio() {
        assert_eq!(format_pct_ratio(3, 10, false), "30.0%");
        assert_eq!(format_pct_ratio(3, 10, true), "30,0%");
        assert_eq!(format_pct_ratio(0, 0, false), "0%");
    }

    #[test]
    fn test_format_decimal() {
        assert_eq!(format_decimal(3.5, 1, false), "3.5");
        assert_eq!(format_decimal(3.5, 1, true), "3,5");
        assert_eq!(format_decimal(1.234, 3, false), "1.234");
        assert_eq!(format_decimal(1.234, 3, true), "1,234");
    }

    #[test]
    fn test_format_countdown() {
        assert_eq!(format_countdown(75.3, "", "0:00", false), "1:15");
        assert_eq!(format_countdown(15.7, "", "0:00", false), "16");
        assert_eq!(format_countdown(3.5, "", "0:00", false), "3.5");
        assert_eq!(format_countdown(3.5, "", "0:00", true), "3,5");
        assert_eq!(format_countdown(0.0, "", "0:00", false), "0:00");
        assert_eq!(format_countdown(3.5, "s", "Ready", false), "3.5s");
        assert_eq!(format_countdown(3.5, "s", "Ready", true), "3,5s");
        assert_eq!(format_countdown(0.0, "s", "Ready", false), "Ready");
    }

    #[test]
    fn test_format_countdown_compact() {
        assert_eq!(format_countdown_compact(75.3, "0", false), "1m");
        assert_eq!(format_countdown_compact(15.7, "0", false), "16");
        assert_eq!(format_countdown_compact(3.5, "0", false), "3.5");
        assert_eq!(format_countdown_compact(3.5, "0", true), "3,5");
        assert_eq!(format_countdown_compact(0.0, "0", false), "0");
    }

    #[test]
    fn test_format_duration() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(59), "0:59");
        assert_eq!(format_duration(60), "1:00");
        assert_eq!(format_duration(125), "2:05");
    }

    #[test]
    fn test_format_duration_f32() {
        assert_eq!(format_duration_f32(125.7), "2:06");
        assert_eq!(format_duration_f32(59.4), "0:59");
    }

    #[test]
    fn test_format_duration_ms() {
        assert_eq!(format_duration_ms(0.0), "0:00.000");
        assert_eq!(format_duration_ms(0.486), "0:00.486");
        assert_eq!(format_duration_ms(65.25), "1:05.250");
        assert_eq!(format_duration_ms(342.861), "5:42.861");
        assert_eq!(format_duration_ms(59.999), "0:59.999");
        assert_eq!(format_duration_ms(60.0), "1:00.000");
    }

    #[test]
    fn test_europeanize() {
        assert_eq!(europeanize("1.50K"), "1,50K");
        assert_eq!(europeanize("42.7%"), "42,7%");
        assert_eq!(europeanize("1,500,000"), "1.500.000");
        assert_eq!(europeanize("500"), "500");
    }
}
