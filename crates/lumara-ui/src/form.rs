//! Form factor: which layout the device gets.
//!
//! - **TV**: remote-driven 10-foot layout. 1rem follows the screen width
//!   (24px at 1080p, 48px at 4K) so every resolution looks identical.
//! - **Desktop**: mouse and keyboard in a window of any size. 1rem follows
//!   the window width but stays between 15 and 24px, so text stays readable
//!   in a narrow window and doesn't balloon on a 4K monitor.
//! - **Touch**: phones and tablets. Fixed 16px base, swipeable rows, larger
//!   tap targets, no focus glow (fingers don't have focus).
//!
//! Decided once per session from the platform and the pointer the browser
//! reports, because iPhones and iPads present desktop-style user agents.

use lumara_core::Platform;
use lumara_platform::perf::DeviceSignals;

/// Layout family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormFactor {
    /// 10-foot, remote-driven.
    Tv,
    /// Mouse and keyboard.
    Desktop,
    /// Fingers.
    Touch,
}

impl FormFactor {
    /// Picks the form factor.
    pub fn detect(platform: Platform, s: &DeviceSignals) -> FormFactor {
        if platform.is_tv() {
            FormFactor::Tv
        } else if platform == Platform::AndroidMobile || (s.coarse_pointer && !s.fine_pointer) {
            FormFactor::Touch
        } else {
            FormFactor::Desktop
        }
    }

    /// Value of the `data-form` attribute the stylesheet keys off.
    pub const fn attr(self) -> &'static str {
        match self {
            FormFactor::Tv => "tv",
            FormFactor::Desktop => "desktop",
            FormFactor::Touch => "touch",
        }
    }

    /// CSS value for the root font size (1rem), times the text-size setting.
    ///
    /// TVs use plain `vw`: their engines (Chromium 68 on 2020 sets) lack
    /// `clamp()`. Desktop and touch browsers are modern.
    pub fn root_font_size(self, text_scale: f64) -> String {
        match self {
            FormFactor::Tv => format!("calc(1.25vw * {text_scale})"),
            FormFactor::Desktop => format!("calc(clamp(15px, 1.05vw, 24px) * {text_scale})"),
            FormFactor::Touch => format!("calc(16px * {text_scale})"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sig(coarse: bool, fine: bool) -> DeviceSignals {
        DeviceSignals {
            coarse_pointer: coarse,
            fine_pointer: fine,
            ..Default::default()
        }
    }

    #[test]
    fn detection() {
        assert_eq!(
            FormFactor::detect(Platform::WebOs, &sig(false, true)),
            FormFactor::Tv
        );
        assert_eq!(
            FormFactor::detect(Platform::Desktop, &sig(false, true)),
            FormFactor::Desktop
        );
        assert_eq!(
            FormFactor::detect(Platform::Desktop, &sig(true, false)),
            FormFactor::Touch,
            "iPhone/iPad report desktop UAs"
        );
        assert_eq!(
            FormFactor::detect(Platform::Desktop, &sig(true, true)),
            FormFactor::Desktop,
            "touch laptop with a trackpad"
        );
        assert_eq!(
            FormFactor::detect(Platform::AndroidMobile, &sig(false, false)),
            FormFactor::Touch
        );
    }

    #[test]
    fn font_sizes() {
        assert_eq!(FormFactor::Tv.root_font_size(1.0), "calc(1.25vw * 1)");
        assert!(
            FormFactor::Desktop
                .root_font_size(1.12)
                .contains("clamp(15px")
        );
    }
}
