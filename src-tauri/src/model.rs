use crate::config::Prefs;
use ns2_core::{ControllerState, Profile, Xbox, map};
use serde::Serialize;
use std::time::{Duration, Instant};

#[derive(Serialize, PartialEq, Clone)]
pub struct Candidate {
    pub suffix: String,
    pub rssi: i16,
}

#[derive(Serialize, PartialEq, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub prefs: Prefs,
    pub radio: String,
    pub link: String,
    pub hint: String,
    pub candidates: Vec<Candidate>,
    pub buttons: u32,
    pub sticks: [i16; 4],
    pub battery: Option<u8>,
    pub charging: bool,
    pub haptics: bool,
    pub grip: Option<usize>,
    pub hz: Option<u32>,
    pub metrics: String,
    pub output: String,
    pub output_hint: String,
    pub p95: Option<f64>,
    pub notice: String,
    pub read_only: bool,
}

#[derive(Debug, PartialEq)]
pub enum Close {
    Explain,
    Hide,
    Exit,
}

pub struct Model {
    pub logs: Vec<String>,
    pub view: Snapshot,
    profile: Profile,
    physical: Option<ControllerState>,
    mapped: Xbox,
    edges: [Option<Instant>; 21],
    explained: bool,
    origin: Instant,
    pulse: Option<(usize, Instant)>,
}

impl Model {
    pub fn new(prefs: Prefs, read_only: bool) -> Self {
        let profile = prefs.profile();
        let mut view = Snapshot {
            prefs,
            read_only,
            radio: "unknown".into(),
            link: "idle".into(),
            ..Snapshot::default()
        };
        if read_only {
            view.notice = "配置版本或内容不受支持，已保留原文件并禁用输出。".into();
        }
        Self {
            logs: Vec::new(),
            view,
            profile,
            physical: None,
            mapped: Xbox::default(),
            edges: [None; 21],
            explained: false,
            origin: Instant::now(),
            pulse: None,
        }
    }
    pub fn close(&mut self, tray_available: bool) -> Close {
        if !tray_available || !self.view.prefs.tray {
            return Close::Exit;
        }
        if self.explained {
            return Close::Hide;
        }
        self.explained = true;
        self.view.notice =
            "再次关闭窗口将最小化到系统托盘，右键托盘图标可完全退出。可在诊断页更改。".into();
        Close::Explain
    }
    pub fn set_prefs(&mut self, next: Prefs) {
        self.profile = next.profile();
        self.view.prefs = next;
        self.mapped = self
            .physical
            .as_ref()
            .map(|s| map(s, &self.profile))
            .unwrap_or_default();
    }
    pub fn log(&mut self, msg: &str) {
        let logs = &mut self.logs;
        if logs.len() >= 48 {
            logs.remove(0);
        }
        logs.push(format!("+{}s  {msg}", self.origin.elapsed().as_secs()));
    }
    pub fn pulse(&mut self, side: usize, now: Instant) -> Result<(), String> {
        if side > 1 || !self.live() || !self.view.haptics {
            return Err("震动尚不可用，请检查手柄连接。".into());
        }
        self.pulse = Some((side, now));
        Ok(())
    }
    fn current_pulse(&self, now: Instant) -> Option<(usize, u128)> {
        let (side, start) = self.pulse?;
        let ms = now.saturating_duration_since(start).as_millis();
        (ms < 360 && self.live() && self.view.haptics).then_some((side, ms))
    }
    pub fn vibration(&self, now: Instant, [left, right]: [u8; 2]) -> ns2_ble::Vibration {
        let Some((side, ms)) = self.current_pulse(now) else {
            return [[left, 0], [0, right]];
        };
        // A bright tap, a pause, then a deeper impact with a soft tail.
        let mut levels = [[0; 2]; 2];
        levels[side] = match ms {
            0..70 => [24, 184],
            70..120 => [0, 0],
            120..220 => [190, 40],
            _ => [((360 - ms) * 190 / 140) as u8, 0],
        };
        levels
    }
    pub fn clear(&mut self) {
        self.pulse = None;
        self.physical = None;
        self.edges.fill(None);
        self.mapped = Xbox::default();
    }
    pub fn link(&mut self, link: String, hint: String) {
        if self.view.link != link {
            self.clear();
            self.view.haptics = false;
            self.view.hz = None;
            self.view.metrics.clear();
            if link != "choosing" {
                self.view.candidates.clear();
            }
            self.log(&format!("连接 · {link}"));
        }
        self.view.link = link;
        self.view.hint = hint;
    }
    pub fn preview(&self) -> Xbox {
        self.mapped
    }
    pub fn live(&self) -> bool {
        self.view.link == "online" && self.physical.is_some()
    }
    pub fn frame(&mut self, p: ControllerState, at: Instant) -> Option<Xbox> {
        if self.view.link != "online" && !(cfg!(test) && self.view.link == "replay") {
            return None;
        }
        let mut pressed = p.buttons & !self.physical.map_or(0, |old| old.buttons) & 0x1fffff;
        while pressed != 0 {
            self.edges[pressed.trailing_zeros() as usize] = Some(at);
            pressed &= pressed - 1;
        }
        self.physical = Some(p);
        self.mapped = map(&p, &self.profile);
        (self.live() && self.view.prefs.enabled).then_some(self.mapped)
    }
    fn visible_buttons(&self, now: Instant) -> u32 {
        let mut bits = self.physical.map_or(0, |p| p.buttons);
        for (i, edge) in self.edges.iter().enumerate() {
            if edge.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(80)) {
                bits |= 1 << i
            }
        }
        bits
    }
    pub fn snapshot(
        &mut self,
        now: Instant,
        state: String,
        detail: String,
        p95: Option<f64>,
    ) -> Snapshot {
        let (out, hint) = if !self.view.prefs.enabled {
            (
                "disabled".to_owned(),
                "游戏输出已关闭，蓝牙连接不受影响。".to_owned(),
            )
        } else if !self.live() {
            (
                "waiting".to_owned(),
                "连接手柄后自动开启游戏输出。".to_owned(),
            )
        } else {
            (state, detail)
        };
        if self.view.output != out {
            self.log(&format!("Xbox 360 · {out}"));
        }
        self.view.p95 = if out == "ready" { p95 } else { None };
        self.view.output = out;
        self.view.output_hint = hint;
        self.view.grip = self.current_pulse(now).map(|(side, _)| side);
        self.view.buttons = self.visible_buttons(now);
        self.view.sticks = self.mapped.sticks;
        self.view.battery = self.physical.and_then(|s| s.battery);
        self.view.charging = self.physical.is_some_and(|s| s.charging);
        self.view.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grip_pulse_is_directional_bounded_and_session_scoped() {
        let mut m = Model::new(Prefs::default(), false);
        let t = Instant::now();
        assert!(m.pulse(0, t).is_err());
        m.link("online".into(), String::new());
        m.frame(b(), t);
        assert!(m.pulse(1, t).is_err());
        m.view.haptics = true;
        assert!(m.pulse(2, t).is_err());
        for side in 0..2 {
            m.pulse(side, t).unwrap();
            let a = m.vibration(t, [80, 90]);
            let b = m.vibration(t + Duration::from_millis(200), [80, 90]);
            assert_eq!(a[1 - side], [0, 0]);
            assert_eq!(b[1 - side], [0, 0]);
            assert!(a[side][1] > a[side][0]);
            assert!(b[side][0] > b[side][1]);
            assert_eq!(
                m.vibration(t + Duration::from_millis(400), [80, 90]),
                [[80, 0], [0, 90]]
            );
        }
        m.clear();
        assert_eq!(m.vibration(t, [0, 0]), [[0; 2]; 2]);
    }
    fn b() -> ControllerState {
        ControllerState {
            counter: 1,
            battery: Some(4),
            charging: false,
            buttons: 1,
            sticks: [2048; 4],
        }
    }
    #[test]
    fn replay_never_submits() {
        let mut m = Model::new(Prefs::default(), false);
        let now = Instant::now();
        m.link("replay".into(), "".into());
        assert!(m.frame(b(), now).is_none());
        assert_eq!(m.preview().buttons, 4096);
        m.link("connecting".into(), "".into());
        assert_eq!(m.preview(), Xbox::default());
        assert!(m.frame(b(), now).is_none());
        m.link("online".into(), "".into());
        assert_eq!(m.frame(b(), now).unwrap().buttons, 4096);
        m.set_prefs(Prefs {
            by_letter: true,
            ..Prefs::default()
        });
        assert_eq!(m.preview().buttons, 8192);
        m.set_prefs(Prefs {
            enabled: false,
            ..Prefs::default()
        });
        assert!(m.frame(b(), now).is_none());
        assert_eq!(m.preview().buttons, 4096);
    }
    #[test]
    fn brief_press_is_extended_only_on_screen() {
        let mut m = Model::new(Prefs::default(), false);
        let t = Instant::now();
        m.link("online".into(), "".into());
        m.frame(b(), t);
        assert_eq!(
            m.frame(
                ControllerState { buttons: 0, ..b() },
                t + Duration::from_millis(1)
            )
            .unwrap()
            .buttons,
            0
        );
        assert_eq!(m.visible_buttons(t + Duration::from_millis(78)), 1);
        assert_eq!(m.visible_buttons(t + Duration::from_millis(82)), 0);
        m.frame(b(), t);
        m.clear();
        assert_eq!(m.visible_buttons(t), 0);
    }
    #[test]
    fn first_close_is_explained_and_never_traps_exit() {
        let mut m = Model::new(Prefs::default(), false);
        assert_eq!(m.close(false), Close::Exit);
        assert_eq!(m.close(true), Close::Explain);
        assert_eq!(m.close(true), Close::Hide);
        m.view.prefs.tray = false;
        assert_eq!(m.close(true), Close::Exit);
    }
}
