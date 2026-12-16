//! 자동 업데이트 실제 통신 시험 (U20). 인터넷 · 공개 저장소가 필요해 기본은 건너뜀:
//! `cargo test -p winder-shell --test updater_net -- --ignored`

use winder_shell::updater;

#[test]
#[ignore = "needs the internet and the public GitHub repository"]
fn reads_the_latest_tag_from_the_release_redirect() {
    let version = updater::latest_version_by_redirect().expect("redirect");
    assert!(version >= winder_core::update::Version::parse("0.4.2").unwrap());
}

#[test]
#[ignore = "needs the internet and the public GitHub repository"]
fn finds_and_stages_the_latest_release_from_github() {
    let staged = updater::check_and_stage("0.0.1").expect("check");
    let version = staged.expect("a release newer than 0.0.1");
    assert!(winder_core::update::Version::parse(&version).is_some());
    // 받아 둔 시험 파일 정리 (실제 업데이트 폴더).
    let dir = updater::update_dir().expect("dir");
    for entry in std::fs::read_dir(&dir).expect("read") {
        let _ = std::fs::remove_file(entry.expect("entry").path());
    }
}
