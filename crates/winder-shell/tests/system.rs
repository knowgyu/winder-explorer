//! 시스템 조회 시험 (M14 보강 + U2 N14, NFR-04 · NFR-12, BR-F-02 · 22 · 60 ~ 62, BR-N-54 · 62, LC-22):
//! 읽기 전용 조회만 한다 (새 창 실행은 하지 않고 인수 따옴표 규칙만).

use std::time::Duration;

use winder_core::error::ErrorKind;
use winder_shell::shell_tasks::{DriveType, drive_types};
use winder_shell::task::{CancelToken, TaskContext};
use winder_shell::{metrics, system, theme};
use windows::Win32::Storage::FileSystem::GetLogicalDrives;

#[test]
fn drive_type_table_marks_the_system_drive_local_and_missing_letters_unknown() {
    let cancel = CancelToken::new();
    let emit = |_| {};
    let ctx = TaskContext::new(&cancel, &emit);
    let table = drive_types(&ctx).unwrap();
    let system_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_owned());
    let letter = system_drive.as_bytes()[0].to_ascii_uppercase();
    assert_eq!(
        table[usize::from(letter - b'A')],
        DriveType::Local,
        "{system_drive}"
    );
    // SAFETY: 인수 없는 조회 함수.
    let present = unsafe { GetLogicalDrives() };
    if let Some(index) = (0..26usize).find(|i| present & (1 << i) == 0) {
        assert_eq!(table[index], DriveType::Unknown, "없는 문자 = 모름");
    }
    cancel.cancel();
    assert_eq!(drive_types(&ctx).unwrap_err().kind, ErrorKind::Cancelled);
}

#[test]
fn new_window_arguments_are_quoted_as_one_argument() {
    let cases = [
        (r"C:\Users\a b", r#""C:\Users\a b""#),
        (r"C:\", r#""C:\\""#),
        (r"\\server\share\", r#""\\server\share\\""#),
        (r"C:\x\a.zip\하위", r#""C:\x\a.zip\하위""#),
        (
            "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
            r#""::{20D04FE0-3AEA-1069-A2D8-08002B30309D}""#,
        ),
        (r#"a"b"#, r#""a\"b""#),
        (r#"a\"b"#, r#""a\\\"b""#),
        ("", r#""""#),
    ];
    for (arg, quoted) in cases {
        assert_eq!(system::quote_arg(arg), quoted, "{arg}");
    }
}

#[test]
fn os_version_and_paths() {
    let os = system::os_info().unwrap();
    assert_eq!(os.major, 10, "Windows 10 · 11 의 주 버전");
    assert!(winder_core::os::is_supported_build(os.build), "{os:?}");
    assert_eq!(system::os_build().unwrap(), os.build);
    let local = system::local_app_data().unwrap();
    assert!(local.is_dir(), "{}", local.display());
    assert_eq!(system::app_data_dir().unwrap(), local.join("Winder"));
    assert!(system::log_dir().unwrap().ends_with(r"Winder\logs"));
    assert!(
        system::verification_log_path()
            .unwrap()
            .ends_with(r"verify\verification-log.md")
    );
    let exe = system::exe_path().unwrap();
    assert!(exe.is_file(), "{}", exe.display());
    assert_eq!(exe, std::env::current_exe().unwrap());
    assert!(system::now_ms() > 1_767_225_600_000, "2026-01-01 이후");
    assert_ne!(system::current_thread_id(), 0);
}

#[test]
fn memory_and_process_age() {
    let memory = metrics::memory_usage().unwrap();
    assert!(memory.private_working_set > 0);
    assert!(memory.private_usage > 0);
    assert!(memory.private_working_set_mb() < 1024.0);
    let age = metrics::since_process_start().unwrap();
    assert!(
        age > Duration::ZERO && age < Duration::from_secs(3600),
        "{age:?}"
    );
}

#[test]
fn theme_detection_reads_without_changing_anything() {
    let current = theme::current_theme();
    assert_eq!(current.high_contrast, theme::is_high_contrast());
    assert_eq!(current.accent_on_title_bar, theme::accent_on_title_bar());
    if let Some(accent) = theme::accent_color() {
        assert_eq!(current.accent, accent);
    }
    let colors = theme::system_colors();
    let palette = winder_core::theme::palette(&current, Some(&colors));
    if current.high_contrast {
        assert_eq!(palette.background, colors.window);
    } else {
        assert_eq!(palette.selection, current.accent);
    }
}
