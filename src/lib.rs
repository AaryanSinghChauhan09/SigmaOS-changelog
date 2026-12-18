// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
//! SigmaOS Changelog Management

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeEntry {
    pub version: String,
    pub date: DateTime<Utc>,
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub deprecated: Vec<String>,
    pub removed: Vec<String>,
    pub fixed: Vec<String>,
    pub security: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Changelog {
    pub entries: BTreeMap<String, ChangeEntry>,
}

impl Changelog {
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    pub fn add_entry(&mut self, entry: ChangeEntry) -> Result<(), String> {
        if self.entries.contains_key(&entry.version) {
            return Err(format!("Version {} already exists", entry.version));
        }
        self.entries.insert(entry.version.clone(), entry);
        Ok(())
    }

    pub fn get_entry(&self, version: &str) -> Option<&ChangeEntry> {
        self.entries.get(version)
    }

    pub fn list_versions(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    pub fn render_markdown(&self) -> String {
        let mut md = String::from("# SigmaOS Changelog\n\n");
        for version in self.entries.keys().rev() {
            if let Some(entry) = self.entries.get(version) {
                md.push_str(&format!("## {}\n\n", version));
                md.push_str(&format!("**Date:** {}\n\n", entry.date.format("%Y-%m-%d")));
                if !entry.added.is_empty() {
                    md.push_str("### Added\n");
                    for item in &entry.added {
                        md.push_str(&format!("- {}\n", item));
                    }
                    md.push('\n');
                }
                if !entry.changed.is_empty() {
                    md.push_str("### Changed\n");
                    for item in &entry.changed {
                        md.push_str(&format!("- {}\n", item));
                    }
                    md.push('\n');
                }
                if !entry.deprecated.is_empty() {
                    md.push_str("### Deprecated\n");
                    for item in &entry.deprecated {
                        md.push_str(&format!("- {}\n", item));
                    }
                    md.push('\n');
                }
                if !entry.fixed.is_empty() {
                    md.push_str("### Fixed\n");
                    for item in &entry.fixed {
                        md.push_str(&format!("- {}\n", item));
                    }
                    md.push('\n');
                }
                if !entry.security.is_empty() {
                    md.push_str("### Security\n");
                    for item in &entry.security {
                        md.push_str(&format!("- {}\n", item));
                    }
                    md.push('\n');
                }
                if !entry.removed.is_empty() {
                    md.push_str("### Removed\n");
                    for item in &entry.removed {
                        md.push_str(&format!("- {}\n", item));
                    }
                    md.push('\n');
                }
            }
        }
        md
    }

    /// Render all entries in Debian `debian/changelog` format compatible with `dpkg-parsechangelog`.
    pub fn render_debian(
        &self,
        package: &str,
        suite: &str,
        urgency: &str,
        maintainer: &str,
        email: &str,
    ) -> Result<String, String> {
        validate_debian_package_name(package)?;
        validate_debian_suite(suite)?;
        validate_debian_urgency(urgency)?;
        if maintainer.trim().is_empty() || maintainer.contains('\n') {
            return Err("invalid maintainer name".into());
        }
        if email.trim().is_empty() || email.contains(['<', '>', '\n', ' ']) {
            return Err("invalid maintainer email".into());
        }

        let mut out = String::new();
        for version in self.entries.keys().rev() {
            if let Some(entry) = self.entries.get(version) {
                out.push_str(&format!(
                    "{package} ({version}) {suite}; urgency={urgency}\n\n"
                ));
                let mut has_items = false;
                for (label, items) in [
                    ("Added", &entry.added),
                    ("Changed", &entry.changed),
                    ("Fixed", &entry.fixed),
                    ("Security", &entry.security),
                    ("Deprecated", &entry.deprecated),
                    ("Removed", &entry.removed),
                ] {
                    for item in items {
                        has_items = true;
                        out.push_str(&format!("  * {label}: {item}\n"));
                    }
                }
                if !has_items {
                    out.push_str("  * Maintenance release.\n");
                }
                let rfc2822 = entry.date.format("%a, %d %b %Y %H:%M:%S +0000");
                out.push_str(&format!("\n -- {maintainer} <{email}>  {rfc2822}\n\n"));
            }
        }
        Ok(out)
    }

    pub fn state_path() -> PathBuf {
        if let Ok(p) = std::env::var("SIGMAOS_CHANGELOG_FILE") {
            return PathBuf::from(p);
        }
        let base = std::env::var("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                let mut p = std::env::var("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|_| PathBuf::from("/tmp"));
                p.push(".local/state");
                p
            });
        base.join("sigmaos/changelog.json")
    }

    pub fn save_to(&self, path: &PathBuf) -> Result<(), String> {
        let j = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        // Atomic write via sibling temp file + rename; owner-only mode —
        // changelog state must not be world-writable state.
        let mut tmp = path.clone().into_os_string();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        std::fs::write(&tmp, j).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))
                .map_err(|e| e.to_string())?;
        }
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    pub fn load_from(path: &PathBuf) -> Result<Self, String> {
        let txt = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str(&txt).map_err(|e| e.to_string())
    }
}

fn validate_debian_package_name(name: &str) -> Result<(), String> {
    let bytes = name.as_bytes();
    if bytes.len() < 2 || !bytes[0].is_ascii_lowercase() && !bytes[0].is_ascii_digit() {
        return Err(format!("invalid Debian package name: {name}"));
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.'))
    {
        return Err(format!("invalid Debian package name: {name}"));
    }
    Ok(())
}

fn validate_debian_suite(suite: &str) -> Result<(), String> {
    if suite.is_empty()
        || !suite
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(format!("invalid Debian suite: {suite}"));
    }
    Ok(())
}

fn validate_debian_urgency(urgency: &str) -> Result<(), String> {
    match urgency {
        "low" | "medium" | "high" | "emergency" | "critical" => Ok(()),
        _ => Err(format!("invalid Debian urgency: {urgency}")),
    }
}

impl Default for Changelog {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_add_entry() {
        let mut cl = Changelog::new();
        let entry = ChangeEntry {
            version: "2024.12.01".to_string(),
            date: Utc::now(),
            added: vec!["New feature".to_string()],
            changed: vec![],
            deprecated: vec![],
            removed: vec![],
            fixed: vec![],
            security: vec![],
        };
        assert!(cl.add_entry(entry.clone()).is_ok());
        assert!(cl.add_entry(entry).is_err());
    }

    #[test]
    fn test_render_markdown() {
        let mut cl = Changelog::new();
        let entry = ChangeEntry {
            version: "2024.12.01".to_string(),
            date: Utc::now(),
            added: vec!["Feature A".to_string()],
            deprecated: vec!["Old API".to_string()],
            fixed: vec!["Bug B".to_string()],
            changed: vec![],
            removed: vec![],
            security: vec![],
        };
        cl.add_entry(entry).unwrap();
        let md = cl.render_markdown();
        assert!(md.contains("## 2024.12.01"));
        assert!(md.contains("Feature A"));
        assert!(md.contains("Bug B"));
        assert!(md.contains("### Deprecated"));
        assert!(md.contains("Old API"));
    }

    #[test]
    fn test_state_persistence() {
        let mut cl = Changelog::new();
        let entry = ChangeEntry {
            version: "2024.12.01".to_string(),
            date: Utc::now(),
            added: vec!["Test".to_string()],
            changed: vec![],
            deprecated: vec![],
            removed: vec![],
            fixed: vec![],
            security: vec![],
        };
        cl.add_entry(entry).unwrap();
        let path = PathBuf::from("/tmp/test-changelog.json");
        cl.save_to(&path).unwrap();
        let cl2 = Changelog::load_from(&path).unwrap();
        assert_eq!(cl2.list_versions().len(), 1);
        std::fs::remove_file(path).ok();
    }
}
