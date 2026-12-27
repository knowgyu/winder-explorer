//! check:worker-module — 이 모듈의 함수는 작업 스레드 (STA) 에서만 부른다 (AC-33-4, BR-F-82).
//!
//! 셸 작업 (C-11 ShellGateway 일부, LC-02, BR-F-32 ~ 35 · 70 · 72 · 82):
//!
//! - 열거 ([`enumerate`]): 위치 → 셸 폴더 → 항목마다 절대 PIDL (`ItemId`) · 표시 이름 · 폴더 여부 ·
//!   아이콘 인덱스 (폴더가 빨리 알려 주면, `IShellIcon`) 를 적응형 묶음 (첫 100개 · 50ms, 이후 1,000개 ·
//!   100ms) 으로 보낸다. 항목마다 취소 확인 (BR-F-34)
//! - 아이콘 ([`icons`]): 열거 때 빠진 항목만 시스템 이미지 목록 인덱스 조회 (BR-F-72)
//! - 경로 해석 ([`resolve_path`], U2 BR-N-01 ~ 04): 정리 · 환경 변수 확장 · 분류 → 다른 스킴 거부 →
//!   셸 해석 (상대 경로 = 기준 위치 폴더 안에서 해석, 실패하면 전체 이름 1회) → 도달성 확인 (파일 시스템
//!   경로면 속성 읽기) → 폴더 ([`ResolvedPath::Folder`], zip 포함) 또는 파일 ([`ResolvedPath::File`] = 상위 +
//!   항목) (BR-F-82: UI 스레드에서 해석 금지, S6 실측 42 s 정지)
//! - 위치 설명 ([`describe`], BR-N-06 · 07): breadcrumb 구간 (앞부분 PIDL + 표시 이름) · 편집 문자열 + 폴더
//!   능력 ([`folder_caps`], U3 BR-O-10 · 17)
//! - 하위 폴더 ([`list_subfolders`], BR-N-08 · 09): 폴더만, zip (파일 겸 폴더) 포함 여부 선택
//! - 존재하는 상위 찾기 ([`find_existing_ancestor`], BR-N-48): 가까운 상위부터 도달성 확인, 드라이브 · 공유
//!   루트까지 없으면 내 PC
//! - 드라이브 종류 ([`drive_types`], BR-N-62 · LC-22): `GetDriveTypeW` x 26
//! - [`ShellTaskHandler`]: `TaskKind` 별 실행기 (파일 조작 = [`crate::fileop`], 휴지통 복원 = [`crate::recycle`],
//!   검증 = 앱이 넣는 함수). U4: 열 열거 · 기본 동사 = [`crate::column_enum`], 미리보기 정보 =
//!   [`crate::preview_info`], 세부 정보 = [`crate::details`], 그래픽 장치 준비 = 화면 계층이 넣는 함수
//!   ([`GraphicsPreparer`], shell 은 그래픽 API 를 부르지 않음)
//!
//! U2 의 새 결과 타입 ([`ResolvedPath`], [`PathDescription`], [`DriveType`]) 은 shell 지역 타입이고,
//! [`ShellTaskHandler`] 가 core 의 새 작업 결과 (`ResolvedTarget`, `Description`, `DriveKinds`, `FilterSet`,
//! `SearchReady` 등) 로 바꿔 돌려준다 (계획 Phase C, `aidlc-docs/construction/navigation/code/shell-summary.md` 4절).

use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use std::cell::RefCell;

use winder_core::address::{Crumb, Description, DriveKind, DriveKinds, ResolvedTarget};
use winder_core::error::{AppError, AppResult, ErrorKind};
use winder_core::fileop::FolderCaps;
use winder_core::filter::FilterSet;
use winder_core::path::normalize;
use winder_core::strings::{StrKey, text_with};
use winder_core::task::{
    BatchPolicy, Item, ItemId, ItemKind, ListTarget, Location, TaskKind, TaskOutcome, TaskSpec,
};
use winder_core::verify::TvId;
use windows::Win32::Foundation::{HWND, S_OK};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAGS_AND_ATTRIBUTES, GetDriveTypeW, GetLogicalDrives,
};
use windows::Win32::System::Com::IBindCtx;
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::SystemServices::{
    SFGAO_DROPTARGET, SFGAO_FILESYSTEM, SFGAO_FOLDER, SFGAO_STREAM,
};
use windows::Win32::UI::Shell::Common::{ITEMIDLIST, STRRET};
use windows::Win32::UI::Shell::{
    FOLDERID_ComputerFolder, GIL_FORSHELL, IEnumIDList, IShellFolder, IShellIcon, SHBindToObject,
    SHBindToParent, SHCONTF_FOLDERS, SHCONTF_INCLUDEHIDDEN, SHCONTF_NONFOLDERS, SHFILEINFOW,
    SHGDN_FORPARSING, SHGDN_INFOLDER, SHGDN_NORMAL, SHGDNF, SHGFI_PIDL, SHGFI_SYSICONINDEX,
    SHGetFileInfoW, SHParseDisplayName, StrRetToStrW,
};
use windows::core::{HSTRING, Interface, PCWSTR, PWSTR};

use crate::boundary::ShellResultExt;
use crate::com::take_co_string;
use crate::pidl::Pidl;
use crate::recycle;
use crate::task::{TaskContext, TaskHandler};
use crate::{column_enum, details, display, fileop, preview_info, scan, search};

/// 열거 옵션.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EnumOptions {
    /// 숨김 항목 포함 (U1 = 포함 안 함, U2 설정에서 노출).
    pub include_hidden: bool,
}

/// 기술 검증 실행 함수 (debug 검증 메뉴, BR-F-75). 앱이 [`ShellTaskHandler::with_verifier`] 로 넣는다.
pub type Verifier = dyn Fn(TvId, &TaskContext<'_>) -> TaskOutcome + Send + Sync;

/// 그래픽 장치 준비 함수 (U4 LC-37, `TaskKind::PrepareGraphics`): 작업 스레드에서 장치를 만들어 화면 계층이
/// 가진 자리에 넣고 결과만 돌려준다. 화면 계층이 [`ShellTaskHandler::set_graphics_preparer`] 로 넣는다.
pub type GraphicsPreparer = dyn Fn(&TaskContext<'_>) -> AppResult<()> + Send + Sync;

/// `TaskKind` 별 셸 작업 실행기 (작업 스레드 · 파일 조작 스레드).
pub struct ShellTaskHandler {
    /// 파일 조작 대화상자 (충돌 · 진행) 의 소유 창 (주 창 HWND 값, 0 = 없음).
    owner: AtomicIsize,
    options: EnumOptions,
    batch: BatchPolicy,
    verifier: Option<Arc<Verifier>>,
    graphics: Mutex<Option<Arc<GraphicsPreparer>>>,
}

impl Default for ShellTaskHandler {
    fn default() -> Self {
        Self::new()
    }
}

impl ShellTaskHandler {
    /// 기본 실행기 (소유 창 없음, 숨김 제외, 적응형 묶음 기본값, 검증 없음).
    pub fn new() -> Self {
        Self {
            owner: AtomicIsize::new(0),
            options: EnumOptions::default(),
            batch: BatchPolicy::default(),
            verifier: None,
            graphics: Mutex::new(None),
        }
    }

    /// 열거 옵션 지정.
    pub fn with_options(mut self, options: EnumOptions) -> Self {
        self.options = options;
        self
    }

    /// 묶음 정책 지정 (시험용).
    pub fn with_batch(mut self, batch: BatchPolicy) -> Self {
        self.batch = batch;
        self
    }

    /// 기술 검증 실행 함수 지정 (debug 검증 메뉴).
    pub fn with_verifier(mut self, verifier: Arc<Verifier>) -> Self {
        self.verifier = Some(verifier);
        self
    }

    /// 파일 조작 대화상자 소유 창 (주 창을 만든 뒤 설정).
    pub fn set_owner(&self, owner: Option<HWND>) {
        let value = owner.map_or(0, |hwnd| hwnd.0 as isize);
        self.owner.store(value, Ordering::SeqCst);
    }

    /// 그래픽 장치 준비 함수 (U4 LC-37, 주 창을 만들 때 화면 계층이 설정, `None` = 해제).
    pub fn set_graphics_preparer(&self, preparer: Option<Arc<GraphicsPreparer>>) {
        if let Ok(mut slot) = self.graphics.lock() {
            *slot = preparer;
        }
    }

    fn graphics_preparer(&self) -> Option<Arc<GraphicsPreparer>> {
        self.graphics.lock().ok().and_then(|slot| slot.clone())
    }

    fn owner(&self) -> Option<HWND> {
        let value = self.owner.load(Ordering::SeqCst);
        (value != 0).then_some(HWND(value as *mut c_void))
    }
}

impl TaskHandler for ShellTaskHandler {
    fn run(&self, task: &TaskSpec, ctx: &TaskContext<'_>) -> TaskOutcome {
        #[cfg(debug_assertions)]
        if hold_for_pane_fault(task, ctx) {
            return TaskOutcome::Cancelled;
        }
        let result = match &task.kind {
            TaskKind::Enumerate(location) => enumerate(location, self.options, self.batch, ctx),
            // 기준 위치 (`request.base`) 로 상대 경로를 풀고, 파일이면 상위 폴더 + 선택 항목 (BR-N-03 · 04).
            TaskKind::ResolvePath(request) => {
                resolve_path(&request.text, request.base.as_ref(), ctx).map(|resolved| {
                    TaskOutcome::Resolved(match resolved {
                        ResolvedPath::Folder(location) => ResolvedTarget::Folder(location),
                        ResolvedPath::File { parent, item } => {
                            ResolvedTarget::File { parent, item }
                        }
                    })
                })
            }
            TaskKind::Icons(ids) => Ok(icons(ids, ctx)),
            TaskKind::FileOp(request) => fileop::run(self.owner(), request, ctx),
            TaskKind::RecycleRestore(record) => recycle::restore(self.owner(), record, ctx),
            // U2 새 작업 (shell 지역 타입 → core 타입, shell-summary.md 4절 표). 폴더 능력 (U3 BR-O-10 · 17)
            // 은 같은 작업에서 함께 조회한다 (모르면 기본값 = 버튼 비활성).
            TaskKind::Describe(location) => describe(location, ctx).map(|d| {
                TaskOutcome::Described(
                    Description {
                        crumbs: d
                            .crumbs
                            .into_iter()
                            .map(|c| Crumb {
                                id: c.id,
                                name: c.name,
                            })
                            .collect(),
                        edit_text: d.edit_text,
                    },
                    folder_caps(location),
                )
            }),
            TaskKind::ListSubfolders { of, include_zip } => {
                list_target_subfolders(of, *include_zip, self.options, ctx)
                    .map(TaskOutcome::Subfolders)
            }
            TaskKind::CreateSearch(spec) => {
                // 검색 결과 화면 이름은 문자열 표에서 (shell 에 사용자 문구를 두지 않음, N21).
                let title = text_with(StrKey::SearchResultsTitle, &[&spec.query]);
                search::prepare_search(&spec.query, &spec.scope, &title, ctx).map(|prepared| {
                    TaskOutcome::SearchReady {
                        location: prepared.location,
                        source: prepared.source,
                    }
                })
            }
            TaskKind::ScanNames(spec) => {
                let hidden =
                    self.options.include_hidden || display::read_display_options().show_hidden;
                scan::scan_names(spec, hidden, ctx)
            }
            TaskKind::FindExistingAncestor(location) => {
                find_existing_ancestor(location, ctx).map(TaskOutcome::Ancestor)
            }
            TaskKind::DriveKinds => drive_types(ctx).map(|table| {
                let mut kinds = DriveKinds::new();
                for (letter, kind) in (b'A'..=b'Z').zip(table) {
                    kinds.set(char::from(letter), kind.to_core());
                }
                TaskOutcome::DriveKinds(kinds)
            }),
            TaskKind::FilterNames { location, text } => {
                filter_names(location, text, self.options, ctx).map(TaskOutcome::FilterSet)
            }
            // U4 (계획 Step C2 골격, C7 · C8 에서 채움).
            TaskKind::EnumerateColumn { folder, sort } => {
                column_enum::enumerate_column(folder, sort, self.options, self.batch, ctx)
            }
            TaskKind::OpenItems(items) => column_enum::open_items(self.owner(), items, ctx),
            TaskKind::LoadPreviewInfo { item, thumbnail_px } => {
                preview_info::load_preview_info(item, *thumbnail_px, ctx)
                    .map(|info| TaskOutcome::PreviewInfo(Box::new(info)))
            }
            TaskKind::LoadDetails(target) => {
                details::load_details(target, ctx).map(TaskOutcome::Details)
            }
            TaskKind::PrepareGraphics => match self.graphics_preparer() {
                Some(prepare) => prepare(ctx).map(|()| TaskOutcome::Done),
                None => Err(AppError::unsupported("그래픽 장치 준비 함수가 없습니다")),
            },
            TaskKind::Verification(id) => {
                return match &self.verifier {
                    Some(verify) => verify(*id, ctx),
                    None => TaskOutcome::Failed(AppError::unsupported(format!(
                        "{} 검증 실행기가 없습니다",
                        id.code()
                    ))),
                };
            }
        };
        match result {
            Ok(outcome) => outcome,
            Err(error) if error.kind == ErrorKind::Cancelled => TaskOutcome::Cancelled,
            Err(error) => TaskOutcome::Failed(error),
        }
    }
}

/// 폴더 열거 (BR-F-70 · 72, LC-02 적응형 묶음). 중간 묶음은 `ctx.emit(Items(_, false))`, 마지막 묶음은
/// 반환 (`Items(_, true)`). 취소되면 `Cancelled` 오류.
pub fn enumerate(
    location: &Location,
    options: EnumOptions,
    policy: BatchPolicy,
    ctx: &TaskContext<'_>,
) -> AppResult<TaskOutcome> {
    let last = enumerate_with(
        location,
        options,
        policy,
        ctx,
        SFGAO_FOLDER.0,
        &mut |_, _| {},
        &mut |batch| ctx.emit(TaskOutcome::Items(batch, false)),
    )?;
    Ok(TaskOutcome::Items(last, true))
}

/// 열거 항목 1개의 셸 문맥 (U4 열 열거 [`crate::column_enum`] 이 항목 값을 더 채울 때 씀).
pub(crate) struct ChildContext<'a> {
    /// 열거 중인 셸 폴더.
    pub folder: &'a IShellFolder,
    /// 그 폴더 기준 상대 PIDL.
    pub child: &'a Pidl,
    /// 폴더가 빠른 아이콘 인덱스 (`IShellIcon`) 를 주는지.
    pub has_quick_icons: bool,
    /// 요청한 속성 중 참인 것 (`SFGAO_*`, 조회 실패 = 0).
    pub attributes: u32,
}

/// 적응형 묶음 열거의 공통 부분 (U1 [`enumerate`] · U4 열 열거). 항목마다 `on_item` 으로 값을 더 채우고,
/// 묶음이 차면 `on_batch` 로 넘긴다. 반환 = 마지막 묶음 (넘기지 않은 나머지). `attributes` = 항목마다 물을
/// 속성 (`SFGAO_FOLDER` 는 항상 포함). 항목마다 취소 확인 (BR-F-34, 취소 = `Cancelled` 오류).
pub(crate) fn enumerate_with(
    location: &Location,
    options: EnumOptions,
    policy: BatchPolicy,
    ctx: &TaskContext<'_>,
    attributes: u32,
    on_item: &mut dyn FnMut(&mut Item, &ChildContext<'_>),
    on_batch: &mut dyn FnMut(Vec<Item>),
) -> AppResult<Vec<Item>> {
    let folder_pidl = match location {
        Location::ThisPc => Pidl::known_folder(&FOLDERID_ComputerFolder)?,
        Location::Item { id, .. } => delegate_target(Pidl::from_item_id(id)?),
    };
    // SAFETY: 소유한 올바른 절대 PIDL (빈 PIDL = 바탕 화면도 허용), 바인드 문맥 없음.
    let folder: IShellFolder =
        unsafe { SHBindToObject(None, folder_pidl.as_ptr(), None) }.or_shell("폴더 열기")?;
    let quick_icons = folder.cast::<IShellIcon>().ok();
    let mut flags = SHCONTF_FOLDERS.0 | SHCONTF_NONFOLDERS.0;
    if options.include_hidden {
        flags |= SHCONTF_INCLUDEHIDDEN.0;
    }
    let mut list: Option<IEnumIDList> = None;
    // SAFETY: 소유 창 없음 (대화상자 금지), out 포인터는 지역 변수.
    let hr = unsafe { folder.EnumObjects(HWND::default(), flags as u32, &mut list) };
    if hr.is_err() {
        return Err(crate::boundary::shell_error(hr, "폴더 항목 열거 시작"));
    }
    // S_FALSE = 항목 없음 (열거자 없음).
    let Some(list) = list else {
        return Ok(Vec::new());
    };
    let mask = attributes | SFGAO_FOLDER.0;
    let mut batch: Vec<Item> = Vec::new();
    let mut first_batch = true;
    let mut batch_started = Instant::now();
    loop {
        if ctx.is_cancelled() {
            return Err(AppError::cancelled());
        }
        let mut slot = [std::ptr::null_mut::<ITEMIDLIST>(); 1];
        let mut fetched = 0u32;
        // SAFETY: 1칸 배열과 받은 개수 변수 (지역).
        let hr = unsafe { list.Next(&mut slot, Some(&mut fetched)) };
        if hr.is_err() {
            return Err(crate::boundary::shell_error(hr, "폴더 항목 열거"));
        }
        if hr != S_OK || fetched == 0 {
            break;
        }
        // SAFETY: 열거자가 넘긴 CoTaskMemAlloc 상대 PIDL, 소유권을 받는다.
        let Some(child) = (unsafe { Pidl::from_raw(slot[0]) }) else {
            continue;
        };
        let (mut item, found) =
            describe_child_with(&folder, quick_icons.as_ref(), &folder_pidl, &child, mask)?;
        on_item(
            &mut item,
            &ChildContext {
                folder: &folder,
                child: &child,
                has_quick_icons: quick_icons.is_some(),
                attributes: found,
            },
        );
        batch.push(item);
        if policy.should_flush(first_batch, batch.len(), batch_started.elapsed()) {
            on_batch(std::mem::take(&mut batch));
            first_batch = false;
            batch_started = Instant::now();
        }
    }
    Ok(batch)
}

/// 열거 항목 1개 → `Item` (절대 PIDL · 표시 이름 · 폴더 여부 · 빠른 아이콘 인덱스).
fn describe_child(
    folder: &IShellFolder,
    quick_icons: Option<&IShellIcon>,
    folder_pidl: &Pidl,
    child: &Pidl,
) -> AppResult<Item> {
    describe_child_with(folder, quick_icons, folder_pidl, child, SFGAO_FOLDER.0)
        .map(|(item, _)| item)
}

/// [`describe_child`] + 속성 `mask` 조회 결과 (참인 속성, 조회 실패 = 0).
fn describe_child_with(
    folder: &IShellFolder,
    quick_icons: Option<&IShellIcon>,
    folder_pidl: &Pidl,
    child: &Pidl,
    mask: u32,
) -> AppResult<(Item, u32)> {
    let mut attributes = mask;
    // SAFETY: 이 폴더가 열거한 상대 PIDL 1개, 속성 변수는 지역.
    let found = if unsafe { folder.GetAttributesOf(&[child.as_ptr()], &mut attributes) }.is_ok() {
        attributes & mask
    } else {
        0
    };
    let is_folder = found & SFGAO_FOLDER.0 != 0;
    let name = display_name(folder, child).unwrap_or_default();
    let file_name = file_name(folder, child);
    let icon = quick_icons.and_then(|icons| quick_icon_index(icons, child));
    let absolute = folder_pidl.join(child.as_ptr())?;
    Ok((
        Item {
            id: absolute.to_item_id(),
            name,
            is_folder,
            icon,
            file_name,
            size: None,
            modified: None,
            type_text: None,
            kind: ItemKind::from_folder_flag(is_folder),
        },
        found,
    ))
}

/// 폴더 안 표시 이름 (`SHGDN_NORMAL | SHGDN_INFOLDER`).
fn display_name(folder: &IShellFolder, child: &Pidl) -> AppResult<String> {
    folder_item_name(folder, child, SHGDNF(SHGDN_NORMAL.0 | SHGDN_INFOLDER.0))
}

/// 확장자를 포함한 파일 이름 (`SHGDN_INFOLDER | SHGDN_FORPARSING`, BR-N-27). 가상 항목 (`::{GUID}`) ·
/// 드라이브 (`C:\`) 처럼 경로 문자가 든 파싱 이름은 파일 이름이 아니라 `None`.
fn file_name(folder: &IShellFolder, child: &Pidl) -> Option<String> {
    let name =
        folder_item_name(folder, child, SHGDNF(SHGDN_INFOLDER.0 | SHGDN_FORPARSING.0)).ok()?;
    (!name.is_empty() && !name.contains(['\\', '/', ':'])).then_some(name)
}

/// 폴더 안 항목 이름 (`flags` = `SHGDN_*` 조합).
fn folder_item_name(folder: &IShellFolder, child: &Pidl, flags: SHGDNF) -> AppResult<String> {
    let mut name = STRRET::default();
    // SAFETY: 이 폴더의 상대 PIDL, STRRET 은 지역 변수.
    unsafe { folder.GetDisplayNameOf(child.as_ptr(), flags, &mut name) }
        .or_shell("항목 이름 읽기")?;
    let mut text = PWSTR::null();
    // SAFETY: 방금 받은 STRRET (StrRetToStrW 가 내부 메모리를 해제), 같은 상대 PIDL, out 문자열은 지역.
    unsafe { StrRetToStrW(&mut name, Some(child.as_ptr()), &mut text) }
        .or_shell("항목 이름 변환")?;
    // SAFETY: StrRetToStrW 가 CoTaskMemAlloc 으로 돌려준 문자열.
    Ok(unsafe { take_co_string(text) })
}

/// 폴더가 빨리 알려 주는 아이콘 인덱스 (`IShellIcon::GetIconOf` 가 `S_OK` 일 때만, `S_FALSE` = 모름).
fn quick_icon_index(icons: &IShellIcon, child: &Pidl) -> Option<i32> {
    let mut index = 0i32;
    // SAFETY: 원시 vtable 호출 (S_FALSE 를 성공과 구분하려고): 살아 있는 인터페이스, 이 폴더의 상대 PIDL,
    // out 변수는 지역. 래퍼 `GetIconOf` 는 S_FALSE 도 Ok 로 접어 쓰레기 인덱스를 돌려줄 수 있다.
    let hr = unsafe {
        (Interface::vtable(icons).GetIconOf)(
            Interface::as_raw(icons),
            child.as_ptr(),
            GIL_FORSHELL,
            &mut index,
        )
    };
    (hr == S_OK).then_some(index)
}

/// 아이콘 인덱스 조회 (BR-F-72, Low 우선순위). 찾은 항목만 돌려주고 (빠진 항목 = 기본 아이콘), 항목마다
/// 취소를 확인한다 (취소되면 그때까지 찾은 것만).
pub fn icons(ids: &[ItemId], ctx: &TaskContext<'_>) -> TaskOutcome {
    let mut found = Vec::with_capacity(ids.len());
    for id in ids {
        if ctx.is_cancelled() {
            return TaskOutcome::Cancelled;
        }
        if let Some(index) = icon_index(id) {
            found.push((id.clone(), index));
        }
    }
    TaskOutcome::Icons(found)
}

/// 시스템 이미지 목록 인덱스 (`SHGetFileInfoW` + `SHGFI_PIDL | SHGFI_SYSICONINDEX`).
pub fn icon_index(id: &ItemId) -> Option<i32> {
    let pidl = Pidl::from_item_id(id).ok()?;
    let mut info = SHFILEINFOW::default();
    // SAFETY: SHGFI_PIDL 이면 첫 인수는 PIDL 포인터 (소유한 올바른 절대 PIDL), 정보 구조체는 지역 변수.
    let list = unsafe {
        SHGetFileInfoW(
            PCWSTR(pidl.as_ptr().cast::<u16>()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_PIDL | SHGFI_SYSICONINDEX,
        )
    };
    (list != 0).then_some(info.iIcon)
}

/// 경로 해석 결과 (BR-N-04, shell 지역 타입 → Phase C 에서 core `ResolvedTarget` 으로 연결).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedPath {
    /// 폴더처럼 열리는 항목 (zip 포함) = 그 위치로 이동.
    Folder(Location),
    /// 파일 = 상위 폴더로 이동 + 도착 뒤 그 항목 선택 (실행하지 않음).
    File {
        /// 상위 폴더 위치.
        parent: Location,
        /// 파일 항목 (절대 PIDL).
        item: ItemId,
    },
}

impl ResolvedPath {
    /// 폴더만 받는 호출 측용 (U1 의미: 명령줄 시작 위치 · 트리 루트 · 검증). 파일 = `Unsupported`.
    pub fn into_folder(self) -> AppResult<Location> {
        match self {
            Self::Folder(location) => Ok(location),
            Self::File { item, .. } => Err(AppError::unsupported(format!(
                "폴더가 아닙니다 (항목 식별자 {}바이트)",
                item.as_bytes().len()
            ))),
        }
    }
}

/// 주소 입력 분류 (BR-N-01 의 shell 사본: 해석 경로 선택용). core `classify` (Phase A) 와 같은 순서이고,
/// 병합 뒤 Phase C 에서 core 함수로 바꿀 수 있다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputShape {
    Empty,
    /// `shell:` (대소문자 무시).
    ShellName,
    /// `file:`.
    FileUri,
    /// 그 밖의 `<scheme>:` (2자 이상) = 거부 (해석 · 실행 없음).
    OtherUri,
    /// `\\` 또는 `//`.
    Unc,
    /// 드라이브 문자 + `:`.
    Absolute,
    /// 그 밖 전부 (`sub`, `..\x`, `::{GUID}` 등).
    Relative,
}

fn starts_with_ignore_case(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// `<scheme>:` 의 scheme 길이 (영문자로 시작하고 영문자 · 숫자 · `+` · `-` · `.` 로 이어진 뒤 `:`). 없으면 0.
fn scheme_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    if !bytes.first().is_some_and(u8::is_ascii_alphabetic) {
        return 0;
    }
    let len = bytes
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        .count();
    if bytes.get(len) == Some(&b':') {
        len
    } else {
        0
    }
}

fn input_shape(text: &str) -> InputShape {
    if text.is_empty() {
        InputShape::Empty
    } else if starts_with_ignore_case(text, "shell:") {
        InputShape::ShellName
    } else if starts_with_ignore_case(text, "file:") {
        InputShape::FileUri
    } else if scheme_len(text) >= 2 {
        InputShape::OtherUri
    } else if text.starts_with(r"\\") || text.starts_with("//") {
        InputShape::Unc
    } else if scheme_len(text) == 1 {
        InputShape::Absolute
    } else {
        InputShape::Relative
    }
}

/// 앞뒤 공백 제거 + 전체를 감싼 큰따옴표 1쌍 제거 (BR-N-01).
fn clean_input(text: &str) -> &str {
    let trimmed = text.trim();
    trimmed
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .map_or(trimmed, str::trim)
}

/// 경로 해석 (BR-F-82, BR-N-01 ~ 04): 문자열 → 도달 가능한 폴더 또는 파일. 작업 스레드 전용.
///
/// 1. 앞뒤 공백 · 감싼 큰따옴표 제거, 환경 변수 확장 (`%USERPROFILE%` 등, 정의 안 된 변수는 그대로)
/// 2. 분류: 다른 스킴 (`http:` 등) = 해석 없이 `Unsupported`. `shell:` · `file:` = 셸 이름 해석,
///    드라이브 · UNC = 정규화 (`C:x` → `C:\x`, `/` → `\`) 후 셸 이름 해석
/// 3. 상대 경로: `base` 가 있으면 (1) 그 폴더 안에서 해석 (앞쪽 `..` 은 상위로, zip 내부 · 가상 폴더 포함)
///    (2) 실패하면 입력 전체를 셸 이름으로 1회 더 해석 (BR-N-02 · 03). `base` 가 없으면 U1 그대로 프로세스
///    현재 폴더 기준 절대 경로로 (명령줄 인수용)
/// 4. 파일 시스템 경로면 속성을 읽어 도달성 확인 (응답 없는 UNC 는 여기서 오래 걸려도 작업 스레드)
/// 5. `SFGAO_FOLDER` (zip 포함) = [`ResolvedPath::Folder`], 그 밖 = [`ResolvedPath::File`]
pub fn resolve_path(
    text: &str,
    base: Option<&Location>,
    ctx: &TaskContext<'_>,
) -> AppResult<ResolvedPath> {
    let input = clean_input(text);
    if input.is_empty() {
        return Err(AppError::not_found("빈 경로"));
    }
    let expanded = expand_environment(input);
    let pidl = match input_shape(&expanded) {
        InputShape::Empty => return Err(AppError::not_found("빈 경로")),
        InputShape::OtherUri => {
            return Err(AppError::unsupported(format!(
                "주소창에서 열 수 없는 형식입니다: {input}"
            )));
        }
        InputShape::ShellName | InputShape::FileUri => parse_name(&expanded, input)?,
        InputShape::Unc | InputShape::Absolute => parse_name(&normalize(&expanded), input)?,
        InputShape::Relative => match base {
            Some(base) => match parse_in_base(base, &expanded, ctx) {
                Ok(pidl) => pidl,
                Err(error) if error.is_cancelled() => return Err(error),
                Err(_) => parse_name(&expanded, input)?,
            },
            None => parse_name(&absolutize(&expanded), input)?,
        },
    };
    if ctx.is_cancelled() {
        return Err(AppError::cancelled());
    }
    // 도달성 확인은 실제 경로 (드라이브 · UNC) 일 때만: 파일 시스템 속성을 가진 셸 폴더 중 경로가 `::{CLSID}`
    // 인 것 (자주 사용하는 폴더 등, N18 실측) 은 속성 읽기가 항상 실패한다.
    if let Some(path) = pidl.file_system_path().filter(|p| is_path_shaped(p)) {
        std::fs::metadata(Path::new(&path))
            .map_err(|e| AppError::io(format!("경로에 접근할 수 없습니다: {input} ({e})")))?;
    }
    let folder = is_folder(&pidl)?;
    if ctx.is_cancelled() {
        return Err(AppError::cancelled());
    }
    if folder {
        return Ok(ResolvedPath::Folder(pidl.to_location()));
    }
    let parent = pidl
        .parent()
        .ok_or_else(|| AppError::not_found(format!("상위 폴더 없음: {input}")))?;
    Ok(ResolvedPath::File {
        parent: parent.to_location(),
        item: pidl.to_item_id(),
    })
}

/// 빠른 액세스 (Frequent Places `{3936E9E4-...}`) · 홈 (`{679F85CB-...}`) 루트 아래 항목의 실제 위치 (FR-30,
/// 이슈 #1). 이 루트의 항목은 대리 (delegate) 항목이라, 그 PIDL 뒤에 자식 상대 PIDL 을 붙이면 셸이 자식을
/// 무시하고 대리 항목 자신 (예: 바탕 화면) 으로 해석한다. 그래서 칼럼뷰에서 바탕 화면 → a → b 로 내려가도
/// 열이 계속 같은 폴더를 보였다. 대리 항목이면 파싱 이름을 다시 해석한 실제 PIDL 을 돌려주고, 아니거나
/// 해석에 실패하면 받은 PIDL 그대로.
pub(crate) fn delegate_target(pidl: Pidl) -> Pidl {
    if !is_delegate_root(&pidl.to_bytes()) {
        return pidl;
    }
    let Ok(name) = pidl.parsing_name() else {
        return pidl;
    };
    parse_name(&name, &name).unwrap_or(pidl)
}

/// 첫 구간이 빠른 액세스 · 홈 루트 폴더 항목 (`0x1F` + CLSID) 이고 그 아래 구간이 더 있는지.
pub fn is_delegate_root(bytes: &[u8]) -> bool {
    /// Frequent Places Folder `{3936E9E4-D92C-4EEE-A85A-BC16D5EA0819}` (GUID 메모리 배치).
    const FREQUENT_PLACES: [u8; 16] = [
        0xE4, 0xE9, 0x36, 0x39, 0x2C, 0xD9, 0xEE, 0x4E, 0xA8, 0x5A, 0xBC, 0x16, 0xD5, 0xEA, 0x08,
        0x19,
    ];
    /// 홈 `{679F85CB-0220-4080-B29B-5540CC05AAB6}`.
    const HOME: [u8; 16] = [
        0xCB, 0x85, 0x9F, 0x67, 0x20, 0x02, 0x80, 0x40, 0xB2, 0x9B, 0x55, 0x40, 0xCC, 0x05, 0xAA,
        0xB6,
    ];
    let Some(head) = bytes.get(..2) else {
        return false;
    };
    let first = usize::from(u16::from_le_bytes([head[0], head[1]]));
    if first < 20 || bytes.len() < first + 4 || bytes[2] != 0x1F {
        return false;
    }
    let clsid = &bytes[4..20];
    let below = u16::from_le_bytes([bytes[first], bytes[first + 1]]) != 0;
    below && (clsid == FREQUENT_PLACES || clsid == HOME)
}

/// 셸 이름 해석 (`SHParseDisplayName`, 바탕 화면 기준).
fn parse_name(target: &str, input: &str) -> AppResult<Pidl> {
    let mut raw = std::ptr::null_mut();
    // SAFETY: NUL 로 끝나는 경로 문자열 (HSTRING), 바인드 문맥 없음, out PIDL 은 지역 변수.
    unsafe { SHParseDisplayName(&HSTRING::from(target), None, &mut raw, 0, None) }
        .or_shell(&format!("경로를 해석하지 못했습니다: {input}"))?;
    // SAFETY: SHParseDisplayName 이 돌려준 CoTaskMemAlloc 절대 PIDL.
    unsafe { Pidl::from_raw(raw) }
        .ok_or_else(|| AppError::not_found(format!("경로 항목 없음: {input}")))
}

/// 기준 위치 폴더 안에서 상대 경로 해석 (BR-N-02 (1), BR-N-03). 정규화 (`/` → `\`, 가운데 `.` · `..`
/// 정리) 뒤 앞쪽 `..` 마다 기준 PIDL 을 한 단계 올리고, 남은 부분을 그 폴더의 `ParseDisplayName` 으로
/// 해석한다 (zip 내부 · 가상 폴더도 셸 폴더면 가능). 남은 부분이 없으면 (`.` · `..`) 그 폴더 자체.
fn parse_in_base(base: &Location, relative: &str, ctx: &TaskContext<'_>) -> AppResult<Pidl> {
    let mut folder_pidl = Pidl::from_location(base)?;
    let normalized = normalize(relative);
    let mut rest = normalized.as_str();
    loop {
        let (head, tail) = rest.split_once('\\').unwrap_or((rest, ""));
        if head != ".." {
            break;
        }
        folder_pidl = folder_pidl
            .parent()
            .ok_or_else(|| AppError::not_found("기준 위치보다 위로 갈 수 없습니다"))?;
        rest = tail;
    }
    if rest.is_empty() {
        return Ok(folder_pidl);
    }
    if ctx.is_cancelled() {
        return Err(AppError::cancelled());
    }
    let folder = bind_folder(&folder_pidl)?;
    let mut child = std::ptr::null_mut();
    // SAFETY: 살아 있는 셸 폴더, 소유 창 없음 (대화상자 금지), 바인드 문맥 없음, NUL 로 끝나는 이름 (HSTRING),
    // out PIDL 은 지역 변수, 속성 요청 없음 (null).
    unsafe {
        folder.ParseDisplayName(
            HWND::default(),
            None::<&IBindCtx>,
            &HSTRING::from(rest),
            None,
            &mut child,
            std::ptr::null_mut(),
        )
    }
    .or_shell("기준 폴더 안에서 경로 해석")?;
    // SAFETY: ParseDisplayName 이 돌려준 CoTaskMemAlloc 상대 PIDL.
    let child = unsafe { Pidl::from_raw(child) }
        .ok_or_else(|| AppError::not_found("기준 폴더 안 항목 없음"))?;
    folder_pidl.join(child.as_ptr())
}

/// 절대 PIDL 의 셸 폴더 (`IShellFolder`).
fn bind_folder(pidl: &Pidl) -> AppResult<IShellFolder> {
    // SAFETY: 소유한 올바른 절대 PIDL (빈 PIDL = 바탕 화면도 허용), 바인드 문맥 없음.
    unsafe { SHBindToObject(None, pidl.as_ptr(), None) }.or_shell("폴더 열기")
}

/// 절대 PIDL 이 폴더 (`SFGAO_FOLDER`) 인지.
fn is_folder(pidl: &Pidl) -> AppResult<bool> {
    let mut last: *mut ITEMIDLIST = std::ptr::null_mut();
    // SAFETY: 소유한 올바른 절대 PIDL. `last` 는 pidl 안을 가리키는 포인터라 해제하지 않는다.
    let parent: IShellFolder =
        unsafe { SHBindToParent(pidl.as_ptr(), Some(&mut last)) }.or_shell("상위 폴더 열기")?;
    let mut attributes = SFGAO_FOLDER.0;
    // SAFETY: 위에서 받은 상대 PIDL 1개 (pidl 이 살아 있는 동안 유효), 속성 변수는 지역.
    unsafe { parent.GetAttributesOf(&[last.cast_const()], &mut attributes) }
        .or_shell("항목 속성 읽기")?;
    Ok(attributes & SFGAO_FOLDER.0 != 0)
}

/// 환경 변수 확장 (`%LOCALAPPDATA%` 등). 실패하면 그대로.
fn expand_environment(text: &str) -> String {
    if !text.contains('%') {
        return text.to_owned();
    }
    let source = HSTRING::from(text);
    // SAFETY: NUL 로 끝나는 원본, 버퍼 없이 필요한 길이만 묻는다.
    let needed = unsafe { ExpandEnvironmentStringsW(&source, None) } as usize;
    if needed == 0 {
        return text.to_owned();
    }
    let mut buffer = vec![0u16; needed];
    // SAFETY: 같은 원본, 버퍼 길이는 슬라이스가 알려 준다.
    let written = unsafe { ExpandEnvironmentStringsW(&source, Some(&mut buffer)) } as usize;
    if written == 0 || written > buffer.len() {
        return text.to_owned();
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..len])
}

/// 드라이브 · UNC · 셸 경로가 아닌 상대 경로를 현재 폴더 기준 절대 경로로 (파일 시스템 조회 없음).
/// 기준 위치가 없는 해석 (명령줄 인수, U1) 에만 쓴다 (주소창 입력은 BR-N-03 기준 위치).
fn absolutize(text: &str) -> String {
    let shell_style = text.contains(':') || text.starts_with('\\') || text.starts_with('/');
    if shell_style {
        return text.to_owned();
    }
    std::path::absolute(text).map_or_else(|_| text.to_owned(), |p| p.display().to_string())
}

/// breadcrumb 구간 1개 (shell 지역 타입 → Phase C 에서 core `Crumb`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrumbName {
    /// 그 구간까지의 절대 PIDL.
    pub id: ItemId,
    /// 표시 이름.
    pub name: String,
}

/// 위치 설명 (BR-N-06 · 07, shell 지역 타입 → Phase C 에서 core `Description`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathDescription {
    /// 바탕 화면 루트를 뺀 앞부분 구간 (짧은 것부터, 마지막 = 위치 자신). 위치가 바탕 화면이면 1구간.
    pub crumbs: Vec<CrumbName>,
    /// 편집 문자열: 파싱 이름이 드라이브 · UNC 경로 모양이면 그것 (zip 내부 포함), 아니면 표시 이름.
    pub edit_text: String,
}

/// 위치 설명 만들기 (BR-N-06 · 07, key `Describe(pane)`): 구간마다 표시 이름 조회 (구간 사이 취소 확인).
pub fn describe(location: &Location, ctx: &TaskContext<'_>) -> AppResult<PathDescription> {
    let pidl = Pidl::from_location(location)?;
    let mut prefixes = pidl.prefixes()?;
    if prefixes.is_empty() {
        // 바탕 화면 자체 = "바탕 화면" 1구간.
        prefixes.push(Pidl::from_bytes(&pidl.to_bytes())?);
    }
    let mut crumbs = Vec::with_capacity(prefixes.len());
    for prefix in &prefixes {
        if ctx.is_cancelled() {
            return Err(AppError::cancelled());
        }
        let name = prefix
            .display_name()
            .or_else(|_| prefix.parsing_name())
            .unwrap_or_default();
        crumbs.push(CrumbName {
            id: prefix.to_item_id(),
            name,
        });
    }
    if ctx.is_cancelled() {
        return Err(AppError::cancelled());
    }
    let parsing = pidl.parsing_name().unwrap_or_default();
    let edit_text = if is_path_shaped(&parsing) {
        parsing
    } else {
        crumbs.last().map(|c| c.name.clone()).unwrap_or_default()
    };
    Ok(PathDescription { crumbs, edit_text })
}

/// 폴더 능력 (U3 BR-O-10 · 17, Step O8): 파일 시스템 폴더 (`SFGAO_FILESYSTEM`, 새 폴더 가능) · 셸 드롭을
/// 받는 위치 (`SFGAO_DROPTARGET`, zip 포함, 붙여넣기 가능). 조회 실패 = 모두 아님 (버튼 비활성).
pub fn folder_caps(location: &Location) -> FolderCaps {
    let item = match Pidl::from_location(location) {
        Ok(pidl) if !search::is_results_folder(&pidl) => pidl.shell_item(),
        _ => return FolderCaps::default(),
    };
    let item = match item {
        Ok(item) => item,
        Err(_) => return FolderCaps::default(),
    };
    // SAFETY: 살아 있는 셸 항목, 요청 비트만 돌려받는다 (S_FALSE = 일부만 있음, 성공으로 처리).
    let attributes = unsafe { item.GetAttributes(SFGAO_FILESYSTEM | SFGAO_DROPTARGET) }
        .map_or(0, |flags| flags.0);
    FolderCaps {
        file_system: attributes & SFGAO_FILESYSTEM.0 != 0,
        accepts_paste: attributes & SFGAO_DROPTARGET.0 != 0,
    }
}

/// 드라이브 경로 (`C:\...`) 또는 UNC (`\\...`) 모양인지.
fn is_path_shaped(text: &str) -> bool {
    let bytes = text.as_bytes();
    let drive =
        bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\';
    drive || text.starts_with(r"\\")
}

/// 하위 폴더 열거 (BR-N-08 구간 메뉴 · BR-N-09 자동 완성, key `CrumbMenu(pane)` · `Complete(pane)`).
///
/// 폴더 (`SFGAO_FOLDER`) 만 돌려주고, 파일 겸 폴더 (`SFGAO_STREAM`, zip 등) 는 `include_zip` 일 때만 넣는다.
/// 숨김 항목 = `options.include_hidden` (표시 옵션). 순서 = 셸 열거 순서 (이름순 정렬은 core · 화면 계층).
/// 항목마다 취소 확인.
pub fn list_subfolders(
    location: &Location,
    include_zip: bool,
    options: EnumOptions,
    ctx: &TaskContext<'_>,
) -> AppResult<Vec<Item>> {
    let folder_pidl = Pidl::from_location(location)?;
    let folder = bind_folder(&folder_pidl)?;
    let mut flags = SHCONTF_FOLDERS.0;
    if include_zip {
        // zip 은 열거자에 따라 파일 쪽으로 나올 수 있어 함께 열거하고 속성으로 거른다.
        flags |= SHCONTF_NONFOLDERS.0;
    }
    if options.include_hidden {
        flags |= SHCONTF_INCLUDEHIDDEN.0;
    }
    let mut list: Option<IEnumIDList> = None;
    // SAFETY: 소유 창 없음 (대화상자 금지), out 포인터는 지역 변수.
    let hr = unsafe { folder.EnumObjects(HWND::default(), flags as u32, &mut list) };
    if hr.is_err() {
        return Err(crate::boundary::shell_error(hr, "하위 폴더 열거 시작"));
    }
    let Some(list) = list else {
        return Ok(Vec::new());
    };
    let quick_icons = folder.cast::<IShellIcon>().ok();
    let mut folders = Vec::new();
    loop {
        if ctx.is_cancelled() {
            return Err(AppError::cancelled());
        }
        let mut slot = [std::ptr::null_mut::<ITEMIDLIST>(); 1];
        let mut fetched = 0u32;
        // SAFETY: 1칸 배열과 받은 개수 변수 (지역).
        let hr = unsafe { list.Next(&mut slot, Some(&mut fetched)) };
        if hr.is_err() {
            return Err(crate::boundary::shell_error(hr, "하위 폴더 열거"));
        }
        if hr != S_OK || fetched == 0 {
            break;
        }
        // SAFETY: 열거자가 넘긴 CoTaskMemAlloc 상대 PIDL, 소유권을 받는다.
        let Some(child) = (unsafe { Pidl::from_raw(slot[0]) }) else {
            continue;
        };
        let mut attributes = SFGAO_FOLDER.0 | SFGAO_STREAM.0;
        // SAFETY: 이 폴더가 열거한 상대 PIDL 1개, 속성 변수는 지역.
        let known = unsafe { folder.GetAttributesOf(&[child.as_ptr()], &mut attributes) }.is_ok();
        let is_folder = known && attributes & SFGAO_FOLDER.0 != 0;
        let is_zip_like = attributes & SFGAO_STREAM.0 != 0;
        if is_folder && (include_zip || !is_zip_like) {
            folders.push(describe_child(
                &folder,
                quick_icons.as_ref(),
                &folder_pidl,
                &child,
            )?);
        }
    }
    Ok(folders)
}

/// 존재하는 가장 가까운 상위 찾기 (BR-N-48, AC-30-3, key `Pane(pane)`).
///
/// 앞부분을 가까운 것부터 확인한다: 파일 시스템 경로가 있으면 속성 읽기 (U1 도달성 확인), 없으면 (zip
/// 내부 · 가상 폴더) 셸 폴더로 열리는지. 드라이브 · 공유 루트 (가장 바깥 파일 시스템 앞부분) 보다 위로는
/// 가지 않고 내 PC 를 돌려준다. 위치 자신은 확인하지 않는다. 단계마다 취소 확인.
pub fn find_existing_ancestor(location: &Location, ctx: &TaskContext<'_>) -> AppResult<Location> {
    let pidl = match location {
        Location::ThisPc => return Ok(Location::ThisPc),
        Location::Item { id, .. } => Pidl::from_item_id(id)?,
    };
    let mut ancestors = pidl.prefixes()?;
    ancestors.pop();
    let paths: Vec<Option<String>> = ancestors.iter().map(Pidl::file_system_path).collect();
    let file_system_root = paths.iter().position(Option::is_some);
    for (index, ancestor) in ancestors.iter().enumerate().rev() {
        if ctx.is_cancelled() {
            return Err(AppError::cancelled());
        }
        let reachable = match (&paths[index], file_system_root) {
            (Some(path), _) => std::fs::metadata(Path::new(path)).is_ok(),
            // 드라이브 · 공유 루트 위 (내 PC · 네트워크 등) = 더 올라가지 않음.
            (None, Some(root)) if index < root => break,
            (None, _) => bind_folder(ancestor).is_ok(),
        };
        if reachable {
            if ctx.is_cancelled() {
                return Err(AppError::cancelled());
            }
            return Ok(ancestor.to_location());
        }
    }
    Ok(Location::ThisPc)
}

/// 드라이브 문자 종류 (LC-22, shell 지역 타입 → Phase C 에서 core `DriveKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveType {
    /// 고정 디스크 · RAM 디스크.
    Local,
    /// 이동식 · CD/DVD.
    Removable,
    /// 네트워크 드라이브 (연결이 끊긴 매핑 포함).
    Remote,
    /// 드라이브 없음 · 종류 모름.
    Unknown,
}

/// `GetDriveTypeW` 반환값 (WinBase.h `DRIVE_*`, `Win32_System_WindowsProgramming` feature 없이 쓰려고 값만).
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;
const DRIVE_RAMDISK: u32 = 6;

impl DriveType {
    /// `GetDriveTypeW` 값 → 종류.
    pub fn from_win32(value: u32) -> Self {
        match value {
            DRIVE_FIXED | DRIVE_RAMDISK => Self::Local,
            DRIVE_REMOVABLE | DRIVE_CDROM => Self::Removable,
            DRIVE_REMOTE => Self::Remote,
            _ => Self::Unknown,
        }
    }
}

/// 드라이브 문자 A ~ Z 종류 표 (LC-22, BR-N-62, key `DriveKinds`). `GetLogicalDrives` 에 없는 문자 =
/// `Unknown`, 있는 문자만 `GetDriveTypeW` 로 조회한다 (문자마다 취소 확인). 작업 스레드 전용 (UI 는 결과 표만).
pub fn drive_types(ctx: &TaskContext<'_>) -> AppResult<[DriveType; 26]> {
    let mut table = [DriveType::Unknown; 26];
    // SAFETY: 인수 없는 조회 함수.
    let present = unsafe { GetLogicalDrives() };
    for (index, kind) in table.iter_mut().enumerate() {
        if ctx.is_cancelled() {
            return Err(AppError::cancelled());
        }
        if present & (1 << index) == 0 {
            continue;
        }
        let root = format!("{}:\\", char::from(b'A' + index as u8));
        // SAFETY: NUL 로 끝나는 드라이브 루트 문자열 (HSTRING).
        let value = unsafe { GetDriveTypeW(&HSTRING::from(root)) };
        *kind = DriveType::from_win32(value);
    }
    Ok(table)
}

impl DriveType {
    /// core 드라이브 종류 (변형 4개 1:1, LC-22).
    pub fn to_core(self) -> DriveKind {
        match self {
            DriveType::Local => DriveKind::Local,
            DriveType::Removable => DriveKind::Removable,
            DriveType::Remote => DriveKind::Remote,
            DriveType::Unknown => DriveKind::Unknown,
        }
    }
}

/// `ListSubfolders` 대상의 하위 폴더 (BR-N-08 · 09). 경로 대상 (자동 완성 상위 부분) 은 먼저 기준 위치로
/// 해석해 폴더를 얻는다 (파일 = `Unsupported`). 숨김 항목 = 실행기 옵션 또는 지금 Windows 표시 옵션
/// (`SHGetSetSettings` 읽기, BR-N-26: 다음 열거부터 반영).
pub fn list_target_subfolders(
    target: &ListTarget,
    include_zip: bool,
    options: EnumOptions,
    ctx: &TaskContext<'_>,
) -> AppResult<Vec<Item>> {
    let location = match target {
        ListTarget::Location(location) => location.clone(),
        ListTarget::Path(request) => {
            resolve_path(&request.text, request.base.as_ref(), ctx)?.into_folder()?
        }
    };
    let options = EnumOptions {
        include_hidden: options.include_hidden || display::read_display_options().show_hidden,
    };
    list_subfolders(&location, include_zip, options, ctx)
}

/// 이름 필터 통과 집합 (조건부 대안 LC-16, key `Filter(pane)`): 위치 전체를 열거해 (묶음을 보내지 않고 모음)
/// core `FilterSet::compute` 로 계산한다. 숨김 항목 = [`list_target_subfolders`] 와 같은 규칙.
pub fn filter_names(
    location: &Location,
    text: &str,
    options: EnumOptions,
    ctx: &TaskContext<'_>,
) -> AppResult<FilterSet> {
    let collected = RefCell::new(Vec::new());
    let collect = |outcome: TaskOutcome| {
        if let TaskOutcome::Items(items, _) = outcome {
            collected.borrow_mut().extend(items);
        }
    };
    let inner = TaskContext::new(ctx.cancel_token(), &collect);
    let options = EnumOptions {
        include_hidden: options.include_hidden || display::read_display_options().show_hidden,
    };
    let last = enumerate(location, options, BatchPolicy::default(), &inner)?;
    collect(last);
    if ctx.is_cancelled() {
        return Err(AppError::cancelled());
    }
    Ok(FilterSet::compute(&collected.into_inner(), text))
}

/// U5 pane 격리 주입 (LC-53): 걸린 pane 의 열거 작업은 취소 신호까지 멈춘다 (20 ms 간격 확인). 멈췄다가
/// 취소되면 `true`.
#[cfg(debug_assertions)]
pub(crate) fn hold_for_pane_fault(task: &TaskSpec, ctx: &TaskContext<'_>) -> bool {
    let Some(crate::probe::PaneFault::HangEnumerate(pane)) = crate::probe::pane_fault() else {
        return false;
    };
    let enumerates = matches!(
        task.kind,
        TaskKind::Enumerate(_) | TaskKind::EnumerateColumn { .. } | TaskKind::FilterNames { .. }
    );
    if !enumerates || task.key.pane() != Some(pane) {
        return false;
    }
    crate::log_info!("pane 격리 주입: {pane:?} 열거 작업 멈춤 (취소까지)");
    while !ctx.is_cancelled() {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_shapes_follow_br_n_01_order() {
        let cases = [
            ("", InputShape::Empty),
            ("shell:Downloads", InputShape::ShellName),
            (
                "SHELL:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
                InputShape::ShellName,
            ),
            ("file:///C:/Windows", InputShape::FileUri),
            ("http://example.com", InputShape::OtherUri),
            ("ms-settings:display", InputShape::OtherUri),
            ("mailto:a@b", InputShape::OtherUri),
            (r"\\server\share", InputShape::Unc),
            ("//server/share", InputShape::Unc),
            (r"C:\Windows", InputShape::Absolute),
            ("c:x", InputShape::Absolute),
            ("D:", InputShape::Absolute),
            ("sub", InputShape::Relative),
            (r"..\x", InputShape::Relative),
            (
                "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
                InputShape::Relative,
            ),
            (r"\Windows", InputShape::Relative),
            ("1a:b", InputShape::Relative),
        ];
        for (text, shape) in cases {
            assert_eq!(input_shape(text), shape, "{text}");
        }
    }

    #[test]
    fn cleaning_strips_one_pair_of_quotes_and_spaces() {
        assert_eq!(clean_input(r#"  "C:\a b"  "#), r"C:\a b");
        assert_eq!(clean_input(r#""" x """#), r#"" x ""#);
        assert_eq!(clean_input(r#""unterminated"#), r#""unterminated"#);
        assert_eq!(clean_input("   "), "");
    }

    #[test]
    fn path_shape_and_drive_type_mapping() {
        assert!(is_path_shaped(r"C:\x\a.zip\b"));
        assert!(is_path_shaped(r"\\server\share"));
        assert!(!is_path_shaped("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"));
        assert!(!is_path_shaped("C:"));
        assert_eq!(DriveType::from_win32(DRIVE_FIXED), DriveType::Local);
        assert_eq!(DriveType::from_win32(DRIVE_RAMDISK), DriveType::Local);
        assert_eq!(DriveType::from_win32(DRIVE_REMOVABLE), DriveType::Removable);
        assert_eq!(DriveType::from_win32(DRIVE_CDROM), DriveType::Removable);
        assert_eq!(DriveType::from_win32(DRIVE_REMOTE), DriveType::Remote);
        assert_eq!(DriveType::from_win32(0), DriveType::Unknown);
        assert_eq!(DriveType::from_win32(1), DriveType::Unknown);
    }
}
