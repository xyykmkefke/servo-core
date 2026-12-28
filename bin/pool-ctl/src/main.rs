//! pool-ctl — zenith-pool 真实内容子进程池 CLI（discover / rotate）。
//!
//! 用法：
//!   pool-ctl --registry <path> --spool <dir> [--stream <id>] [--epoch <n>] discover
//!   pool-ctl --registry <path> --spool <dir> [--stream <id>] [--epoch <n>] rotate <pid>

use std::path::PathBuf;

use zenith_pool::RealContentPool;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut registry: Option<String> = None;
    let mut spool: Option<String> = None;
    let mut stream = "pool-real".to_string();
    let mut epoch = 1u64;
    let mut cmd: Option<String> = None;
    let mut pid: Option<u32> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--registry" => {
                i += 1;
                registry = args.get(i).cloned();
            }
            "--spool" => {
                i += 1;
                spool = args.get(i).cloned();
            }
            "--stream" => {
                i += 1;
                if let Some(s) = args.get(i) {
                    stream = s.clone();
                }
            }
            "--epoch" => {
                i += 1;
                if let Some(e) = args.get(i) {
                    epoch = e.parse().unwrap_or(1);
                }
            }
            "discover" => cmd = Some("discover".to_string()),
            "rotate" => {
                cmd = Some("rotate".to_string());
                i += 1;
                pid = args.get(i).and_then(|p| p.parse::<u32>().ok());
            }
            other => {
                eprintln!("unknown arg: {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    let Some(registry) = registry else {
        eprintln!("--registry required");
        std::process::exit(2);
    };
    let Some(spool) = spool else {
        eprintln!("--spool required");
        std::process::exit(2);
    };
    let mut pool = RealContentPool::new(&registry, &PathBuf::from(&spool), &stream, epoch);
    match cmd.as_deref() {
        Some("discover") => match pool.discover() {
            Ok(pids) => println!("{{\"pids\":{}}}", serde_json::to_string(&pids).unwrap()),
            Err(e) => {
                eprintln!("discover failed: {e}");
                std::process::exit(1);
            }
        },
        Some("rotate") => {
            let Some(pid) = pid else {
                eprintln!("rotate requires <pid>");
                std::process::exit(2);
            };
            match pool.kill_and_rotate(pid) {
                Ok((old, new)) => println!(
                    "{{\"pid\":{pid},\"old_epoch\":{old},\"new_epoch\":{new},\"rotations\":{},\"gaps\":{}}}",
                    pool.rotations(),
                    serde_json::to_string(pool.gaps()).unwrap()
                ),
                Err(e) => {
                    eprintln!("rotate failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!(
                "usage: pool-ctl --registry <path> --spool <dir> [--stream <id>] [--epoch <n>] <discover|rotate <pid>>"
            );
            std::process::exit(2);
        }
    }
}
