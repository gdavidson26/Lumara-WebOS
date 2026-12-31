//! Small timing helpers that work on both web (WASM) and native targets.

use std::time::Duration;

/// Waits for `d` without blocking the UI thread.
pub async fn sleep(d: Duration) {
    #[cfg(target_arch = "wasm32")]
    {
        gloo_timers::future::sleep(d).await;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Dioxus desktop/mobile run on a Tokio runtime.
        tokio::time::sleep(d).await;
    }
}

/// Runs `f`, giving up after `d`. Browser requests have no timeout of their
/// own: a server that's switched off can leave one hanging for minutes.
pub async fn with_timeout<F: std::future::Future>(d: Duration, f: F) -> Option<F::Output> {
    use std::task::Poll;
    let mut f = std::pin::pin!(f);
    let mut timer = std::pin::pin!(sleep(d));
    std::future::poll_fn(|cx| {
        if let Poll::Ready(v) = f.as_mut().poll(cx) {
            return Poll::Ready(Some(v));
        }
        if timer.as_mut().poll(cx).is_ready() {
            return Poll::Ready(None);
        }
        Poll::Pending
    })
    .await
}

/// When the key or button being handled was pressed, in milliseconds. Only for
/// comparing with another such time. A busy TV hands over presses late and
/// several at once, so the clock says little about how far apart they were.
pub fn pressed_at() -> f64 {
    #[cfg(target_arch = "wasm32")]
    if let Some(at) = web_sys::window()
        .and_then(|w| js_sys::Reflect::get(&w, &"event".into()).ok())
        .and_then(|e| js_sys::Reflect::get(&e, &"timeStamp".into()).ok())
        .and_then(|t| t.as_f64())
    {
        return at;
    }
    now_ms()
}

/// Milliseconds since the Unix epoch, with sub-second precision on the web
/// (connection health timing).
pub fn now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64() * 1000.0)
            .unwrap_or(0.0)
    }
}

/// Local wall-clock time as `(hours, minutes)`.
///
/// On the web this uses the TV's own time zone via `Date`. Native shells will
/// supply the time zone from the OS in Phase 7; until then native returns `None`.
pub fn local_hm() -> Option<(u32, u32)> {
    #[cfg(target_arch = "wasm32")]
    {
        let d = js_sys::Date::new_0();
        Some((d.get_hours(), d.get_minutes()))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

/// Whole minutes from now until a server timestamp (ISO 8601 UTC), rounded
/// up, or `None` where the clock or time zone isn't available (native shells
/// until Phase 11) or the time can't be read.
pub fn minutes_until(iso: &str) -> Option<i64> {
    #[cfg(target_arch = "wasm32")]
    {
        let plain = format!("{}Z", iso.get(..19).unwrap_or(iso));
        let then = js_sys::Date::new(&js_sys::JsString::from(plain.as_str()).into()).get_time();
        if then.is_nan() {
            return None;
        }
        let diff = (then - js_sys::Date::now()) / 60_000.0;
        Some(diff.ceil() as i64)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = iso;
        None
    }
}

/// Unix seconds as the server writes a moment ("2026-12-31T22:00:00Z").
fn iso_utc(unix: i64) -> String {
    let (y, m, d) = civil_from_days(unix.div_euclid(86_400));
    let s = unix.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}

/// The moment `minutes` from now, as the server writes it.
pub fn iso_after(minutes: i64) -> String {
    iso_utc(now_unix() + minutes * 60)
}

/// Minutes between UTC and this device's clock at a moment given in
/// milliseconds, as JavaScript counts them (positive west of Greenwich).
/// UTC where the time zone isn't known (native shells).
fn zone_offset(ms: f64) -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        let d = js_sys::Date::new(&js_sys::Number::from(ms).into());
        d.get_timezone_offset() as i64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = ms;
        0
    }
}

/// A server timestamp as a date-and-time field wants it: this device's own
/// clock, "2026-12-31T22:00". Empty when it can't be read.
pub fn to_local_input(iso: &str) -> String {
    let Some(unix) = lumara_core::admin::tasks::iso_seconds(iso).map(|s| s as i64) else {
        return String::new();
    };
    let local = iso_utc(unix - zone_offset(unix as f64 * 1000.0) * 60);
    local.get(..16).unwrap_or_default().to_string()
}

/// The other way around. `None` for an empty or half-filled field.
pub fn from_local_input(text: &str) -> Option<String> {
    let wall = lumara_core::admin::tasks::iso_seconds(&format!("{}:00Z", text.get(..16)?))? as i64;
    // The offset depends on the moment itself, and changes with summer time:
    // a second look with the first answer settles it.
    let first = wall + zone_offset(wall as f64 * 1000.0) * 60;
    Some(iso_utc(wall + zone_offset(first as f64 * 1000.0) * 60))
}

/// Short local time for a server timestamp (ISO 8601 UTC): "14:05" today,
/// otherwise "12 Oct 14:05". Falls back to the UTC date and time where the
/// time zone isn't known (native shells, until Phase 7).
pub fn local_when(iso: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    #[cfg(target_arch = "wasm32")]
    {
        // Jellyfin sends 7 fractional digits; old engines only parse the
        // plain "YYYY-MM-DDTHH:MM:SSZ" form reliably, so trim to that.
        let plain = format!("{}Z", iso.get(..19).unwrap_or(iso));
        let d = js_sys::Date::new(&js_sys::JsString::from(plain.as_str()).into());
        if !d.get_time().is_nan() {
            let now = js_sys::Date::new_0();
            let today = d.get_full_year() == now.get_full_year()
                && d.get_month() == now.get_month()
                && d.get_date() == now.get_date();
            let style = if today { CLOCK } else { DAY_MONTH_CLOCK };
            if let Some(text) = lumara_platform::locale::format_date(d.get_time(), style) {
                return text;
            }
            let hm = format!("{:02}:{:02}", d.get_hours(), d.get_minutes());
            if today {
                return hm;
            }
            let month = MONTHS.get(d.get_month() as usize).copied().unwrap_or("");
            return format!("{} {month} {hm}", d.get_date());
        }
    }
    // "2026-10-12T14:05:33.123Z" -> "12 Oct 14:05" (UTC).
    let date = iso.get(..10).unwrap_or("");
    let time = iso.get(11..16).unwrap_or("");
    let mut parts = date.split('-').skip(1);
    let month = parts
        .next()
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(|m| MONTHS.get(m.wrapping_sub(1)));
    let day = parts.next().and_then(|d| d.parse::<u32>().ok());
    match (day, month) {
        (Some(d), Some(m)) => format!("{d} {m} {time}"),
        _ => iso.to_string(),
    }
}

/// Now, as Unix seconds (the live TV guide's clock). Native shells use the
/// system clock.
pub fn now_unix() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() / 1000.0).floor() as i64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
}

/// What the clock on the wall will say in `seconds` (0 for now), in the
/// device's 12- or 24-hour format. `None` where the time zone isn't known.
pub fn clock_in(seconds: i64) -> Option<String> {
    local_hm().map(|_| local_clock(now_unix() + seconds))
}

/// Local wall-clock "HH:MM" for Unix seconds (guide times). Falls back to
/// UTC where the time zone isn't known (native shells, until Phase 7).
pub fn local_clock(unix: i64) -> String {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(text) = lumara_platform::locale::format_date(unix as f64 * 1000.0, CLOCK) {
            return text;
        }
        let d = js_sys::Date::new(&js_sys::Number::from(unix as f64 * 1000.0).into());
        if !d.get_time().is_nan() {
            return format!("{:02}:{:02}", d.get_hours(), d.get_minutes());
        }
    }
    let secs = unix.rem_euclid(86_400);
    format!("{:02}:{:02}", secs / 3600, secs / 60 % 60)
}

/// Local day label for Unix seconds: "Today", "Tomorrow" or "Sat 24 Oct"
/// (the guide's day picker).
pub fn local_day(unix: i64) -> String {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    #[cfg(target_arch = "wasm32")]
    {
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let d = js_sys::Date::new(&js_sys::Number::from(unix as f64 * 1000.0).into());
        let today = js_sys::Date::new_0();
        let start = |x: &js_sys::Date| {
            js_sys::Date::new_with_year_month_day(
                x.get_full_year(),
                x.get_month() as i32,
                x.get_date() as i32,
            )
            .get_time()
        };
        let days = ((start(&d) - start(&today)) / 86_400_000.0).round() as i64;
        match days {
            0 => crate::i18n::t("livetv.today").to_string(),
            1 => crate::i18n::t("livetv.tomorrow").to_string(),
            _ if let Some(text) =
                lumara_platform::locale::format_date(d.get_time(), WEEKDAY_DAY_MONTH) =>
            {
                text
            }
            _ => format!(
                "{} {} {}",
                DAYS.get(d.get_day() as usize).copied().unwrap_or(""),
                d.get_date(),
                MONTHS.get(d.get_month() as usize).copied().unwrap_or("")
            ),
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let days = unix.div_euclid(86_400) - now_unix().div_euclid(86_400);
        match days {
            0 => crate::i18n::t("livetv.today").to_string(),
            1 => crate::i18n::t("livetv.tomorrow").to_string(),
            // Day of week from days since 1970-01-01 (a Thursday).
            _ => {
                DAYS.get(((unix.div_euclid(86_400) + 4).rem_euclid(7)) as usize)
                    .copied()
                    .unwrap_or("")
                    .to_string()
                    + &format!(" +{days}")
            }
        }
    }
}

/// Local midnight at or before Unix seconds `unix` (the guide's day start).
pub fn local_midnight(unix: i64) -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        let d = js_sys::Date::new(&js_sys::Number::from(unix as f64 * 1000.0).into());
        let m = js_sys::Date::new_with_year_month_day(
            d.get_full_year(),
            d.get_month() as i32,
            d.get_date() as i32,
        );
        (m.get_time() / 1000.0).floor() as i64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        unix - unix.rem_euclid(86_400)
    }
}

/// Days since 1970-01-01 for a calendar date (proleptic Gregorian). Pure
/// arithmetic (Howard Hinnant's `days_from_civil`), so calendar maths works
/// the same on every engine and in tests.
pub fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The calendar date for days since 1970-01-01 (inverse of [`days_from_civil`]).
pub fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((if m <= 2 { y + 1 } else { y }) as i32, m, d)
}

/// Day of the week for days since 1970-01-01: 0 = Monday ... 6 = Sunday
/// (1970-01-01 was a Thursday).
pub fn weekday(days: i64) -> u32 {
    (days + 3).rem_euclid(7) as u32
}

/// "2026-10-20" for days since 1970-01-01.
pub fn ymd_string(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Days since 1970-01-01 for a "2026-10-20..." string, if it starts with a date.
pub fn days_of_ymd(s: &str) -> Option<i64> {
    let y = s.get(0..4)?.parse().ok()?;
    let m = s.get(5..7)?.parse().ok()?;
    let d = s.get(8..10)?.parse().ok()?;
    Some(days_from_civil(y, m, d))
}

/// Today's local date as days since 1970-01-01 (UTC where the time zone
/// isn't known: native shells).
pub fn today_days() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        let d = js_sys::Date::new_0();
        days_from_civil(d.get_full_year() as i32, d.get_month() + 1, d.get_date())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        now_unix().div_euclid(86_400)
    }
}

/// When something happens on the local calendar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalMoment {
    /// Days since 1970-01-01.
    pub day: i64,
    /// Minutes after midnight, for sorting: the clock text doesn't sort
    /// ("10:00 PM" comes before "9:00 PM").
    pub minute: u32,
    /// The time in the device's 12- or 24-hour format.
    pub clock: String,
}

/// The local date and time of a UTC timestamp ("2026-10-20T03:00:00Z").
/// Falls back to the UTC date and time.
pub fn local_moment(iso: &str) -> Option<LocalMoment> {
    #[cfg(target_arch = "wasm32")]
    {
        let plain = format!("{}Z", iso.get(..19).unwrap_or(iso));
        let d = js_sys::Date::new(&js_sys::JsString::from(plain.as_str()).into());
        if !d.get_time().is_nan() {
            return Some(LocalMoment {
                day: days_from_civil(d.get_full_year() as i32, d.get_month() + 1, d.get_date()),
                minute: d.get_hours() * 60 + d.get_minutes(),
                clock: local_clock((d.get_time() / 1000.0) as i64),
            });
        }
    }
    let clock = iso.get(11..16)?;
    let (h, m) = clock.split_once(':')?;
    Some(LocalMoment {
        day: days_of_ymd(iso)?,
        minute: h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?,
        clock: clock.to_string(),
    })
}

/// "Wed 21 Oct" for days since 1970-01-01; "Today" and "Tomorrow" nearby.
pub fn day_label(days: i64) -> String {
    match days - today_days() {
        0 => crate::i18n::t("livetv.today").to_string(),
        1 => crate::i18n::t("livetv.tomorrow").to_string(),
        -1 => crate::i18n::t("calendar.yesterday").to_string(),
        _ => date_text(days, DateStyle::WeekdayDayMonth),
    }
}

// `Intl.DateTimeFormat` options for each kind of date or time Lumara shows.
// "numeric" hours follow the device's 12- or 24-hour clock.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const CLOCK: &[(&str, &str)] = &[("hour", "numeric"), ("minute", "2-digit")];
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const DAY_MONTH_CLOCK: &[(&str, &str)] = &[
    ("day", "numeric"),
    ("month", "short"),
    ("hour", "numeric"),
    ("minute", "2-digit"),
];
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const WEEKDAY_DAY_MONTH: &[(&str, &str)] =
    &[("weekday", "short"), ("day", "numeric"), ("month", "short")];

/// Which parts of a date [`date_text`] shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateStyle {
    /// "12 Oct"
    DayMonth,
    /// "12 Oct 2026"
    DayMonthYear,
    /// "October 2026"
    MonthYear,
    /// "Mon 12 Oct"
    WeekdayDayMonth,
    /// "4 May 2022" (a title's release date)
    Long,
}

impl DateStyle {
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn options(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::DayMonth => &[("day", "numeric"), ("month", "short")],
            Self::DayMonthYear => &[("day", "numeric"), ("month", "short"), ("year", "numeric")],
            Self::MonthYear => &[("month", "long"), ("year", "numeric")],
            Self::WeekdayDayMonth => WEEKDAY_DAY_MONTH,
            Self::Long => &[("day", "numeric"), ("month", "long"), ("year", "numeric")],
        }
    }
}

/// A calendar date (days since 1970-01-01) in the device's own format on
/// the web (`Intl`), English elsewhere ("12 Oct 2026").
pub fn date_text(days: i64, style: DateStyle) -> String {
    let (y, m, d) = civil_from_days(days);
    #[cfg(target_arch = "wasm32")]
    {
        // Local noon of that date, so no time zone moves it to another day.
        let at = js_sys::Date::new_with_year_month_day_hr(y as u32, m as i32 - 1, d as i32, 12)
            .get_time();
        if let Some(text) = lumara_platform::locale::format_date(at, style.options()) {
            return text;
        }
    }
    const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    match style {
        DateStyle::DayMonth => format!("{d} {}", month_short(m)),
        DateStyle::DayMonthYear => format!("{d} {} {y}", month_short(m)),
        DateStyle::MonthYear => format!("{} {y}", month_long(m)),
        DateStyle::WeekdayDayMonth => {
            format!("{} {d} {}", DAYS[weekday(days) as usize], month_short(m))
        }
        DateStyle::Long => format!("{d} {} {y}", month_long(m)),
    }
}

/// "Oct" for month 10.
pub fn month_short(m: u32) -> &'static str {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    MONTHS
        .get(m.wrapping_sub(1) as usize)
        .copied()
        .unwrap_or("")
}

/// "October" for month 10.
pub fn month_long(m: u32) -> &'static str {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    MONTHS
        .get(m.wrapping_sub(1) as usize)
        .copied()
        .unwrap_or("")
}

/// A title's length: "48 min", "2h 5m", "2h".
pub fn runtime(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moments_round_trip() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        let iso = "2026-12-31T22:05:00Z";
        // Tests run without a time zone, so the wall clock is UTC.
        assert_eq!(to_local_input(iso), "2026-12-31T22:05");
        assert_eq!(from_local_input("2026-12-31T22:05").as_deref(), Some(iso));
        assert_eq!(from_local_input(""), None);
        assert_eq!(from_local_input("2026-12-31"), None);
        assert_eq!(to_local_input("soon"), "");
    }

    #[test]
    fn civil_round_trips() {
        for (y, m, d) in [
            (1970, 1, 1),
            (2000, 2, 29),
            (2026, 10, 19),
            (2024, 12, 31),
            (1969, 12, 31),
        ] {
            let days = days_from_civil(y, m, d);
            assert_eq!(civil_from_days(days), (y, m, d));
        }
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        // 2026-10-19 is a Monday.
        assert_eq!(weekday(days_from_civil(2026, 10, 19)), 0);
        assert_eq!(ymd_string(days_from_civil(2026, 3, 5)), "2026-03-05");
        assert_eq!(
            days_of_ymd("2026-03-05T00:00:00Z"),
            Some(days_from_civil(2026, 3, 5))
        );
        assert_eq!(days_of_ymd("x"), None);
    }
}
