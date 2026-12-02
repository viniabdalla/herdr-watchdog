//! Relogio: data local (`date.today()`) e instante UTC (`datetime.now(utc).isoformat()`).
use std::time::{SystemTime, UNIX_EPOCH};

/// `YYYY-MM-DD` no fuso local, como `date.today().isoformat()`.
pub fn today_local() -> String {
    let now: libc::time_t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as libc::time_t).unwrap_or(0);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { !libc::localtime_r(&now, &mut tm).is_null() };
    if !ok {
        return utc_date(now as i64);
    }
    format!("{:04}-{:02}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday)
}

fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn utc_date(secs: i64) -> String {
    let (y, m, d) = civil(secs.div_euclid(86400));
    format!("{y:04}-{m:02}-{d:02}")
}

/// `2026-11-29T12:34:56.123456+00:00` (sem fracao quando for zero, como o Python).
pub fn utc_stamp() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = now.as_secs() as i64;
    let micros = now.subsec_micros();
    let rem = secs.rem_euclid(86400);
    let frac = if micros == 0 { String::new() } else { format!(".{micros:06}") };
    format!("{}T{:02}:{:02}:{:02}{}+00:00", utc_date(secs), rem / 3600, rem % 3600 / 60, rem % 60, frac)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(1_796_000_000), "2026-11-30");
        assert_eq!(utc_date(951_782_400), "2000-02-29");
    }

    #[test]
    fn shapes() {
        assert_eq!(today_local().len(), 10);
        assert!(utc_stamp().ends_with("+00:00"));
    }
}

/// Hora local ingenua (`datetime` sem fuso) em segundos desde a epoca, como `.timestamp()` do Python.
pub fn local_epoch(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> i64 {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = (year - 1900) as i32;
    tm.tm_mon = (month - 1) as i32;
    tm.tm_mday = day as i32;
    tm.tm_hour = hour as i32;
    tm.tm_min = minute as i32;
    tm.tm_sec = second as i32;
    tm.tm_isdst = -1;
    unsafe { libc::mktime(&mut tm) as i64 }
}

/// Seconds since the Unix epoch for persisted delivery/executor timestamps.
pub fn epoch_seconds() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64()
}
