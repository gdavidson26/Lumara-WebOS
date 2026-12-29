//! Adaptive motion: picks how much animation the device can afford.
//!
//! The device's **performance class** (Low / Mid / High / Ultra) comes from
//! its web engine, CPU cores, memory and a short frame sample. Each class has
//! a default **motion tier**:
//!
//! | Class | Typical devices | Tier |
//! |---|---|---|
//! | Low | 2020 TVs (Chromium < 79), 2-core sticks | Lite |
//! | Mid | 2021–2023 TVs, older boxes, laptops on battery | Standard |
//! | High | 2024+ TVs, desktops | Cinematic |
//! | Ultra | 120 Hz phones/tablets and fast desktops | Cinematic+ |
//!
//! The viewer can force a tier in Settings → Appearance → Motion. On
//! Automatic, a [`FrameMonitor`] watches real frames and steps the tier down
//! one level for the session after sustained drops; it never steps back up
//! by itself. The system "reduce motion" setting caps Automatic at Lite.
//!
//! Everything here is pure so it can be tested without a browser; the
//! numbers come from `lumara_platform::perf`.

use lumara_core::Platform;
use lumara_platform::perf::DeviceSignals;

/// How capable the device is at drawing the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PerfClass {
    /// 2020 TVs, weak sticks.
    Low,
    /// Typical TVs and laptops.
    Mid,
    /// Fast TVs, desktops.
    High,
    /// High refresh rate and plenty of headroom.
    Ultra,
}

/// How much the UI animates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MotionTier {
    /// No animation at all.
    Off,
    /// Quick fades only; rows jump instead of gliding.
    Lite,
    /// Focus scale and glow, smooth scrolling, cross-fading backdrops.
    Standard,
    /// Adds slowly drifting backdrops and springier focus.
    Cinematic,
    /// Cinematic, tuned for 120 Hz screens.
    CinematicPlus,
}

impl MotionTier {
    /// Value of the `data-motion` attribute the stylesheet keys off.
    pub const fn attr(self) -> &'static str {
        match self {
            MotionTier::Off => "off",
            MotionTier::Lite => "lite",
            MotionTier::Standard => "standard",
            MotionTier::Cinematic => "cinematic",
            MotionTier::CinematicPlus => "cinematic-plus",
        }
    }

    /// One tier lower (never below Lite: Off is only ever chosen by the viewer).
    pub fn step_down(self) -> MotionTier {
        match self {
            MotionTier::CinematicPlus => MotionTier::Cinematic,
            MotionTier::Cinematic => MotionTier::Standard,
            _ => MotionTier::Lite.min(self),
        }
    }

    /// Whether focus moves should scroll smoothly.
    pub fn smooth_scroll(self) -> bool {
        self >= MotionTier::Standard
    }
}

/// Summary of a frame sample.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameStats {
    /// Median frame time (ms), which tracks the display's refresh interval.
    pub median_ms: f64,
    /// 95th-percentile frame time (ms): the slow frames people notice.
    pub p95_ms: f64,
}

impl FrameStats {
    /// Summarises frame deltas. `None` for too few frames to judge (hidden
    /// tab, sample too short).
    pub fn from_deltas(deltas: &[f64]) -> Option<FrameStats> {
        if deltas.len() < 20 {
            return None;
        }
        let mut d: Vec<f64> = deltas
            .iter()
            .copied()
            .filter(|x| x.is_finite() && *x > 0.0)
            .collect();
        d.sort_by(f64::total_cmp);
        let at = |q: f64| d[((d.len() - 1) as f64 * q).round() as usize];
        Some(FrameStats {
            median_ms: at(0.5),
            p95_ms: at(0.95),
        })
    }

    /// Refresh rate estimate (Hz).
    pub fn refresh_hz(&self) -> f64 {
        1000.0 / self.median_ms.max(1.0)
    }
}

/// Chromium version of the 2021 TV engines (webOS 6 = 79, Tizen 6 = 76);
/// anything older is a 2020-era engine.
const LEGACY_CHROMIUM: u32 = 79;
/// Chromium of the 2024 TV engines (webOS 24, Tizen 8 both ship 108+).
const RECENT_TV_CHROMIUM: u32 = 108;

/// Picks the performance class.
pub fn classify(
    platform: Platform,
    chromium: Option<u32>,
    s: &DeviceSignals,
    frames: Option<FrameStats>,
) -> PerfClass {
    let cores = s.cores.unwrap_or(4);
    // Unknown memory (Firefox, Safari) is treated as "enough".
    let memory = s.memory_gb.unwrap_or(8.0);
    let tv = platform.is_tv();
    let legacy = chromium.is_some_and(|c| c < LEGACY_CHROMIUM);
    // A device that already misses 30 fps at idle can't afford effects.
    let janky = frames.is_some_and(|f| f.p95_ms > 34.0);
    if legacy || cores <= 2 || memory <= 1.0 || janky {
        return PerfClass::Low;
    }
    let high_refresh = frames.is_some_and(|f| f.refresh_hz() >= 100.0);
    let smooth = frames.is_none_or(|f| f.p95_ms <= f.median_ms * 1.6);
    if tv {
        let recent = chromium.is_some_and(|c| c >= RECENT_TV_CHROMIUM);
        return if recent && smooth {
            PerfClass::High
        } else {
            PerfClass::Mid
        };
    }
    if high_refresh && cores >= 6 && memory >= 4.0 && smooth {
        PerfClass::Ultra
    } else if cores >= 6 && memory >= 4.0 && smooth {
        PerfClass::High
    } else {
        PerfClass::Mid
    }
}

/// Default tier for a class.
pub fn tier_for(class: PerfClass) -> MotionTier {
    match class {
        PerfClass::Low => MotionTier::Lite,
        PerfClass::Mid => MotionTier::Standard,
        PerfClass::High => MotionTier::Cinematic,
        PerfClass::Ultra => MotionTier::CinematicPlus,
    }
}

/// The tier to use, from the setting (`auto` or a forced tier id), the
/// device class, the system reduce-motion preference and how many times the
/// frame monitor stepped down this session (Automatic only).
pub fn resolve(
    setting: &str,
    class: PerfClass,
    reduced_motion: bool,
    step_downs: u32,
) -> MotionTier {
    match setting {
        "off" => MotionTier::Off,
        "lite" => MotionTier::Lite,
        "standard" => MotionTier::Standard,
        "cinematic" => {
            if class >= PerfClass::Ultra {
                MotionTier::CinematicPlus
            } else {
                MotionTier::Cinematic
            }
        }
        _ => {
            let mut t = tier_for(class);
            if reduced_motion {
                t = t.min(MotionTier::Lite);
            }
            for _ in 0..step_downs {
                t = t.step_down();
            }
            t
        }
    }
}

/// Watches frame samples and says when to step down.
///
/// A window is "bad" when more than a quarter of its frames take over 1.5×
/// the display's normal frame time. Two bad windows in a row trigger a step
/// down, then the counter resets so the next step needs fresh evidence.
#[derive(Debug, Default, Clone)]
pub struct FrameMonitor {
    bad_in_a_row: u32,
}

impl FrameMonitor {
    /// Feeds one window of frame deltas; returns true to step down now.
    pub fn feed(&mut self, deltas: &[f64]) -> bool {
        let Some(stats) = FrameStats::from_deltas(deltas) else {
            return false;
        };
        let budget = stats.median_ms.max(4.0) * 1.5;
        let slow = deltas.iter().filter(|d| **d > budget).count();
        let bad = slow * 4 > deltas.len();
        self.bad_in_a_row = if bad { self.bad_in_a_row + 1 } else { 0 };
        if self.bad_in_a_row >= 2 {
            self.bad_in_a_row = 0;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sig(cores: u32, mem: f64) -> DeviceSignals {
        DeviceSignals {
            cores: Some(cores),
            memory_gb: Some(mem),
            ..Default::default()
        }
    }

    fn frames(ms: f64, n: usize) -> Vec<f64> {
        vec![ms; n]
    }

    #[test]
    fn classes() {
        let smooth60 = FrameStats::from_deltas(&frames(16.7, 60));
        let smooth120 = FrameStats::from_deltas(&frames(8.3, 120));
        assert_eq!(
            classify(Platform::WebOs, Some(68), &sig(4, 2.0), smooth60),
            PerfClass::Low
        );
        assert_eq!(
            classify(Platform::WebOs, Some(94), &sig(4, 2.0), smooth60),
            PerfClass::Mid
        );
        assert_eq!(
            classify(Platform::WebOs, Some(120), &sig(4, 2.0), smooth60),
            PerfClass::High
        );
        assert_eq!(
            classify(Platform::Desktop, None, &sig(8, 8.0), smooth60),
            PerfClass::High
        );
        assert_eq!(
            classify(Platform::Desktop, None, &sig(8, 8.0), smooth120),
            PerfClass::Ultra
        );
        assert_eq!(
            classify(Platform::Desktop, None, &sig(2, 8.0), smooth60),
            PerfClass::Low
        );
        assert_eq!(
            classify(Platform::Desktop, None, &sig(4, 8.0), smooth60),
            PerfClass::Mid
        );
        let janky = FrameStats::from_deltas(&[vec![16.7; 50], vec![50.0; 10]].concat());
        assert_eq!(
            classify(Platform::Desktop, None, &sig(8, 8.0), janky),
            PerfClass::Low
        );
    }

    #[test]
    fn resolution() {
        assert_eq!(
            resolve("auto", PerfClass::High, false, 0),
            MotionTier::Cinematic
        );
        assert_eq!(
            resolve("auto", PerfClass::High, true, 0),
            MotionTier::Lite,
            "reduce motion caps Automatic"
        );
        assert_eq!(
            resolve("auto", PerfClass::Ultra, false, 1),
            MotionTier::Cinematic
        );
        assert_eq!(
            resolve("auto", PerfClass::Mid, false, 5),
            MotionTier::Lite,
            "never below Lite by itself"
        );
        assert_eq!(
            resolve("cinematic", PerfClass::Low, true, 3),
            MotionTier::Cinematic,
            "a forced tier is respected"
        );
        assert_eq!(
            resolve("cinematic", PerfClass::Ultra, false, 0),
            MotionTier::CinematicPlus
        );
        assert_eq!(resolve("off", PerfClass::Ultra, false, 0), MotionTier::Off);
        assert_eq!(
            resolve("full", PerfClass::Mid, false, 0),
            MotionTier::Standard,
            "unknown ids act as Automatic"
        );
    }

    #[test]
    fn step_down_floor() {
        assert_eq!(MotionTier::Lite.step_down(), MotionTier::Lite);
        assert_eq!(MotionTier::Off.step_down(), MotionTier::Off);
        assert_eq!(MotionTier::Standard.step_down(), MotionTier::Lite);
    }

    #[test]
    fn monitor_needs_two_bad_windows() {
        let mut m = FrameMonitor::default();
        let good = frames(16.7, 60);
        let bad = [vec![16.7; 40], vec![40.0; 20]].concat();
        assert!(!m.feed(&bad));
        assert!(!m.feed(&good), "a good window resets the count");
        assert!(!m.feed(&bad));
        assert!(m.feed(&bad));
        assert!(!m.feed(&bad), "fresh evidence needed after a step");
        assert!(!m.feed(&frames(16.7, 5)), "too few frames is no evidence");
    }

    #[test]
    fn stats() {
        let s = FrameStats::from_deltas(&frames(8.33, 100)).unwrap();
        assert!((s.refresh_hz() - 120.0).abs() < 1.0);
    }
}
