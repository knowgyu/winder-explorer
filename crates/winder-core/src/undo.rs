//! 실행 취소 · 다시 실행 경로 (C-09 UndoJournal 재정의, U3 BR-O-19 ~ 22, LC-31).
//!
//! 앱 자체 기록 · 역조작 계산은 없다 (FR-03): Winder 조작은 셸 실행 취소 기록에 합류하고 (BR-O-05), 여기는
//! 포커스 영역별로 셸 실행 취소를 어디로 보낼지만 정한다.

use crate::keymap::KeyContext;
use crate::task::PaneId;

/// 실행 취소 · 다시 실행.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UndoAction {
    /// 실행 취소 (Ctrl+Z).
    Undo,
    /// 다시 실행 (Ctrl+Y).
    Redo,
}

/// 실행 취소 경로 (BR-O-20).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UndoRoute {
    /// 기본 보기가 가속키로 직접 처리 (Winder 개입 없음).
    NativeView,
    /// 이 pane 의 기본 보기에 가속키 전달.
    ForwardToView(PaneId),
    /// 입력란 · 편집 상자 글자 취소 (입력란이 처리).
    TextEdit,
    /// 기본 보기가 아닌 화면 (칼럼뷰): [`NON_VIEW_UNDO_METHOD`] 방법으로 (BR-O-22).
    NonViewSurface,
}

/// 기본 보기가 아닌 화면의 실행 취소 방법 (BR-O-22, NFR Design Q4-A, LC-31 · 32).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UndoMethod {
    /// (1) 공개 셸 명령 직접 호출.
    ShellCommand,
    /// (2) 같은 창의 숨긴 기본 보기에 가속키 전달 (LC-32).
    HiddenView,
    /// (3) 앱 자체 기록 (미구현, FR-03 변경이라 사용자 재확인 필요).
    AppJournal,
}

impl UndoMethod {
    /// 확인 순서 (BR-O-22): (1) 이 안 되면 (2). (3) 은 사용자 재확인 전에는 시도하지 않는다.
    pub const TRIAL_ORDER: [UndoMethod; 2] = [UndoMethod::ShellCommand, UndoMethod::HiddenView];
}

/// 기본 보기가 아닌 화면에 쓰는 방법. 계획 Step O18 실측으로 확정 = 셸 명령 (`Windows.undo` · `Windows.redo`,
/// 숨긴 기본 보기는 통하지 않음). 기본 보기 전달 경로 (`ForwardToView`) 도 같은 셸 명령을 쓴다 (U4 입력).
pub const NON_VIEW_UNDO_METHOD: UndoMethod = UndoMethod::ShellCommand;

/// 포커스 영역 → 실행 취소 경로 (BR-O-20): 기본 보기 = `NativeView`, 폴더 트리 · 주소창 표시 모드 · 그 밖
/// (명령 모음 등) = `ForwardToView(활성 pane)`, 주소창 편집 · 검색창 · 이름 편집 상자 = `TextEdit`,
/// 칼럼뷰 = `NonViewSurface`.
pub fn undo_route(focus: KeyContext, active_pane: PaneId) -> UndoRoute {
    match focus {
        KeyContext::View => UndoRoute::NativeView,
        KeyContext::Tree | KeyContext::AddressBar | KeyContext::Other => {
            UndoRoute::ForwardToView(active_pane)
        }
        KeyContext::AddressEdit | KeyContext::SearchBox | KeyContext::NameEdit => {
            UndoRoute::TextEdit
        }
        KeyContext::Column => UndoRoute::NonViewSurface,
    }
}
