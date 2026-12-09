use gc_system::collect;
use std::process::ExitCode;

const HELP: &str = "gc-system 0.1.0-dev.1\nLinux telemetry and guarded same-user process control (not Stable).\nUsage:\n  gc-system status [--json]\n  gc-system cpu status [--json]\n  gc-system memory status [--json]\n  gc-system cpu cores --json\n  gc-system memory pressure --json\n  gc-system process list --json\n  gc-system process tree --json\n  gc-system process inspect <pid> --json\n  gc-system process control <pause|resume> <pid> <start_ticks> <control_token> --confirm --json\n  gc-system process control terminate <pid> <start_ticks> <terminate_token> --confirm-terminate --json\n  gc-system audit summary --json\n  gc-system diagnose --json\n  gc-system services list --json\n  gc-system startup status --json\n  gc-system startup desktop --json\n  gc-system storage list --json\n  gc-system clean preview --json\n  gc-system hardware status --json\n  gc-system network status --json\n  gc-system storage scan /absolute/owned/directory --json\n  gc-system storage map /absolute/owned/directory --json\n  gc-system storage duplicates /absolute/owned/directory --json\n  gc-system packages summary --json\n  gc-system packages summary --all-sources --json\n  gc-system --version\n  gc-system --help";

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [] => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        [a] if a == "--help" || a == "help" => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        [a] if a == "--version" || a == "version" => {
            println!("gc-system {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    let json = args.last().is_some_and(|a| a == "--json");
    if json {
        args.pop();
    }
    if let ["storage", "duplicates", path] = args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        if !json {
            return ExitCode::from(2);
        }
        return match gc_system::duplicates::observe(std::path::Path::new(path)) {
            Ok(s) => {
                println!("{s}");
                ExitCode::SUCCESS
            }
            Err(_) => {
                eprintln!("Duplicate target unavailable or unsupported.");
                ExitCode::from(1)
            }
        };
    }
    if let ["storage", mode @ ("scan" | "map"), path] = args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        if !json {
            eprintln!("Scan requires --json.");
            return ExitCode::from(2);
        }
        let result = if *mode == "map" {
            gc_system::scan::map(std::path::Path::new(path))
        } else {
            gc_system::scan::scan(std::path::Path::new(path))
        };
        match result {
            Ok(result) => {
                println!("{}", result.json());
                return ExitCode::SUCCESS;
            }
            Err(_) => {
                eprintln!("Scan target unavailable or unsupported.");
                return ExitCode::from(1);
            }
        }
    }
    if args.as_slice() == ["clean", "preview"] {
        if !json {
            eprintln!("Preview requires --json.");
            return ExitCode::from(2);
        }
        match gc_system::clean::preview() {
            Ok(result) => {
                println!("{result}");
                return ExitCode::SUCCESS;
            }
            Err(_) => {
                eprintln!("Cache preview unavailable or unsupported.");
                return ExitCode::from(1);
            }
        }
    }
    if args.as_slice() == ["hardware", "status"] || args.as_slice() == ["network", "status"] {
        if !json {
            eprintln!("Observation requires --json.");
            return ExitCode::from(2);
        }
        let result = if args[0] == "hardware" {
            gc_system::hardware::hardware()
        } else {
            gc_system::hardware::network()
        };
        return match result {
            Some(s) => {
                println!("{s}");
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("Observation unavailable.");
                ExitCode::from(1)
            }
        };
    }
    #[cfg(target_os = "linux")]
    if args.as_slice() == ["packages", "summary"]
        || args.as_slice() == ["packages", "summary", "--all-sources"]
    {
        if !json {
            eprintln!("Package summary requires --json.");
            return ExitCode::from(2);
        }
        let result = if args.len() == 3 {
            gc_system::packages::summary_all()
        } else {
            gc_system::packages::summary()
        };
        println!("{result}");
        return ExitCode::SUCCESS;
    }
    if args.as_slice() == ["audit", "summary"] {
        if !json {
            return ExitCode::from(2);
        }
        return match gc_system::audit::summary() {
            Ok(s) => {
                println!("{s}");
                ExitCode::SUCCESS
            }
            Err(_) => {
                eprintln!("Local operation receipts unavailable or unsafe.");
                ExitCode::from(1)
            }
        };
    }
    if args.as_slice() == ["diagnose"] {
        if !json {
            eprintln!("Diagnostics require --json.");
            return ExitCode::from(2);
        }
        return match gc_system::diagnostics::diagnose() {
            Some(s) => {
                println!("{s}");
                ExitCode::SUCCESS
            }
            None => ExitCode::from(1),
        };
    }
    if let ["process", "control", action, pid, start, token, confirmation] = args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        if !json
            || !matches!(
                (*action, *confirmation),
                ("pause" | "resume", "--confirm") | ("terminate", "--confirm-terminate")
            )
            || !pid.bytes().all(|b| b.is_ascii_digit())
            || !start.bytes().all(|b| b.is_ascii_digit())
            || token.len() != 64
            || !token
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return ExitCode::from(2);
        }
        let (Ok(pid), Ok(start)) = (pid.parse::<u32>(), start.parse::<u64>()) else {
            return ExitCode::from(2);
        };
        if pid <= 1 || start == 0 {
            return ExitCode::from(2);
        }
        return match gc_system::control::execute(pid, start, action, token) {
            Some(s) => {
                println!("{s}");
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("Process control refused or unavailable (including local receipt storage). Re-inspect before retrying.");
                ExitCode::from(1)
            }
        };
    }
    if let ["process", "inspect", pid] = args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        if !json || pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
            return ExitCode::from(2);
        }
        let Ok(pid) = pid.parse::<u32>() else {
            return ExitCode::from(2);
        };
        if pid == 0 {
            return ExitCode::from(2);
        }
        return match gc_system::extended::inspect(pid) {
            Some(s) => {
                println!("{s}");
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("Process unavailable or outside caller scope.");
                ExitCode::from(1)
            }
        };
    }
    if args.as_slice() == ["process", "tree"] {
        if !json {
            return ExitCode::from(2);
        }
        return match gc_system::extended::process_tree() {
            Some(s) => {
                println!("{s}");
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("Process hierarchy unavailable.");
                ExitCode::from(1)
            }
        };
    }
    if args.as_slice() == ["services", "list"] || args.as_slice() == ["startup", "status"] {
        if !json {
            return ExitCode::from(2);
        }
        let result = if args[0] == "services" {
            gc_system::services::services()
        } else {
            gc_system::services::startup()
        };
        return match result {
            Some(s) => {
                println!("{s}");
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("Service observation unavailable.");
                ExitCode::from(1)
            }
        };
    }
    if args.as_slice() == ["startup", "desktop"] {
        if !json {
            return ExitCode::from(2);
        }
        return match gc_system::autostart::observe() {
            Some(s) => {
                println!("{s}");
                ExitCode::SUCCESS
            }
            None => ExitCode::from(1),
        };
    }
    let extended = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["cpu", "cores"] => Some("cores"),
        ["memory", "pressure"] => Some("pressure"),
        ["process", "list"] => Some("processes"),
        ["storage", "list"] => Some("storage"),
        _ => None,
    };
    if let Some(command) = extended {
        if !json || !cfg!(target_os = "linux") {
            eprintln!("This read-only command requires Linux and --json.");
            return ExitCode::from(2);
        }
        match gc_system::extended::observe(command) {
            Some(result) => {
                println!("{result}");
                return ExitCode::SUCCESS;
            }
            None => {
                eprintln!("Observation unavailable.");
                return ExitCode::from(1);
            }
        }
    }
    let (cpu, memory, uptime) = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["status"] => (true, true, true),
        ["cpu", "status"] => (true, false, false),
        ["memory", "status"] => (false, true, false),
        _ => {
            eprintln!("Unsupported command. Use --help.");
            return ExitCode::from(2);
        }
    };
    if !cfg!(target_os = "linux") {
        eprintln!("Linux required.");
        return ExitCode::from(1);
    }
    let s = collect(cpu, memory, uptime);
    let missing = (cpu && s.cpu_percent.is_none())
        || (memory && s.memory.is_none())
        || (uptime && s.uptime_seconds.is_none());
    if json {
        println!("{}", s.json());
    } else {
        if cpu {
            println!(
                "CPU: {}",
                s.cpu_percent
                    .map(|v| format!("{v:.1}%"))
                    .unwrap_or_else(|| "Unavailable".into())
            );
        }
        if memory {
            match s.memory {
                Some(m) => println!("Memory: {} MiB used / {} MiB total; {} MiB available\nSwap: {} MiB used / {} MiB total", m.used_bytes()/1048576, m.total_bytes/1048576, m.available_bytes/1048576, (m.swap_total_bytes-m.swap_free_bytes)/1048576, m.swap_total_bytes/1048576),
                None => println!("Memory: Unavailable"),
            }
        }
        if uptime {
            println!(
                "Uptime: {}",
                s.uptime_seconds
                    .map(|v| format!("{v} seconds"))
                    .unwrap_or_else(|| "Unavailable".into())
            );
        }
    }
    if missing {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
