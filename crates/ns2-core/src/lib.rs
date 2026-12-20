//! Nintendo Switch 2 Pro BLE input. The characteristic identifies report 0x09.
mod mapping;
pub use mapping::*;

/// WinRT has already stripped the two company bytes. Only accept undirected
/// discovery, so a request for a paired console isn't intercepted.
pub fn is_pro(company: u16, data: &[u8]) -> bool {
    company == 0x0553
        && data.len() >= 16
        && data[..7] == [1, 0, 3, 0x7e, 5, 0x69, 0x20]
        && data[9..16] == [0; 7]
}

pub const B: u32 = 1;
pub const A: u32 = 2;
pub const Y: u32 = 4;
pub const X: u32 = 8;
pub const GR: u32 = 1 << 18;
pub const GL: u32 = 1 << 19;
pub const C: u32 = 1 << 20;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct ControllerState {
    pub counter: u8,
    pub battery: Option<u8>,
    pub charging: bool,
    pub buttons: u32,
    pub sticks: [u16; 4],
}

/// Candidate compact and padded layouts. Reject inconsistent motion lengths
/// even though motion itself is never forwarded.
pub fn decode(bytes: &[u8]) -> Option<ControllerState> {
    let motion = *bytes.get(14)? as usize;
    if !matches!(bytes[11], 0x30 | 0x38)
        || !matches!(motion, 0 | 30 | 40)
        || !(bytes.len() == 15 + motion || bytes.len() == 63)
    {
        return None;
    }
    let level = (bytes[1] >> 2) & 15;
    let pair = |i: usize| {
        (
            u16::from_le_bytes([bytes[i], bytes[i + 1]]) & 4095,
            u16::from_le_bytes([bytes[i + 1], bytes[i + 2]]) >> 4,
        )
    };
    let (lx, ly) = pair(5);
    let (rx, ry) = pair(8);
    Some(ControllerState {
        counter: bytes[0],
        battery: (level <= 9).then_some(level),
        charging: bytes[1] & 2 != 0,
        buttons: u32::from_le_bytes([bytes[2], bytes[3], bytes[4], 0]),
        sticks: [lx, ly, rx, ry],
    })
}
mod session;
pub use session::*;
