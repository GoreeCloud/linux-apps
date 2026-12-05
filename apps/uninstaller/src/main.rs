// SPDX-License-Identifier: MIT
use gc_uninstaller::{inventory, list_json, preflight, resolve};

const HELP: &str = "GoreeCloud Uninstaller (read-only development preview)\n\
  gc-uninstaller apps list [--format json]\n  gc-uninstaller apps catalog --format json\n  gc-uninstaller apps launchers --format json\n  gc-uninstaller services list --format json\n  gc-uninstaller scan NAME[:ARCH] [--observe-system] --format json\n  gc-uninstaller dependencies NAME[:ARCH] --format json\n\
  gc-uninstaller apps inspect NAME[:ARCH] [--format json]\n\
  gc-uninstaller remove NAME[:ARCH] --dry-run [--format json]\n\
  gc-uninstaller --version\n\
  gc-uninstaller remove NAME[:ARCH] --dry-run --simulate-apt\nNo real removal is available; explicit APT simulation is read-only.";

fn run(args: &[String]) -> Result<(), String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (args, json) = if args.ends_with(&["--format", "json"]) {
        (&args[..args.len() - 2], true)
    } else {
        (&args[..], false)
    };
    match args {
        [] | ["--help"] | ["-h"] => println!("{HELP}"),
        ["--version"] => println!("gc-uninstaller {}", env!("CARGO_PKG_VERSION")),
        ["apps", "catalog"] if json => println!("{}", gc_uninstaller::catalog::catalog()),
        ["scan", id, "--observe-system"] if json => {
            println!("{}", gc_uninstaller::deepscan::inspect_mode(id, true)?)
        }
        ["scan", id] if json => println!("{}", gc_uninstaller::deepscan::inspect(id)?),
        ["dependencies", id] if json => println!("{}", gc_uninstaller::dependencies::inspect(id)?),
        ["apps", "launchers"] if json => println!("{}", gc_uninstaller::launchers::inspect()?),
        ["services", "list"] if json => println!("{}", gc_uninstaller::services::inspect()?),
        ["apps", "list"] => {
            let items = inventory()?;
            if json {
                println!("{}", list_json(&items));
            } else {
                for p in items {
                    println!(
                        "{}\t{}\t{} KiB\t{}",
                        p.id(),
                        p.version,
                        p.installed_kib.map_or("unknown".into(), |v| v.to_string()),
                        if p.blocked() {
                            "protected/uncertain"
                        } else {
                            "inspection only"
                        }
                    );
                }
            }
        }
        ["apps", "inspect", id] => {
            let items = inventory()?;
            let p = resolve(&items, id)?;
            println!(
                "{{\"schema_version\":1,\"kind\":\"package_detail\",\"package\":{}}}",
                p.json()
            );
        }
        ["remove", id, "--dry-run", "--simulate-apt"] => {
            println!("{}", gc_uninstaller::apt::simulate(id)?);
        }
        ["remove", id, "--dry-run"] => {
            let items = inventory()?;
            let p = resolve(&items, id)?;
            println!("{}", preflight(p));
        }
        _ => return Err("unsupported command; only read-only inspection is implemented".into()),
    }
    Ok(())
}

fn main() {
    if let Err(e) = run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("gc-uninstaller: {e}");
        std::process::exit(2);
    }
}
