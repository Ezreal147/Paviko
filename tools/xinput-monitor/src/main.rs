use windows_sys::Win32::{System::Performance::*, UI::Input::XboxController::*};

fn changes(old: Option<u32>, new: Option<u32>) -> bool {
    old != new
}

fn main() {
    let mut freq = 0;
    // SAFETY: Win32 initializes the provided counters and XINPUT_STATE.
    unsafe {
        QueryPerformanceFrequency(&mut freq);
    }
    eprintln!("XInput 0–3，按 Ctrl+C 结束。QPC 频率 {freq} Hz");
    println!("qpc,slot,packet,buttons,lt,rt,lx,ly,rx,ry");
    let mut last = [None; 4];
    loop {
        for (slot, prev) in last.iter_mut().enumerate() {
            let mut state = XINPUT_STATE::default();
            let mut qpc = 0;
            let connected = unsafe {
                let ok = XInputGetState(slot as u32, &mut state) == 0;
                QueryPerformanceCounter(&mut qpc);
                ok
            };
            let new = connected.then_some(state.dwPacketNumber);
            if changes(*prev, new) {
                if let Some(packet) = new {
                    let p = state.Gamepad;
                    println!(
                        "{qpc},{slot},{packet},0x{:04X},{},{},{},{},{},{}",
                        p.wButtons,
                        p.bLeftTrigger,
                        p.bRightTrigger,
                        p.sThumbLX,
                        p.sThumbLY,
                        p.sThumbRX,
                        p.sThumbRY
                    );
                } else {
                    println!("{qpc},{slot},disconnected,,,,,,,");
                }
                *prev = new;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[test]
fn reports_intervals_only_on_connect_change_or_disconnect() {
    assert!(changes(None, Some(0)));
    assert!(!changes(Some(1), Some(1)));
    assert!(changes(Some(1), Some(2)));
    assert!(changes(Some(2), None));
    assert!(!changes(None, None));
}
