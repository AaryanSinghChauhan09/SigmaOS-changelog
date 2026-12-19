// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS Changelog CLI

use sigmaos_changelog::{ChangeEntry, Changelog, DebianChangelogOptions};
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

fn usage() -> ! {
    eprintln!("usage: sigmaos-changelog <command> [--json] [args]");
    eprintln!("commands:");
    eprintln!("  add <version>             Add a new version entry");
    eprintln!("  item <version> <category> <text...>");
    eprintln!("                           Add a categorized change item");
    eprintln!("  get <version>             Show one version entry");
    eprintln!("  list                      List all versions");
    eprintln!("  render                    Render changelog as markdown");
    eprintln!("  render-debian             Render Debian changelog format");
    eprintln!("  path                      Show state file path");
    eprintln!("  stats                     Summary statistics");
    eprintln!("flags:");
    eprintln!("  --json                    Machine-readable JSON output");
    eprintln!("render-debian options:");
    eprintln!("  --package <name>          Debian source package name");
    eprintln!("                           (default: sigmaos-changelog or SIGMAOS_DEBIAN_PACKAGE)");
    eprintln!("  --distribution <dist>     Debian distribution (default: UNRELEASED)");
    eprintln!("  --urgency <level>         low|medium|high|critical|emergency (default: medium)");
    eprintln!("  --maintainer <identity>   'Name <email>' or SIGMAOS_DEBIAN_MAINTAINER");
    exit(2);
}

fn parse_debian_flags(args: &[&String]) -> Result<DebianChangelogOptions, String> {
    let mut package = None;
    let mut distribution = None;
    let mut urgency = None;
    let mut maintainer = None;
    let mut index = 1;

    while index < args.len() {
        let arg = args[index].as_str();
        let (name, inline_value) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
            _ if arg.starts_with("--") => (arg, None),
            _ => return Err(format!("unexpected render-debian argument: {arg}")),
        };
        let slot = match name {
            "--package" => &mut package,
            "--distribution" => &mut distribution,
            "--urgency" => &mut urgency,
            "--maintainer" => &mut maintainer,
            other => return Err(format!("unknown render-debian flag: {other}")),
        };
        let value = match inline_value {
            Some(value) => value,
            None => {
                index += 1;
                if index >= args.len() {
                    return Err(format!("missing value for {name}"));
                }
                args[index].to_string()
            }
        };
        *slot = Some(value);
        index += 1;
    }

    let package = package
        .or_else(|| std::env::var("SIGMAOS_DEBIAN_PACKAGE").ok())
        .unwrap_or_else(|| "sigmaos-changelog".to_string());
    let distribution = distribution.unwrap_or_else(|| "UNRELEASED".to_string());
    let urgency = urgency.unwrap_or_else(|| "medium".to_string());
    let maintainer = maintainer
        .or_else(|| std::env::var("SIGMAOS_DEBIAN_MAINTAINER").ok())
        .ok_or_else(|| {
            "render-debian requires --maintainer or SIGMAOS_DEBIAN_MAINTAINER".to_string()
        })?;

    Ok(DebianChangelogOptions::new(
        package,
        distribution,
        urgency,
        maintainer,
    ))
}

fn main() {
    let all_args: Vec<String> = std::env::args().skip(1).collect();

    // Strip --json flag and collect remaining positional args.
    let json_mode = all_args.iter().any(|a| a == "--json");
    let args: Vec<&String> = all_args.iter().filter(|a| *a != "--json").collect();

    if args.is_empty() {
        usage();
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
            "item" => {
                if args.len() < 4 {
                    return Err(
                        "usage: sigmaos-changelog item <version> <category> <text...>".into(),
                    );
                }
                let text = args[3..]
                    .iter()
                    .map(|arg| arg.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                {
                    let entry = cl
                        .entry_mut(args[1])
                        .ok_or_else(|| format!("version not found: {}", args[1]))?;
                    entry.add_item(args[2], text.as_str())?;
                }
                save(&cl)?;
                if json_mode {
                    println!(
                        "{}",
                        serde_json::json!({
                            "ok": true,
                            "version": args[1],
                            "category": args[2],
                        })
                    );
                } else {
                    println!("added {} item to {}", args[2], args[1]);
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
                let options = parse_debian_flags(&args)?;
                let rendered = cl.render_debian_changelog(&options)?;
                if json_mode {
                    let payload = serde_json::json!({
                        "format": "debian",
                        "changelog": rendered,
                    });
                    let j = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
                    println!("{j}");
                } else {
                    print!("{rendered}");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_debian_flags_accepts_split_and_inline_values() {
        let args = [
            "render-debian".to_string(),
            "--package=sigmaos-changelog".to_string(),
            "--distribution".to_string(),
            "trixie".to_string(),
            "--urgency=high".to_string(),
            "--maintainer".to_string(),
            "SigmaOS Maintainers <sigmaos@example.com>".to_string(),
        ];
        let refs: Vec<&String> = args.iter().collect();
        let options = parse_debian_flags(&refs).unwrap();

        assert_eq!(options.package, "sigmaos-changelog");
        assert_eq!(options.distribution, "trixie");
        assert_eq!(options.urgency, "high");
        assert_eq!(
            options.maintainer,
            "SigmaOS Maintainers <sigmaos@example.com>"
        );
    }

    #[test]
    fn parse_debian_flags_rejects_unknown_flag_and_missing_value() {
        let args = ["render-debian".to_string(), "--bogus".to_string()];
        let refs: Vec<&String> = args.iter().collect();
        assert!(parse_debian_flags(&refs).is_err());

        let args = ["render-debian".to_string(), "--maintainer".to_string()];
        let refs: Vec<&String> = args.iter().collect();
        assert!(parse_debian_flags(&refs).is_err());
    }
}
