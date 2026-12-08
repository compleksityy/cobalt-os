//! Shared motion engine for Cobalt OS.
//!
//! Animations are presentation only. Every animation can be disabled, sped up
//! or slowed down, and reduced-motion turns any animation into an instant
//! state change. Callers that keep working without an animation are correct.

use serde::{Deserialize, Serialize};

/// A timing curve. All curves map 0.0 to 0.0 and 1.0 to 1.0.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Easing {
    Linear,
    /// Slow start, fast finish. The default for entering surfaces.
    #[default]
    EaseOut,
    EaseIn,
    EaseInOut,
    /// Overshoots slightly before settling. Used for playful dock motion.
    Spring {
        damping: f32,
    },
}

impl Easing {
    /// Evaluate the curve at `t`, clamped to 0.0..=1.0.
    pub fn sample(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        // A settled animation is exactly at its target, whatever the curve.
        if t >= 1.0 {
            return 1.0;
        }
        match self {
            Easing::Linear => t,
            Easing::EaseOut => 1.0 - (1.0 - t).powi(3),
            Easing::EaseIn => t * t * t,
            Easing::EaseInOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
            Easing::Spring { damping } => {
                // Underdamped step response of a unit mass. `damping` is the
                // damping ratio: below 1.0 returns overshoot, 1.0 is critical.
                let zeta = damping.clamp(0.15, 1.0);
                if zeta >= 0.999 {
                    let omega = 6.0_f32;
                    return 1.0 - (-omega * t).exp() * (1.0 + omega * t);
                }
                let omega0 = 9.0_f32;
                let omega_d = omega0 * (1.0 - zeta * zeta).sqrt();
                let e = (-zeta * omega0 * t).exp();
                1.0 - e * ((omega_d * t).cos() + (zeta * omega0 / omega_d) * (omega_d * t).sin())
            }
        }
    }
}

/// Motion categories that a user can disable one by one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MotionCategory {
    Window,
    Launcher,
    Dock,
    Notification,
    Theme,
    Loading,
    Widget,
}

impl MotionCategory {
    pub const ALL: [MotionCategory; 7] = [
        MotionCategory::Window,
        MotionCategory::Launcher,
        MotionCategory::Dock,
        MotionCategory::Notification,
        MotionCategory::Theme,
        MotionCategory::Loading,
        MotionCategory::Widget,
    ];

    pub fn id(self) -> &'static str {
        match self {
            MotionCategory::Window => "window",
            MotionCategory::Launcher => "launcher",
            MotionCategory::Dock => "dock",
            MotionCategory::Notification => "notification",
            MotionCategory::Theme => "theme",
            MotionCategory::Loading => "loading",
            MotionCategory::Widget => "widget",
        }
    }
}

/// User motion preferences.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionSettings {
    /// 0.25 = four times slower, 1.0 = normal, 3.0 = three times faster.
    pub speed: f32,
    /// 0.0..=1.0 travel distance and overshoot multiplier.
    pub intensity: f32,
    /// The accessibility setting. Overrides every category.
    pub reduced_motion: bool,
    pub disabled: Vec<MotionCategory>,
}

impl Default for MotionSettings {
    fn default() -> Self {
        Self {
            speed: 1.0,
            intensity: 1.0,
            reduced_motion: false,
            disabled: Vec::new(),
        }
    }
}

impl MotionSettings {
    pub fn clamped(mut self) -> Self {
        self.speed = self.speed.clamp(0.25, 3.0);
        self.intensity = self.intensity.clamp(0.0, 1.0);
        self.disabled.sort_unstable();
        self.disabled.dedup();
        self
    }

    pub fn allows(&self, category: MotionCategory) -> bool {
        !self.reduced_motion && !self.disabled.contains(&category)
    }

    /// Scale a design duration for a category. `None` means change state at once.
    pub fn duration(&self, design_ms: u32, category: MotionCategory) -> Option<u32> {
        if !self.allows(category) {
            return None;
        }
        let scaled = (design_ms as f32 / self.speed).round() as u32;
        Some(scaled.clamp(1, 5_000))
    }

    /// Travel distance for a slide of `design_px`, honouring intensity.
    pub fn travel(&self, design_px: f32) -> f32 {
        if self.reduced_motion {
            return 0.0;
        }
        design_px * self.intensity
    }
}

/// One running animation.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Animation {
    from: f32,
    to: f32,
    start_ms: u64,
    duration_ms: u32,
    easing: Easing,
}

impl Animation {
    /// Create an animation, or `None` when the category is disabled.
    pub fn new(
        from: f32,
        to: f32,
        start_ms: u64,
        design_ms: u32,
        category: MotionCategory,
        easing: Easing,
        settings: &MotionSettings,
    ) -> Option<Self> {
        let duration_ms = settings.duration(design_ms, category)?;
        Some(Self {
            from,
            to,
            start_ms,
            duration_ms,
            easing,
        })
    }

    /// Value at `now_ms`. Returns the final value once the animation is done.
    pub fn value_at(&self, now_ms: u64) -> f32 {
        let elapsed = now_ms.saturating_sub(self.start_ms) as f32;
        let t = (elapsed / self.duration_ms as f32).clamp(0.0, 1.0);
        let e = self.easing.sample(t);
        self.from + (self.to - self.from) * e
    }

    pub fn is_done(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.start_ms) >= u64::from(self.duration_ms)
    }
}

/// A changing value with a target. Used by surfaces that animate on demand.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Transition {
    current: f32,
    target: f32,
}

impl Transition {
    pub fn new(value: f32) -> Self {
        Self {
            current: value,
            target: value,
        }
    }

    pub fn set(&mut self, target: f32) {
        self.target = target;
    }

    pub fn current(&self) -> f32 {
        self.current
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    /// Advance toward the target with exponential smoothing.
    /// `dt_s` is the frame delta. `half_life_s` is the time to cover half the gap.
    pub fn advance(&mut self, dt_s: f32, half_life_s: f32) -> f32 {
        if half_life_s <= 0.0 || dt_s <= 0.0 {
            self.current = self.target;
            return self.current;
        }
        let k = 1.0 - 0.5_f32.powf(dt_s / half_life_s);
        self.current += (self.target - self.current) * k;
        if (self.target - self.current).abs() < 0.001 {
            self.current = self.target;
        }
        self.current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_hit_both_ends() {
        for easing in [
            Easing::Linear,
            Easing::EaseIn,
            Easing::EaseOut,
            Easing::EaseInOut,
            Easing::Spring { damping: 0.6 },
            Easing::Spring { damping: 1.0 },
        ] {
            assert!(easing.sample(0.0).abs() < 1e-4, "{easing:?} at 0");
            assert!((easing.sample(1.0) - 1.0).abs() < 1e-3, "{easing:?} at 1");
        }
    }

    #[test]
    fn curves_are_monotonic_where_they_should_be() {
        for easing in [
            Easing::Linear,
            Easing::EaseIn,
            Easing::EaseOut,
            Easing::EaseInOut,
        ] {
            let mut last = -1.0;
            for i in 0..=100 {
                let v = easing.sample(i as f32 / 100.0);
                assert!(v >= last - 1e-6, "{easing:?} went backwards at {i}");
                last = v;
            }
        }
    }

    #[test]
    fn spring_overshoots_then_settles() {
        let spring = Easing::Spring { damping: 0.35 };
        let peak = (1..=100)
            .map(|i| spring.sample(i as f32 / 100.0))
            .fold(f32::MIN, f32::max);
        assert!(peak > 1.02, "expected overshoot, peak was {peak}");
        assert!((spring.sample(1.0) - 1.0).abs() < 1e-2);
    }

    #[test]
    fn reduced_motion_disables_every_category() {
        let settings = MotionSettings {
            reduced_motion: true,
            ..MotionSettings::default()
        };
        for category in MotionCategory::ALL {
            assert!(settings.duration(200, category).is_none());
            assert!(!settings.allows(category));
        }
        assert_eq!(settings.travel(80.0), 0.0);
    }

    #[test]
    fn category_can_be_disabled_alone() {
        let settings = MotionSettings {
            disabled: vec![MotionCategory::Dock],
            ..MotionSettings::default()
        }
        .clamped();
        assert!(settings.duration(200, MotionCategory::Dock).is_none());
        assert_eq!(settings.duration(200, MotionCategory::Window), Some(200));
    }

    #[test]
    fn speed_scales_duration() {
        let fast = MotionSettings {
            speed: 2.0,
            ..MotionSettings::default()
        };
        assert_eq!(fast.duration(240, MotionCategory::Window), Some(120));
        let slow = MotionSettings {
            speed: 0.5,
            ..MotionSettings::default()
        };
        assert_eq!(slow.duration(240, MotionCategory::Window), Some(480));
    }

    #[test]
    fn animation_reaches_target_and_stops() {
        let settings = MotionSettings::default();
        let anim = Animation::new(
            0.0,
            100.0,
            1_000,
            300,
            MotionCategory::Window,
            Easing::EaseOut,
            &settings,
        )
        .expect("animation enabled");
        assert_eq!(anim.value_at(1_000), 0.0);
        assert_eq!(anim.value_at(1_300), 100.0);
        assert!(!anim.is_done(1_299));
        assert!(anim.is_done(1_300));
        let mid = anim.value_at(1_150);
        assert!(mid > 0.0 && mid < 100.0);
    }

    #[test]
    fn easing_clamps_out_of_range_input() {
        assert_eq!(Easing::EaseOut.sample(-1.0), 0.0);
        assert_eq!(Easing::EaseOut.sample(4.0), 1.0);
    }

    #[test]
    fn transition_smooths_to_target_without_overshoot() {
        let mut t = Transition::new(0.0);
        t.set(1.0);
        for _ in 0..120 {
            t.advance(1.0 / 60.0, 0.08);
            assert!((0.0..=1.0).contains(&t.current()));
        }
        assert_eq!(t.current(), 1.0);
    }
}
