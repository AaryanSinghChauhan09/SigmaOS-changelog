#![forbid(unsafe_code)]

// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS Changelog CLI

use sigmaos_changelog::{ChangeEntry, Changelog};
use std::path::PathBuf;
use std::process::exit;

fn state_path() -> PathBuf {
    Changelog::state_path()
}

fn load() -> Changelog {
    let path = state_path();
    if path.exists() {
        if let Ok(c) = Changelog::load_from(&path) {
            return c;
        }
    }
    Changelog::new()
}

fn save(cl: &Changelog) -> Result<(), String> {
    cl.save_to(&state_path())
}

fn usage_text() -> &'static str {
    "usage: sigmaos-changelog <command> [--json] [args]\n\
     commands:\n\
     \x20 add <version>             Add a new version entry\n\
     \x20 get <version>             Show one version entry\n\
     \x20 list                      List all versions\n\
     \x20 render                    Render changelog as markdown\n\
     \x20 render-debian <package>   Render valid debian/changelog entries\n\
     \x20 path                      Show state file path\n\
     \x20 stats                     Summary statistics\n\
     flags:\n\
     \x20 --json                    Machine-readable JSON output\n\
     \x20 --suite <name>            Debian suite (default: trixie-sigmaos)\n\
     \x20 --urgency <level>         Debian urgency (default: medium)\n\
     \x20 --maintainer <name>       Maintainer name\n\
     \x20 --email <addr>            Maintainer email\n"
}

fn print_usage() {
    print!("{}", usage_text());
}

fn usage() -> ! {
    eprint!("{}", usage_text());
    exit(2);
}

fn main() {
    let all_args: Vec<String> = std::env::args().skip(1).collect();

    // Strip --json flag and collect remaining positional args.
    let json_mode = all_args.iter().any(|a| a == "--json");
    let args: Vec<&String> = all_args.iter().filter(|a| *a != "--json").collect();

    if args.is_empty() {
        usage();
    }

    if matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print_usage();
        return;
    }

    let mut cl = load();
    let result: Result<(), String> = (|| {
        match args[0].as_str() {
            "add" => {
                if args.len() != 2 {
                    return Err("usage: sigmaos-changelog add <version>".into());
                }
                let entry = ChangeEntry {
                    version: args[1].clone(),
                    date: chrono::Utc::now(),
                    added: vec![],
                    changed: vec![],
                    deprecated: vec![],
                    removed: vec![],
                    fixed: vec![],
                    security: vec![],
                };
                cl.add_entry(entry)?;
                save(&cl)?;
                if json_mode {
                    println!(r#"{{"ok":true,"version":"{}"}}"#, args[1]);
                } else {
                    println!("added version {}", args[1]);
                }
            }
            "get" => {
                if args.len() != 2 {
                    return Err("usage: sigmaos-changelog get <version>".into());
                }
                match cl.get_entry(args[1]) {
                    None => {
                        return Err(format!("version not found: {}", args[1]));
                    }
                    Some(e) => {
                        if json_mode {
                            let j = serde_json::to_string_pretty(e).map_err(|e| e.to_string())?;
                            println!("{j}");
                        } else {
                            println!("version: {}", e.version);
                            println!("date:    {}", e.date.format("%Y-%m-%d"));
                            if !e.added.is_empty() {
                                println!("added:   {}", e.added.join(", "));
                            }
                            if !e.changed.is_empty() {
                                println!("changed: {}", e.changed.join(", "));
                            }
                            if !e.fixed.is_empty() {
                                println!("fixed:   {}", e.fixed.join(", "));
                            }
                            if !e.security.is_empty() {
                                println!("security: {}", e.security.join(", "));
                            }
                        }
                    }
                }
            }
            "list" => {
                let versions = cl.list_versions();
                if json_mode {
                    let j = serde_json::to_string(&versions).map_err(|e| e.to_string())?;
                    println!("{j}");
                } else {
                    for v in versions {
                        println!("{v}");
                    }
                }
            }
            "render" => {
                if json_mode {
                    // JSON mode: serialize the full changelog structure
                    let j = serde_json::to_string_pretty(&cl).map_err(|e| e.to_string())?;
                    println!("{j}");
                } else {
                    print!("{}", cl.render_markdown());
                }
            }
            "render-debian" => {
                let mut suite = "trixie-sigmaos".to_string();
                let mut urgency = "medium".to_string();
                let mut maintainer = "SigmaOS Maintainers".to_string();
                let mut email = "maintainers@sigmaos.org".to_string();
                let mut positional: Vec<&str> = Vec::new();
                let mut i = 1;
                while i < args.len() {
                    match args[i].as_str() {
                        "--suite" => {
                            i += 1;
                            suite = args.get(i).ok_or("--suite requires a value")?.to_string();
                        }
                        "--urgency" => {
                            i += 1;
                            urgency = args.get(i).ok_or("--urgency requires a value")?.to_string();
                        }
                        "--maintainer" => {
                            i += 1;
                            maintainer = args
                                .get(i)
                                .ok_or("--maintainer requires a value")?
                                .to_string();
                        }
                        "--email" => {
                            i += 1;
                            email = args.get(i).ok_or("--email requires a value")?.to_string();
                        }
                        other => positional.push(other),
                    }
                    i += 1;
                }
                if positional.len() != 1 {
                    return Err("usage: sigmaos-changelog render-debian <package> [--suite S] [--urgency U]".into());
                }
                let deb = cl.render_debian(positional[0], &suite, &urgency, &maintainer, &email)?;
                if json_mode {
                    let j = serde_json::json!({ "package": positional[0], "suite": suite, "urgency": urgency, "changelog": deb });
                    println!("{j}");
                } else {
                    print!("{deb}");
                }
            }
            "stats" => {
                let count = cl.entries.len();
                let total_items: usize = cl
                    .entries
                    .values()
                    .map(|e| {
                        e.added.len()
                            + e.changed.len()
                            + e.fixed.len()
                            + e.security.len()
                            + e.deprecated.len()
                            + e.removed.len()
                    })
                    .sum();
                if json_mode {
                    println!(r#"{{"versions":{},"total_items":{}}}"#, count, total_items);
                } else {
                    println!("versions:    {count}");
                    println!("total items: {total_items}");
                }
            }
            "path" => {
                let p = state_path().display().to_string();
                if json_mode {
                    println!(r#"{{"path":"{}"}}"#, p);
                } else {
                    println!("{p}");
                }
            }
            other => return Err(format!("unknown command: {}", other)),
        }
        Ok(())
    })();
    match result {
        Ok(()) => {}
        Err(e) => {
            eprintln!("sigmaos-changelog: {}", e);
            if e.starts_with("unknown command") {
                usage();
            }
            exit(1);
        }
    }
}
