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

impl ChangeEntry {
    pub fn add_item(&mut self, category: &str, item: impl Into<String>) -> Result<(), String> {
        let normalized = match category.to_ascii_lowercase().as_str() {
            "add" | "added" => "added",
            "change" | "changed" => "changed",
            "deprecate" | "deprecated" => "deprecated",
            "remove" | "removed" => "removed",
            "fix" | "fixed" => "fixed",
            "security" => "security",
            other => return Err(format!("unknown change category: {other}")),
        };
        let item = item.into();
        if item.trim().is_empty() {
            return Err("change item cannot be empty".into());
        }
        match normalized {
            "added" => self.added.push(item),
            "changed" => self.changed.push(item),
            "deprecated" => self.deprecated.push(item),
            "removed" => self.removed.push(item),
            "fixed" => self.fixed.push(item),
            "security" => self.security.push(item),
            _ => unreachable!(),
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Changelog {
    pub entries: BTreeMap<String, ChangeEntry>,
}

#[derive(Debug, Clone)]
pub struct DebianChangelogOptions {
    pub package: String,
    pub distribution: String,
    pub urgency: String,
    pub maintainer: String,
}

impl DebianChangelogOptions {
    pub fn new(
        package: impl Into<String>,
        distribution: impl Into<String>,
        urgency: impl Into<String>,
        maintainer: impl Into<String>,
    ) -> Self {
        Self {
            package: package.into(),
            distribution: distribution.into(),
            urgency: urgency.into(),
            maintainer: maintainer.into(),
        }
    }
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

    pub fn entry_mut(&mut self, version: &str) -> Option<&mut ChangeEntry> {
        self.entries.get_mut(version)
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

    pub fn render_debian_changelog(
        &self,
        options: &DebianChangelogOptions,
    ) -> Result<String, String> {
        validate_debian_package_name(&options.package)?;
        validate_debian_distribution(&options.distribution)?;
        validate_debian_urgency(&options.urgency)?;
        validate_debian_maintainer(&options.maintainer)?;
        if self.entries.is_empty() {
            return Err("changelog has no entries".into());
        }

        let mut entries: Vec<&ChangeEntry> = self.entries.values().collect();
        entries.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.version.cmp(&a.version)));

        let mut out = String::new();
        for entry in entries {
            if !valid_debian_version(&entry.version) {
                return Err(format!(
                    "entry version '{}' is not a valid Debian version",
                    entry.version
                ));
            }
            let item_count = entry.added.len()
                + entry.changed.len()
                + entry.deprecated.len()
                + entry.removed.len()
                + entry.fixed.len()
                + entry.security.len();
            if item_count == 0 {
                return Err(format!(
                    "entry '{}' has no categorized changes",
                    entry.version
                ));
            }

            out.push_str(&format!(
                "{} ({}) {}; urgency={}\n\n",
                options.package, entry.version, options.distribution, options.urgency
            ));
            for (label, items) in [
                ("added", &entry.added),
                ("changed", &entry.changed),
                ("deprecated", &entry.deprecated),
                ("fixed", &entry.fixed),
                ("security", &entry.security),
                ("removed", &entry.removed),
            ] {
                for item in items {
                    let mut first_line = true;
                    for line in item.lines() {
                        let line = line.trim_end();
                        if line.trim().is_empty() {
                            continue;
                        }
                        if first_line {
                            out.push_str(&format!("  * {label}: {line}\n"));
                            first_line = false;
                        } else {
                            out.push_str(&format!("    {line}\n"));
                        }
                    }
                }
            }
            out.push_str(&format!(
                "\n -- {}  {}\n\n",
                options.maintainer,
                entry.date.format("%a, %d %b %Y %H:%M:%S %z")
            ));
        }
        Ok(out.trim_end().to_string() + "\n")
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

impl Default for Changelog {
    fn default() -> Self {
        Self::new()
    }
}

fn validate_debian_package_name(package: &str) -> Result<(), String> {
    let valid = !package.is_empty()
        && package.bytes().enumerate().all(|(index, byte)| {
            byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || (index > 0 && matches!(byte, b'+' | b'-' | b'.'))
        })
        && package
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
    if valid {
        Ok(())
    } else {
        Err(format!("invalid Debian package name: {package}"))
    }
}

fn valid_debian_version(version: &str) -> bool {
    let version = version.trim();
    if version.is_empty() {
        return false;
    }
    let (epoch, rest) = match version.split_once(':') {
        Some((epoch, rest)) if !rest.is_empty() => (Some(epoch), rest),
        _ => (None, version),
    };
    if let Some(epoch) = epoch {
        if epoch.is_empty() || !epoch.bytes().all(|byte| byte.is_ascii_digit()) {
            return false;
        }
    }
    let (upstream, revision) = match rest.rsplit_once('-') {
        Some((upstream, revision)) => (upstream, Some(revision)),
        None => (rest, None),
    };
    if upstream.is_empty()
        || !upstream
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_digit())
        || revision.is_some_and(str::is_empty)
    {
        return false;
    }
    version.bytes().all(|byte| {
        matches!(
            byte,
            b'-' | b'+' | b':' | b'.' | b'~' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z'
        )
    })
}

fn validate_debian_distribution(distribution: &str) -> Result<(), String> {
    let valid = !distribution.trim().is_empty()
        && !distribution
            .chars()
            .any(|ch| matches!(ch, '\n' | '\r' | ';'))
        && distribution.split_whitespace().all(|token| {
            !token.is_empty()
                && token
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'+' | b'.'))
        });
    if valid {
        Ok(())
    } else {
        Err(format!("invalid Debian distribution: {distribution}"))
    }
}

fn validate_debian_urgency(urgency: &str) -> Result<(), String> {
    match urgency {
        "low" | "medium" | "high" | "critical" | "emergency" => Ok(()),
        other => Err(format!("invalid Debian urgency: {other}")),
    }
}

fn validate_debian_maintainer(maintainer: &str) -> Result<(), String> {
    let maintainer = maintainer.trim();
    let Some(open) = maintainer.find(" <") else {
        return Err("Debian maintainer must use 'Name <email>' format".into());
    };
    let Some(close) = maintainer.rfind('>') else {
        return Err("Debian maintainer must use 'Name <email>' format".into());
    };
    let email = &maintainer[open + 2..close];
    if open == 0
        || close <= open + 2
        || !email.contains('@')
        || maintainer.chars().any(|ch| matches!(ch, '\n' | '\r'))
    {
        return Err("Debian maintainer must use 'Name <email>' format".into());
    }
    Ok(())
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

    #[test]
    fn test_add_item_and_render_debian() {
        let mut cl = Changelog::new();
        let entry = ChangeEntry {
            version: "1.2.3-1".to_string(),
            date: DateTime::parse_from_rfc3339("2026-12-19T14:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            added: vec![],
            changed: vec![],
            deprecated: vec![],
            removed: vec![],
            fixed: vec![],
            security: vec![],
        };
        cl.add_entry(entry).unwrap();
        let entry = cl.entry_mut("1.2.3-1").unwrap();
        entry
            .add_item("added", "Debian changelog rendering")
            .unwrap();
        entry.add_item("fix", "Validate maintainer").unwrap();

        let rendered = cl
            .render_debian_changelog(&DebianChangelogOptions::new(
                "sigmaos-changelog",
                "UNRELEASED",
                "medium",
                "SigmaOS Maintainers <sigmaos@example.com>",
            ))
            .unwrap();

        assert!(rendered.contains("sigmaos-changelog (1.2.3-1) UNRELEASED; urgency=medium"));
        assert!(rendered.contains("  * added: Debian changelog rendering"));
        assert!(rendered.contains("  * fixed: Validate maintainer"));
        assert!(rendered.contains(" -- SigmaOS Maintainers <sigmaos@example.com>  "));
        assert!(rendered.contains("19 Dec 2026 14:00:00 +0000"));
    }

    #[test]
    fn test_render_debian_rejects_invalid_options() {
        let cl = Changelog::new();
        let options = DebianChangelogOptions::new(
            "sigmaos-changelog",
            "UNRELEASED",
            "urgent",
            "SigmaOS Maintainers <sigmaos@example.com>",
        );
        assert!(cl.render_debian_changelog(&options).is_err());

        let options = DebianChangelogOptions::new(
            "Bad_Package",
            "UNRELEASED",
            "medium",
            "SigmaOS Maintainers <sigmaos@example.com>",
        );
        assert!(cl.render_debian_changelog(&options).is_err());

        let options = DebianChangelogOptions::new(
            "sigmaos-changelog",
            "UNRELEASED",
            "medium",
            "not-an-email",
        );
        assert!(cl.render_debian_changelog(&options).is_err());
    }

    #[test]
    fn test_render_debian_requires_changes() {
        let mut cl = Changelog::new();
        cl.add_entry(ChangeEntry {
            version: "1.0.0-1".to_string(),
            date: Utc::now(),
            added: vec![],
            changed: vec![],
            deprecated: vec![],
            removed: vec![],
            fixed: vec![],
            security: vec![],
        })
        .unwrap();

        let rendered = cl.render_debian_changelog(&DebianChangelogOptions::new(
            "sigmaos-changelog",
            "UNRELEASED",
            "medium",
            "SigmaOS Maintainers <sigmaos@example.com>",
        ));
        assert!(rendered.is_err());
    }

    #[test]
    fn test_add_item_rejects_unknown_category() {
        let mut entry = ChangeEntry {
            version: "1.0.0-1".to_string(),
            date: Utc::now(),
            added: vec![],
            changed: vec![],
            deprecated: vec![],
            removed: vec![],
            fixed: vec![],
            security: vec![],
        };
        assert!(entry.add_item("unknown", "item").is_err());
        assert!(entry.add_item("added", "  ").is_err());
        entry.add_item("security", "Patch CVE").unwrap();
        assert_eq!(entry.security, vec!["Patch CVE".to_string()]);
    }
}
