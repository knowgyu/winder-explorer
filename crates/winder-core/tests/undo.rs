//! 실행 취소 경로 예시 테스트 (U3 계획 Step O4). 대상: BR-O-20 (`undo_route` 맥락 x 경로 전수), BR-O-22 (확인
//! 순서 · 확정 방법), AC-07-2 (기본 보기 밖 Ctrl+Z 도 셸 기록 경로). 표가 작아 PBT 없이 전수 확인한다 (U3
//! business-logic-model 11절).

use winder_core::keymap::KeyContext;
use winder_core::task::PaneId;
use winder_core::undo::{NON_VIEW_UNDO_METHOD, UndoMethod, UndoRoute, undo_route};

/// BR-O-20: 기본 보기 = 직접, 트리 · 주소창 표시 모드 · 그 밖 = 활성 pane 기본 보기로 전달, 입력란 = 글자 취소,
/// 칼럼뷰 = 기본 보기가 아닌 화면. 모든 맥락 x pane 3개.
#[test]
fn every_focus_context_has_its_route() {
    for pane in [PaneId(0), PaneId(1), PaneId(3)] {
        for context in KeyContext::ALL {
            let expected = match context {
                KeyContext::View => UndoRoute::NativeView,
                KeyContext::Tree | KeyContext::AddressBar | KeyContext::Other => {
                    UndoRoute::ForwardToView(pane)
                }
                KeyContext::AddressEdit | KeyContext::SearchBox | KeyContext::NameEdit => {
                    UndoRoute::TextEdit
                }
                KeyContext::Column => UndoRoute::NonViewSurface,
            };
            assert_eq!(undo_route(context, pane), expected, "{context:?} {pane:?}");
        }
    }
}

/// BR-O-22: 확인 순서 = 공개 셸 명령 → 숨긴 기본 보기. 앱 자체 기록은 사용자 재확인 전에는 후보가 아니고,
/// 확정 방법 (Step O18 실측 = 셸 명령) 은 확인 순서의 첫 후보.
#[test]
fn the_non_view_method_is_one_of_the_trial_candidates() {
    assert_eq!(
        UndoMethod::TRIAL_ORDER,
        [UndoMethod::ShellCommand, UndoMethod::HiddenView]
    );
    assert!(!UndoMethod::TRIAL_ORDER.contains(&UndoMethod::AppJournal));
    assert_eq!(NON_VIEW_UNDO_METHOD, UndoMethod::ShellCommand);
}
