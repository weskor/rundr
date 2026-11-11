//! Forge timestamps (`2026-11-03T21:29:19Z`, GitLab's `…19.123+01:00`) as Unix seconds, without a date crate.

/// Unix seconds of an RFC 3339 timestamp; `None` if it is not one.
pub fn parse_unix(s: &str) -> Option<u64> {
    let s = s.trim();
    let (date, rest) = s.split_once(['T', ' '])?;
    let mut d = date.split('-');
    let (y, m, day): (i64, i64, i64) = (d.next()?.parse().ok()?, d.next()?.parse().ok()?, d.next()?.parse().ok()?);
    if d.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&day) {
        return None;
    }
    // Time, then a zone: `Z`, `+hh:mm` or `-hh:mm`.
    let (clock, offset) = match rest.find(['Z', 'z', '+', '-']) {
        Some(i) if rest[i..].starts_with(['Z', 'z']) => (&rest[..i], 0),
        Some(i) => {
            let sign = if rest[i..].starts_with('-') { -1 } else { 1 };
            let (h, mi) = rest[i + 1..].split_once(':').unwrap_or((&rest[i + 1..], "0"));
            (&rest[..i], sign * (h.parse::<i64>().ok()? * 3600 + mi.parse::<i64>().ok()? * 60))
        }
        None => (rest, 0),
    };
    let mut c = clock.split(':');
    let (h, mi): (i64, i64) = (c.next()?.parse().ok()?, c.next()?.parse().ok()?);
    // Seconds may carry a fraction.
    let sec: i64 = c.next().unwrap_or("0").split('.').next()?.parse().ok()?;
    // Days since 1970-01-01 (Howard Hinnant's civil-from-days, inverted).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + h * 3600 + mi * 60 + sec - offset).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forge_timestamps_become_unix_seconds() {
        assert_eq!(parse_unix("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_unix("2026-11-03T21:29:19Z"), Some(1_793_741_359));
        // GitLab: fractional seconds and a zone offset (01:00 ahead of UTC is an hour earlier in UTC).
        assert_eq!(parse_unix("2026-11-03T22:29:19.456+01:00"), Some(1_793_741_359));
        assert_eq!(parse_unix("2026-11-03T20:29:19-01:00"), Some(1_793_741_359));
        assert_eq!(parse_unix("2024-02-29T00:00:00Z"), Some(1_709_164_800));
        assert_eq!(parse_unix("yesterday"), None);
        assert_eq!(parse_unix(""), None);
    }
}
