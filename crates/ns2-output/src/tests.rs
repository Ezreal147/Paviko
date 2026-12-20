use super::*;
use Event::*;
use std::sync::Arc;
use tokio::sync::{Semaphore, mpsc};

#[derive(Debug, PartialEq)]
enum Event {
    Start,
    Report(u16),
    Release,
}
struct Driver {
    log: mpsc::UnboundedSender<Event>,
    writes: Arc<Semaphore>,
    gate: Arc<Semaphore>,
    failure: Option<Fault>,
}
impl GamepadOutput for Driver {
    fn health(&mut self) -> Result<(), Fault> {
        if self.gate.is_closed() {
            return Err(Fault::Send);
        }
        Ok(())
    }
    async fn start(&mut self, _: Feedback) -> Result<(), Fault> {
        self.log.send(Start).unwrap();
        self.gate.acquire().await.unwrap().forget();
        if self.failure == Some(Fault::Missing) {
            return Err(self.failure.take().unwrap());
        }
        Ok(())
    }
    async fn send(&mut self, pad: Xbox) -> Result<(), Fault> {
        self.log.send(Report(pad.buttons)).unwrap();
        let _permit = self.writes.acquire().await.unwrap();
        if self.failure == Some(Fault::Send) {
            return Err(self.failure.take().unwrap());
        }
        Ok(())
    }
    async fn release(&mut self) -> Result<(), Fault> {
        self.log.send(Release).unwrap();
        if self.failure == Some(Fault::Cleanup) {
            return Err(self.failure.take().unwrap());
        }
        Ok(())
    }
}
struct Rig {
    out: Output,
    writes: Arc<Semaphore>,
    events: mpsc::UnboundedReceiver<Event>,
    gate: Arc<Semaphore>,
}
impl Rig {
    fn new(failure: Option<Fault>, permits: usize) -> Self {
        let (log, events) = mpsc::unbounded_channel();
        let gate = Arc::new(Semaphore::new(permits));
        let writes = Arc::new(Semaphore::new(1));
        let out = Output::with_backend(Driver {
            log,
            writes: writes.clone(),
            gate: gate.clone(),
            failure,
        });
        Self {
            out,
            events,
            gate,
            writes,
        }
    }
    fn push(&self, button: u16) {
        self.out.submit(
            Xbox {
                buttons: button,
                ..Xbox::default()
            },
            Instant::now(),
        )
    }
    async fn expect(&mut self, events: &[Event]) {
        for expected in events {
            let next = tokio::time::timeout(Duration::from_secs(1), self.events.recv()).await;
            assert_eq!(next.unwrap().as_ref(), Some(expected));
        }
    }
}
#[tokio::test]
async fn preserves_edges_during_first_submission() {
    let mut r = Rig::new(None, 1);
    let permit = r.writes.clone().acquire_owned().await.unwrap();
    r.push(1);
    r.expect(&[Start, Report(1)]).await;
    assert_eq!(r.out.status().state, "starting");
    r.push(2);
    r.push(0);
    drop(permit);
    r.expect(&[Report(2), Report(0)]).await;
    r.out.shutdown().await;
}
#[tokio::test]
async fn helper_exit_is_reported_even_without_input() {
    let mut r = Rig::new(None, 1);
    r.push(1);
    r.expect(&[Start, Report(1)]).await;
    r.gate.close();
    r.expect(&[Report(0), Release]).await;
    assert_eq!(r.out.status().state, "failed");
    r.out.shutdown().await;
}
#[tokio::test]
async fn remap_discards_pending_input_and_centers_without_recreation() {
    let mut r = Rig::new(None, 1);
    assert_eq!(r.out.status().state, "waiting");
    r.push(1);
    r.expect(&[Start, Report(1)]).await;
    assert_eq!(r.out.status().state, "ready");
    assert!(r.out.status().p95_ms.is_some());
    r.push(2);
    r.out.remap();
    r.push(4);
    r.push(8);
    r.expect(&[Report(0), Report(4), Report(8)]).await;
    r.out.disconnect();
    r.expect(&[Report(0), Release]).await;
    assert_eq!(r.out.status().state, "waiting");
    r.out.shutdown().await;
}
#[tokio::test]
async fn cancel_during_start_releases_before_reenable_and_ignores_old_frame() {
    let mut r = Rig::new(None, 0);
    r.push(1);
    r.expect(&[Start]).await;
    for _ in 0..20 {
        r.out.enable(false);
        r.out.enable(true);
    }
    r.out.enable(true);
    r.push(2);
    r.expect(&[Release, Start]).await;
    for _ in 0..100 {
        r.push(4);
    }
    r.gate.add_permits(1);
    r.expect(&[Report(4)]).await;
    r.out.shutdown().await;
    r.expect(&[Report(0), Release]).await;
}
#[tokio::test]
async fn disabled_survives_disconnect_and_input() {
    let mut r = Rig::new(None, 1);
    r.out.enable(false);
    r.out.disconnect();
    r.push(1);
    r.out.retry();
    r.out.shutdown().await;
    assert_eq!(r.out.status().state, "disabled");
    assert!(r.events.try_recv().is_err());
}
#[tokio::test]
async fn startup_or_submit_failure_latches_until_retry() {
    for (fault, state) in [(Fault::Missing, "missing"), (Fault::Send, "failed")] {
        let mut r = Rig::new(Some(fault), 2);
        r.push(1);
        r.expect(&[Start]).await;
        if fault == Fault::Send {
            r.expect(&[Report(1), Report(0)]).await;
        }
        r.expect(&[Release]).await;
        r.push(2);
        r.out.enable(true);
        assert_eq!(r.out.status().state, state);
        assert!(r.out.status().p95_ms.is_none());
        r.out.retry();
        r.push(4);
        r.expect(&[Start, Report(4)]).await;
        r.out.shutdown().await;
    }
}
#[tokio::test]
async fn backlog_or_age_fault_preempts_fifo() {
    for stale in [true, false] {
        let mut r = Rig::new(None, 1);
        r.push(1);
        r.expect(&[Start, Report(1)]).await;
        if stale {
            r.out
                .submit(Xbox::default(), Instant::now() - Duration::from_millis(60));
        } else {
            for _ in 0..33 {
                r.push(2);
            }
        }
        r.expect(&[Report(0), Release]).await;
        assert_eq!(r.out.status().state, "failed");
        r.out.shutdown().await;
    }
}
#[tokio::test]
async fn unresolved_release_blocks_another_start() {
    let mut r = Rig::new(Some(Fault::Cleanup), 2);
    r.push(1);
    r.expect(&[Start, Report(1)]).await;
    r.out.disconnect();
    r.push(2);
    r.expect(&[Report(0), Release]).await;
    assert_eq!(r.out.status().state, "failed");
    r.out.retry();
    r.push(4);
    r.expect(&[Release, Start, Report(4)]).await;
    r.out.shutdown().await;
}

#[test]
fn feedback_is_scoped_to_live_epoch_and_expires() {
    let shared = Arc::new(Shared::default());
    let feedback = Feedback(Arc::downgrade(&shared), 0);
    let now = Instant::now();
    feedback.set([123, 45]);
    let mut s = shared.state.lock().unwrap();
    assert_eq!(s.rumble(now), [0, 0]);
    s.ready = true;
    assert_eq!(s.rumble(now), [123, 45]);
    assert_eq!(s.rumble(now + Duration::from_secs(1)), [123, 45]);
    assert_eq!(s.rumble(now + Duration::from_secs(6)), [0, 0]);
    s.invalidate(None);
    drop(s);
    feedback.set([200, 200]);
    let mut s = shared.state.lock().unwrap();
    s.ready = true;
    assert_eq!(s.rumble(now), [0, 0]);
}
