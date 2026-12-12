//! 자동 업데이트 판단 시험 (U20, FR-63 ~ 66).

use winder_core::update::{
    CHECK_INTERVAL_SECS, Manifest, Pending, Version, check_due, is_newer, manifest_url,
};

const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn versions_parse_and_order() {
    let v = |s| Version::parse(s).unwrap();
    assert_eq!(v("0.4.1").to_string(), "0.4.1");
    assert_eq!(v(" v1.2.3 "), v("1.2.3"));
    assert!(v("0.10.0") > v("0.9.9"));
    assert!(v("1.0.0") > v("0.99.99"));
    for bad in [
        "",
        "1.2",
        "1.2.3.4",
        "1.x.3",
        "-1.2.3",
        "1..3",
        "v",
        "1.2.3-beta",
    ] {
        assert_eq!(Version::parse(bad), None, "{bad}");
    }
}

#[test]
fn newer_only_when_strictly_greater() {
    let v = Version::parse("0.4.1").unwrap();
    assert!(is_newer("0.4.0", v));
    assert!(!is_newer("0.4.1", v));
    assert!(!is_newer("0.5.0", v));
    assert!(!is_newer("unknown", v));
}

#[test]
fn manifest_round_trip_and_rejects_bad_values() {
    let text = format!(
        "# Winder\nversion=0.4.1\nfile=winder-v0.4.1-x64.exe\nsha256={}\nextra=1\n",
        HASH.to_uppercase()
    );
    let manifest = Manifest::parse(&text).unwrap();
    assert_eq!(manifest.sha256, HASH);
    assert_eq!(Manifest::parse(&manifest.to_text()), Some(manifest.clone()));
    assert_eq!(
        manifest.asset_url(),
        "https://github.com/knowgyu/winder-explorer/releases/download/v0.4.1/winder-v0.4.1-x64.exe"
    );
    assert!(manifest_url().ends_with("/releases/latest/download/winder-update.txt"));
    for file in ["..\\evil.exe", "a/b.exe", "setup.msi", ".exe", ""] {
        let bad = format!("version=0.4.1\nfile={file}\nsha256={HASH}\n");
        assert_eq!(Manifest::parse(&bad), None, "{file}");
    }
    let short = "version=0.4.1\nfile=w.exe\nsha256=abc\n";
    assert_eq!(Manifest::parse(short), None);
    assert_eq!(Manifest::parse("file=w.exe\n"), None);
}

#[test]
fn pending_keeps_the_exe_path() {
    let manifest = Manifest::parse(&format!("version=1.0.0\nfile=w.exe\nsha256={HASH}\n")).unwrap();
    let pending = Pending {
        manifest,
        exe: r"C:\Users\me\AppData\Local\Programs\Winder\winder.exe".to_owned(),
    };
    assert_eq!(Pending::parse(&pending.to_text()), Some(pending.clone()));
    assert_eq!(Pending::parse(&pending.manifest.to_text()), None);
}

#[test]
fn check_is_due_once_a_day() {
    assert!(check_due(None, 100));
    assert!(!check_due(Some(100), 100 + CHECK_INTERVAL_SECS - 1));
    assert!(check_due(Some(100), 100 + CHECK_INTERVAL_SECS));
    assert!(check_due(Some(500), 100), "clock went back");
}
