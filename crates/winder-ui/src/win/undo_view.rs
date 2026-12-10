//! 기본 보기 밖 실행 취소 · 다시 실행 (U3 LC-31 · LC-32, BR-O-20 · 22, 계획 Step O18).
//!
//! 확인 순서 (BR-O-22, `UndoMethod::TRIAL_ORDER`) 의 실측 결과 (2026-12-08, 이 PC, Windows 11 26300, 시험 폴더
//! 파일 이름 바꾸기 실제 기록 2건):
//!
//! | 후보 | 방법 | 결과 |
//! | --- | --- | --- |
//! | (1) 공개 셸 명령 | 탐색기 명령 저장소 `Windows.undo` · `Windows.redo` 의 명령 처리기 (`IExplorerCommand`, 항목 · site 없이 `Invoke`) | 통함 (이름 바꾸기 되돌림) |
//! | (2) 숨긴 기본 보기 | 보이지 않는 `IExplorerBrowser` 에 Ctrl+Z 가속키 (`TranslateAcceleratorIO` · `IShellView::TranslateAccelerator`) | 안 됨 (포커스 없는 보기는 처리하지 않음 = `S_FALSE`, 되돌림 없음) |
//!
//! 다시 실행 (`Windows.redo`) 은 같은 방식이며 실제 기록으로는 확인하지 않았다 (O24 수동 확인 대상).
//!
//! 그래서 `undo::NON_VIEW_UNDO_METHOD` = `ShellCommand` 로 확정하고, 숨긴 기본 보기 (LC-32) 는 만들지 않는다
//! (설계상 (1) 이 안 될 때만 처음 필요할 때 만드는 부품, 실측으로 (2) 자체도 통하지 않음). 기본 보기 전달 경로
//! (`ForwardToView`, 트리 · 주소창 · 명령 모음 포커스) 도 그 보기에 포커스가 없어 가속키가 처리되지 않으므로
//! (`ExplorerHost::forward_accelerator` 는 포커스 없는 보기에 넘기지 않음) 같은 셸 명령을 쓴다. 셸 실행 취소
//! 기록은 보기 · 폴더와 무관한 하나의 기록이라 결과는 같다 (BR-O-21).
//!
//! 명령 처리기 CLSID = 탐색기 명령 저장소 (`HKLM` 의 `...\Explorer\CommandStore\shell\Windows.undo` ·
//! `Windows.redo`) 의 `ExplorerCommandHandler` 값 (이 PC 에서 읽어 확인, 실행 중에는 레지스트리를 읽지 않음).
//! 만들기 · 실행 실패 = 오류 (호출 측 Warn 로그, 앱 유지). 되돌릴 것이 없으면 셸이 아무것도 하지 않는다
//! (AC-07-2).
//!
//! UI 스레드 (STA + OLE) 에서 부른다. 처리기가 셸 대화상자 (예: 복사 되돌림의 삭제 확인) 를 띄우면 그 모달 루프
//! 동안 메시지는 계속 처리된다. 처리 시간은 호출 측이 로그로 남긴다 (큰 조작 되돌림의 UI 정지는 O24 확인).

use std::time::{Duration, Instant};

use winder_core::error::AppResult;
use winder_core::undo::UndoAction;
use winder_shell::boundary::{ShellResultExt, guard};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::IExplorerCommand;
use windows::core::GUID;

/// `Windows.undo` 명령 처리기.
const UNDO_HANDLER: GUID = GUID::from_u128(0x0dbd7044_8ea5_4573_a924_fe8565cce18f);
/// `Windows.redo` 명령 처리기.
const REDO_HANDLER: GUID = GUID::from_u128(0x1cc6b704_d0f5_4dc3_a521_13620d89e8bc);

/// 셸 실행 취소 · 다시 실행 1회 (경계 = `guard`). 결과 = 처리기 만들기 · 실행 시간 (로그용).
pub(crate) fn invoke(action: UndoAction) -> AppResult<Duration> {
    let clsid = match action {
        UndoAction::Undo => UNDO_HANDLER,
        UndoAction::Redo => REDO_HANDLER,
    };
    guard("셸 실행 취소 명령", || {
        let started = Instant::now();
        // SAFETY: 등록된 셸 명령 처리기를 이 STA (UI 스레드) 에서 만든다.
        let command: IExplorerCommand =
            unsafe { CoCreateInstance(&clsid, None, CLSCTX_INPROC_SERVER) }
                .or_shell("셸 실행 취소 명령 처리기 만들기")?;
        // SAFETY: 살아 있는 명령 처리기, 항목 · 바인드 문맥 없음 (실측: 셸 실행 취소 기록 전체 대상).
        unsafe { command.Invoke(None, None) }.or_shell("셸 실행 취소 명령 실행")?;
        Ok(started.elapsed())
    })
}
