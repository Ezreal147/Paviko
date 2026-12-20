use crate::{ControllerState, decode};
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Input(ControllerState),
    Neutral,
    Timeout,
    Invalid,
    Ignored,
    Idle,
}

/// Time is measured relative to the subscription, also for synthetic replay.
#[derive(Default)]
pub struct Session {
    epoch: u64,
    floor: Duration,
    stopped: bool,
    current: Option<ControllerState>,
    last: Option<Duration>,
    counter: Option<u8>,
    pub repeats: u64,
    pub jumps: u64,
    pub presses: u64,
    pub valid: u64,
    pub invalid: u64,
    pub stale: u64,
}
impl Session {
    pub fn current(&self) -> Option<ControllerState> {
        self.current
    }
    pub fn invalidate(&mut self, epoch: u64, now: Duration) -> Event {
        self.epoch = epoch;
        self.floor = now;
        self.current = None;
        Event::Neutral
    }
    pub fn disconnect(&mut self) -> Event {
        self.stopped = true;
        self.current = None;
        Event::Neutral
    }
    pub fn tick(&mut self, now: Duration) -> Event {
        if self.stopped {
            return Event::Idle;
        }
        let gap = now.saturating_sub(self.last.unwrap_or_default());
        if gap >= Duration::from_secs(if self.last.is_some() { 2 } else { 3 }) {
            self.disconnect();
            return Event::Timeout;
        }
        if self.current.is_some() && gap >= Duration::from_millis(250) {
            self.current = None;
            return Event::Neutral;
        }
        Event::Idle
    }
    pub fn accept(&mut self, epoch: u64, arrival: Duration, now: Duration, data: &[u8]) -> Event {
        if self.stopped
            || epoch != self.epoch
            || arrival < self.floor
            || self.last.is_some_and(|prev| arrival < prev)
        {
            return Event::Ignored;
        }
        if now.saturating_sub(arrival) > Duration::from_millis(50) {
            self.stale += 1;
            return self.invalidate(epoch, now);
        }
        let Some(p) = decode(data) else {
            self.invalid += 1;
            return Event::Invalid;
        };
        if let Some(last) = self.counter {
            match p.counter.wrapping_sub(last) {
                0 => self.repeats += 1,
                1 => {}
                _ => self.jumps += 1,
            }
        }
        self.presses += (p.buttons & !self.current.map_or(0, |x| x.buttons)).count_ones() as u64;
        self.current = Some(p);
        self.counter = Some(p.counter);
        self.last = Some(arrival);
        self.valid += 1;
        Event::Input(p)
    }
}
