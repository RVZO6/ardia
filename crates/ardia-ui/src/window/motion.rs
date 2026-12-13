use std::time::{Duration, Instant};

use ardia_state::model::EffectiveLayout;
use ardia_theme::motion::{
    ARC_PEEK_OUT_MS, CubicBezier, PEEK_IN_MS, SIDEBAR_DOCK_MS, Spring, ease_in_out_cubic,
    ease_out_cubic,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    EaseOut,
    EaseInOut,
    EaseInQuad,
    EaseInOutQuad,
    StripSlide,
    SidebarSlide,
    Linear,
}

pub const STRIP_SLIDE: Duration = Duration::from_millis(200);
pub const SIDEBAR_SLIDE: Duration = Duration::from_millis(SIDEBAR_DOCK_MS);
pub const PEEK_IN: Duration = Duration::from_millis(PEEK_IN_MS);
pub const ARC_PEEK_OUT: Duration = Duration::from_millis(ARC_PEEK_OUT_MS);

pub fn peek_move(wanted: bool, arc: bool) -> (Duration, Curve) {
    if wanted || !arc {
        (PEEK_IN, Curve::EaseOut)
    } else {
        (ARC_PEEK_OUT, Curve::EaseInOut)
    }
}

pub fn dock_move(
    layout: EffectiveLayout,
    animated: bool,
    from_peek: bool,
    distance: f32,
) -> (Duration, Curve) {
    if !animated || from_peek {
        (Duration::ZERO, Curve::Linear)
    } else if layout == EffectiveLayout::TopStrip {
        (STRIP_SLIDE, Curve::StripSlide)
    } else {
        (SIDEBAR_SLIDE.mul_f32(distance.sqrt()), Curve::SidebarSlide)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DockResize {
    Live,
    Paced(Duration),
    Hold,
}

impl DockResize {
    pub(crate) fn for_page(history: crate::host::ResizeHistory, frame: Duration) -> Self {
        let typical = history.typical();
        let stalled = history.latest() >= SIDEBAR_SLIDE;
        if typical >= SIDEBAR_SLIDE || (stalled && !history.is_full()) {
            Self::Hold
        } else if stalled || typical > frame.saturating_mul(2) {
            Self::Paced(typical)
        } else {
            Self::Live
        }
    }

    pub(crate) fn covering_width(self, visible: f32, narrow: f32, wide: f32) -> f32 {
        match self {
            Self::Live => visible,
            Self::Hold => wide,
            Self::Paced(ack) if narrow < visible && visible < wide => {
                let steps = SIDEBAR_SLIDE.div_duration_f32(ack).ceil().clamp(3.0, 10.0);
                let landing = narrow + (wide - narrow) * 0.01;
                let step = (wide - landing) / steps;
                let passed = ((wide - visible) / step).floor();
                (wide - passed * step).max(visible)
            }
            Self::Paced(_) => visible,
        }
    }
}

impl Curve {
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Curve::EaseOut => ease_out_cubic(f64::from(t)) as f32,
            Curve::EaseInOut => ease_in_out_cubic(f64::from(t)) as f32,
            Curve::EaseInQuad => t * t,
            Curve::EaseInOutQuad => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
                }
            }
            Curve::StripSlide => CubicBezier::EASE_IN_OUT.ease(f64::from(t)) as f32,
            Curve::SidebarSlide => {
                let spring = Spring::SIDEBAR_SHOW;
                let peak = spring.response / (2.0 * (1.0 - spring.damping_ratio.powi(2)).sqrt());
                (spring.value(f64::from(t) * peak, 0.0) / spring.value(peak, 0.0)) as f32
            }
            Curve::Linear => t,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    from: f32,
    to: f32,
    start: Option<Instant>,
    progress_limit: f32,
    duration: Duration,
    curve: Curve,
}

impl Motion {
    pub const fn rest(value: f32) -> Self {
        Motion {
            from: value,
            to: value,
            start: None,
            progress_limit: 1.0,
            duration: Duration::ZERO,
            curve: Curve::Linear,
        }
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn value(&self, now: Instant) -> f32 {
        self.from + (self.to - self.from) * self.progress(now)
    }

    fn progress(&self, now: Instant) -> f32 {
        let Some(start) = self.start else {
            return 1.0;
        };
        if self.duration.is_zero() {
            return 1.0;
        }
        let elapsed = now.saturating_duration_since(start).as_secs_f32();
        let t = (elapsed / self.duration.as_secs_f32()).min(1.0);
        let progress = self.curve.apply(t);
        if self.progress_limit < 1.0 {
            let floor = t * t * (3.0 - 2.0 * t);
            progress.min(self.progress_limit.max(floor))
        } else {
            progress
        }
    }

    pub(crate) fn pace_dock(&mut self, now: Instant, previous: Instant, frame: Duration) {
        if self.curve != Curve::SidebarSlide || !self.running(now) || now <= previous {
            return;
        }
        const PEAK_SPRING_SPEED: f32 = 2.2;
        let tick = (now - previous).min(frame);
        let step = PEAK_SPRING_SPEED * tick.div_duration_f32(self.duration);
        self.progress_limit = (self.progress(previous) + step).min(1.0);
    }

    pub fn ends_at(&self) -> Option<Instant> {
        self.start.map(|start| start + self.duration)
    }

    pub fn running(&self, now: Instant) -> bool {
        self.start
            .is_some_and(|start| now.saturating_duration_since(start) < self.duration)
    }

    pub fn go(&mut self, to: f32, duration: Duration, curve: Curve, now: Instant) {
        if (self.to - to).abs() < f32::EPSILON && !self.running(now) {
            self.snap(to);
            return;
        }
        let from = self.value(now);
        *self = Motion {
            from,
            to,
            progress_limit: 1.0,
            start: (!duration.is_zero()).then_some(now),
            duration,
            curve,
        };
    }

    pub fn snap(&mut self, value: f32) {
        *self = Motion::rest(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motions_run_from_where_they_are_to_their_target_without_overshoot() {
        let start = Instant::now();
        let mut peek = Motion::rest(0.0);
        peek.go(1.0, Duration::from_millis(150), Curve::EaseOut, start);
        assert_eq!(peek.value(start), 0.0);
        let mid = peek.value(start + Duration::from_millis(75));
        assert!(mid > 0.5 && mid < 1.0);
        assert_eq!(peek.value(start + Duration::from_millis(150)), 1.0);
        assert!(peek.running(start + Duration::from_millis(10)));
        assert!(!peek.running(start + Duration::from_millis(200)));
        let samples: Vec<f32> = (0..=30)
            .map(|step| peek.value(start + Duration::from_millis(step * 5)))
            .collect();
        assert!(samples.windows(2).all(|pair| pair[1] >= pair[0]));
        assert!(samples.iter().all(|value| *value <= 1.0));
        peek.go(
            0.0,
            Duration::from_millis(150),
            Curve::EaseInOut,
            start + Duration::from_millis(75),
        );
        assert!((peek.value(start + Duration::from_millis(75)) - mid).abs() < 1e-5);
        peek.snap(1.0);
        assert_eq!(peek.target(), 1.0);
        assert!(!peek.running(start));
    }

    #[test]
    fn quad_curves_match_react_natives_easings() {
        assert_eq!(Curve::EaseInQuad.apply(0.5), 0.25);
        assert_eq!(Curve::EaseInOutQuad.apply(0.25), 0.125);
        assert_eq!(Curve::EaseInOutQuad.apply(0.75), 0.875);
        assert_eq!(Curve::EaseInOutQuad.apply(1.0), 1.0);
    }

    #[test]
    fn the_sidebar_rises_to_the_first_peak_without_crossing_it() {
        let progress = |ms: u64| Curve::SidebarSlide.apply(ms as f32 / SIDEBAR_DOCK_MS as f32);
        for (ms, expected) in [(17, 0.09), (50, 0.49), (100, 0.90)] {
            assert!(
                (progress(ms) - expected).abs() < 0.015,
                "{ms}: {}",
                progress(ms)
            );
        }
        assert_eq!(progress(0), 0.0);
        assert_eq!(progress(SIDEBAR_DOCK_MS), 1.0);
        assert!(progress(SIDEBAR_DOCK_MS - 8) > 0.999);
        for ms in 1..=SIDEBAR_DOCK_MS {
            assert!(progress(ms) >= progress(ms - 1));
        }
        for layout in [EffectiveLayout::Sidebar, EffectiveLayout::ArcSidebar] {
            assert_eq!(dock_move(layout, false, false, 1.0).0, Duration::ZERO);
            assert_eq!(dock_move(layout, true, true, 1.0).0, Duration::ZERO);
            assert_eq!(dock_move(layout, true, false, 0.25).0, SIDEBAR_SLIDE / 2);
        }
    }

    #[test]
    fn resize_pacing_needs_repeated_backpressure_on_this_display() {
        let mut history = crate::host::ResizeHistory::default();
        let frame = Duration::from_secs(1) / 120;
        let lag = Duration::from_millis(24);
        history.note(lag);
        assert_eq!(DockResize::for_page(history, frame), DockResize::Live);
        history.note(frame);
        history.note(lag);
        assert_eq!(DockResize::for_page(history, frame), DockResize::Paced(lag));
        assert_eq!(DockResize::for_page(history, frame * 2), DockResize::Live);
        history.note(frame);
        assert_eq!(DockResize::for_page(history, frame), DockResize::Live);
        let stall = Duration::from_millis(450);
        history.note(stall);
        assert_eq!(DockResize::for_page(history, frame), DockResize::Paced(lag));
        history.note(stall);
        assert_eq!(DockResize::for_page(history, frame), DockResize::Hold);
    }

    #[test]
    fn a_zero_duration_motion_lands_at_once() {
        let now = Instant::now();
        let mut dock = Motion::rest(1.0);
        dock.go(0.0, Duration::ZERO, Curve::EaseOut, now);
        assert_eq!(dock.value(now), 0.0);
        assert!(!dock.running(now));
    }
}
