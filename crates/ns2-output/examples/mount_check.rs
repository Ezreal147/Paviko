use ns2_core::Xbox;
use ns2_output::Output;
use std::time::{Duration, Instant};
#[tokio::main]
async fn main() {
    assert_eq!(std::env::args().nth(1).as_deref(), Some("--mount"));
    let neutral = std::env::args().any(|arg| arg == "--neutral");
    let frames = if std::env::args().any(|arg| arg == "--hold") {
        2800
    } else {
        140
    };
    let out = Output::spawn();
    let mut n = 0;
    let mut prev = String::new();
    for _ in 0..frames + 1200 {
        let s = out.status();
        if prev != s.state {
            println!("{} {}", s.state, s.detail);
            prev = s.state.clone();
        }
        if matches!(s.state.as_str(), "failed" | "missing") {
            break;
        }
        if s.state == "ready" {
            n += 1;
        }
        let mut pad = Xbox::default();
        if (40..65).contains(&n) {
            pad = Xbox {
                buttons: 0x1000,
                triggers: [127, 255],
                sticks: [12000, -4000, -8000, 15000],
            };
        }
        if (85..110).contains(&n) {
            pad.buttons = 0x2000;
        }
        out.submit(if neutral { Xbox::default() } else { pad }, Instant::now());
        tokio::time::sleep(Duration::from_millis(12)).await;
        if n >= frames {
            break;
        }
    }
    out.disconnect();
    out.shutdown().await;
    println!("{}", out.status().detail);
    assert_eq!(n, frames);
}
