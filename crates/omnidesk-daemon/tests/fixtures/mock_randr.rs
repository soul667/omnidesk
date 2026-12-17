// Private fixture: a scalar file remains compatible with the original drift test.
use std::{env, fs, io::Write, path::PathBuf, process::exit};
fn main() {
    let path = PathBuf::from(env::args().next().unwrap());
    let case = path.file_name().unwrap().to_str().unwrap();
    let args: Vec<_> = env::args().skip(1).collect();
    let state = path.with_extension("value");
    let log = path.with_extension("writes");
    let wrote = log.exists();
    let raw = fs::read_to_string(&state).unwrap_or_else(|_| "1.0".into());
    let mut levels: Vec<_> = raw.split_whitespace().map(String::from).collect();
    levels.resize(2, levels[0].clone());
    let fault = fs::read_to_string(path.with_extension("fault")).unwrap_or_default();
    if args == ["--verbose"] {
        if (wrote && case == "query_fail") || fault == "query" {
            exit(2)
        }
        for i in 0..2 {
            let second = i == 1;
            if second && ((wrote && case == "partial") || fault == "missing") {
                return;
            }
            let name = format!("DP-{}", i + 1);
            let link = if second && ((wrote && case == "disconnected") || fault == "disconnected") {
                "disconnected"
            } else {
                "connected"
            };
            let value = match (second, wrote, case) {
                (true, true, "wrong") => "1.0",
                (true, true, "bad") => "NaN",
                _ => &levels[i],
            };
            let crtc = match (second, fault.as_str()) {
                (true, "clone") => 0,
                (true, "remap") => 5,
                _ => i,
            };
            let gamma = if second && fault == "gamma" {
                "0.8:1.0:1.0"
            } else {
                "1.0:1.0:1.0"
            };
            println!("{name} {link} 1920x1080+0+0\n\tGamma: {gamma}\n\tBrightness: {value}\n\tCRTC: {crtc}");
            if !(second && fault == "no_edid") {
                let mut block = [0u8; 128];
                block[1..7].fill(255);
                block[12] = if second && fault == "replacement" {
                    99
                } else {
                    i as u8 + 1
                };
                block[127] = 6u8.wrapping_sub(block[12]);
                if second && fault == "bad_edid" {
                    block[127] ^= 1;
                }
                println!("\tEDID:");
                for row in block.chunks(16) {
                    println!(
                        "\t\t{}",
                        row.iter().map(|b| format!("{b:02x}")).collect::<String>()
                    );
                }
            }
            if second && fault == "duplicate" {
                println!("\tBrightness: {value}");
            }
            if second && fault == "ambiguous" {
                println!("{name} connected");
            }
        }
        return;
    }
    assert!(!args.is_empty() && args.len() % 4 == 0);
    writeln!(
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .unwrap(),
        "{}",
        args.join(" ")
    )
    .unwrap();
    match case {
        "hang" => std::thread::sleep(std::time::Duration::from_secs(10)),
        "slow" => std::thread::sleep(std::time::Duration::from_millis(50)),
        "warning" => eprintln!("output not found"),
        "nonzero" => exit(7),
        "retry" if args[3] == "1.0" && !path.with_extension("failed").exists() => {
            fs::write(path.with_extension("failed"), "once").unwrap();
            exit(2)
        }
        _ => {}
    }
    for (i, part) in args.chunks_exact(4).enumerate() {
        assert_eq!(part[0], "--output");
        assert_eq!(part[2], "--brightness");
        let index = match part[1].as_str() {
            "DP-1" => 0,
            "DP-2" => 1,
            _ => panic!("invalid target"),
        };
        if i == 1 && fault == "partial_exit" {
            exit(7);
        }
        // The first output has already changed. Hold the second until released
        // by the test or killed by the real command deadline.
        if i == 1 && fault == "gate" {
            fs::write(path.with_extension("waiting"), "1").unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while fs::read_to_string(path.with_extension("fault")).unwrap() == "gate" {
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
        if i == 1 && fault == "partial_ok" {
            return;
        }
        levels[index] = part[3].clone();
        fs::write(&state, levels.join(" ")).unwrap();
    }
    if fault == "lose_readback" {
        fs::write(path.with_extension("fault"), "query").unwrap();
    }
}
