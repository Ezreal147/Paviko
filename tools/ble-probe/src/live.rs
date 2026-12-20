use super::{Report, Result};
use ns2_ble::{Candidate, Connection, Frame, ScanStats, choose, scan_with_stats};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    time::Duration,
};
use tokio::{
    sync::mpsc,
    time::{MissedTickBehavior, interval, timeout},
};

pub const HELP: &str = "NS2 Pro · BLE 探针（无配对、无游戏输出）
  ble-probe check
  ble-probe replay <文件>
  ble-probe capture <秒数 1..7200> <新文件> [--fast]
长按手柄顶部 SYNC 至指示灯循环闪烁。Ctrl+C 结束。--fast 请求高吞吐模式。";

fn capture_args(secs: &str, path: &str, opts: &[String]) -> Result<(u64, bool)> {
    let seconds = secs.parse::<u64>()?;
    if !(1..=7200).contains(&seconds)
        || path.is_empty()
        || path.starts_with('-')
        || !(opts.is_empty() || opts == ["--fast"])
    {
        return Err(HELP.into());
    }
    Ok((seconds, !opts.is_empty()))
}

fn relative(subscribed: Duration, arrival: Duration) -> Duration {
    arrival.saturating_sub(subscribed)
}

pub async fn run(args: &[String]) -> Result<()> {
    let _apartment = ns2_ble::Apartment::enter()?;
    match args {
        [cmd] if cmd == "check" => {
            timeout(Duration::from_secs(8), ns2_ble::check())
                .await
                .map_err(|_| "蓝牙检查超时")??;
            println!("默认适配器支持 BLE Central，蓝牙已开启");
            Ok(())
        }
        [cmd, secs, path, opts @ ..] if cmd == "capture" => {
            let (seconds, fast) = capture_args(secs, path, opts)?;
            if std::path::Path::new(path).try_exists()? {
                return Err("采样文件已存在，请指定新文件".into());
            }
            let mut target = None;
            let mut cancel = tokio::signal::windows::ctrl_c()?;
            for attempt in 0..2 {
                let conn = tokio::select! {
                    biased;
                    _ = cancel.recv() => return Ok(()),
                    res = connect(target,fast) => {
                        let (chosen,c) = res?;
                        target = Some(chosen);
                        c
                    }
                };
                if collect(conn, seconds, path, &mut cancel).await? {
                    return Ok(());
                }
                if attempt == 0 {
                    eprintln!("3 秒无有效首包，重新扫描同一手柄一次。");
                }
            }
            Err("两次订阅都没有有效输入，请检查手柄版本与报告长度".into())
        }
        _ => Err(HELP.into()),
    }
}
async fn connect(target: Option<Candidate>, fast: bool) -> Result<(Candidate, Connection)> {
    println!("正在搜索，请拔掉 USB 并长按 SYNC…");
    let mut stats = ScanStats::default();
    let found = timeout(Duration::from_secs(30), scan_with_stats(target, &mut stats))
        .await
        .map_err(|_| "扫描或适配器检查超时")??;
    println!(
        "BLE 广播 {}，Nintendo {}，Pro {}，可连接 Pro {}，符合发现条件 {}",
        stats.advertisements, stats.nintendo, stats.pro, stats.connectable_pro, stats.discovery
    );
    let index = if found.len() > 1 {
        for (i, c) in found.iter().enumerate() {
            println!("{} · 尾号 {:04X} · {} dBm", i + 1, c.suffix(), c.rssi);
        }
        println!("输入序号并回车");
        // A blocking stdin task on the runtime would delay Ctrl+C shutdown.
        let (send, receive) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let mut buf = String::new();
            let _ = send.send(io::stdin().read_line(&mut buf).map(|_| buf));
        });
        Some(receive.await??.trim().parse::<usize>()?)
    } else {
        None
    };
    let chosen = choose(&found, index)?;
    let conn = timeout(Duration::from_secs(15), Connection::open(chosen, fast))
        .await
        .map_err(|_| "GATT 服务发现或订阅超时")??;
    println!(
        "已订阅，等待首包。协商参数原始值 (interval, latency, timeout) {:?}",
        conn.parameters()
    );
    Ok((chosen, conn))
}

enum Record {
    Packet(Frame),
    Marker(Duration, &'static str),
}
fn save(file: impl Write, mut rx: mpsc::Receiver<Record>) -> io::Result<()> {
    let mut out = BufWriter::new(file);
    writeln!(out, "# BLE microseconds, motion zeroed")?;
    while let Some(item) = rx.blocking_recv() {
        match item {
            Record::Packet(f) => {
                write!(out, "{} ", f.at.as_micros())?;
                for b in f.payload() {
                    write!(out, "{b:02x}")?
                }
                writeln!(out)?;
            }
            Record::Marker(t, label) => writeln!(out, "{} {label}", t.as_micros())?,
        }
    }
    out.flush()
}

async fn collect(
    mut conn: Connection,
    seconds: u64,
    path: &str,
    cancel: &mut tokio::signal::windows::CtrlC,
) -> Result<bool> {
    // Timestamping starts before CCCD, but the first-packet deadline starts after it.
    let subscribed = conn.origin.elapsed();
    let elapsed = || relative(subscribed, conn.origin.elapsed());
    let mut report = Report::default();
    let mut clock = interval(Duration::from_millis(10));
    clock.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut last_print = Duration::ZERO;
    let mut count = 0;
    let mut start = None;
    let mut overflows = 0;
    let mut stopped = false;
    let mut failure = None;
    let mut writer = None;
    let (tx, rx) = mpsc::channel(1024);
    let mut reader = Some(rx);
    loop {
        let now = elapsed();
        if *conn.lost.borrow() {
            failure = Some("蓝牙已断开");
            break;
        }
        if report.tick(now) {
            failure = Some("有效报告中断");
            break;
        }
        if let Some(begin) = start
            && now.saturating_sub(begin) >= Duration::from_secs(seconds)
        {
            break;
        }
        if now - last_print >= Duration::from_secs(1) {
            let hz = (report.session.valid - count) as f64 / (now - last_print).as_secs_f64();
            println!(
                "{hz:.1} Hz  溢出 {overflows}  当前输入 {:?}",
                report.session.current()
            );
            last_print = now;
            count = report.session.valid;
        }
        let item = tokio::select! {
            biased;
            _ = cancel.recv() => { stopped = true; break }
            _ = conn.lost.changed() => { failure = Some("蓝牙已断开"); break }
            _ = conn.stream.reset.changed() => {
                overflows = *conn.stream.reset.borrow_and_update();
                let t = elapsed();
                report.session.invalidate(overflows,t);
                Record::Marker(t,"reset")
            }
            _ = clock.tick() => continue,
            next = conn.stream.frames.recv() => {
                let Some(mut f) = next else { failure = Some("通知队列关闭"); break };
                if f.at < subscribed && subscribed-f.at > Duration::from_millis(50) {
                    report.session.stale += 1;
                    continue
                }
                f.at = relative(subscribed,f.at);
                let t = elapsed();
                match report.frame(f.epoch, f.at, t, f.payload(), false) {
                    ns2_core::Event::Ignored => continue,
                    ns2_core::Event::Neutral => Record::Marker(t,"reset"),
                    _ if f.payload().is_empty() => continue,
                    _ => {
                        if start.is_none() && report.session.valid > 0 {
                            start = Some(f.at);
                            let file = File::create_new(path)?;
                            let rx = reader.take().unwrap();
                            writer = Some(tokio::task::spawn_blocking(move || save(file,rx)));
                            println!("已收到有效报告，开始记录 {seconds} 秒");
                        }
                        Record::Packet(f)
                    }
                }
            }
        };
        if writer.is_some() && tx.try_send(item).is_err() {
            failure = Some("采样文件写入滞后或失败");
            break;
        }
    }
    report.session.disconnect();
    let end = elapsed();
    drop(conn);
    if let Some(writer) = writer {
        let _ = tx.send(Record::Marker(end, "disconnect")).await;
        drop(tx);
        writer.await??;
    }
    report.summary();
    if stopped {
        return Ok(true);
    }
    if report.session.valid == 0 && failure == Some("有效报告中断") {
        return Ok(false);
    }
    if let Some(err) = failure {
        return Err(err.into());
    }
    Ok(true)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_unknown_options_before_radio_access() {
        assert!(capture_args("1", "--pair", &[]).is_err());
        assert!(capture_args("0", "test", &[]).is_err());
        assert!(capture_args("1", "test", &["--pair".into()]).is_err());
        assert_eq!(
            capture_args("600", "test", &["--fast".into()]).unwrap(),
            (600, true)
        );
    }
    #[test]
    fn subscription_time_excludes_setup() {
        assert_eq!(
            relative(Duration::from_secs(4), Duration::from_millis(4200)),
            Duration::from_millis(200)
        );
        assert_eq!(
            relative(Duration::from_secs(4), Duration::from_millis(3990)),
            Duration::ZERO
        );
    }
}
#[test]
fn disconnect_flushes_after_queue_drains() {
    let (tx, rx) = mpsc::channel(2);
    tx.try_send(Record::Marker(Duration::from_millis(1), "reset"))
        .unwrap();
    tx.try_send(Record::Marker(Duration::from_millis(2), "disconnect"))
        .unwrap();
    drop(tx);
    let mut bytes = Vec::new();
    save(&mut bytes, rx).unwrap();
    assert!(
        String::from_utf8(bytes)
            .unwrap()
            .ends_with("1000 reset\n2000 disconnect\n")
    );
}
