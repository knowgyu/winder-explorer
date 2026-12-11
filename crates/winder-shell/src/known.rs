//! check:worker-module
//! 알려진 폴더 · 드라이브 목록 (U12 빠른 이동 후보 FR-47, U14 사이드바 고정 영역 FR-55).
//!
//! 알려진 폴더 6개 (바탕 화면 · 다운로드 · 문서 · 사진 · 음악 · 동영상) 의 경로 · 셸 표시 이름 · 위치 (PIDL),
//! 연결된 드라이브 뿌리 (`C:\` …). 셸 이름 · 경로 해석이라 작업 스레드에서 부른다.

use winder_core::task::Location;
use windows::Win32::Storage::FileSystem::GetLogicalDrives;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Videos, KF_FLAG_DEFAULT, SHGetKnownFolderPath, SIGDN_NORMALDISPLAY,
};
use windows::core::GUID;

use crate::pidl::Pidl;

/// 알려진 폴더 1개.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownFolder {
    /// 파일 시스템 경로.
    pub path: String,
    /// 셸 표시 이름 (지역화된 이름, 예: "다운로드").
    pub name: String,
    /// 위치 (PIDL).
    pub location: Location,
}

/// 사이드바 · 빠른 이동 순서 (탐색기 고정 기본값 순서).
const KNOWN: [GUID; 6] = [
    FOLDERID_Desktop,
    FOLDERID_Downloads,
    FOLDERID_Documents,
    FOLDERID_Pictures,
    FOLDERID_Music,
    FOLDERID_Videos,
];

/// 알려진 폴더 6개 (찾지 못한 폴더는 빠짐).
pub fn known_folders() -> Vec<KnownFolder> {
    KNOWN
        .iter()
        .filter_map(|id| {
            // SAFETY: GUID 주소는 호출 동안 유효, 기본 플래그, 현재 사용자. 결과 문자열은 아래에서 복사 후 해제.
            let raw = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
            // SAFETY: SHGetKnownFolderPath 가 돌려준 NUL 끝 문자열.
            let path = unsafe { raw.to_string() }.ok();
            // SAFETY: SHGetKnownFolderPath 결과는 CoTaskMemFree 로 해제한다.
            unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(raw.0.cast())) };
            let path = path?;
            let pidl = Pidl::known_folder(id).ok()?;
            let name = pidl
                .name(SIGDN_NORMALDISPLAY)
                .unwrap_or_else(|_| winder_core::jump::leaf_name(&path).to_owned());
            let mut location = pidl.to_location();
            if let Location::Item { name: n, .. } = &mut location {
                n.clone_from(&name);
            }
            Some(KnownFolder {
                path,
                name,
                location,
            })
        })
        .collect()
}

/// 연결된 드라이브 뿌리 (`C:\` …, 문자 순).
pub fn drive_roots() -> Vec<String> {
    // SAFETY: 인수 없는 조회.
    let present = unsafe { GetLogicalDrives() };
    (0u8..26)
        .filter(|n| present & (1 << n) != 0)
        .map(|n| format!("{}:\\", char::from(b'A' + n)))
        .collect()
}
