//! Measures how long something took. Time the computer slept, or while it was paused, does not count.
use crate::os::awake;
use std::time::Duration;

pub struct Stopwatch {
    ran: Duration,
    /// None while paused.
    since: Option<Duration>,
}

impl Stopwatch {
    pub fn start() -> Self {
        Self::start_at(awake())
    }

    pub fn pause(&mut self) {
        self.pause_at(awake());
    }

    /// Does nothing when it is running.
    pub fn go_on(&mut self) {
        self.since.get_or_insert_with(awake);
    }

    /// To a tenth.
    pub fn seconds(&self) -> f64 {
        self.seconds_at(awake())
    }

    fn start_at(now: Duration) -> Self {
        Stopwatch { ran: Duration::ZERO, since: Some(now) }
    }

    fn pause_at(&mut self, now: Duration) {
        self.ran = self.ran_at(now);
        self.since = None;
    }

    fn ran_at(&self, now: Duration) -> Duration {
        self.ran + self.since.map_or(Duration::ZERO, |since| now.saturating_sub(since))
    }

    fn seconds_at(&self, now: Duration) -> f64 {
        (self.ran_at(now).as_secs_f64() * 10.0).round() / 10.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_do_not_count() {
        let at = Duration::from_millis;
        let mut watch = Stopwatch::start_at(at(1_000));
        assert_eq!(watch.seconds_at(at(3_260)), 2.3);
        watch.pause_at(at(4_000));
        watch.pause_at(at(9_000));
        assert_eq!(watch.seconds_at(at(60_000)), 3.0);
        watch.since = Some(at(60_000));
        assert_eq!(watch.seconds_at(at(61_500)), 4.5);
    }

    #[test]
    fn the_systems_clock_runs() {
        let mut watch = Stopwatch::start();
        std::thread::sleep(Duration::from_millis(120));
        watch.go_on();
        let seconds = watch.seconds();
        assert!((0.1..5.0).contains(&seconds), "{seconds}");
    }
}
