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

fn usage() -> ! {
    eprintln!("usage: sigmaos-changelog <command> [args]");
    eprintln!("commands:");
    eprintln!("  add <version>             Add a new version entry");
    eprintln!("  list                      List all versions");
    eprintln!("  render                    Render changelog as markdown");
    eprintln!("  path                      Show state file path");
    exit(2);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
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
                println!("added version {}", args[1]);
            }
            "list" => {
                for v in cl.list_versions() {
                    println!("{}", v);
                }
            }
            "render" => {
                print!("{}", cl.render_markdown());
            }
            "path" => {
                println!("{}", state_path().display());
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
