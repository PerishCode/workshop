use std::time::{Duration, Instant};

pub struct Burst {
    started: Instant,
    window: Duration,
}
impl Burst {
    pub fn new(window_ms: u64) -> Self {
        Self {
            started: Instant::now(),
            window: Duration::from_millis(window_ms.min(10_000)),
        }
    }
    pub fn accepts(&self) -> bool {
        self.window.is_zero() || self.started.elapsed() <= self.window
    }
}
