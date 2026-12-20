//! Single-owner desktop BLE lifecycle. Dropping the active future cancels all
//! retries, unregisters callbacks and closes the attempt's private channels.
use super::{Candidate, Connection, Frame, ScanStats, check, scan_with_stats};
use ns2_core::{ControllerState, Event, Session};
use std::{
    cell::RefCell,
    future::pending,
    pin::Pin,
    time::{Duration, Instant},
};
use tokio::{
    sync::{mpsc, watch},
    time::{MissedTickBehavior, interval, sleep, timeout},
};

#[derive(Debug)]
pub enum Command {
    Check,
    Scan,
    Choose(usize),
    Disconnect,
    #[cfg(any(test, feature = "test-replay"))]
    Replay,
    Fast(bool),
}

#[derive(Debug)]
pub enum Update {
    Radio(String),
    Link(String, String),
    Candidates(Vec<(String, i16)>),
    Frame(ControllerState, Instant),
    Neutral,
    Haptics(bool),
    Stats(u32, String),
}

fn link(state: &str, detail: impl Into<String>) -> Update {
    Update::Link(state.into(), detail.into())
}

type Task<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// Run on a dedicated Tokio thread. Only Check and Scan access the radio.
/// Replay is always explicitly entered before a synthetic frame is published.
pub async fn run(
    mut commands: mpsc::Receiver<Command>,
    motors: impl Fn() -> crate::Vibration,
    emit: impl FnMut(Update),
) {
    let output = RefCell::new(emit);
    let emit = |u| (output.borrow_mut())(u);
    let (fast, _) = watch::channel(false);
    let mut choices = None::<mpsc::Sender<usize>>;
    let mut active = false;
    let mut work: Task<'_, ()> = Box::pin(pending());
    let mut probing: Task<'_, &'static str> = Box::pin(pending());
    loop {
        tokio::select! {
            biased;
            cmd = commands.recv() => match cmd {
                Some(Command::Fast(value)) => { fast.send_replace(value); }
                Some(Command::Check) => probing = Box::pin(radio()),
                Some(Command::Choose(index)) => { if let Some(tx) = &choices { let _ = tx.try_send(index); } }
                None if !active => return,
                next => {
                    active = matches!(next, Some(Command::Scan));
                    choices = None;
                    emit(Update::Neutral);
                    let status = match next {
                        Some(Command::Scan) => link("scanning", "拔掉 USB，长按 SYNC 至指示灯循环闪烁"),
                        #[cfg(any(test, feature = "test-replay"))]
                        Some(Command::Replay) => link("replay", "离线回放合成报告，游戏输出已停用"),
                        _ => link("idle", "已断开，可重新搜索手柄"),
                    };
                    emit(status);
                    work = Box::pin(pending());
                    emit(Update::Candidates(Vec::new()));
                    match next {
                        Some(Command::Scan) => {
                            // One selection channel per search. Old callbacks
                            // must never select a newly discovered controller.
                            let (tx, rx) = mpsc::channel(4);
                            work = Box::pin(live(rx, fast.subscribe(), &motors, emit));
                            choices = Some(tx);
                        }
                        #[cfg(any(test, feature = "test-replay"))]
                        Some(Command::Replay) => { active=true; work = Box::pin(replay(emit)); },
                        None => return,
                        _ => {}
                    }
                }
            },
            status = &mut probing => {
                emit(Update::Radio(status.into()));
                probing = Box::pin(pending());
            }
            () = &mut work => work = Box::pin(pending()),
        }
    }
}

async fn radio() -> &'static str {
    match timeout(Duration::from_secs(8), check()).await {
        Ok(Ok(())) => "available",
        Ok(Err(e)) if e.to_string().starts_with("蓝牙未开启") => "off",
        _ => "error",
    }
}

fn empty_scan(stats: &ScanStats) -> &'static str {
    if stats.advertisements == 0 {
        "20 秒内未收到任何 BLE 广播。请检查天线和蓝牙适配器，必要时重新打开蓝牙。"
    } else if stats.pro == 0 {
        "已收到周围广播，未发现 Switch 2 Pro。请拔掉 USB 线并长按 SYNC。"
    } else if stats.connectable_pro == 0 {
        "已发现 Switch 2 Pro，但当前不可连接。请检查手柄是否被占用。"
    } else if stats.discovery == 0 {
        "手柄未进入临时连接模式。请长按 SYNC 至指示灯循环闪烁。"
    } else {
        "附近有其他手柄，未找到上次连接的手柄。"
    }
}

async fn discover(target: Option<Candidate>) -> Result<Vec<Candidate>, &'static str> {
    let mut stats = ScanStats::default();
    match timeout(Duration::from_secs(30), scan_with_stats(target, &mut stats)).await {
        Ok(Ok(list)) if !list.is_empty() => Ok(list),
        Ok(Ok(_)) => Err(empty_scan(&stats)),
        Ok(Err(_)) => Err("蓝牙扫描失败，请检查 Windows 蓝牙设置与权限"),
        Err(_) => Err("适配器检查或搜索超时，请重试"),
    }
}

async fn live(
    mut choices: mpsc::Receiver<usize>,
    mut fast: watch::Receiver<bool>,
    motors: &impl Fn() -> crate::Vibration,
    mut emit: impl FnMut(Update),
) {
    let found = match discover(None).await {
        Ok(list) => list,
        Err(detail) => {
            emit(link("error", detail));
            emit(Update::Radio(radio().await.into()));
            return;
        }
    };
    emit(Update::Radio("available".into()));
    let target = if found.len() == 1 {
        found[0]
    } else {
        while choices.try_recv().is_ok() {}
        emit(Update::Candidates(
            found
                .iter()
                .map(|c| (format!("{:04X}", c.suffix()), c.rssi))
                .collect(),
        ));
        emit(link("choosing", "请选择手柄尾号和信号强度"));
        loop {
            let Some(index) = choices.recv().await else {
                return;
            };
            if let Some(&chosen) = found.get(index) {
                break chosen;
            }
            emit(link("choosing", "无效的序号，请重新选择"));
        }
    };
    emit(Update::Candidates(Vec::new()));
    let mut retry = Retry::default();
    loop {
        emit(link("connecting", "正在连接手柄…"));
        let requested = *fast.borrow_and_update();
        let result =
            match timeout(Duration::from_secs(15), Connection::open(target, requested)).await {
                Ok(Ok(mut conn)) => {
                    emit(link("connecting", "正在等待手柄响应…"));
                    let reason = monitor(&mut conn, &mut fast, motors, &mut emit).await;
                    emit(Update::Neutral);
                    if reason.online {
                        emit(link("interrupted", reason.detail.clone()));
                        retry.was_online();
                    }
                    reason
                }
                Ok(Err(_)) => Failure::setup("无法连接，请检查手柄是否已连接其他设备"),
                Err(_) => Failure::setup("连接超时，请将手柄靠近电脑"),
            };
        if !retry.recovering && !result.no_input {
            emit(link("error", result.detail));
            return;
        }
        // Only one rediscovery for a missing initial report. Once online,
        // retry the same controller after 1, 2 and 4 seconds.
        let limit = retry.limit();
        let mut detail = result.detail;
        loop {
            let Some(delay) = retry.next_delay() else {
                emit(link("error", format!("{detail}，请长按 SYNC 后重新搜索")));
                return;
            };
            let retries = retry.attempt;
            emit(link(
                "reconnecting",
                format!("{detail}，{delay} 秒后重新搜索同一手柄（{retries}/{limit}）"),
            ));
            sleep(Duration::from_secs(delay)).await;
            match discover(Some(target)).await {
                Ok(_) => break,
                Err(msg) => detail = msg.into(),
            }
        }
    }
}

#[derive(Default)]
struct Retry {
    recovering: bool,
    attempt: u8,
}
impl Retry {
    fn was_online(&mut self) {
        self.recovering = true;
        self.attempt = 0;
    }
    fn limit(&self) -> u8 {
        if self.recovering { 3 } else { 1 }
    }
    fn next_delay(&mut self) -> Option<u64> {
        if self.attempt >= self.limit() {
            return None;
        }
        let delay = 1 << self.attempt;
        self.attempt += 1;
        Some(delay)
    }
}

struct Failure {
    online: bool,
    no_input: bool,
    detail: String,
}

impl Failure {
    fn setup(detail: &str) -> Self {
        Self {
            online: false,
            no_input: false,
            detail: detail.into(),
        }
    }
}

struct Input {
    origin: Instant,
    subscribed: Duration,
    session: Session,
}

impl Input {
    fn new(origin: Instant, subscribed: Instant) -> Self {
        Self {
            origin,
            subscribed: subscribed.duration_since(origin),
            session: Session::default(),
        }
    }

    fn tick(&mut self, now: Duration, emit: &mut impl FnMut(Update)) -> bool {
        match self.session.tick(now) {
            Event::Timeout => return false,
            Event::Neutral => emit(Update::Neutral),
            _ => {}
        }
        true
    }

    fn overflow(&mut self, epoch: u64, now: Duration, emit: &mut impl FnMut(Update)) {
        self.session.invalidate(epoch, now);
        emit(Update::Neutral);
    }

    fn packet(&mut self, frame: Frame, now: Duration, emit: &mut impl FnMut(Update)) {
        // ValueChanged can run while the CCCD write is still in flight.
        // Keep the original callback timestamp, but start the 3s timer
        // only after subscription succeeds.
        if frame.at < self.subscribed
            && self.subscribed + now - frame.at > Duration::from_millis(50)
        {
            self.session.stale += 1;
            return;
        }
        let at = frame.at.saturating_sub(self.subscribed);
        match self.session.accept(frame.epoch, at, now, frame.payload()) {
            Event::Input(state) => {
                if self.session.valid == 1 {
                    emit(link("online", "蓝牙连接正常"));
                }
                emit(Update::Frame(state, self.origin + frame.at));
            }
            Event::Neutral => emit(Update::Neutral),
            _ => {}
        }
    }
}

#[derive(Default)]
struct Rate {
    since: Duration,
    previous: u64,
}

impl Rate {
    fn sample(&mut self, now: Duration, total: u64) -> Option<u32> {
        let elapsed = now - self.since;
        if elapsed < Duration::from_secs(1) {
            return None;
        }
        let hz = (total - self.previous) as f64 / elapsed.as_secs_f64();
        self.previous = total;
        self.since = now;
        Some(hz.round() as u32)
    }
}

async fn monitor(
    conn: &mut Connection,
    fast: &mut watch::Receiver<bool>,
    motors: &impl Fn() -> crate::Vibration,
    emit: &mut impl FnMut(Update),
) -> Failure {
    let subscribed = Instant::now();
    let mut input = Input::new(conn.origin, subscribed);
    // Lazy polling keeps the write scoped to this session and off the frame path.
    let write = conn.player_light();
    let light = async move { timeout(Duration::from_secs(2), write).await };
    tokio::pin!(light);
    let mut light_status = None;
    let motor_status = std::cell::Cell::new("震动待初始化");
    let live_input = std::cell::Cell::new(false);
    let initialized = std::cell::Cell::new(false);
    let mut ready = false;
    let rumble = conn.drive_rumble(
        || {
            initialized.set(true);
            if live_input.get() {
                motors()
            } else {
                [[0; 2]; 2]
            }
        },
        &motor_status,
    );
    tokio::pin!(rumble);
    let mut motor_done = false;

    let mut rate = Rate::default();
    let mut clock = interval(Duration::from_millis(10));
    clock.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let detail = loop {
        if *conn.lost.borrow() {
            break "蓝牙连接已断开";
        }
        let now = subscribed.elapsed();
        if !input.tick(now, emit) {
            if input.session.valid == 0 {
                return Failure {
                    online: false,
                    no_input: true,
                    detail: "未收到手柄输入".into(),
                };
            }
            break "有效输入已中断 2 秒";
        }
        live_input.set(input.session.current().is_some());
        let available = initialized.get() && !motor_done && live_input.get();
        if available != ready {
            ready = available;
            emit(Update::Haptics(ready));
        }
        if let Some(hz) = rate.sample(now, input.session.valid) {
            let pref = conn.preference_status(*fast.borrow());
            let led = light_status.unwrap_or("玩家灯待设置");
            emit(Update::Stats(
                hz,
                format!("{pref} · {led} · {}", motor_status.get()),
            ));
        }
        tokio::select! {
            biased;
            _ = conn.lost.changed() => break "蓝牙连接已断开",
            result = &mut light, if input.session.valid > 0 && light_status.is_none() => {
                light_status = Some(match result {Ok(Ok(())) => "1 号玩家灯已设置", Ok(Err(_)) => "玩家灯设置失败", Err(_) => "玩家灯设置超时"});
            }
            _ = &mut rumble, if light_status.is_some() && !motor_done => motor_done=true,
            changed = conn.stream.reset.changed() => {
                if changed.is_err() {break "手柄连接已中断";}
                input.overflow(*conn.stream.reset.borrow_and_update(), subscribed.elapsed(), emit);
            }
            _ = fast.changed() => conn.set_fast(*fast.borrow_and_update()),
            _ = clock.tick() => {}
            next = conn.stream.frames.recv() => {
                let Some(frame) = next else { break "手柄连接已中断"; };
                if !*conn.lost.borrow() && frame.epoch == *conn.stream.reset.borrow() {
                    input.packet(frame, subscribed.elapsed(), emit);
                }
            }
        }
    };
    Failure {
        online: input.session.valid > 0,
        no_input: false,
        detail: detail.into(),
    }
}

#[cfg(any(test, feature = "test-replay"))]
fn synthetic(tick: u64) -> [u8; 15] {
    let mut bytes = [0; 15];
    bytes[0] = tick as u8;
    bytes[1] = 8 << 2;
    bytes[11] = 0x30;
    let buttons = if tick % 32 < 23 {
        1u32 << (tick / 32 % 21)
    } else {
        0
    };
    bytes[2..5].copy_from_slice(&buttons.to_le_bytes()[..3]);
    for (i, pair) in bytes[5..11].as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let angle =
            (tick % 240) as f32 * std::f32::consts::TAU / 240.0 * (if i == 0 { 1.0 } else { -2.0 });
        let axis = |value: f32| (2048.0 + 1750.0 * value) as u32;
        let packed = axis(angle.cos()) | (axis(angle.sin()) << 12);
        pair.copy_from_slice(&packed.to_le_bytes()[..3]);
    }
    bytes
}

#[cfg(any(test, feature = "test-replay"))]
async fn replay(mut emit: impl FnMut(Update)) {
    let start = Instant::now();
    let mut clock = interval(Duration::from_millis(16));
    clock.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut session = Session::default();
    let mut rate = Rate::default();
    loop {
        clock.tick().await;
        let stamp = Instant::now();
        let at = stamp.duration_since(start);
        let data = synthetic(session.valid);
        if let Event::Input(state) = session.accept(0, at, at, &data) {
            emit(Update::Frame(state, stamp));
        }

        if let Some(hz) = rate.sample(at, session.valid) {
            emit(Update::Stats(
                hz,
                "合成报告 · 仅供预览 · 非蓝牙实测速率".into(),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(at: u64, epoch: u64) -> Frame {
        let mut frame = Frame::new(Duration::from_millis(at));
        frame.epoch = epoch;
        frame.len = 15;
        frame.bytes[..15].copy_from_slice(&synthetic(0));
        frame
    }

    #[test]
    fn first_frame_gate_and_gap_recovery() {
        let origin = Instant::now();
        let mut input = Input::new(origin, origin + Duration::from_secs(4));
        let mut events = vec![];
        let mut short = packet(4000, 0);
        short.len = 6;
        input.packet(short, Duration::ZERO, &mut |u| events.push(u));
        assert!(events.is_empty());
        input.packet(packet(4001, 0), Duration::from_millis(1), &mut |u| {
            events.push(u)
        });
        assert!(
            matches!(&events[..], [Update::Link(s, _), Update::Frame(p, at)]
            if s == "online" && p.buttons != 0 && *at == origin + Duration::from_millis(4001))
        );
        events.clear();
        assert!(input.tick(Duration::from_millis(251), &mut |u| events.push(u)));
        assert!(matches!(&events[..], [Update::Neutral]));
        assert!(!input.tick(Duration::from_millis(2001), &mut |u| events.push(u)));
    }

    #[test]
    fn overflow_discards_previous_epoch_and_old_callbacks() {
        let origin = Instant::now();
        let mut input = Input::new(origin, origin);
        let mut events = vec![];
        let mut emit = |u| events.push(u);
        input.overflow(2, Duration::from_millis(10), &mut emit);
        for (arrival, epoch) in [(9, 2), (11, 1), (12, 2)] {
            input.packet(packet(arrival, epoch), Duration::from_millis(12), &mut emit);
        }
        assert!(
            matches!(&events[..], [Update::Neutral, Update::Link(..), Update::Frame(_, at)]
            if *at == origin + Duration::from_millis(12))
        );
    }

    #[test]
    fn delayed_reports_during_subscription_cannot_start_output() {
        let origin = Instant::now();
        let mut input = Input::new(origin, origin + Duration::from_secs(2));
        let mut events = vec![];
        let mut emit = |u| events.push(u);
        input.packet(packet(1949, 0), Duration::ZERO, &mut emit);
        assert_eq!(input.session.stale, 1);
        assert!(input.tick(Duration::from_millis(2999), &mut emit));
        assert!(!input.tick(Duration::from_millis(3000), &mut emit));
        assert!(events.is_empty());
    }

    #[test]
    fn hz_uses_elapsed_time_and_per_window_counts() {
        let mut rate = Rate::default();
        assert_eq!(rate.sample(Duration::from_millis(980), 90), None);
        assert_eq!(rate.sample(Duration::from_millis(1200), 120), Some(100));
        assert_eq!(rate.sample(Duration::from_millis(2400), 420), Some(250));
        assert_eq!(rate.sample(Duration::from_millis(3500), 420), Some(0));
    }

    #[test]
    fn distinguish_silent_radio_from_filtered_and_missing_controllers() {
        let mut stats = crate::ScanStats::default();
        assert!(empty_scan(&stats).contains("未收到任何"));
        stats.advertisements = 40;
        assert!(empty_scan(&stats).contains("未发现"));
        stats.pro = 1;
        assert!(empty_scan(&stats).contains("不可连接"));
        stats.connectable_pro = 1;
        assert!(empty_scan(&stats).contains("SYNC"));
        stats.discovery = 1;
        assert!(empty_scan(&stats).contains("上次"));
    }

    #[test]
    fn retries_are_bounded_and_reset_only_after_valid_input() {
        let mut policy = Retry::default();
        assert_eq!(policy.next_delay(), Some(1));
        assert_eq!(policy.next_delay(), None);
        for _ in 0..2 {
            policy.was_online();
            assert_eq!(policy.next_delay(), Some(1));
            assert_eq!(policy.next_delay(), Some(2));
            assert_eq!(policy.next_delay(), Some(4));
            assert_eq!(policy.next_delay(), None);
        }
    }

    #[test]
    fn synthetic_packets_cover_controls() {
        let states = (0..1000)
            .map(|i| ns2_core::decode(&synthetic(i)).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(states.iter().fold(0, |bits, s| bits | s.buttons), 0x1fffff);
        assert!(states.iter().any(|s| s.buttons == 0));
        for axis in 0..4 {
            assert!(states.iter().any(|s| s.sticks[axis] < 1024));
            assert!(states.iter().any(|s| s.sticks[axis] > 3072));
        }
    }

    #[tokio::test]
    async fn replay_is_explicit_and_cancellable_without_radio_access() {
        let (tx, rx) = mpsc::channel(4);
        tx.try_send(Command::Replay).unwrap();
        let mut events = vec![];
        let mut tx = Some(tx);
        let task = run(
            rx,
            || [[0; 2]; 2],
            |u| {
                if matches!(u, Update::Frame(..)) {
                    tx.as_ref().unwrap().try_send(Command::Disconnect).unwrap();
                }
                if matches!(&u, Update::Link(s, _) if s == "idle") {
                    tx.take();
                }
                events.push(u);
            },
        );
        timeout(Duration::from_secs(1), task).await.unwrap();
        let links: Vec<_> = events
            .iter()
            .filter_map(|u| match u {
                Update::Link(s, _) => Some(s.as_str()),
                Update::Frame(..) => Some("frame"),
                Update::Radio(_) => panic!("unexpected radio check"),
                _ => None,
            })
            .collect();
        assert_eq!(links, ["replay", "frame", "idle"]);
    }
}
