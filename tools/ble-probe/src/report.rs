use ns2_core::{Event, Profile, Session, map};
use std::time::Duration;

#[derive(Default)]
pub struct Report {
    pub session: Session,
    previous: Option<Duration>,
    gaps: Vec<u64>,
}
impl Report {
    pub fn frame(
        &mut self,
        epoch: u64,
        at: Duration,
        now: Duration,
        data: &[u8],
        verbose: bool,
    ) -> Event {
        let event = self.session.accept(epoch, at, now, data);
        match event {
            Event::Input(p) => {
                if let Some(t) = self.previous {
                    self.gaps.push((at - t).as_micros() as u64)
                }
                self.previous = Some(at);
                if verbose {
                    println!(
                        "{} counter={} physical={:06x} xbox={:04x} raw={:?}",
                        at.as_micros(),
                        p.counter,
                        p.buttons,
                        map(&p, &Profile::default()).buttons,
                        p.sticks
                    );
                }
            }
            Event::Invalid if self.session.invalid <= 3 => {
                eprintln!("未知报告，长度 {}，已忽略", data.len())
            }
            Event::Neutral => println!("{} neutral", now.as_micros()),
            _ => {}
        }
        event
    }
    pub fn tick(&mut self, now: Duration) -> bool {
        match self.session.tick(now) {
            Event::Neutral => println!("{} neutral", now.as_micros()),
            Event::Timeout => {
                println!("{} timeout", now.as_micros());
                return true;
            }
            _ => {}
        }
        false
    }
    pub fn summary(&mut self) {
        let s = &self.session;
        println!(
            "valid={} invalid={} repeats={} jumps={} presses={} stale={}",
            s.valid, s.invalid, s.repeats, s.jumps, s.presses, s.stale
        );
        self.gaps.sort_unstable();
        if let Some(max) = self.gaps.last() {
            let q = |p: usize| self.gaps[(self.gaps.len() * p).div_ceil(100) - 1];
            println!(
                "通知间隔 (µs) P50={} P95={} P99={} max={max}",
                q(50usize),
                q(95),
                q(99)
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recording_excludes_old_frames_after_reset() {
        let mut r = Report::default();
        let now = Duration::from_millis(60);
        r.session.invalidate(1, now);
        let mut frame = [0; 15];
        frame[11] = 0x30;
        assert_eq!(
            r.frame(1, Duration::from_millis(59), now, &frame, false),
            Event::Ignored
        );
        assert_eq!(
            r.frame(1, now, now, &frame, false),
            Event::Input(ns2_core::decode(&frame).unwrap())
        );
    }
}
