//! 휴지통 삭제 기록 · 복원 대상 선택 · 복원 결과 (C-13, LC-13, BR-F-50 ~ BR-F-53, 리뷰 H6 · H7).
//!
//! 삭제 (`IFileOperation` + `FOFX_RECYCLEONDELETE` + `FOF_ALLOWUNDO` + `FOFX_ADDUNDORECORD`) 와
//! 복원 (휴지통 폴더 열거 + `undelete`) 실행은 `winder-shell` 이 파일 조작 스레드에서 맡고, 여기는
//! 기록 모양 · 복원 대상 선택 · 결과 문구만 둔다.

use crate::fileop::FileOpKind;
use crate::path::paths_equal;
use crate::strings::{StrKey, text, text_with};
use crate::task::ItemId;

/// 대체 규칙의 삭제 시각 허용 오차 (BR-F-51): 작업 시작 시각 - 2초 이후에 지운 항목만.
pub const RESTORE_TOLERANCE_MS: u64 = 2000;

/// 휴지통에서 찾지 못했을 때 안내 (BR-F-52). 문구 = [`StrKey::RestoreNotFound`].
pub const RESTORE_NOT_FOUND_MESSAGE: &str = text(StrKey::RestoreNotFound);

/// 휴지통으로 보낸 항목 1개.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecycledItem {
    /// 지우기 전 항목.
    pub original: ItemId,
    /// 지우기 전 파일 시스템 경로.
    pub original_path: String,
    /// `PostDeleteItem` 이 알려준 휴지통 안 물리 파일 (`$R...`) 의 파일 시스템 경로.
    /// 휴지통 목록 항목이 아님 (S5). 모르면 `None` (대체 규칙으로만 찾음).
    pub bin_item: Option<String>,
}

/// 휴지통 삭제 1회 기록 (BR-F-50, 리뷰 H6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecycledRecord {
    /// 실제로 휴지통으로 간 항목.
    pub items: Vec<RecycledItem>,
    /// 삭제 작업 시작 직전 시각 (UTC, UNIX epoch 밀리초).
    pub started_at_ms: u64,
}

impl RecycledRecord {
    /// 항목이 없는지.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// 끝난 파일 조작 (U1 = 휴지통 삭제, U3 = 그 밖 Winder 조작).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompletedOp {
    /// 휴지통 삭제 (기록은 BR-F-50 ~ 53).
    Recycled(RecycledRecord),
    /// 휴지통 삭제 밖 조작 (복사 · 이동 · 영구 삭제 · 이름 바꾸기 · 새 폴더 · 붙여넣기, BR-O-35 · 36).
    Done {
        /// 조작 종류.
        kind: FileOpKind,
        /// 새로 생긴 · 이름이 바뀐 항목 (셸 파일 조작 진행 알림). 셸 위임 붙여넣기 = 빈 목록.
        created: Vec<ItemId>,
        /// 취소 · 건너뛰기가 있었는지 (`GetAnyOperationsAborted`).
        aborted: bool,
    },
}

/// 휴지통 폴더 (`FOLDERID_RecycleBinFolder`) 열거 결과 1개 (휴지통 목록 항목).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinEntry {
    /// 이 항목의 파일 시스템 경로 (`$R...`). 모르면 `None`.
    pub fs_path: Option<String>,
    /// 원래 경로 (원래 위치 + 이름).
    pub original_path: String,
    /// 삭제 시각 (UTC, UNIX epoch 밀리초).
    pub deleted_at_ms: u64,
}

/// 기록 항목별 복원 대상.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestorePick {
    /// `entries` 의 이 순번 항목에 `undelete` 실행.
    Found(usize),
    /// 찾지 못함 (BR-F-52).
    NotFound,
}

/// 복원 대상 선택 (BR-F-51 · 52). 결과는 `record.items` 와 같은 순서, 한 목록 항목은 한 번만 고른다.
///
/// 1. 파일 시스템 경로가 기록된 `$R` 경로와 같은 목록 항목
/// 2. 1 이 없을 때만: 원래 경로가 같고 삭제 시각 >= 시작 시각 - 2초 인 항목 중 가장 이른 것
///    (나중에 같은 경로를 다시 지운 항목을 고르지 않음, 리뷰 H6)
pub fn pick_restore(record: &RecycledRecord, entries: &[BinEntry]) -> Vec<RestorePick> {
    let mut used = vec![false; entries.len()];
    let mut picks = vec![RestorePick::NotFound; record.items.len()];
    for (pick, item) in picks.iter_mut().zip(&record.items) {
        let Some(bin_item) = &item.bin_item else {
            continue;
        };
        let exact = (0..entries.len()).find(|&i| {
            !used[i]
                && entries[i]
                    .fs_path
                    .as_deref()
                    .is_some_and(|p| paths_equal(p, bin_item))
        });
        if let Some(i) = exact {
            used[i] = true;
            *pick = RestorePick::Found(i);
        }
    }
    let floor = record.started_at_ms.saturating_sub(RESTORE_TOLERANCE_MS);
    for (pick, item) in picks.iter_mut().zip(&record.items) {
        if *pick != RestorePick::NotFound {
            continue;
        }
        let earliest = entries
            .iter()
            .enumerate()
            .filter(|(i, entry)| {
                !used[*i]
                    && entry.deleted_at_ms >= floor
                    && paths_equal(&entry.original_path, &item.original_path)
            })
            .min_by_key(|(i, entry)| (entry.deleted_at_ms, *i))
            .map(|(i, _)| i);
        if let Some(i) = earliest {
            used[i] = true;
            *pick = RestorePick::Found(i);
        }
    }
    picks
}

/// 항목별 복원 결과.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemRestore {
    /// 원래 위치로 복원됨.
    Restored,
    /// 휴지통에서 찾지 못함 (BR-F-52, 다시 시도해도 소용없음).
    NotFound,
    /// `undelete` 실패 (다시 시도 가능). 값 = 오류 요약.
    Failed(String),
}

/// 휴지통 복원 결과 (`TaskOutcome::Restored`). `results` 는 `record.items` 와 같은 순서.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreReport {
    /// 복원을 시도한 기록.
    pub record: RecycledRecord,
    /// 항목별 결과 (모자라면 실패로 본다).
    pub results: Vec<ItemRestore>,
}

impl RestoreReport {
    /// 전체 항목 수.
    pub fn total(&self) -> usize {
        self.record.items.len()
    }

    /// 복원된 항목 수.
    pub fn restored(&self) -> usize {
        self.results
            .iter()
            .take(self.total())
            .filter(|r| **r == ItemRestore::Restored)
            .count()
    }

    /// 다시 시도할 기록 (실패한 항목만, 없으면 `None`). 찾지 못한 항목은 빼고, 실패한 항목은 남겨
    /// 다시 복원할 수 있게 한다 (리뷰 H7).
    pub fn remaining(&self) -> Option<RecycledRecord> {
        let items: Vec<RecycledItem> = self
            .record
            .items
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                !matches!(
                    self.results.get(*i),
                    Some(ItemRestore::Restored | ItemRestore::NotFound)
                )
            })
            .map(|(_, item)| item.clone())
            .collect();
        (!items.is_empty()).then_some(RecycledRecord {
            items,
            started_at_ms: self.record.started_at_ms,
        })
    }

    /// 결과 안내 (BR-F-51 · 52): 모두 복원 / 모두 찾지 못함 / `n개 중 m개 복원`.
    pub fn message(&self) -> String {
        let total = self.total();
        let restored = self.restored();
        let all_not_found =
            total > 0 && (0..total).all(|i| self.results.get(i) == Some(&ItemRestore::NotFound));
        if total > 0 && restored == total {
            text_with(StrKey::RestoredAll, &[&total.to_string()])
        } else if all_not_found {
            RESTORE_NOT_FOUND_MESSAGE.to_owned()
        } else {
            text_with(
                StrKey::RestoredSome,
                &[&total.to_string(), &restored.to_string()],
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str, bin: Option<&str>) -> RecycledItem {
        RecycledItem {
            original: ItemId::new(path.as_bytes().to_vec()),
            original_path: path.to_owned(),
            bin_item: bin.map(str::to_owned),
        }
    }

    fn entry(fs_path: &str, original: &str, at: u64) -> BinEntry {
        BinEntry {
            fs_path: Some(fs_path.to_owned()),
            original_path: original.to_owned(),
            deleted_at_ms: at,
        }
    }

    #[test]
    fn exact_bin_path_wins_even_when_the_same_path_was_deleted_again() {
        let record = RecycledRecord {
            items: vec![item(r"C:\t\a.txt", Some(r"C:\$Recycle.Bin\S-1\$RAAA.txt"))],
            started_at_ms: 10_000,
        };
        let entries = [
            entry(r"C:\$Recycle.Bin\S-1\$RBBB.txt", r"C:\t\a.txt", 20_000),
            entry(r"c:\$recycle.bin\s-1\$raaa.txt", r"C:\t\a.txt", 10_100),
        ];
        assert_eq!(pick_restore(&record, &entries), vec![RestorePick::Found(1)]);
    }

    #[test]
    fn fallback_picks_the_earliest_after_the_tolerance() {
        let record = RecycledRecord {
            items: vec![
                item(r"C:\t\a.txt", None),
                item(r"C:\t\b.txt", Some(r"C:\gone")),
            ],
            started_at_ms: 10_000,
        };
        let entries = [
            entry(r"C:\$R1", r"C:\t\a.txt", 7_999),
            entry(r"C:\$R2", r"C:\t\a.txt", 30_000),
            entry(r"C:\$R3", r"C:\t\A.TXT", 8_000),
        ];
        assert_eq!(
            pick_restore(&record, &entries),
            vec![RestorePick::Found(2), RestorePick::NotFound]
        );
    }

    #[test]
    fn report_messages_and_retry_record() {
        let record = RecycledRecord {
            items: vec![item("a", None), item("b", None), item("c", None)],
            started_at_ms: 1,
        };
        let report = |results: Vec<ItemRestore>| RestoreReport {
            record: record.clone(),
            results,
        };
        let all = report(vec![ItemRestore::Restored; 3]);
        assert_eq!(all.message(), "3개 항목을 복원했어요");
        assert_eq!(all.remaining(), None);
        let none = report(vec![ItemRestore::NotFound; 3]);
        assert_eq!(none.message(), RESTORE_NOT_FOUND_MESSAGE);
        assert_eq!(none.remaining(), None);
        let partial = report(vec![
            ItemRestore::Restored,
            ItemRestore::Failed("x".to_owned()),
            ItemRestore::NotFound,
        ]);
        assert_eq!(partial.message(), "3개 중 1개를 복원했어요");
        let remaining = partial.remaining().unwrap();
        assert_eq!(remaining.items, vec![item("b", None)]);
        let short = report(vec![ItemRestore::Restored]);
        assert_eq!(short.remaining().unwrap().items.len(), 2);
    }
}
