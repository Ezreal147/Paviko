use crate::{
    config::{self, Prefs},
    model::{Candidate, Model, Snapshot},
};
use ns2_ble::desktop::{Command, Update};
use ns2_output::Output;
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
use tauri::{State, ipc::Channel};
use tokio::sync::mpsc;

pub type Shared = Arc<Backend>;
pub struct Backend {
    pub model: Mutex<Model>,
    pub output: Output,
    tx: mpsc::Sender<Command>,
    path: PathBuf,
    writes: Mutex<()>,
    channel: Mutex<Option<Channel<Snapshot>>>,
    pub hidden: AtomicBool,
    busy: AtomicBool,
    pub exiting: AtomicBool,
}
impl Backend {
    pub fn start(path: PathBuf, check_radio: bool) -> Shared {
        let (prefs, locked) = config::load(&path);
        let output = tauri::async_runtime::block_on(async { Output::spawn() });
        output.enable(prefs.enabled);
        let (tx, rx) = mpsc::channel(32);
        let _ = tx.try_send(Command::Fast(prefs.fast));
        if check_radio {
            let _ = tx.try_send(Command::Check);
        }
        let state = Arc::new(Self {
            model: Mutex::new(Model::new(prefs, locked)),
            output,
            tx,
            path,
            writes: Mutex::new(()),
            channel: Mutex::new(None),
            hidden: false.into(),
            busy: false.into(),
            exiting: false.into(),
        });
        let ble = state.clone();
        std::thread::spawn(move || {
            let Ok(_guard) = ns2_ble::Apartment::enter() else {
                ble.update(Update::Radio("error".into()));
                return;
            };
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(ns2_ble::desktop::run(
                rx,
                || {
                    ble.model
                        .lock()
                        .unwrap()
                        .vibration(Instant::now(), ble.output.rumble())
                },
                |u| ble.update(u),
            ));
        });
        tauri::async_runtime::spawn(state.clone().push());
        state
    }
    fn update(&self, u: Update) {
        let mut m = self.model.lock().unwrap();
        match u {
            Update::Radio(r) => {
                m.log(&format!("蓝牙 · {r}"));
                m.view.radio = r;
            }
            Update::Candidates(list) => {
                m.view.candidates = list
                    .into_iter()
                    .map(|(suffix, rssi)| Candidate { suffix, rssi })
                    .collect()
            }
            Update::Link(l, h) => {
                if l != "online" {
                    self.output.disconnect()
                }
                m.link(l, h);
            }
            Update::Frame(p, t) => {
                if let Some(x) = m.frame(p, t)
                    && let Ok(_guard) = crate::setup::INSTALL_LOCK.try_lock()
                {
                    self.output.submit(x, t)
                }
            }
            Update::Neutral => {
                m.clear();
                self.output.remap();
            }
            Update::Haptics(ready) => m.view.haptics = ready,
            Update::Stats(rate, msg) => {
                m.view.hz = Some(rate);
                m.view.metrics = msg
            }
        }
    }
    pub fn send(&self, c: Command) -> Result<(), String> {
        self.tx
            .try_send(c)
            .map_err(|_| "蓝牙任务不可用，请重试".into())
    }
    async fn push(self: Arc<Self>) {
        let mut last = None;
        while !self.exiting.load(Relaxed) {
            tokio::time::sleep(Duration::from_millis(17)).await;
            if self.hidden.load(Relaxed) {
                last = None;
                continue;
            }
            if self.busy.load(Relaxed) {
                continue;
            }
            let Some(ch) = self.channel.lock().unwrap().clone() else {
                continue;
            };
            let status = self.output.status();
            let current = self.model.lock().unwrap().snapshot(
                Instant::now(),
                status.state,
                status.detail,
                status.p95_ms,
            );
            if last
                .as_ref()
                .is_some_and(|(id, previous)| *id == ch.id() && previous == &current)
            {
                continue;
            }
            self.busy.store(true, Relaxed);
            last = Some((ch.id(), current.clone()));
            if ch.send(current).is_err() {
                self.busy.store(false, Relaxed);
                last = None;
            }
        }
    }
}

#[tauri::command]
pub fn subscribe(state: State<Shared>, channel: Channel<Snapshot>) {
    *state.channel.lock().unwrap() = Some(channel);
    state.busy.store(false, Relaxed);
}
#[tauri::command]
pub fn ack(state: State<Shared>) {
    state.busy.store(false, Relaxed);
}
#[tauri::command(async)]
pub fn save(state: State<Shared>, prefs: Prefs) -> Result<(), String> {
    let _write = state.writes.lock().unwrap();
    let (fast, changed) = {
        let m = state.model.lock().unwrap();
        if m.view.read_only {
            return Err("配置只读".into());
        }
        (
            prefs.fast != m.view.prefs.fast,
            m.view.prefs.mapping_changed(&prefs),
        )
    };
    config::write(&state.path, &prefs).map_err(|_| "无法写入配置，请检查死区范围与目录权限")?;
    let mut m = state.model.lock().unwrap();
    state.output.enable(prefs.enabled);
    if changed {
        state.output.remap();
    }
    let requested = prefs.fast;
    m.set_prefs(prefs);
    if changed && m.live() && m.view.prefs.enabled {
        state.output.submit(m.preview(), Instant::now())
    }
    if fast {
        state.send(Command::Fast(requested))?
    }
    Ok(())
}
#[tauri::command(async)]
pub fn action(state: State<Shared>, action: String, index: Option<usize>) -> Result<(), String> {
    match action.as_str() {
        "grip" => state
            .model
            .lock()
            .unwrap()
            .pulse(index.ok_or("请选择握把")?, Instant::now()),
        "scan" => state.send(Command::Scan),
        "check" => state.send(Command::Check),
        "disconnect" => state.send(Command::Disconnect),
        "choose" => {
            let n = index.ok_or("缺少序号")?;
            if n >= state.model.lock().unwrap().view.candidates.len() {
                return Err("手柄已不可用".into());
            }
            state.send(Command::Choose(n))
        }
        "retry" => {
            state.output.retry();
            Ok(())
        }
        "dismiss" => {
            state.model.lock().unwrap().view.notice.clear();
            Ok(())
        }
        "settings" | "export" => {
            let mut explorer = std::process::Command::new(r"C:\Windows\explorer.exe");
            if action == "export" {
                let path = state.path.with_file_name("diagnostics.txt");
                let log = state.model.lock().unwrap().logs.join("\r\n");
                std::fs::write(&path, log).map_err(|_| "无法导出日志")?;
                explorer.arg("/select,").arg(path);
            } else {
                explorer.arg("ms-settings:bluetooth");
            }
            explorer.spawn().map_err(|_| "无法打开系统窗口")?;
            Ok(())
        }
        _ => Err("未知操作".into()),
    }
}

#[cfg(test)]
mod webview_tests {
    use super::*;

    // Run explicitly with a built frontend and tauri/custom-protocol. No radio,
    // user settings, single-instance plugin, or virtual controller is involved.
    #[test]
    #[ignore = "requires Windows WebView2 and a built dist directory"]
    fn desktop_channel_replay_roundtrip() {
        let mut context = tauri::generate_context!();
        context.config_mut().app.windows[0].visible = false;
        let dir = std::env::temp_dir().join(format!("ns2-webview-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = Backend::start(dir.join("test.json"), false);
        let app = tauri::Builder::default()
            .any_thread()
            .manage(state.clone())
            .invoke_handler(tauri::generate_handler![subscribe, ack, action, save])
            .build(context)
            .unwrap();
        let handle = app.handle().clone();
        let worker = std::thread::spawn(move || {
            let wait_for = |link: &str| {
                let start = Instant::now();
                while start.elapsed() < Duration::from_secs(12) {
                    if state.channel.lock().unwrap().is_some()
                        && state.model.lock().unwrap().view.link == link
                        && !state.busy.load(Relaxed)
                    {
                        return true;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                false
            };
            let result = (|| {
                if !wait_for("idle") {
                    return Err("Vue did not subscribe");
                }
                state.send(Command::Replay).unwrap();
                if !wait_for("replay") {
                    return Err("replay did not start");
                }
                std::thread::sleep(Duration::from_millis(300));
                let frame = state.model.lock().unwrap().view.clone();
                if frame.sticks == [0; 4] || frame.output != "waiting" || frame.radio != "unknown" {
                    return Err("preview never arrived or accessed the radio");
                }
                state.send(Command::Disconnect).unwrap();
                if !wait_for("idle") {
                    return Err("disconnect timed out");
                }
                std::thread::sleep(Duration::from_millis(200));
                let idle = state.model.lock().unwrap().view.clone();
                if state.busy.load(Relaxed) || idle.buttons != 0 || idle.sticks != [0; 4] {
                    return Err("WebView did not acknowledge neutral state");
                }
                Ok(())
            })();
            state.exiting.store(true, Relaxed);
            tauri::async_runtime::block_on(state.output.shutdown());
            handle.exit(0);
            result
        });
        app.run_return(|_, _| {});
        worker.join().unwrap().unwrap();
        let _ = std::fs::remove_dir(dir);
    }
}
