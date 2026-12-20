//! Opt-in timing probe. Successful unrelated redraws must not consume a press.
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Probe(Option<(Instant, bool)>);

impl Probe {
    pub fn accept(&mut self, at: Instant) {
        self.0 = Some((at, false));
    }

    pub fn moved(&mut self) {
        if let Some((_, moved)) = &mut self.0 {
            *moved = true;
        }
    }

    pub fn submitted(&mut self, at: Instant) -> Option<Duration> {
        if self.0.is_some_and(|(_, moved)| moved) {
            self.0.take().map(|(start, _)| at.duration_since(start))
        } else {
            None
        }
    }

    pub fn clear(&mut self) {
        self.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_first_submit_with_movement_counts() {
        let t = Instant::now();
        let mut probe = Probe::default();
        assert_eq!(probe.submitted(t), None);
        probe.accept(t);
        assert_eq!(probe.submitted(t + Duration::from_millis(1)), None);
        probe.moved();
        assert_eq!(
            probe.submitted(t + Duration::from_millis(10)),
            Some(Duration::from_millis(10))
        );
        assert_eq!(probe.submitted(t + Duration::from_millis(11)), None);
    }

    #[test]
    fn pause_discards_a_pending_press_even_after_a_tick() {
        let t = Instant::now();
        let mut probe = Probe::default();
        probe.accept(t);
        probe.moved();
        probe.clear();
        assert_eq!(probe.submitted(t), None);
    }
}
