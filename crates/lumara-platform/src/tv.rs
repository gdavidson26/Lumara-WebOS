//! Which TV this is, for Settings > About: the model and system version a
//! person needs when they report a problem.
//!
//! On LG the model comes from `webOSSystem.deviceInfo`, which every installed
//! app gets without asking for a permission or calling an LG service. It stays
//! on the TV: the server only ever hears "LG TV".

/// The TV Lumara is installed on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TvModel {
    /// "65UN6950ZUA". Empty when the TV doesn't say.
    pub model: String,
    /// "webOS 5". Empty when the version isn't in [`webos_name`]'s table.
    pub system: String,
}

/// The webOS version people know, from the browser engine it comes with:
/// <https://webostv.developer.lge.com/develop/specifications/web-api-and-web-engine>
///
/// The engine and not the model, because LG brings older sets to newer
/// versions: a 2023 set can run webOS 26.
pub fn webos_name(chromium: Option<u32>) -> Option<&'static str> {
    Some(match chromium? {
        68 => "webOS 5",
        79 => "webOS 6",
        87 => "webOS 22",
        94 => "webOS 23",
        108 => "webOS 24",
        120 => "webOS 25",
        132 => "webOS 26",
        _ => return None,
    })
}

/// Keeps a model name printable and short. It's only ever shown as text.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn clean_model(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
        .take(32)
        .collect()
}

/// The LG TV this app is installed on, `None` anywhere else.
pub fn tv_model() -> Option<TvModel> {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsValue;
        let info = webos_device_info()?;
        let model = js_sys::Reflect::get(&info, &JsValue::from_str("modelName"))
            .ok()
            .and_then(|v| v.as_string())
            .unwrap_or_default();
        let agent = web_sys::window()?
            .navigator()
            .user_agent()
            .unwrap_or_default();
        let engine = crate::engine::EngineInfo::from_user_agent(&agent);
        Some(TvModel {
            model: clean_model(&model),
            system: webos_name(engine.chromium_major)
                .unwrap_or_default()
                .to_string(),
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

/// LG's facts about the set (`modelName`, `screenWidth`...), which arrive as
/// a JSON text.
#[cfg(target_arch = "wasm32")]
pub(crate) fn webos_device_info() -> Option<wasm_bindgen::JsValue> {
    let system = crate::lifecycle::webos_system()?;
    let info =
        js_sys::Reflect::get(&system, &wasm_bindgen::JsValue::from_str("deviceInfo")).ok()?;
    js_sys::JSON::parse(&info.as_string()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engines_map_to_the_versions_people_know() {
        assert_eq!(webos_name(Some(68)), Some("webOS 5"));
        assert_eq!(webos_name(Some(132)), Some("webOS 26"));
        assert_eq!(webos_name(Some(141)), None);
        assert_eq!(webos_name(None), None);
    }

    #[test]
    fn model_names_stay_short_and_plain() {
        assert_eq!(clean_model("65UN6950ZUA"), "65UN6950ZUA");
        assert_eq!(clean_model("OLED65C1<b>\n"), "OLED65C1b");
        assert_eq!(clean_model(&"A".repeat(200)).len(), 32);
    }
}
