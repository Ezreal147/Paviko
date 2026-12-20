use ns2_core::Xbox;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{sync::Notify, time::timeout};
#[cfg(test)]
mod tests;
mod windows;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Fault {
    Missing,
    Start,
    Mount,
    Send,
    Backlog,
    Cleanup,
}

trait GamepadOutput: Send + 'static {
    fn health(&mut self) -> Result<(), Fault>;
    fn start(&mut self, feedback: Feedback) -> impl Future<Output = Result<(), Fault>> + Send;
    fn send(&mut self, pad: Xbox) -> impl Future<Output = Result<(), Fault>> + Send;
    fn release(&mut self) -> impl Future<Output = Result<(), Fault>> + Send;
}
pub struct Status {
    pub state: String,
    pub detail: String,
    pub p95_ms: Option<f64>,
}

const MAX_AGE: Duration = Duration::from_millis(50);

#[derive(Default)]
struct State {
    motors: Option<([u8; 2], Instant)>,
    disabled: bool,
    epoch: u64,
    quit: bool,
    reset: bool,
    active: bool,
    mounted: bool,
    ready: bool,
    fault: Option<Fault>,
    frames: VecDeque<(Xbox, Instant)>,
    latency: VecDeque<Duration>,
}
#[derive(Clone)]
struct Feedback(std::sync::Weak<Shared>, u64);
impl Feedback {
    fn set(&self, levels: [u8; 2]) {
        if let Some(shared) = self.0.upgrade() {
            let mut s = shared.state.lock().unwrap();
            if s.epoch == self.1 && !s.quit {
                s.motors = Some((levels, Instant::now()));
            }
        }
    }
}
impl State {
    fn rumble(&self, now: Instant) -> [u8; 2] {
        if !self.ready || self.quit || self.disabled {
            return [0; 2];
        }
        // Bound sustained output if a game exits without sending a stop.
        self.motors
            .filter(|(_, at)| now.saturating_duration_since(*at) < Duration::from_secs(5))
            .map_or([0; 2], |(levels, _)| levels)
    }
    fn invalidate(&mut self, fault: Option<Fault>) {
        self.epoch += 1;
        self.motors = None;
        self.frames.clear();
        self.latency.clear();
        self.ready = false;
        self.mounted = false;
        self.active = false;
        self.reset = false;
        self.fault = fault;
    }
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    wake: Notify,
    cancel: Notify,
}

pub struct Output {
    shared: Arc<Shared>,
    task: tokio::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
}
impl Output {
    pub fn spawn() -> Self {
        Self::with_backend(windows::Viiper::default())
    }
    fn with_backend(driver: impl GamepadOutput) -> Self {
        let shared = Arc::new(Shared::default());
        let task = tokio::spawn(shared.clone().run(driver));
        Self {
            shared,
            task: tokio::sync::Mutex::new(Some(task)),
        }
    }
    fn control(&self, f: impl FnOnce(&mut State)) {
        let mut s = self.shared.state.lock().unwrap();
        let old = s.epoch;
        f(&mut s);
        if old != s.epoch {
            self.shared.cancel.notify_one();
        }
        self.shared.wake.notify_one();
    }
    pub fn enable(&self, on: bool) {
        self.control(|s| {
            if s.disabled == on {
                s.disabled = !on;
                s.invalidate(None);
            }
        })
    }
    pub fn rumble(&self) -> [u8; 2] {
        self.shared.state.lock().unwrap().rumble(Instant::now())
    }
    pub fn retry(&self) {
        self.control(|s| {
            if !s.disabled && s.fault.is_some() {
                s.invalidate(None);
            }
        })
    }
    pub fn disconnect(&self) {
        self.control(|s| s.invalidate(None))
    }
    pub fn remap(&self) {
        self.control(|s| {
            s.frames.clear();
            s.reset = s.active;
        })
    }
    pub fn submit(&self, pad: Xbox, at: Instant) {
        let mut s = self.shared.state.lock().unwrap();
        if s.quit || s.disabled || s.fault.is_some() {
            return;
        }
        // During USB enumeration there is no consumer. Snapshot once on mount.
        if !s.mounted {
            s.frames.clear();
        }
        if s.frames.len() >= 32 || at.elapsed() > MAX_AGE {
            s.invalidate(Some(Fault::Backlog));
            self.shared.cancel.notify_one();
        } else {
            s.active = true;
            s.frames.push_back((pad, at));
        }
        self.shared.wake.notify_one();
    }
    pub fn status(&self) -> Status {
        let s = self.shared.state.lock().unwrap();
        let (state, detail) = if s.disabled {
            ("disabled", "游戏输出已关闭")
        } else if let Some(f) = s.fault {
            match f {
                Fault::Missing => ("missing", "请检查 VIIPER、usbip-win2 驱动及挂载工具"),
                Fault::Start => ("failed", "VIIPER 启动或认证失败，请检查版本与端口"),
                Fault::Mount => (
                    "failed",
                    "Xbox 360 挂载失败或未检测到唯一新增的 XInput 槽位",
                ),
                Fault::Send => ("failed", "输出连接中断或提交超时，请重试"),
                Fault::Cleanup => ("failed", "上次挂载尚未确认释放，请检查后重试"),
                Fault::Backlog => ("failed", "输入积压，已停止游戏输出，请重试"),
            }
        } else if !s.active {
            ("waiting", "等待有效蓝牙输入")
        } else if !s.ready {
            ("starting", "正在启动 Xbox 360 并检查挂载")
        } else {
            ("ready", "Xbox 360 已就绪，可以开始游戏。")
        };
        let mut samples = s.latency.iter().copied().collect::<Vec<_>>();
        drop(s);
        samples.sort_unstable();
        let p95_ms = samples
            .get((samples.len() * 95).div_ceil(100).saturating_sub(1))
            .map(|d| d.as_secs_f64() * 1000.);
        Status {
            state: state.into(),
            detail: detail.into(),
            p95_ms,
        }
    }
    fn stop(&self) {
        self.control(|s| {
            s.quit = true;
            s.disabled = true;
            s.invalidate(None);
        })
    }
    pub async fn shutdown(&self) {
        self.stop();
        let mut task = self.task.lock().await;
        if let Some(handle) = task.as_mut() {
            let _ = handle.await;
        }
        task.take();
    }
}
impl Drop for Output {
    fn drop(&mut self) {
        self.stop()
    }
}

impl Shared {
    async fn run(self: Arc<Self>, mut driver: impl GamepadOutput) {
        let mut residual = false;
        loop {
            let next = {
                let s = self.state.lock().unwrap();
                if s.quit {
                    break;
                }
                s.active.then_some(s.epoch)
            };
            let Some(epoch) = next else {
                self.wake.notified().await;
                continue;
            };
            if residual && driver.release().await.is_err() {
                self.state.lock().unwrap().invalidate(Some(Fault::Cleanup));
                continue;
            }
            let mut mounted = false;
            let result = self.session(&mut driver, epoch, &mut mounted).await;
            if let Err(f) = result {
                let mut s = self.state.lock().unwrap();
                if s.epoch == epoch {
                    s.invalidate(Some(f));
                }
            }
            if mounted {
                let _ = timeout(MAX_AGE, driver.send(Xbox::default())).await;
            }
            residual = driver.release().await.is_err();
            if residual {
                self.state.lock().unwrap().invalidate(Some(Fault::Cleanup));
            }
        }
        if residual {
            let _ = driver.release().await;
        }
    }
    async fn session(
        self: &Arc<Self>,
        d: &mut impl GamepadOutput,
        epoch: u64,
        mounted: &mut bool,
    ) -> Result<(), Fault> {
        {
            let start = timeout(
                Duration::from_secs(15),
                d.start(Feedback(Arc::downgrade(self), epoch)),
            );
            tokio::pin!(start);
            loop {
                if self.state.lock().unwrap().epoch != epoch {
                    return Ok(());
                }
                tokio::select! {
                    biased;
                    _=self.cancel.notified()=>continue,
                    r=&mut start=>{r.map_err(|_|Fault::Start)??;break;}
                }
            }
        }
        *mounted = true;
        {
            let mut s = self.state.lock().unwrap();
            if s.epoch != epoch {
                return Ok(());
            }
            s.mounted = true;
        }
        loop {
            let frame = {
                let mut s = self.state.lock().unwrap();
                if s.epoch != epoch {
                    return Ok(());
                }
                if std::mem::take(&mut s.reset) {
                    Some((Xbox::default(), None))
                } else {
                    s.frames.pop_front().map(|(p, t)| (p, Some(t)))
                }
            };
            let Some((pad, time)) = frame else {
                if timeout(Duration::from_millis(250), self.wake.notified())
                    .await
                    .is_err()
                {
                    d.health()?;
                }
                continue;
            };
            if time.is_some_and(|t| t.elapsed() > MAX_AGE) {
                // A report received before a slow USB attach must never be replayed.
                if !self.state.lock().unwrap().ready {
                    continue;
                }
                return Err(Fault::Backlog);
            }
            timeout(MAX_AGE, d.send(pad))
                .await
                .map_err(|_| Fault::Send)??;
            if let Some(time) = time {
                let elapsed = time.elapsed();
                let mut s = self.state.lock().unwrap();
                if s.epoch == epoch && !s.reset {
                    s.ready = true;
                    if s.latency.len() >= 512 {
                        s.latency.pop_front();
                    }
                    s.latency.push_back(elapsed);
                }
            }
        }
    }
}
