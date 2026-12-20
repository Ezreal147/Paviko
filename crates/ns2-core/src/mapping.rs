use crate::{C, ControllerState, GL, GR};

#[derive(Clone, Copy, Debug)]
pub struct Axis {
    min: u16,
    center: u16,
    max: u16,
}
impl Axis {
    pub fn new(min: u16, center: u16, max: u16) -> Option<Self> {
        (min < center && center < max && max <= 4095).then_some(Self { min, center, max })
    }
    fn normalize(self, raw: u16) -> f32 {
        let reach = if raw < self.center {
            self.center - self.min
        } else {
            self.max - self.center
        };
        ((raw as f32 - self.center as f32) / reach as f32).clamp(-1., 1.)
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(u16)]
pub enum Target {
    A = 0x1000,
    B = 0x2000,
    X = 0x4000,
    Y = 0x8000,
    Lb = 256,
    Rb = 512,
    Ls = 64,
    Rs = 128,
}

#[derive(Debug, Clone)]
pub struct Profile {
    pub by_letter: bool,
    pub deadzone: u8,
    /// GL, GR, C independently bind to an existing Xbox button.
    pub extra: [Option<Target>; 3],
    pub axes: [Axis; 4],
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            by_letter: false,
            deadzone: 8,
            extra: [None; 3],
            axes: [Axis {
                min: 0,
                center: 2048,
                max: 4095,
            }; 4],
        }
    }
}

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq)]
pub struct Xbox {
    pub buttons: u16,
    pub triggers: [u8; 2],
    pub sticks: [i16; 4],
}

fn radial(x: f32, y: f32, d: f32) -> [i16; 2] {
    let r = x.hypot(y);
    if r <= d {
        return [0; 2];
    }
    let gain = (r.min(1.) - d) / ((1. - d) * r);
    [x, y].map(|a| (a * gain * if a < 0. { 32768. } else { 32767. }).round() as i16)
}

pub fn map(input: &ControllerState, cfg: &Profile) -> Xbox {
    // Physical order B A Y X R ZR + RS / down right left up L ZL - LS
    let mut keys = [
        0x1000, 0x2000, 0x4000, 0x8000, 512, 0, 16, 128, 2, 8, 4, 1, 256, 0, 32, 64,
    ];
    if cfg.by_letter {
        keys.swap(0, 1);
        keys.swap(2, 3);
    }
    let mut buttons = 0;
    for (i, key) in keys.into_iter().enumerate() {
        if input.buttons & (1 << i) != 0 {
            buttons |= key
        }
    }
    for (source, dest) in [GL, GR, C].into_iter().zip(cfg.extra) {
        if input.buttons & source != 0
            && let Some(target) = dest
        {
            buttons |= target as u16
        }
    }
    let triggers = [1u32 << 13, 1 << 5].map(|bit| if input.buttons & bit != 0 { 255 } else { 0 });
    let [x, y, u, v] = [0, 1, 2, 3].map(|i| cfg.axes[i].normalize(input.sticks[i]));
    let d = cfg.deadzone.min(30) as f32 / 100.;
    let [lx, ly] = radial(x, y, d);
    let [rx, ry] = radial(u, v, d);
    Xbox {
        buttons,
        triggers,
        sticks: [lx, ly, rx, ry],
    }
}
