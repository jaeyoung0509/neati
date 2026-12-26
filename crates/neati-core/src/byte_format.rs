//! How neati writes a byte count for a person.

/// Bytes the way the app shows them: 1024-based, at most one decimal, and no
/// decimal for a whole number. Matches `formatBytes` in the interface.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    let rounded = (value * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 {
        format!("{rounded:.0} {}", UNITS[unit])
    } else {
        format!("{rounded:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::format_bytes;

    #[test]
    fn each_unit_starts_at_its_power_of_1024() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1023), "1023 B");
        for (power, unit) in [(1, "KB"), (2, "MB"), (3, "GB"), (4, "TB"), (5, "PB")] {
            assert_eq!(format_bytes(1024u64.pow(power)), format!("1 {unit}"));
        }
        assert_eq!(format_bytes(500 * 1024 * 1024), "500 MB");
        assert_eq!(format_bytes(78 * 1024 * 1024 * 1024), "78 GB");
        assert_eq!(format_bytes(u64::MAX), "16384 PB");
    }

    #[test]
    fn a_value_rounds_to_one_decimal_and_drops_a_zero() {
        assert_eq!(format_bytes(1536), "1.5 KB");
        // 1.25 rounds up, as the interface does.
        assert_eq!(format_bytes(1280), "1.3 KB");
        assert_eq!(format_bytes(1024 + 51), "1 KB");
        assert_eq!(format_bytes(1024 + 52), "1.1 KB");
        // The unit is chosen before rounding.
        assert_eq!(format_bytes(1024 * 1024 - 1), "1024 KB");
    }
}
