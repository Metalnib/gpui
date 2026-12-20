//! Touchpad kinetic scrolling. Wayland reports a finger scroll and its end (`axis_stop`) but no
//! fling, so the client coasts one on GPUI's scroll physics, as GTK and Qt do.

use std::time::{Duration, Instant};

use gpui::{GestureTuning, Pixels, Point, ScrollFling, ScrollVelocity, TouchPhase};

/// How often a coast steps; each step evaluates the fling's curve, so this sets only smoothness.
pub(crate) const COAST_TICK: Duration = Duration::from_millis(8);

/// A touchpad scroll in progress, from its first `axis` event to its `axis_stop`.
pub(crate) struct FingerScroll {
    velocity: ScrollVelocity,
    /// The compositor's millisecond clock against ours, read at the scroll's first event.
    clock: (u32, Instant),
    last_time: u32,
    started: bool,
    stopped_at: Option<u32>,
}

impl FingerScroll {
    pub(crate) fn new(time: u32) -> Self {
        Self {
            velocity: ScrollVelocity::default(),
            clock: (time, Instant::now()),
            last_time: time,
            started: false,
            stopped_at: None,
        }
    }

    pub(crate) fn axis(&mut self, time: u32) {
        self.last_time = time;
    }

    pub(crate) fn stop(&mut self, time: u32) {
        self.stopped_at = Some(time);
    }

    pub(crate) fn is_stopped(&self) -> bool {
        self.stopped_at.is_some()
    }

    /// Records one frame's scroll and says which phase it is reported in.
    pub(crate) fn step(&mut self, delta: Point<Pixels>) -> TouchPhase {
        self.velocity.push(self.instant(self.last_time), delta);
        if std::mem::replace(&mut self.started, true) {
            TouchPhase::Moved
        } else {
            TouchPhase::Started
        }
    }

    /// Whether any step went out, so the scroll is closed with `Ended`; and the fling to coast, if fast enough.
    pub(crate) fn finish(
        self,
        tuning: &GestureTuning,
        now: Instant,
    ) -> (bool, Option<ScrollFling>) {
        let fling = self.stopped_at.and_then(|stop| {
            let velocity = self.velocity.velocity_at(self.instant(stop));
            ScrollFling::new(velocity, tuning, now)
        });
        (self.started, fling)
    }

    /// Event times are the compositor's milliseconds, which keep their spacing when events are read in a burst.
    fn instant(&self, time: u32) -> Instant {
        let (base, at) = self.clock;
        let since = (time.wrapping_sub(base) as i32).max(0);
        at + Duration::from_millis(since as u64)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{point, px};

    use super::*;

    #[test]
    fn a_finger_scroll_starts_moves_and_flings_only_when_lifted_at_speed() {
        let tuning = GestureTuning::default();
        let mut scroll = FingerScroll::new(1_000);
        let mut phases = Vec::new();
        for step in 0..5 {
            scroll.axis(1_000 + 10 * step);
            phases.push(scroll.step(point(px(0.), px(20.))));
        }
        assert_eq!(phases[0], TouchPhase::Started);
        assert!(phases[1..].iter().all(|phase| *phase == TouchPhase::Moved));
        scroll.stop(1_045);
        let lifted = Instant::now();
        let (started, fling) = scroll.finish(&tuning, lifted);
        assert!(started);
        let mut fling = fling.expect("lifted at 2000 px/s");
        let mut at = lifted;
        let mut travelled = px(0.);
        loop {
            at += COAST_TICK;
            let (delta, done) = fling.step(at);
            assert!(delta.x == px(0.) && delta.y >= px(0.), "stays on course");
            travelled += delta.y;
            if done {
                break;
            }
            assert!(at - lifted < Duration::from_secs(5), "a coast ends");
        }
        assert!(travelled > px(200.), "it coasts on: {travelled:?}");

        let mut rested = FingerScroll::new(1_000);
        rested.step(point(px(0.), px(20.)));
        rested.stop(1_200);
        assert!(
            rested.finish(&tuning, Instant::now()).1.is_none(),
            "the fingers rested before lifting"
        );

        for velocity in [point(f32::INFINITY, 0.), point(0., f32::NAN)] {
            assert!(
                ScrollFling::new(velocity, &tuning, Instant::now()).is_none(),
                "no fling at {velocity:?}"
            );
        }
    }
}
