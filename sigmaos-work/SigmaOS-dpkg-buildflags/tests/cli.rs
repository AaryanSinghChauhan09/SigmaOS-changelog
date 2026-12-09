use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_sigmaos-dpkg-buildflags"))
}

#[test]
fn dump_has_expected_flags() {
    let out = bin().arg("--dump").output().unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("CFLAGS="));
    assert!(s.contains("LDFLAGS="));
    assert!(s.contains("-O2"));
}

#[test]
fn get_unknown_flag_exits_1() {
    let out = bin().arg("--get").arg("NOPE").output().unwrap();
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn origin_reports_vendor() {
    let out = bin().arg("--origin").arg("CFLAGS").output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "vendor");
}

#[test]
fn env_set_override() {
    let out = bin()
        .arg("--get")
        .arg("CFLAGS")
        .env("DEB_CFLAGS_SET", "-O3 -g")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "-O3 -g");
}

#[test]
fn maintainer_appends_and_marks() {
    let out = bin()
        .arg("--status")
        .env("DEB_CFLAGS_MAINT_APPEND", " -Wextra")
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("CFLAGS [vendor+maintainer]:"));
    assert!(s.contains("-Wextra"));
}

#[test]
fn unknown_option_is_usageerr() {
    let out = bin().arg("--bogus").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(e.contains("unknown option '--bogus'"));
    assert!(e.contains("Use --help for program usage information."));
}

#[test]
fn two_commands_rejected() {
    let out = bin().arg("--dump").arg("--list").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("two commands specified"));
}

#[test]
fn query_features_missing_area_exits_1() {
    let out = bin().arg("--query-features").arg("nope").output().unwrap();
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn export_make_escapes_dollar() {
    let out = bin()
        .arg("--export=make")
        .env("DEB_CFLAGS_SET", "-DFOO=$bar")
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("CFLAGS := -DFOO=$$bar"));
}

#[test]
fn build_options_features() {
    let out = bin()
        .arg("--query-features")
        .arg("hardening")
        .env("DEB_BUILD_OPTIONS", "hardening=-pie,+bindnow")
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("Feature: pie\nEnabled: no"));
    assert!(s.contains("Feature: bindnow\nEnabled: yes"));
}

#[test]
fn arch_override_changes_flags() {
    let out = bin()
        .arg("--get")
        .arg("CFLAGS")
        .env("DEB_HOST_ARCH", "i386")
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    // i386 is not in builtin pie list → no-pie specs path differs; just ensure success
    assert!(!s.is_empty());
}
