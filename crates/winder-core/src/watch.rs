//! 위치 감시 판정 (LC-19 LocationWatcher 순수 부분, BR-N-16 · 48).
//!
//! 셸 변경 알림 등록 · 수신 · 500ms 묶음은 화면 계층 (창당 1개), 존재 확인은 작업 스레드가 한다. 여기는
//! 알림이 pane 위치에 닿는지 (PIDL 앞부분 판정) 와 이름 변경 뒤 새 위치 계산만 한다. 삭제 · 제거 계열은
//! 바로 결론 내리지 않고 확인 작업 (`LocationVanished` → 존재하는 상위 찾기) 으로 넘긴다.

use crate::path::fold_case;
use crate::task::ItemId;

/// 휴지통 CLSID (휴지통 가상 폴더 파싱 이름 `::{...}`).
pub const RECYCLE_BIN_CLSID: &str = "{645FF040-5081-101B-9F08-00AA002F954E}";

/// 드라이브마다 휴지통 실제 폴더 이름 (`C:\$Recycle.Bin\...`).
pub const RECYCLE_BIN_FOLDER: &str = "$Recycle.Bin";

/// 폴더 수준 셸 변경 알림 (LC-19). 항목 = 알림이 알려 준 절대 PIDL (잠금 구간 안에서 복사한 바이트).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeEvent {
    /// 폴더 삭제.
    FolderDeleted(ItemId),
    /// 폴더 이름 변경 (이동 포함): 옛 위치 → 새 위치.
    FolderRenamed {
        /// 옛 위치.
        from: ItemId,
        /// 새 위치.
        to: ItemId,
    },
    /// 드라이브 제거.
    DriveRemoved(ItemId),
    /// 미디어 제거.
    MediaRemoved(ItemId),
    /// 서버 연결 끊김.
    ServerDisconnected(ItemId),
    /// 폴더 안 항목 추가 · 삭제 · 이름 변경 · 폴더 전체 갱신 (U4 칼럼뷰 열 감시, BR-C-48, LC-36). 항목 = 바뀐
    /// 내용을 가진 폴더. 위치 자체의 변화가 아니므로 [`location_change`] 는 `None` (열 다시 열거 =
    /// `Command::ColumnChanged`).
    ContentsChanged(ItemId),
}

impl ChangeEvent {
    /// 알림이 가리키는 (옛) 위치.
    pub fn item(&self) -> &ItemId {
        match self {
            ChangeEvent::FolderDeleted(id)
            | ChangeEvent::DriveRemoved(id)
            | ChangeEvent::MediaRemoved(id)
            | ChangeEvent::ServerDisconnected(id)
            | ChangeEvent::ContentsChanged(id) => id,
            ChangeEvent::FolderRenamed { from, .. } => from,
        }
    }
}

/// 알림 판정 결과 (pane 마다).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocationChange {
    /// 위치 (또는 상위) 가 사라졌을 수 있음 → `LocationVanished` (확인 작업, BR-N-48).
    Vanished,
    /// 위치 (또는 상위) 이름이 바뀜 → `LocationRenamed` (새 위치, 기록 교체, BR-N-16).
    Renamed(ItemId),
}

/// 알림이 `location` 에 닿는지: 알림 위치가 `location` 자신이거나 그 상위 (구간 단위 앞부분) 인지.
pub fn affects(location: &ItemId, event: &ChangeEvent) -> bool {
    location.starts_with(event.item())
}

/// 이름 변경 뒤 새 위치 (BR-N-16): `location` 이 `from` 아래 (또는 자신) 면 `from` 부분을 `to` 로 바꾼 PIDL.
/// 닿지 않거나 모양이 틀리면 `None`.
pub fn renamed_location(location: &ItemId, from: &ItemId, to: &ItemId) -> Option<ItemId> {
    if !location.starts_with(from) {
        return None;
    }
    let location_segments = location.segments()?;
    let from_depth = from.depth()?;
    let to_segments = to.segments()?;
    ItemId::from_segments(
        to_segments
            .into_iter()
            .chain(location_segments.into_iter().skip(from_depth)),
    )
}

/// pane 위치에 대한 알림 판정 (LC-19). 이름 변경의 새 위치가 휴지통 안이면 (`in_recycle_bin`, 화면 계층이
/// 새 위치 파싱 이름으로 [`is_recycle_bin_path`] 등을 써서 판정) 삭제로 본다.
pub fn location_change(
    location: &ItemId,
    event: &ChangeEvent,
    in_recycle_bin: impl Fn(&ItemId) -> bool,
) -> Option<LocationChange> {
    if !affects(location, event) {
        return None;
    }
    match event {
        ChangeEvent::ContentsChanged(_) => None,
        ChangeEvent::FolderRenamed { from, to } => {
            if in_recycle_bin(to) {
                return Some(LocationChange::Vanished);
            }
            Some(
                renamed_location(location, from, to)
                    .map_or(LocationChange::Vanished, LocationChange::Renamed),
            )
        }
        _ => Some(LocationChange::Vanished),
    }
}

/// 파싱 이름이 휴지통 안인지: 휴지통 가상 폴더 (`::{645FF040-...}`) 아래, 또는 드라이브 루트의
/// `$Recycle.Bin` 폴더 아래 (대소문자 무시).
pub fn is_recycle_bin_path(parsing_name: &str) -> bool {
    let folded = fold_case(parsing_name);
    if folded.starts_with(&format!("::{}", fold_case(RECYCLE_BIN_CLSID))) {
        return true;
    }
    let bytes = parsing_name.as_bytes();
    let has_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    if !has_drive {
        return false;
    }
    let first = folded[3..].split(['\\', '/']).next().unwrap_or("");
    first == fold_case(RECYCLE_BIN_FOLDER)
}
