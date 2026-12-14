use std::time::{Duration, Instant};

use ardia_theme::motion::{
    ARC_DOCK_MS, ARC_PEEK_OUT_MS, CubicBezier, PEEK_IN_MS, Spring, ease_in_out_cubic,
    ease_out_cubic,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    EaseOut,
    EaseInOut,
    EaseInQuad,
    EaseInOutQuad,
    DockSlide,
    SidebarSpring,
    Linear,
}

pub const DOCK_SLIDE_MS: u64 = 200;
pub const PEEK_IN: Duration = Duration::from_millis(PEEK_IN_MS);
pub const ARC_PEEK_OUT: Duration = Duration::from_millis(ARC_PEEK_OUT_MS);

pub fn peek_move(wanted: bool, arc: bool) -> (Duration, Curve) {
    if wanted || !arc {
        (PEEK_IN, Curve::EaseOut)
    } else {
        (ARC_PEEK_OUT, Curve::EaseInOut)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockMove {
    Jump,
    ArcDock,
    Slide,
}

pub fn dock_move(open: bool, animated: bool, arc: bool, peek_out: bool) -> DockMove {
    if !animated || (arc && open && peek_out) {
        DockMove::Jump
    } else if arc {
        DockMove::ArcDock
    } else {
        DockMove::Slide
    }
}

pub(super) struct DockSlide {
    pub(super) resize_budget: Duration,
    pub(super) held_counted: bool,
    pub(super) decided: Option<(Vec<ardia_state::TabId>, bool)>,
    frame: Duration,
    last_draw: Instant,
    position: f32,
}

impl DockSlide {
    pub(super) fn begin(
        motion: &mut Motion,
        previous: Option<Self>,
        target: f32,
        movement: DockMove,
        frame: Option<Duration>,
        now: Instant,
    ) -> Option<Self> {
        const ARC_LIVE_RESIZE_BUDGET: Duration = Duration::from_millis(100);
        let (millis, curve, resize_budget) = match movement {
            DockMove::Jump => {
                motion.snap(target);
                return None;
            }
            DockMove::ArcDock => (ARC_DOCK_MS, Curve::SidebarSpring, ARC_LIVE_RESIZE_BUDGET),
            DockMove::Slide => (
                DOCK_SLIDE_MS,
                Curve::DockSlide,
                Duration::from_millis(DOCK_SLIDE_MS),
            ),
        };
        let full = Duration::from_millis(millis);
        let mut duration = full;
        if motion.running(now)
            && let Some(previous) = previous
        {
            motion.snap(previous.position);
            duration = full.mul_f32((target - previous.position).abs().sqrt());
        }
        let position = motion.value(now);
        motion.go(target, duration, curve, now);
        motion.running(now).then_some(Self {
            resize_budget,
            held_counted: false,
            decided: None,
            frame: frame
                .filter(|d| !d.is_zero())
                .unwrap_or(Duration::from_secs(1) / 60),
            last_draw: now,
            position,
        })
    }

    pub(super) fn sample(&mut self, motion: &Motion, now: Instant) -> f32 {
        const PEAK_TRAVEL_PER_DURATION: f32 = 2.2;
        let mut position = motion.value(now);
        if motion.curve == Curve::SidebarSpring
            && motion.running(now)
            && let Some(start) = motion.start
        {
            let t = now
                .saturating_duration_since(start)
                .div_duration_f32(motion.duration);
            let tick = now
                .saturating_duration_since(self.last_draw)
                .min(self.frame);
            let travel = motion.to - motion.from;
            let max_step =
                PEAK_TRAVEL_PER_DURATION * tick.div_duration_f32(motion.duration) * travel.abs();
            let floor = motion.from + travel * t * t * (3.0 - 2.0 * t);
            position = if travel > 0.0 {
                position.min(self.position + max_step).max(floor)
            } else {
                position.max(self.position - max_step).min(floor)
            };
        }
        self.last_draw = now;
        self.position = position;
        position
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
            Curve::SidebarSpring => {
                let spring = Spring::SIDEBAR_SHOW;
                let peak = spring.response / (2.0 * (1.0 - spring.damping_ratio.powi(2)).sqrt());
                (spring.value(f64::from(t) * peak, 0.0) / spring.value(peak, 0.0)) as f32
            }
            Curve::DockSlide => CubicBezier::EASE_IN_OUT.ease(f64::from(t)) as f32,
            Curve::Linear => t,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    from: f32,
    to: f32,
    start: Option<Instant>,
    duration: Duration,
    curve: Curve,
}

impl Motion {
    pub const fn rest(value: f32) -> Self {
        Motion {
            from: value,
            to: value,
            start: None,
            duration: Duration::ZERO,
            curve: Curve::Linear,
        }
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn value(&self, now: Instant) -> f32 {
        let Some(start) = self.start else {
            return self.to;
        };
        if self.duration.is_zero() {
            return self.to;
        }
        let elapsed = now.saturating_duration_since(start).as_secs_f32();
        let t = (elapsed / self.duration.as_secs_f32()).min(1.0);
        self.from + (self.to - self.from) * self.curve.apply(t)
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
    fn arc_uses_the_same_move_in_both_directions_and_jumps_from_a_peek() {
        assert_eq!(dock_move(true, false, false, false), DockMove::Jump);
        assert_eq!(dock_move(true, true, true, true), DockMove::Jump);
        assert_eq!(dock_move(false, true, true, false), DockMove::ArcDock);
        assert_eq!(dock_move(false, true, false, false), DockMove::Slide);
        assert_eq!(dock_move(true, true, true, false), DockMove::ArcDock);
        assert_eq!(dock_move(true, true, false, false), DockMove::Slide);
        assert!((Curve::DockSlide.apply(0.5) - 0.5).abs() < 1e-4);
        assert!(Curve::DockSlide.apply(0.25) < 0.25);
    }

    #[test]
    fn sidebar_rise_tracks_the_measured_spring_and_settles_without_overshoot() {
        let start = Instant::now();
        for hz in [60, 120, 144] {
            let mut motion = Motion::rest(0.0);
            let tick = Duration::from_secs(1) / hz;
            let mut slide =
                DockSlide::begin(&mut motion, None, 1.0, DockMove::ArcDock, Some(tick), start)
                    .unwrap();
            assert_eq!(slide.resize_budget, Duration::from_millis(100));
            let mut previous = 0.0;
            for i in 0..=hz / 5 {
                let now = start + tick * i;
                let position = slide.sample(&motion, now);
                assert!((previous..=1.0).contains(&position));
                assert!((position - motion.value(now)).abs() < 0.001);
                assert_eq!(slide.sample(&motion, now), position);
                previous = position;
            }
            assert_eq!(previous, 1.0);
            for (ms, expected) in [(17, 0.10), (50, 0.49), (100, 0.89), (175, 1.0)] {
                let actual = motion.value(start + Duration::from_millis(ms));
                assert!((actual - expected).abs() < 0.015, "{ms}ms: {actual}");
            }
        }
    }

    #[test]
    fn a_reversal_before_the_first_frame_does_not_start_an_empty_slide() {
        let start = Instant::now();
        let mut motion = Motion::rest(0.0);
        let slide = DockSlide::begin(&mut motion, None, 1.0, DockMove::ArcDock, None, start);
        let now = start + Duration::from_millis(4);
        assert!(DockSlide::begin(&mut motion, slide, 0.0, DockMove::ArcDock, None, now).is_none());
        assert_eq!(motion, Motion::rest(0.0));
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
