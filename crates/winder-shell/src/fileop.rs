//! check:worker-module — 파일 조작 스레드에서만 부른다 (AC-33-4, BR-O-33).
//! check:fileop-module — `IFileOperation` 은 이 표시가 있는 모듈에서만 쓴다 (BR-O-03, NFR Design Q6-A).
//!
//! Winder 파일 조작 실행기 (C-13 FileOperations, LC-24 FileOpRunner · LC-25 OpProgressSink, U3 BR-O-03 ~ 13 ·
//! 33 ~ 36).
//!
//! - 조작마다 전용 STA 스레드 ([`crate::task`] 의 파일 조작 스레드, BR-O-33) 에서 [`run`] 1번
//! - 복사 · 이동 · 영구 삭제 · 이름 바꾸기 · 새 폴더 = `IFileOperation` (플래그 = core `flags_for` 변환
//!   [`operation_flags`], 부모 창 = 주 창, 진행률 · 충돌 · 확인 · 오류 = Windows 대화상자, BR-O-04 · 07)
//! - 휴지통 삭제 = [`crate::recycle::recycle_items`] (확인 설정 = [`delete_confirm`] 조작마다, BR-O-11)
//! - 붙여넣기 = 이 스레드에서 `OleGetClipboard` → 대상 폴더 셸 드롭 처리에 `DragEnter` · `Drop` (BR-O-09).
//!   셸이 뒤처리 스레드에서 이 스레드의 클립보드 데이터 객체를 부를 수 있어, 셸 프로세스 참조가 남아 있는
//!   동안 메시지를 처리하며 스레드를 유지한다
//! - 진행 알림 ([`OpSink`]) = `Post*Item` 의 새 항목 (`created`) · 휴지통 항목 수집만. 진입점 = 오류 경계,
//!   오류 · 패닉이어도 `S_OK` (조작 계속, LC-25)
//! - 시작 전 실패 (원본 사라짐 · 대상 없음 · 클립보드 비었음) = `winder_core::fileop::not_started` (BR-O-35)

use std::sync::Mutex;
use std::time::{Duration, Instant};

use winder_core::error::{AppError, AppResult};
use winder_core::fileop::{
    DeleteConfirm, FileOpKind, FileOpRequest, OpFlags, flags_for, not_started,
};
use winder_core::recycle::CompletedOp;
use winder_core::strings::{StrKey, text};
use winder_core::task::{ItemId, Location, TaskOutcome};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND, POINTL};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, IDataObject};
use windows::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, OleGetClipboard};
use windows::Win32::System::SystemServices::MK_LBUTTON;
use windows::Win32::UI::Shell::{
    FILEOPERATION_FLAGS, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_RENAMEONCOLLISION,
    FOF_WANTNUKEWARNING, FOFX_ADDUNDORECORD, FOFX_RECYCLEONDELETE, FileOperation, IFileOperation,
    IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem, SHELLSTATEA,
    SHGetIDListFromObject, SHGetSetSettings, SIGDN_FILESYSPATH, SSF_NOCONFIRMRECYCLE,
};
use windows::core::{ComObject, HRESULT, HSTRING, PCWSTR, Ref, implement};

use crate::boundary::{ShellResultExt, catch_panic, shell_error};
use crate::clipboard::{
    clipboard_sequence, file_list_bytes, has_file_formats, preferred_effect, win_effect,
};
use crate::com::take_co_string;
use crate::dragdrop::folder_drop_target;
use crate::pidl::Pidl;
use crate::sync::{WaitOutcome, wait_pumping};
use crate::task::TaskContext;
use crate::{keepalive, log_info, log_warn, recycle};

/// `IFileOperation` 사용자 취소 (`COPYENGINE_E_USER_CANCELLED`, sherrors.h).
const COPYENGINE_E_USER_CANCELLED: HRESULT = HRESULT(0x8027_0000_u32 as i32);

/// `SHELLSTATE.fNoConfirmRecycle` 비트 (shlobj_core.h 비트 필드 순서: 숨긴 항목 0, 확장자 1, 이 값 2).
const NO_CONFIRM_RECYCLE_BIT: i32 = 1 << 2;

/// 붙여넣기 뒤 셸 프로세스 참조 확인 간격 (메시지는 그 사이에도 처리).
const PASTE_SETTLE_TICK: Duration = Duration::from_millis(100);

/// 조작 실행 옵션. 기본값 = 실제 사용 (셸 실행 취소 기록 합류).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunOptions {
    /// 셸 실행 취소 기록에 넣는지 (`FOF_ALLOWUNDO` · `FOFX_ADDUNDORECORD`). 거짓 = 자동 시험 전용 (사용자
    /// 세션의 실행 취소 기록에 시험 조작을 남기지 않음, 계획 7절 결정 2).
    pub undo_record: bool,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self { undo_record: true }
    }
}

impl RunOptions {
    /// 자동 시험 전용: 실행 취소 기록 없이.
    pub const TEST_NO_UNDO: RunOptions = RunOptions { undo_record: false };
}

/// 조작 1건 실행 (파일 조작 스레드, STA). `owner` = 대화상자 부모 창 (주 창, 닫는 중이면 `None`, BR-O-04).
///
/// 결과 = `Completed(Recycled)` (휴지통 삭제) · `Completed(Done)` (그 밖) · 오류 (`Cancelled` 포함). 시작 전
/// 실패 (원본 사라짐 · 대상 없음 · 클립보드 비었음) 는 `winder_core::fileop::not_started` 오류 (BR-O-35).
pub fn run(
    owner: Option<HWND>,
    request: &FileOpRequest,
    ctx: &TaskContext<'_>,
) -> AppResult<TaskOutcome> {
    run_with(owner, request, ctx, RunOptions::default())
}

/// [`run`] 의 옵션 판 (자동 시험 = [`RunOptions::TEST_NO_UNDO`]).
pub fn run_with(
    owner: Option<HWND>,
    request: &FileOpRequest,
    ctx: &TaskContext<'_>,
    options: RunOptions,
) -> AppResult<TaskOutcome> {
    let started = Instant::now();
    let result = match &request.kind {
        FileOpKind::Recycle => recycle::recycle_items_with(owner, &request.items, ctx, options),
        FileOpKind::Paste { sequence } => paste(owner, *sequence, request.target.as_ref(), ctx),
        _ => perform(owner, request, ctx, options),
    };
    // 실패는 작업 실행 경계가 수준에 맞게 기록한다 (BR-F-37). 여기서는 완료만 (BR-O-35, NFR-10).
    if let Ok(TaskOutcome::Completed(done)) = &result {
        let (count, aborted) = match done {
            CompletedOp::Recycled(record) => (record.items.len(), false),
            CompletedOp::Done {
                created, aborted, ..
            } => (created.len(), *aborted),
        };
        log_info!(
            "파일 조작 {} 끝: 요청 항목 {}개, 결과 항목 {count}개, 중단 {aborted}, {}ms",
            request.kind.name(),
            request.items.len(),
            started.elapsed().as_millis()
        );
    }
    result
}

/// Windows 휴지통 속성 "삭제 확인 대화 상자 표시" 읽기 (`SHGetSetSettings` + `SSF_NOCONFIRMRECYCLE`, 조작마다,
/// BR-O-11).
pub fn delete_confirm() -> AppResult<DeleteConfirm> {
    let mut state = SHELLSTATEA::default();
    // SAFETY: 지역 구조체, 읽기 (bset = false), 요청한 비트만 채워진다.
    unsafe { SHGetSetSettings(Some(&raw mut state), SSF_NOCONFIRMRECYCLE, false) };
    Ok(DeleteConfirm {
        confirm_recycle: state._bitfield1 & NO_CONFIRM_RECYCLE_BIT == 0,
    })
}

/// core 플래그 → Windows 상수 (BR-O-05 ~ 07, 변환만). `options.undo_record` 가 거짓이면 실행 취소 플래그를
/// 뺀다 (자동 시험 전용).
pub fn win_flags(flags: OpFlags, options: RunOptions) -> FILEOPERATION_FLAGS {
    let pairs = [
        (flags.allow_undo && options.undo_record, FOF_ALLOWUNDO),
        (
            flags.add_undo_record && options.undo_record,
            FOFX_ADDUNDORECORD,
        ),
        (flags.recycle, FOFX_RECYCLEONDELETE),
        (flags.no_confirmation, FOF_NOCONFIRMATION),
        (flags.want_nuke_warning, FOF_WANTNUKEWARNING),
        (flags.rename_on_collision, FOF_RENAMEONCOLLISION),
    ];
    pairs
        .into_iter()
        .filter(|(on, _)| *on)
        .fold(FILEOPERATION_FLAGS(0), |all, (_, flag)| all | flag)
}

/// 조작 종류 · 확인 설정 → Windows 플래그 (`flags_for` + [`win_flags`]).
pub fn operation_flags(
    kind: &FileOpKind,
    confirm: DeleteConfirm,
    options: RunOptions,
) -> FILEOPERATION_FLAGS {
    win_flags(flags_for(kind, confirm), options)
}

/// 셸 항목의 파일 시스템 경로 (가상 항목 = `None`).
pub(crate) fn fs_path(item: &IShellItem) -> Option<String> {
    // SAFETY: 살아 있는 셸 항목.
    let raw = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }.ok()?;
    // SAFETY: GetDisplayName 이 돌려준 CoTaskMemAlloc 문자열.
    let path = unsafe { take_co_string(raw) };
    (!path.is_empty()).then_some(path)
}

fn item_id_of(item: &IShellItem) -> Option<ItemId> {
    // SAFETY: 살아 있는 셸 항목.
    let raw = unsafe { SHGetIDListFromObject(item) }.ok()?;
    // SAFETY: SHGetIDListFromObject 가 돌려준 CoTaskMemAlloc PIDL (소유권 받음).
    let pidl = unsafe { Pidl::from_raw(raw) }?;
    Some(pidl.to_item_id())
}

/// 진행 알림 `Post*Item` 보고 1건.
#[derive(Debug, Clone)]
pub(crate) struct PostReport {
    /// 원본 항목의 파일 시스템 경로 (새 폴더 = `None`).
    pub(crate) source: Option<String>,
    /// 항목 결과.
    pub(crate) hr: HRESULT,
    /// 새로 생긴 · 이름이 바뀐 항목 (삭제 = 휴지통 안 새 항목).
    pub(crate) created: Option<ItemId>,
    /// 새 항목의 파일 시스템 경로 (휴지통 삭제 = `$R...`).
    pub(crate) created_path: Option<String>,
}

/// 조작 1건의 진행 알림 수신 (LC-25). 수집만 하고, 오류 · 패닉이어도 `S_OK` 를 돌려 조작을 막지 않는다.
#[implement(IFileOperationProgressSink)]
#[derive(Default)]
pub(crate) struct OpSink {
    reports: Mutex<Vec<PostReport>>,
}

impl OpSink {
    /// 지금까지 받은 보고.
    pub(crate) fn reports(&self) -> Vec<PostReport> {
        self.reports
            .lock()
            .map(|r| r.clone())
            .unwrap_or_else(|p| p.into_inner().clone())
    }

    fn record(
        &self,
        name: &str,
        source: Option<&IShellItem>,
        hr: HRESULT,
        created: Option<&IShellItem>,
    ) {
        let entry = || -> AppResult<()> {
            #[cfg(debug_assertions)]
            crate::probe::fire_op_panic(crate::probe::OpPanicSite::ProgressSink);
            // 이 호출 동안만 빌린 항목: 인터페이스가 아니라 경로 · PIDL 만 보관한다.
            let report = PostReport {
                source: source.and_then(fs_path),
                hr,
                created: created.and_then(item_id_of),
                created_path: created.and_then(fs_path),
            };
            self.reports
                .lock()
                .map_err(|_| AppError::io("진행 알림 기록 잠금이 손상되었습니다"))?
                .push(report);
            Ok(())
        };
        // 패닉은 경계가 Error 로 기록한다 (1줄). 오류는 Warn. 어느 쪽이든 조작은 계속 (S_OK).
        if let Ok(Err(error)) = catch_panic(name, entry) {
            log_warn!("{name}: {error} (조작은 계속)");
        }
    }
}

impl IFileOperationProgressSink_Impl for OpSink_Impl {
    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _hrresult: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(
        &self,
        _dwflags: u32,
        _psiitem: Ref<IShellItem>,
        _psznewname: &PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _dwflags: u32,
        psiitem: Ref<IShellItem>,
        _psznewname: &PCWSTR,
        hrrename: HRESULT,
        psinewlycreated: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        self.record(
            "PostRenameItem",
            psiitem.as_ref(),
            hrrename,
            psinewlycreated.as_ref(),
        );
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _dwflags: u32,
        _psiitem: Ref<IShellItem>,
        _psidestinationfolder: Ref<IShellItem>,
        _psznewname: &PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _dwflags: u32,
        psiitem: Ref<IShellItem>,
        _psidestinationfolder: Ref<IShellItem>,
        _psznewname: &PCWSTR,
        hrmove: HRESULT,
        psinewlycreated: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        self.record(
            "PostMoveItem",
            psiitem.as_ref(),
            hrmove,
            psinewlycreated.as_ref(),
        );
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _dwflags: u32,
        _psiitem: Ref<IShellItem>,
        _psidestinationfolder: Ref<IShellItem>,
        _psznewname: &PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _dwflags: u32,
        psiitem: Ref<IShellItem>,
        _psidestinationfolder: Ref<IShellItem>,
        _psznewname: &PCWSTR,
        hrcopy: HRESULT,
        psinewlycreated: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        self.record(
            "PostCopyItem",
            psiitem.as_ref(),
            hrcopy,
            psinewlycreated.as_ref(),
        );
        Ok(())
    }
    fn PreDeleteItem(&self, _dwflags: u32, _psiitem: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        _dwflags: u32,
        psiitem: Ref<IShellItem>,
        hrdelete: HRESULT,
        psinewlycreated: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        self.record(
            "PostDeleteItem",
            psiitem.as_ref(),
            hrdelete,
            psinewlycreated.as_ref(),
        );
        Ok(())
    }
    fn PreNewItem(
        &self,
        _dwflags: u32,
        _psidestinationfolder: Ref<IShellItem>,
        _psznewname: &PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _dwflags: u32,
        _psidestinationfolder: Ref<IShellItem>,
        _psznewname: &PCWSTR,
        _psztemplatename: &PCWSTR,
        _dwfileattributes: u32,
        hrnew: HRESULT,
        psinewitem: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        self.record("PostNewItem", None, hrnew, psinewitem.as_ref());
        Ok(())
    }
    fn UpdateProgress(&self, _iworktotal: u32, _iworksofar: u32) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}

/// 준비한 `IFileOperation` + 진행 알림 (조작 1건, 이 스레드 전용).
pub(crate) struct PreparedOp {
    operation: IFileOperation,
    sink: ComObject<OpSink>,
}

/// 실행 결과.
pub(crate) struct Performed {
    /// `PerformOperations` 결과.
    pub(crate) result: windows::core::Result<()>,
    /// `GetAnyOperationsAborted` (취소 · 건너뛰기).
    pub(crate) aborted: bool,
    /// 진행 알림 보고.
    pub(crate) reports: Vec<PostReport>,
}

impl PreparedOp {
    /// 파일 조작 개체 생성 + 소유 창 + 플래그.
    pub(crate) fn new(owner: Option<HWND>, flags: FILEOPERATION_FLAGS) -> AppResult<Self> {
        // SAFETY: 셸 파일 조작 COM 클래스 생성 (이 스레드는 STA 로 초기화됨).
        let operation: IFileOperation =
            unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_ALL) }
                .or_shell("파일 조작 만들기")?;
        if let Some(owner) = owner {
            // SAFETY: 주 창 핸들 (대화상자 소유 창).
            unsafe { operation.SetOwnerWindow(owner) }.or_shell("파일 조작 소유 창 지정")?;
        }
        // SAFETY: core 표에서 변환한 문서화된 플래그 조합.
        unsafe { operation.SetOperationFlags(flags) }.or_shell("파일 조작 플래그 지정")?;
        Ok(Self {
            operation,
            sink: ComObject::new(OpSink::default()),
        })
    }

    pub(crate) fn operation(&self) -> &IFileOperation {
        &self.operation
    }

    /// 알림 등록 → 실행 (Windows 대화상자) → 중단 여부 → 알림 해제.
    pub(crate) fn perform(self) -> AppResult<Performed> {
        // SAFETY: 살아 있는 알림 수신 개체 (아래 Unadvise 까지 self.sink 가 유지됨).
        let cookie = unsafe {
            self.operation
                .Advise(self.sink.as_interface::<IFileOperationProgressSink>())
        }
        .or_shell("파일 조작 알림 등록")?;
        // SAFETY: 준비한 조작 실행 (진행 · 충돌 대화상자는 소유 창 아래에 뜸).
        let result = unsafe { self.operation.PerformOperations() };
        // SAFETY: 같은 조작 개체 조회.
        let aborted =
            unsafe { self.operation.GetAnyOperationsAborted() }.is_ok_and(|b| b.as_bool());
        // SAFETY: Advise 가 준 쿠키 (결과와 관계없이 해제).
        let _ = unsafe { self.operation.Unadvise(cookie) };
        Ok(Performed {
            result,
            aborted,
            reports: self.sink.reports(),
        })
    }
}

/// 사용자 취소 HRESULT 인지.
pub(crate) fn is_user_cancel(hr: HRESULT) -> bool {
    hr == COPYENGINE_E_USER_CANCELLED || hr == ERROR_CANCELLED.to_hresult()
}

/// 원본 항목: 셸 항목으로 바꾸고, 파일 시스템 항목이면 아직 있는지 확인 (없음 = 시작 전 실패).
fn source_item(id: &ItemId) -> AppResult<IShellItem> {
    let pidl = Pidl::from_item_id(id).map_err(|e| not_started(e.context))?;
    if let Some(path) = pidl.file_system_path()
        && !std::path::Path::new(&path).try_exists().unwrap_or(true)
    {
        return Err(not_started(format!("원본 항목이 없습니다: {path}")));
    }
    pidl.shell_item()
}

/// 대상 폴더: 없거나 (파일 시스템 경로가 사라짐) 위치가 없으면 시작 전 실패.
fn target_folder(target: Option<&Location>) -> AppResult<Pidl> {
    let target = target.ok_or_else(|| not_started("대상 폴더가 없습니다"))?;
    let pidl = Pidl::from_location(target).map_err(|e| not_started(e.context))?;
    if let Some(path) = pidl.file_system_path()
        && !std::path::Path::new(&path).is_dir()
    {
        return Err(not_started(format!("대상 폴더가 없습니다: {path}")));
    }
    Ok(pidl)
}

/// 복사 · 이동 · 영구 삭제 · 이름 바꾸기 · 새 폴더 (`IFileOperation`).
fn perform(
    owner: Option<HWND>,
    request: &FileOpRequest,
    ctx: &TaskContext<'_>,
    options: RunOptions,
) -> AppResult<TaskOutcome> {
    if ctx.is_cancelled() {
        return Err(AppError::cancelled());
    }
    let kind = &request.kind;
    let needs_items = !matches!(kind, FileOpKind::NewFolder);
    if needs_items && request.items.is_empty() {
        return Err(not_started("조작할 항목이 없습니다"));
    }
    let sources = request
        .items
        .iter()
        .map(source_item)
        .collect::<AppResult<Vec<IShellItem>>>()?;
    // 휴지통 확인 설정은 휴지통 삭제에만 쓰인다 (그 밖 조작의 플래그와 무관, flags_for 표).
    let prepared = PreparedOp::new(
        owner,
        operation_flags(kind, DeleteConfirm::default(), options),
    )?;
    let operation = prepared.operation();
    match kind {
        FileOpKind::Copy | FileOpKind::Move => {
            let folder = &target_folder(request.target.as_ref())?.shell_item()?;
            for item in &sources {
                if matches!(kind, FileOpKind::Copy) {
                    // SAFETY: 살아 있는 셸 항목 · 대상 폴더, 새 이름 · 항목별 알림 없음.
                    unsafe { operation.CopyItem(item, folder, PCWSTR::null(), None) }
                        .or_shell("복사할 항목 추가")?;
                } else {
                    // SAFETY: 위와 같음.
                    unsafe { operation.MoveItem(item, folder, PCWSTR::null(), None) }
                        .or_shell("이동할 항목 추가")?;
                }
            }
        }
        FileOpKind::DeletePermanent => {
            for item in &sources {
                // SAFETY: 살아 있는 셸 항목, 항목별 알림 없음.
                unsafe { operation.DeleteItem(item, None) }.or_shell("삭제할 항목 추가")?;
            }
        }
        FileOpKind::Rename { new_name } => {
            let [item] = sources.as_slice() else {
                return Err(AppError::unsupported("이름 바꾸기는 항목 1개만 받습니다"));
            };
            let name = HSTRING::from(new_name.as_str());
            // SAFETY: 살아 있는 셸 항목, 새 이름 (호출 동안 유효), 항목별 알림 없음.
            unsafe { operation.RenameItem(item, &name, None) }.or_shell("이름 바꿀 항목 추가")?;
        }
        FileOpKind::NewFolder => {
            let folder = &target_folder(request.target.as_ref())?.shell_item()?;
            let name = HSTRING::from(text(StrKey::NewFolderName));
            // SAFETY: 살아 있는 대상 폴더, 이름 (호출 동안 유효), 서식 없음, 항목별 알림 없음.
            unsafe {
                operation.NewItem(
                    folder,
                    FILE_ATTRIBUTE_DIRECTORY.0,
                    &name,
                    PCWSTR::null(),
                    None,
                )
            }
            .or_shell("새 폴더 추가")?;
        }
        FileOpKind::Recycle | FileOpKind::Paste { .. } => {
            return Err(AppError::unsupported(format!(
                "{} 는 이 실행기가 처리하지 않습니다",
                kind.name()
            )));
        }
    }
    let performed = prepared.perform()?;
    let succeeded = performed.reports.iter().filter(|r| r.hr.is_ok()).count();
    let created: Vec<ItemId> = performed
        .reports
        .iter()
        .filter(|r| r.hr.is_ok())
        .filter_map(|r| r.created.clone())
        .collect();
    if succeeded == 0 {
        if let Err(error) = &performed.result {
            if is_user_cancel(error.code()) {
                return Err(AppError::cancelled());
            }
            return Err(shell_error(
                error.code(),
                format!("파일 조작 {} 실패", kind.name()),
            ));
        }
        if performed.aborted {
            return Err(AppError::cancelled());
        }
    }
    Ok(TaskOutcome::Completed(CompletedOp::Done {
        kind: kind.clone(),
        created,
        aborted: performed.aborted || performed.result.is_err(),
    }))
}

/// 붙여넣기가 읽는 클립보드 (시험 = 대역).
trait Clipboard {
    /// 지금 순번.
    fn sequence(&self) -> u32;
    /// 지금 데이터 객체.
    fn data(&self) -> Option<IDataObject>;
}

struct SystemClipboard;

impl Clipboard for SystemClipboard {
    fn sequence(&self) -> u32 {
        clipboard_sequence()
    }

    fn data(&self) -> Option<IDataObject> {
        // SAFETY: 인수 없음 (이 스레드 = OLE 초기화된 파일 조작 스레드).
        unsafe { OleGetClipboard() }.ok()
    }
}

/// 붙여넣기 요청이 가리킨 클립보드 내용.
struct PasteSource {
    data: IDataObject,
    allowed: DROPEFFECT,
    sequence: u32,
    files: Option<Vec<u8>>,
}

fn clipboard_changed() -> AppError {
    not_started("붙여넣기를 준비하는 동안 클립보드 내용이 바뀌었습니다")
}

impl PasteSource {
    /// 요청할 때의 내용을 잡는다. `sequence` (요청 순번) 뒤에 바뀌었으면 오류.
    fn take(clipboard: &impl Clipboard, sequence: u32) -> AppResult<Self> {
        let data = clipboard.data().filter(has_file_formats);
        // 잘라내기 = 이동, 그 밖 (복사 · 다른 앱 데이터) = 복사 (탐색기 붙여넣기와 같음).
        let source = data.map(|data| Self {
            allowed: match preferred_effect(&data).ok().flatten() {
                Some(effect) if win_effect(effect) != DROPEFFECT_NONE => win_effect(effect),
                _ => DROPEFFECT_COPY,
            },
            files: file_list_bytes(&data),
            sequence,
            data,
        });
        // 읽는 도중의 교체도 잡도록 다 읽은 뒤에 본다.
        if clipboard.sequence() != sequence {
            return Err(clipboard_changed());
        }
        source.ok_or_else(|| not_started("클립보드에 파일이 없습니다"))
    }

    /// 잡아 둔 객체가 아직 같은 내용인지. 원본 앱이 살아 있으면 클립보드가 바뀌어도 객체는 처음 내용을 유지하지만,
    /// 확정된 (`OleFlushClipboard`) 클립보드에서 얻은 객체는 지금 클립보드를 다시 읽는다 (실측).
    fn confirm(&self, clipboard: &impl Clipboard) -> AppResult<()> {
        if clipboard.sequence() == self.sequence
            || (self.files.is_some() && file_list_bytes(&self.data) == self.files)
        {
            Ok(())
        } else {
            Err(clipboard_changed())
        }
    }
}

/// 붙여넣기 (BR-O-09): 이 스레드에서 클립보드 데이터 객체를 얻어 대상 폴더 셸 드롭 처리에 넘긴다. 대상 확인은 느린
/// 네트워크에서 오래 걸릴 수 있어, 원본을 먼저 잡고 놓기 직전에 그대로인지 다시 본다.
fn paste(
    owner: Option<HWND>,
    sequence: u32,
    target: Option<&Location>,
    ctx: &TaskContext<'_>,
) -> AppResult<TaskOutcome> {
    if ctx.is_cancelled() {
        return Err(AppError::cancelled());
    }
    let source = PasteSource::take(&SystemClipboard, sequence)?;
    let folder = target_folder(target)?;
    let PasteSource { data, allowed, .. } = &source;
    let allowed = *allowed;
    let drop_target = folder_drop_target(owner, &folder)?;
    let point = POINTL::default();
    let mut effect = allowed;
    // SAFETY: 살아 있는 셸 드롭 처리 · 데이터 객체, 효과 변수는 지역.
    unsafe { drop_target.DragEnter(data, MK_LBUTTON, point, &mut effect) }
        .or_shell("붙여넣기 대상 준비")?;
    if effect == DROPEFFECT_NONE {
        // SAFETY: 위에서 DragEnter 를 보낸 같은 드롭 처리.
        let _ = unsafe { drop_target.DragLeave() };
        return Err(not_started("대상 폴더가 붙여넣기를 받지 않습니다"));
    }
    if let Err(error) = source.confirm(&SystemClipboard) {
        // SAFETY: 위에서 DragEnter 를 보낸 같은 드롭 처리 (놓기는 보내지 않음).
        let _ = unsafe { drop_target.DragLeave() };
        return Err(error);
    }
    effect = allowed;
    // SAFETY: 같은 드롭 처리 · 데이터 객체 (셸이 복사 · 이동 · 잘라내기 뒤처리를 함).
    unsafe { drop_target.Drop(data, MK_LBUTTON, point, &mut effect) }.or_shell("붙여넣기")?;
    drop(drop_target);
    settle_after_paste();
    Ok(TaskOutcome::Completed(CompletedOp::Done {
        kind: FileOpKind::Paste { sequence },
        created: Vec::new(),
        aborted: false,
    }))
}

/// 셸 드롭 처리가 뒤처리 스레드에서 이 스레드의 데이터 객체를 부를 수 있으므로, 셸 프로세스 참조가 남아
/// 있는 동안 메시지를 처리하며 기다린다 (프로세스 참조 미등록 = 기다리지 않음).
fn settle_after_paste() {
    while keepalive::shell_refs() > 0 {
        if matches!(
            wait_pumping(&[], Some(PASTE_SETTLE_TICK)),
            WaitOutcome::Quit | WaitOutcome::Failed
        ) {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use winder_core::fileop::{ClipIntent, is_not_started};

    use super::*;
    use crate::clipboard::create_data_object;
    use crate::com::ComApartment;
    use crate::shell_tasks::{ResolvedPath, resolve_path};
    use crate::task::CancelToken;

    /// 내용이 바뀌는 클립보드 대역: (순번, 데이터 객체).
    struct Fake(RefCell<(u32, Option<IDataObject>)>);

    impl Fake {
        fn new(data: IDataObject) -> Self {
            Self(RefCell::new((7, Some(data))))
        }

        fn replace(&self, data: Option<IDataObject>) {
            let mut now = self.0.borrow_mut();
            *now = (now.0 + 1, data);
        }
    }

    impl Clipboard for Fake {
        fn sequence(&self) -> u32 {
            self.0.borrow().0
        }

        fn data(&self) -> Option<IDataObject> {
            self.0.borrow().1.clone()
        }
    }

    /// Windows 폴더의 파일 1개를 가리키는 데이터 객체 (식별자만 쓰고 파일은 건드리지 않음).
    fn files(name: &str, intent: ClipIntent) -> IDataObject {
        let path = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(name);
        let cancel = CancelToken::new();
        let emit = |_: TaskOutcome| {};
        let ctx = TaskContext::new(&cancel, &emit);
        match resolve_path(&path.display().to_string(), None, &ctx).unwrap() {
            ResolvedPath::File { item, .. } => create_data_object(&[item], Some(intent)).unwrap(),
            other => panic!("파일이 아님: {other:?}"),
        }
    }

    /// 이슈 #1: 요청한 뒤 바뀐 파일 · 이동 효과 · 형식은 이전 요청으로 전달되지 않는다.
    #[test]
    fn paste_keeps_the_source_that_was_on_the_clipboard_when_requested() {
        let _apartment = ComApartment::ole().unwrap();
        let copy_a = files("notepad.exe", ClipIntent::Copy);
        let cut_a = files("notepad.exe", ClipIntent::Cut);
        let cut_b = files("explorer.exe", ClipIntent::Cut);

        // 변경 없음: 복사 · 잘라내기 의도 그대로.
        for (data, effect) in [
            (&copy_a, DROPEFFECT_COPY),
            (&cut_a, win_effect(winder_core::fileop::DropEffect::Move)),
        ] {
            let clipboard = Fake::new(data.clone());
            let source = PasteSource::take(&clipboard, 7).unwrap();
            assert_eq!(source.allowed, effect);
            source.confirm(&clipboard).unwrap();
        }

        // 원본을 잡기 전에 바뀜 (다른 파일 · 같은 파일의 효과 · 파일 아님) = 시작하지 않음.
        for next in [Some(cut_b.clone()), Some(cut_a.clone()), None] {
            let clipboard = Fake::new(copy_a.clone());
            clipboard.replace(next);
            let error = PasteSource::take(&clipboard, 7).err().unwrap();
            assert!(is_not_started(&error), "{error}");
        }

        // 대상 확인 중에 바뀜: 잡아 둔 객체가 A 와 복사를 유지하면 그대로 붙여넣는다.
        let clipboard = Fake::new(copy_a.clone());
        let source = PasteSource::take(&clipboard, 7).unwrap();
        clipboard.replace(Some(cut_b.clone()));
        source.confirm(&clipboard).unwrap();
        assert_eq!(source.allowed, DROPEFFECT_COPY);
        assert_eq!(file_list_bytes(&source.data), file_list_bytes(&copy_a));

        // 객체 내용까지 바뀌었으면 (확정된 클립보드) 멈춘다.
        let swapped = PasteSource {
            data: cut_b,
            ..source
        };
        assert!(swapped.confirm(&clipboard).is_err());

        let empty = Fake(RefCell::new((7, None)));
        assert!(PasteSource::take(&empty, 7).is_err());
    }
}
