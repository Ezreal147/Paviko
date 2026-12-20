mod live;
mod report;
use report::Report;
use std::{
    fs::File,
    io::{BufRead, BufReader},
    process::ExitCode,
    time::Duration,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn replay(path: &str) -> Result<()> {
    let mut run = Report::default();
    let mut last = 0;
    for (i, line) in BufReader::new(File::open(path)?).lines().enumerate() {
        let line = line?;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let err = || format!("第 {} 行回放格式有误", i + 1);
        let (time, value) = line.split_once(' ').ok_or_else(err)?;
        let us = time.parse::<u64>().map_err(|_| err())?;
        if us < last || !value.is_ascii() {
            return Err(err().into());
        }
        last = us;
        let now = Duration::from_micros(us);
        if run.tick(now) {
            break;
        }
        match value {
            "tick" => {}
            "disconnect" => {
                run.session.disconnect();
                println!("{us} disconnect");
                break;
            }
            "reset" => {
                run.session.invalidate(0, now);
                println!("{us} neutral");
            }
            _ => {
                if value.is_empty() || value.len() > 512 || value.len() % 2 != 0 {
                    return Err(err().into());
                }
                let data = (0..value.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&value[i..i + 2], 16))
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(|_| err())?;
                run.frame(0, now, now, &data, true);
            }
        }
    }
    run.summary();
    if run.session.valid == 0 {
        return Err("未收到有效报告".into());
    }
    Ok(())
}
fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let result = match args.as_slice() {
        [cmd, path] if cmd == "replay" => replay(path),
        [] => {
            println!("{}", live::HELP);
            Ok(())
        }
        [flag] if flag == "--help" => {
            println!("{}", live::HELP);
            Ok(())
        }
        _ => tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(live::run(&args)),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
