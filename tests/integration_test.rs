// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for sigmaos-changelog.
//! Pattern: Arrange → Act → Assert (AAA).

use sigmaos_changelog::{ChangeEntry, Changelog};

fn make_entry(version: &str) -> ChangeEntry {
    ChangeEntry {
        version: version.to_string(),
        date: chrono::Utc::now(),
        added: vec![format!("{} added item", version)],
        changed: vec![],
        deprecated: vec![],
        removed: vec![],
        fixed: vec![format!("{} fix", version)],
        security: vec![],
    }
}

// --- round-trip persistence --------------------------------------------------

#[test]
fn roundtrip_save_and_load() {
    // Arrange
    let mut cl = Changelog::new();
    cl.add_entry(make_entry("2026.01.01")).unwrap();
    cl.add_entry(make_entry("2026.06.01")).unwrap();
    let path = std::path::PathBuf::from("/tmp/sigmaos-changelog-integration-roundtrip.json");

    // Act
    cl.save_to(&path).unwrap();
    let loaded = Changelog::load_from(&path).unwrap();
    std::fs::remove_file(&path).ok();

    // Assert
    assert_eq!(loaded.list_versions().len(), 2);
    assert!(loaded.get_entry("2026.01.01").is_some());
    assert!(loaded.get_entry("2026.06.01").is_some());
}

// --- duplicate version rejection --------------------------------------------

#[test]
fn duplicate_version_is_rejected() {
    // Arrange
    let mut cl = Changelog::new();
    cl.add_entry(make_entry("2026.01.01")).unwrap();

    // Act
    let result = cl.add_entry(make_entry("2026.01.01"));

    // Assert
    assert!(result.is_err());
    let msg = result.unwrap_err();
    assert!(
        msg.contains("2026.01.01"),
        "error should name the version: {msg}"
    );
}

// --- markdown rendering completeness ----------------------------------------

#[test]
fn markdown_render_contains_all_sections() {
    // Arrange
    let mut cl = Changelog::new();
    let entry = ChangeEntry {
        version: "2026.12.01".to_string(),
        date: chrono::Utc::now(),
        added: vec!["new boot splash".to_string()],
        changed: vec!["kernel updated".to_string()],
        deprecated: vec!["old init".to_string()],
        removed: vec!["legacy udev".to_string()],
        fixed: vec!["network race".to_string()],
        security: vec!["CVE-2026-9999 patched".to_string()],
    };
    cl.add_entry(entry).unwrap();

    // Act
    let md = cl.render_markdown();

    // Assert
    assert!(md.contains("## 2026.12.01"));
    assert!(md.contains("### Added"));
    assert!(md.contains("new boot splash"));
    assert!(md.contains("### Changed"));
    assert!(md.contains("kernel updated"));
    assert!(md.contains("### Deprecated"));
    assert!(md.contains("old init"));
    assert!(md.contains("### Removed"));
    assert!(md.contains("legacy udev"));
    assert!(md.contains("### Fixed"));
    assert!(md.contains("network race"));
    assert!(md.contains("### Security"));
    assert!(md.contains("CVE-2026-9999 patched"));
}

// --- version ordering in markdown -------------------------------------------

#[test]
fn markdown_versions_rendered_newest_first() {
    // Arrange
    let mut cl = Changelog::new();
    cl.add_entry(make_entry("2026.01.01")).unwrap();
    cl.add_entry(make_entry("2026.12.01")).unwrap();
    cl.add_entry(make_entry("2026.06.15")).unwrap();

    // Act
    let md = cl.render_markdown();

    // Assert — later lexicographic key must appear before earlier ones
    let pos_dec = md.find("## 2026.12.01").expect("december heading missing");
    let pos_jun = md.find("## 2026.06.15").expect("june heading missing");
    let pos_jan = md.find("## 2026.01.01").expect("january heading missing");
    assert!(pos_dec < pos_jun, "2026.12.01 should precede 2026.06.15");
    assert!(pos_jun < pos_jan, "2026.06.15 should precede 2026.01.01");
}

// --- state_path respects env override ---------------------------------------

#[test]
fn state_path_env_override() {
    // Arrange
    let custom = "/tmp/custom-changelog-path.json";
    std::env::set_var("SIGMAOS_CHANGELOG_FILE", custom);

    // Act
    let path = Changelog::state_path();

    // Assert
    std::env::remove_var("SIGMAOS_CHANGELOG_FILE");
    assert_eq!(path.to_str().unwrap(), custom);
}

// --- load from missing file returns error -----------------------------------

#[test]
fn load_missing_file_returns_err() {
    // Arrange
    let path = std::path::PathBuf::from("/tmp/sigmaos-changelog-does-not-exist-xyz.json");
    let _ = std::fs::remove_file(&path);

    // Act
    let result = Changelog::load_from(&path);

    // Assert
    assert!(result.is_err());
}

// --- debian/changelog rendering & validation ----------------------------------

#[test]
fn debian_changelog_renders_valid_stanza() {
    // Arrange
    let mut cl = Changelog::new();
    cl.add_entry(make_entry("2026.12.01-1")).unwrap();

    // Act
    let deb = cl
        .render_debian(
            "sigmaos-changelog",
            "trixie-sigmaos",
            "medium",
            "SigmaOS Maintainers",
            "maintainers@sigmaos.org",
        )
        .unwrap();

    // Assert
    assert!(deb.contains("sigmaos-changelog (2026.12.01-1) trixie-sigmaos; urgency=medium"));
    assert!(deb.contains("  * Added: 2026.12.01-1 added item"));
    assert!(deb.contains("  * Fixed: 2026.12.01-1 fix"));
    assert!(deb.contains(" -- SigmaOS Maintainers <maintainers@sigmaos.org>  "));
}

#[test]
fn debian_changelog_rejects_invalid_package_and_urgency() {
    // Arrange
    let cl = Changelog::new();

    // Act
    let bad_pkg = cl.render_debian(
        "Invalid_Pkg",
        "trixie-sigmaos",
        "medium",
        "SigmaOS Maintainers",
        "maintainers@sigmaos.org",
    );
    let bad_urg = cl.render_debian(
        "sigmaos-changelog",
        "trixie-sigmaos",
        "bogus",
        "SigmaOS Maintainers",
        "maintainers@sigmaos.org",
    );

    // Assert
    assert!(bad_pkg.is_err());
    assert!(bad_urg.is_err());
}

// --- dpkg-parsechangelog round-trip -------------------------------------------

#[test]
fn debian_changelog_output_parses_with_dpkg_parsechangelog() {
    // Arrange: entries whose lexicographic order differs from Debian order
    // (1.10 > 1.2) plus an epoch and a tilde case.
    let mut cl = Changelog::new();
    cl.add_entry(make_entry("1.2-1")).unwrap();
    cl.add_entry(make_entry("1.10-1")).unwrap();
    cl.add_entry(make_entry("1:0.9-1")).unwrap();
    cl.add_entry(make_entry("2.0~rc1-1")).unwrap();
    let deb = cl
        .render_debian(
            "sigmaos-changelog",
            "trixie-sigmaos",
            "medium",
            "SigmaOS Maintainers",
            "maintainers@sigmaos.org",
        )
        .unwrap();
    let path = std::path::PathBuf::from("/tmp/sigmaos-changelog-parsechangelog.debian");
    std::fs::write(&path, &deb).unwrap();

    // Act: real dpkg-parsechangelog must accept the file.
    let out = std::process::Command::new("dpkg-parsechangelog")
        .arg("-l")
        .arg(&path)
        .arg("--all")
        .output();
    std::fs::remove_file(&path).ok();
    let out = match out {
        Ok(o) => o,
        Err(_) => return, // tool absent — skip
    };

    // Assert: parse succeeded and versions come out newest-first.
    assert!(
        out.status.success(),
        "dpkg-parsechangelog rejected output: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    // --all echoes every stanza under Changes: in file order.
    let order = [
        "sigmaos-changelog (1:0.9-1)",   // epoch 1 beats everything
        "sigmaos-changelog (2.0~rc1-1)", // 2.0~rc1 > 1.x
        "sigmaos-changelog (1.10-1)",    // 1.10 > 1.2 in Debian order
        "sigmaos-changelog (1.2-1)",
    ];
    let mut pos = 0;
    for want in order {
        let idx = stdout[pos..]
            .find(want)
            .unwrap_or_else(|| panic!("missing/out-of-order stanza {want} in:\n{stdout}"));
        pos += idx + want.len();
    }
}
