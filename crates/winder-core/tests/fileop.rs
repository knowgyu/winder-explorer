//! 파일 조작 순수 판정 예시 테스트 (U3 계획 Step O4). 대상: AC-04-3 · AC-04-5 · AC-05-1 · AC-05-2 · AC-06-2,
//! BR-O-05 ~ 07 (플래그 표 전수), BR-O-16 (`check_name` 사례), BR-O-42 (`command_states` 표), BR-O-32 · LC-28
//! (`drop_allowed`: UNC · 원격 · 모름 · 표 없음 = 거짓), BR-O-31 · 결함 D-2 (`drop_request`: 드롭 놓기 →
//! Winder 복사 · 이동 요청), BR-O-35 (시작 전 실패 판정).

use winder_core::AppError;
use winder_core::address::{DriveKind, DriveKinds};
use winder_core::fileop::{
    ClipboardState, CommandStates, DeleteConfirm, DropEffect, FORBIDDEN_NAME_CHARS, FileOpKind,
    FolderCaps, NameCheck, OP_CONCURRENCY_WARN, OpFlags, OpOrigin, Surface, check_name,
    command_states, drop_allowed, drop_request, flags_for, is_not_started, not_started,
};
use winder_core::task::{ItemId, Location, PaneId};

/// 모든 조작 종류 (이름 바꾸기 = 대표 이름 1개).
fn all_kinds() -> Vec<FileOpKind> {
    vec![
        FileOpKind::Copy,
        FileOpKind::Move,
        FileOpKind::Recycle,
        FileOpKind::DeletePermanent,
        FileOpKind::Rename {
            new_name: "보고서.txt".to_owned(),
        },
        FileOpKind::NewFolder,
        FileOpKind::Paste { sequence: 0 },
    ]
}

const CONFIRM_ON: DeleteConfirm = DeleteConfirm {
    confirm_recycle: true,
};
const CONFIRM_OFF: DeleteConfirm = DeleteConfirm {
    confirm_recycle: false,
};

/// 실행 취소 합류 (`FOF_ALLOWUNDO` + `FOFX_ADDUNDORECORD`) 만 켠 플래그.
fn undo_only() -> OpFlags {
    OpFlags {
        allow_undo: true,
        add_undo_record: true,
        ..OpFlags::default()
    }
}

// ---------- flags_for (BR-O-05 ~ 07, AC-04-5 · AC-05-1 · AC-05-2) ----------

/// BR-O-05 표 전수: 조작 종류 x 휴지통 확인 설정 (켜짐 · 꺼짐).
#[test]
fn flags_follow_the_table_for_every_kind_and_confirm_setting() {
    for confirm in [CONFIRM_ON, CONFIRM_OFF] {
        for kind in all_kinds() {
            let expected = match kind {
                FileOpKind::Copy
                | FileOpKind::Move
                | FileOpKind::Rename { .. }
                | FileOpKind::Paste { .. } => undo_only(),
                FileOpKind::Recycle => OpFlags {
                    recycle: true,
                    // BR-O-11 · AC-05-1: Windows 설정이 "확인 안 함" 일 때만 확인 생략.
                    no_confirmation: !confirm.confirm_recycle,
                    want_nuke_warning: true,
                    ..undo_only()
                },
                // BR-O-12 · AC-05-2: 영구 삭제 = 실행 취소 기록 없음 · 항상 확인.
                FileOpKind::DeletePermanent => OpFlags::default(),
                FileOpKind::NewFolder => OpFlags {
                    rename_on_collision: true,
                    ..undo_only()
                },
            };
            assert_eq!(flags_for(&kind, confirm), expected, "{kind:?} {confirm:?}");
        }
    }
}

/// BR-O-07 · AC-04-3: 충돌 시 자동 이름 변경은 새 폴더만 (그 밖 = Windows 충돌 대화상자), 확인 생략은 휴지통
/// 삭제 · 확인 꺼짐일 때만 (영구 삭제는 설정과 상관없이 확인).
#[test]
fn forbidden_flags_appear_only_where_the_table_allows() {
    for confirm in [CONFIRM_ON, CONFIRM_OFF] {
        for kind in all_kinds() {
            let flags = flags_for(&kind, confirm);
            assert_eq!(
                flags.rename_on_collision,
                kind == FileOpKind::NewFolder,
                "{kind:?}"
            );
            assert_eq!(
                flags.no_confirmation,
                kind == FileOpKind::Recycle && !confirm.confirm_recycle,
                "{kind:?} {confirm:?}"
            );
            assert_eq!(flags.recycle, kind == FileOpKind::Recycle, "{kind:?}");
            assert_eq!(flags.want_nuke_warning, kind == FileOpKind::Recycle);
            let undo = kind != FileOpKind::DeletePermanent;
            assert_eq!((flags.allow_undo, flags.add_undo_record), (undo, undo));
        }
    }
    // Windows 11 기본 (확인 꺼짐) = 기본값.
    assert_eq!(DeleteConfirm::default(), CONFIRM_OFF);
}

/// 로그용 조작 이름 (NFR-10): 종류마다 다르고 이름 바꾸기는 새 이름과 상관없음.
#[test]
fn kind_names_are_distinct() {
    let names: Vec<&str> = all_kinds().iter().map(FileOpKind::name).collect();
    let mut unique = names.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), names.len(), "{names:?}");
    let other = FileOpKind::Rename {
        new_name: String::new(),
    };
    assert_eq!(other.name(), "rename");
    assert_eq!(OP_CONCURRENCY_WARN, 8);
}

// ---------- check_name (BR-O-16, AC-06-2) ----------

/// BR-O-16: 앞뒤 공백 제거 → 빈 이름 = `Empty`, 금지 · 제어 문자 = `Forbidden(처음 나온 문자)`, 그 밖 = `Ok`.
#[test]
fn check_name_cases() {
    let ok = |s: &str| NameCheck::Ok(s.to_owned());
    for (input, expected) in [
        ("보고서.txt", ok("보고서.txt")),
        ("  새 폴더  ", ok("새 폴더")),
        ("a b", ok("a b")),
        // 끝 마침표 · 예약 이름 · 마침표만 = Windows 가 조작 때 판정 (여기서는 통과).
        ("이름.", ok("이름.")),
        ("CON", ok("CON")),
        ("..", ok("..")),
        ("\u{3000}전각 공백\u{3000}", ok("전각 공백")),
        ("", NameCheck::Empty),
        ("   ", NameCheck::Empty),
        ("\u{3000}", NameCheck::Empty),
        ("a/b", NameCheck::Forbidden('/')),
        (r"a\b", NameCheck::Forbidden('\\')),
        ("<a>", NameCheck::Forbidden('<')),
        ("a?*b", NameCheck::Forbidden('?')),
        ("파일:이름", NameCheck::Forbidden(':')),
        ("\"인용\"", NameCheck::Forbidden('"')),
        ("a|b", NameCheck::Forbidden('|')),
        // 제어 문자: 탭 · 줄바꿈은 앞뒤에 있어도 금지 (공백 제거보다 먼저 검사).
        ("\t이름", NameCheck::Forbidden('\t')),
        ("이름\n", NameCheck::Forbidden('\n')),
        ("a\u{7f}b", NameCheck::Forbidden('\u{7f}')),
        ("   ?", NameCheck::Forbidden('?')),
    ] {
        assert_eq!(check_name(input), expected, "{input:?}");
    }
    for ch in FORBIDDEN_NAME_CHARS {
        assert_eq!(check_name(&format!("x{ch}y")), NameCheck::Forbidden(ch));
    }
    for code in (0u32..0x20).chain(0x7f..0xa0) {
        let ch = char::from_u32(code).unwrap();
        assert_eq!(
            check_name(&format!("x{ch}")),
            NameCheck::Forbidden(ch),
            "{code:#x}"
        );
    }
}

// ---------- command_states (BR-O-42, AC-06-3) ----------

/// BR-O-42 표: 선택 수 (0 · 1 · 여러 개) x 클립보드 (있음 · 없음) x 폴더 능력 4가지 전수.
#[test]
fn command_states_follow_the_table() {
    for count in [0usize, 1, 5] {
        for has_files in [false, true] {
            for (file_system, accepts_paste) in
                [(false, false), (false, true), (true, false), (true, true)]
            {
                let caps = FolderCaps {
                    file_system,
                    accepts_paste,
                };
                let selected = count > 0;
                assert_eq!(
                    command_states(
                        count,
                        ClipboardState {
                            has_files,
                            sequence: 0
                        },
                        caps
                    ),
                    CommandStates {
                        new_folder: file_system,
                        cut: selected,
                        copy: selected,
                        paste: has_files && accepts_paste,
                        rename: selected,
                        delete: selected,
                        properties: true,
                    },
                    "{count} {has_files} {caps:?}"
                );
            }
        }
    }
}

/// BR-O-10 · 17 · AC-06-3: 능력을 모르는 폴더 (기본값 = 내 PC · 검색 결과 · 휴지통 · 조회 전) 는 새 폴더 ·
/// 붙여넣기 비활성, 속성은 항상.
#[test]
fn unknown_folder_caps_disable_new_folder_and_paste() {
    let states = command_states(
        0,
        ClipboardState {
            has_files: true,
            sequence: 0,
        },
        FolderCaps::default(),
    );
    assert!(!states.new_folder && !states.paste);
    assert!(states.properties);
}

// ---------- drop_allowed (BR-O-32, LC-28, NFR Design Q3-A) ----------

fn drive_table() -> DriveKinds {
    let mut drives = DriveKinds::new();
    drives.set('C', DriveKind::Local);
    drives.set('E', DriveKind::Removable);
    drives.set('N', DriveKind::Remote);
    drives.set('U', DriveKind::Unknown);
    drives
}

/// LC-28: 로컬 · 이동식 드라이브 경로만 허용. UNC · 원격 · 모름 · 표 없음 (조회 전) · 가상 폴더 = 거짓.
#[test]
fn drops_are_allowed_only_on_local_drives() {
    let drives = drive_table();
    for (path, allowed) in [
        (r"C:\", true),
        (r"C:\작업\폴더", true),
        (r"c:\lower", true),
        (r"E:\USB", true),
        (r"N:\share\folder", false),
        (r"U:\x", false),
        (r"D:\not-in-table", false),
        (r"\\server\share", false),
        (r"\\?\C:\long", false),
        ("//server/share", false),
        ("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", false),
        ("", false),
        ("C", false),
    ] {
        assert_eq!(drop_allowed(path, &drives), allowed, "{path:?}");
    }
    // 드라이브 종류 표를 아직 조회하지 않았으면 모두 거짓.
    assert!(!drop_allowed(r"C:\", &DriveKinds::new()));
}

// ---------- drop_request (BR-O-31 변경, 결함 D-2) ----------

/// 구간마다 바이트 1개인 절대 PIDL (`[cb=4, 0, 이름, 0]` 구간 + 끝 표시).
fn pidl(names: &[u8]) -> ItemId {
    let segments: Vec<[u8; 4]> = names.iter().map(|&n| [4, 0, n, 0]).collect();
    ItemId::from_segments(segments.iter().map(|s| &s[..])).expect("PIDL")
}

fn crumb_origin() -> OpOrigin {
    OpOrigin {
        pane: PaneId(1),
        surface: Surface::Breadcrumb,
    }
}

/// D-2: 복사 · 이동 놓기 = Winder 복사 · 이동 조작 (대상 = 놓은 구간 폴더, 항목 = 데이터 객체 항목 그대로).
#[test]
fn a_copy_or_move_drop_becomes_a_winder_operation() {
    let folder = pidl(b"cd");
    let items = vec![pidl(b"xa"), pidl(b"xb")];
    for (effect, kind) in [
        (DropEffect::Copy, FileOpKind::Copy),
        (DropEffect::Move, FileOpKind::Move),
    ] {
        let request = drop_request(crumb_origin(), &folder, items.clone(), effect).expect("요청");
        assert_eq!(request.kind, kind);
        assert_eq!(request.items, items);
        assert_eq!(request.origin, crumb_origin());
        match request.target {
            Some(Location::Item { id, .. }) => assert_eq!(id, folder),
            other => panic!("대상 = 놓은 폴더: {other:?}"),
        }
    }
    let desktop = drop_request(crumb_origin(), &ItemId::desktop(), items, DropEffect::Copy)
        .expect("바탕 화면");
    assert!(desktop.target.is_some_and(|t| t.is_desktop()));
}

/// D-2: 바로 가기 · 효과 없음 · 항목 없음 · 폴더 자신 · 같은 폴더 안 이동 = Winder 조작 없음 (셸 위임).
#[test]
fn other_drops_stay_with_the_shell() {
    let folder = pidl(b"cd");
    let outside = vec![pidl(b"xa")];
    for effect in [DropEffect::Link, DropEffect::None] {
        assert_eq!(
            drop_request(crumb_origin(), &folder, outside.clone(), effect),
            None,
            "{effect:?}"
        );
    }
    assert_eq!(
        drop_request(crumb_origin(), &folder, Vec::new(), DropEffect::Copy),
        None
    );
    assert_eq!(
        drop_request(
            crumb_origin(),
            &folder,
            vec![folder.clone()],
            DropEffect::Copy
        ),
        None,
        "폴더를 자기 자신에 놓음"
    );
    let inside = vec![pidl(b"cde"), pidl(b"cdf")];
    assert_eq!(
        drop_request(crumb_origin(), &folder, inside.clone(), DropEffect::Move),
        None,
        "이미 그 폴더 안 = 이동할 것 없음"
    );
    // 같은 폴더 안 복사는 Windows 가 사본 이름을 만든다 (조작 그대로).
    assert!(drop_request(crumb_origin(), &folder, inside.clone(), DropEffect::Copy).is_some());
    // 일부만 그 폴더 안이면 이동 조작 (나머지는 Windows 가 처리).
    let mixed = vec![inside[0].clone(), pidl(b"xa")];
    assert!(drop_request(crumb_origin(), &folder, mixed, DropEffect::Move).is_some());
}

// ---------- 시작 전 실패 (BR-O-35) ----------

/// BR-O-35: 시작 전 실패 (`not_started` = 찾을 수 없음) 만 배너 대상, 그 밖 실패 · 취소 · 패닉은 아님.
#[test]
fn only_not_started_errors_are_reported() {
    assert!(is_not_started(&not_started("clipboard empty")));
    assert!(is_not_started(&AppError::not_found("source gone")));
    for error in [
        AppError::io("access denied"),
        AppError::cancelled(),
        AppError::unsupported("paste"),
    ] {
        assert!(!is_not_started(&error), "{error:?}");
    }
}
