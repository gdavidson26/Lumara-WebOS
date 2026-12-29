//! Dates and times in the device's own format, through the browser's
//! `Intl.DateTimeFormat` (present since Chromium 24, so on every supported
//! TV). The words and order follow the device's language and region ("12 Oct
//! 14:05" in the UK, "Oct 12, 2:05 PM" in the US, "12. Okt., 14:05" in
//! Germany), while Lumara's own text stays in its catalogue.
//!
//! Off the web this returns `None` and callers fall back to their English
//! form; native shells add their own in Phases 9 to 11.

#[cfg(target_arch = "wasm32")]
thread_local! {
    /// The person's own clock style; see [`set_hour12`].
    static HOUR12: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Makes every clock 12-hour (`Some(true)`) or 24-hour (`Some(false)`)
/// whatever the device's region says; `None` follows the device.
pub fn set_hour12(choice: Option<bool>) {
    #[cfg(target_arch = "wasm32")]
    HOUR12.with(|h| h.set(choice));
    #[cfg(not(target_arch = "wasm32"))]
    let _ = choice;
}

/// Asks for the 12- or 24-hour clock. "h23" comes first because plain
/// `hour12: false` writes midnight as "24:10" in US English; engines before
/// Chromium 73 don't know it and only take the plain form.
#[cfg(target_arch = "wasm32")]
fn force_clock(opts: &js_sys::Object, hour12: bool) -> Option<()> {
    use wasm_bindgen::JsValue;
    let set = |k: &str, v: JsValue| js_sys::Reflect::set(opts, &JsValue::from_str(k), &v).ok();
    let cycle = if hour12 { "h12" } else { "h23" };
    set("hourCycle", JsValue::from_str(cycle))?;
    let dtf = js_sys::Intl::DateTimeFormat::new(&js_sys::Array::new(), opts);
    let got = js_sys::Reflect::get(&dtf.resolved_options(), &JsValue::from_str("hour12"));
    if got.ok().and_then(|v| v.as_bool()) != Some(hour12) {
        set("hour12", JsValue::from_bool(hour12))?;
    }
    Some(())
}

/// Formats `epoch_ms` (local time zone) with `Intl.DateTimeFormat` options
/// given as `(name, value)` pairs, e.g. `[("day", "numeric"), ("month",
/// "short")]`. Formatters are kept per option set: building one is far
/// slower than using it, and a calendar asks for dozens per render.
pub fn format_date(epoch_ms: f64, options: &[(&str, &str)]) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        use std::cell::RefCell;
        use std::collections::HashMap;
        use wasm_bindgen::JsValue;
        thread_local! {
            static CACHE: RefCell<HashMap<String, js_sys::Function>> = RefCell::new(HashMap::new());
        }
        let has_hour = options.iter().any(|(k, _)| *k == "hour");
        let forced = HOUR12.with(|h| h.get()).filter(|_| has_hour);
        let mut key: String = options.iter().map(|(k, v)| format!("{k}={v};")).collect();
        key.push_str(&format!("{forced:?}"));
        let format = CACHE.with(|c| c.borrow().get(&key).cloned()).or_else(|| {
            let opts = js_sys::Object::new();
            for (k, v) in options {
                js_sys::Reflect::set(&opts, &JsValue::from_str(k), &JsValue::from_str(v)).ok()?;
            }
            if let Some(hour12) = forced {
                force_clock(&opts, hour12)?;
            }
            // No locale list: the device's own language and region.
            let mut dtf = js_sys::Intl::DateTimeFormat::new(&js_sys::Array::new(), &opts);
            // A "numeric" hour reads "0:10" on 24-hour clocks, where people
            // expect "00:10"; 12-hour clocks keep "2:05 PM" (not "02:05 PM").
            let numeric_hour = options.iter().any(|(k, v)| *k == "hour" && *v == "numeric");
            let hour12 =
                js_sys::Reflect::get(&dtf.resolved_options(), &JsValue::from_str("hour12"))
                    .ok()
                    .and_then(|v| v.as_bool());
            if numeric_hour && hour12 == Some(false) {
                js_sys::Reflect::set(
                    &opts,
                    &JsValue::from_str("hour"),
                    &JsValue::from_str("2-digit"),
                )
                .ok()?;
                dtf = js_sys::Intl::DateTimeFormat::new(&js_sys::Array::new(), &opts);
            }
            let f = dtf.format();
            CACHE.with(|c| c.borrow_mut().insert(key.clone(), f.clone()));
            Some(f)
        })?;
        let date = js_sys::Date::new(&JsValue::from_f64(epoch_ms));
        if date.get_time().is_nan() {
            return None;
        }
        format.call1(&JsValue::NULL, &date).ok()?.as_string()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (epoch_ms, options);
        None
    }
}

/// `value` with between `min_digits` and `max_digits` decimals, in the
/// device's own number format ("1.5" in the US, "1,5" in Germany). `None`
/// off the web.
pub fn format_number(value: f64, min_digits: u8, max_digits: u8) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        use std::cell::RefCell;
        use std::collections::HashMap;
        use wasm_bindgen::JsValue;
        thread_local! {
            static CACHE: RefCell<HashMap<(u8, u8), js_sys::Intl::NumberFormat>> = RefCell::new(HashMap::new());
        }
        let nf = CACHE
            .with(|c| c.borrow().get(&(min_digits, max_digits)).cloned())
            .or_else(|| {
                let opts = js_sys::Object::new();
                js_sys::Reflect::set(
                    &opts,
                    &JsValue::from_str("minimumFractionDigits"),
                    &JsValue::from_f64(min_digits.into()),
                )
                .ok()?;
                js_sys::Reflect::set(
                    &opts,
                    &JsValue::from_str("maximumFractionDigits"),
                    &JsValue::from_f64(max_digits.into()),
                )
                .ok()?;
                let nf = js_sys::Intl::NumberFormat::new(&js_sys::Array::new(), &opts);
                CACHE.with(|c| c.borrow_mut().insert((min_digits, max_digits), nf.clone()));
                Some(nf)
            })?;
        nf.format()
            .call1(&JsValue::NULL, &JsValue::from_f64(value))
            .ok()?
            .as_string()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (value, min_digits, max_digits);
        None
    }
}
