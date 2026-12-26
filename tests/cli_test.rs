// SPDX-License-Identifier: GPL-3.0-or-later
//! CLI integration tests for sigmaos-changelog.
//! Pattern: Arrange → Act → Assert (AAA).
//! Covers the `render-debian` command, invalid flags, and non-zero exit codes.
//!
//! Each test sets `SIGMAOS_CHANGELOG_FILE` per child process via
//! `Command::env()` (thread-safe; `std::env::set_var` is not).

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_sigmaos-changelog");

fn run_with_state(args: &[&str], state_file: &std::path::Path) -> Command {
    let mut cmd = Command::new(BIN);
    cmd.env("SIGMAOS_CHANGELOG_FILE", state_file);
    cmd.args(args);
    cmd
}

fn assert_failure(mut cmd: Command, expected_substr: &str) {
    let output = cmd.output().expect("failed to execute binary");
    assert!(
        !output.status.success(),
        "expected failure but command succeeded: {:?}",
        output
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(expected_substr),
        "stderr should contain {expected_substr:?}, got: {stderr}"
    );
}

fn temp_name(suffix: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("sigmaos-changelog-cli-{suffix}.json"))
}

#[test]
fn cli_render_debian_valid_produces_debian_format() {
    // Arrange — build a changelog with one entry via the `add` and `item` commands,
    // then render it as Debian changelog.
    let tmp = temp_name("debian");
    let _ = std::fs::remove_file(&tmp);

    run_with_state(&["add", "1.2.3-1"], &tmp)
        .output()
        .expect("add failed");
    run_with_state(
        &["item", "1.2.3-1", "added", "Emit Debian changelog format"],
        &tmp,
    )
    .output()
    .expect("item failed");

    // Act
    let output = run_with_state(
        &[
            "render-debian",
            "--package=sigmaos-changelog",
            "--distribution=UNRELEASED",
            "--urgency=medium",
            "--maintainer=SigmaOS Maintainers <sigmaos@example.com>",
        ],
        &tmp,
    )
    .output()
    .expect("render-debian failed");

    // Assert
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("sigmaos-changelog (1.2.3-1) UNRELEASED; urgency=medium"));
    assert!(stdout.contains("  * added: Emit Debian changelog format"));
    assert!(stdout.contains(" -- SigmaOS Maintainers <sigmaos@example.com>  "));

    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn cli_render_debian_rejects_invalid_package_name() {
    // Arrange
    let tmp = temp_name("badpkg");
    let _ = std::fs::remove_file(&tmp);

    run_with_state(&["add", "1.0.0"], &tmp)
        .output()
        .expect("add failed");
    run_with_state(&["item", "1.0.0", "added", "x"], &tmp)
        .output()
        .expect("item failed");

    // Act + Assert
    assert_failure(
        run_with_state(
            &[
                "render-debian",
                "--package=Bad_Package",
                "--maintainer=SigmaOS Maintainers <sigmaos@example.com>",
            ],
            &tmp,
        ),
        "invalid Debian package name",
    );

    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn cli_render_debian_rejects_invalid_urgency() {
    // Arrange
    let tmp = temp_name("badurg");
    let _ = std::fs::remove_file(&tmp);

    run_with_state(&["add", "1.0.0"], &tmp)
        .output()
        .expect("add failed");
    run_with_state(&["item", "1.0.0", "added", "x"], &tmp)
        .output()
        .expect("item failed");

    // Act + Assert
    assert_failure(
        run_with_state(
            &[
                "render-debian",
                "--urgency=urgent",
                "--maintainer=SigmaOS Maintainers <sigmaos@example.com>",
            ],
            &tmp,
        ),
        "invalid Debian urgency",
    );

    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn cli_render_debian_rejects_missing_maintainer() {
    // Arrange
    let tmp = temp_name("nomaint");
    let _ = std::fs::remove_file(&tmp);

    run_with_state(&["add", "1.0.0"], &tmp)
        .output()
        .expect("add failed");
    run_with_state(&["item", "1.0.0", "added", "x"], &tmp)
        .output()
        .expect("item failed");

    // Act + Assert
    assert_failure(
        run_with_state(&["render-debian", "--package=sigmaos-changelog"], &tmp),
        "render-debian requires --maintainer",
    );

    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn cli_render_debian_rejects_empty_changelog() {
    // Arrange — no entries added
    let tmp = temp_name("empty");
    let _ = std::fs::remove_file(&tmp);

    // Act + Assert
    assert_failure(
        run_with_state(
            &[
                "render-debian",
                "--package=sigmaos-changelog",
                "--maintainer=SigmaOS Maintainers <sigmaos@example.com>",
            ],
            &tmp,
        ),
        "changelog has no entries",
    );

    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn cli_unknown_command_returns_nonzero() {
    // Act + Assert
    assert_failure(
        run_with_state(&["bogus-command"], &temp_name("x")),
        "unknown command",
    );
}

#[test]
fn cli_invalid_render_debian_flag_returns_nonzero() {
    // Act + Assert — `--bogus` after `render-debian` is an unexpected argument.
    assert_failure(
        run_with_state(&["render-debian", "--bogus"], &temp_name("x")),
        "unknown render-debian flag",
    );
}

#[test]
fn cli_json_mode_produces_valid_json() {
    // Arrange
    let tmp = temp_name("json");
    let _ = std::fs::remove_file(&tmp);

    run_with_state(&["add", "2.0.0-1"], &tmp)
        .output()
        .expect("add failed");
    run_with_state(&["item", "2.0.0-1", "fixed", "JSON smoke test"], &tmp)
        .output()
        .expect("item failed");

    // Act
    let output = run_with_state(&["--json", "list"], &tmp)
        .output()
        .expect("list failed");

    // Assert
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout).expect("output is not valid JSON");
    assert!(parsed.is_array());

    let _ = std::fs::remove_file(&tmp);
}
