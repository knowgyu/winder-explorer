//! 클래식 전체 컨텍스트 메뉴 호스트 (C-14 ContextMenuHost, TV-03, AC-08-1 U1 검증, NFR-03 예외).
//!
//! - UI 스레드에서 만들고 · 띄우고 · 실행한다. 타사 셸 확장 코드가 들어오므로 NFR-03 (50ms) 의 예외이고,
//!   만들기 전에 대기 커서를 보인다 (S6 실측: 응답 없는 UNC 항목도 0.46 s, 응답 없음 상태까지 가지 않음).
//!   작업 스레드에서 메뉴를 만드는 방식은 COM 아파트 · 메뉴 메시지 전달 제약으로 쓰지 않는다
//! - 모든 처리기: `CMF_NORMAL | CMF_EXPLORE | CMF_CANRENAME` (+ 항목 메뉴 `CMF_ITEMMENU`, Shift 를 누르고
//!   있으면 `CMF_EXTENDEDVERBS`). Windows 11 의 새 메뉴가 아니라 "더 많은 옵션" 의 클래식 전체 메뉴다
//! - 하위 메뉴 (보내기 · 연결 프로그램 등) 는 메뉴가 열려 있는 동안 소유 창 프로시저가
//!   [`handle_menu_message`] 로 넘긴 메시지를 `IContextMenu3::HandleMenuMsg2` (없으면
//!   `IContextMenu2::HandleMenuMsg`) 로 처리해 채운다
//! - 앱 처리 동사 (U3 BR-O-26 · 27, 계획 Step O8) 는 실행하지 않고 [`MenuOutcome::App`] 으로 돌려 화면 계층이
//!   처리한다: 이름 바꾸기 (`rename`), 새로 만들기 > 폴더 (`NewFolder`, 빈 공간 메뉴), 폴더 열기 (`open` 을
//!   폴더 · zip · 폴더 바로 가기 1개에), 새 창에서 열기 (`opennewwindow`), 파일 위치 열기 (`openfilelocation`).
//!   그 밖 명령 (복사 · 붙여넣기 · 삭제 · 보내기 · 확장 메뉴 등) 은 처리기에 실행을 맡긴다. 확장 오류 · 패닉 =
//!   메뉴 닫힘 + 경계 기록 (Warn 이상), 앱 유지 (BR-O-25, AC-08-4)
//! - 속성 창 ([`show_properties`], BR-O-28): 항목 1개 · 폴더 = `properties` 동사, 여러 항목 = 합친 속성 창
//!   (`SHMultiFileProperties`)

use std::cell::RefCell;
use std::mem::size_of;

use winder_core::error::{AppError, AppResult};
use winder_core::fileop::{AppVerb, PropertiesTarget};
use winder_core::task::ItemId;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::SystemServices::{SFGAO_FLAGS, SFGAO_FOLDER, SFGAO_LINK};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_LinkTargetItem, CMF_CANRENAME, CMF_EXPLORE, CMF_EXTENDEDVERBS, CMF_ITEMMENU, CMF_NORMAL,
    CMIC_MASK_CONTROL_DOWN, CMIC_MASK_PTINVOKE, CMIC_MASK_SHIFT_DOWN, CMINVOKECOMMANDINFO,
    CMINVOKECOMMANDINFOEX, GCS_VERBW, IContextMenu, IContextMenu2, IContextMenu3, ILFindLastID,
    IShellFolder, IShellItem, SEE_MASK_UNICODE, SHBindToObject, SHBindToParent,
    SHGetIDListFromObject, SHMultiFileProperties,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, DestroyMenu, GetMenuItemCount, GetMenuItemInfoW, HMENU, IDC_WAIT, LoadCursorW,
    MENUITEMINFOW, MFT_SEPARATOR, MIIM_FTYPE, MIIM_ID, MIIM_SUBMENU, SW_SHOWNORMAL, SetCursor,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_DRAWITEM, WM_INITMENUPOPUP,
    WM_MEASUREITEM, WM_MENUCHAR,
};
use windows::core::{HSTRING, Interface, PCSTR, PCWSTR, PSTR};

use crate::boundary::{ShellResultExt, guard, shell_error};
use crate::pidl::Pidl;

/// 처리기 명령 ID 범위 (`QueryContextMenu`).
const ID_FIRST: u32 = 1;
const ID_LAST: u32 = 0x7FFF;

/// `CMIC_MASK_UNICODE` (shobjidl: `SEE_MASK_UNICODE` 와 같은 값). 유니코드 동사 · 경로 필드를 쓴다.
const CMIC_MASK_UNICODE: u32 = SEE_MASK_UNICODE;

/// 새로 만들기 > 폴더 정식 동사 (shlobj_core.h `CMDSTR_NEWFOLDERA`).
const NEW_FOLDER_VERB: &str = "NewFolder";

/// 메뉴 결과.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuOutcome {
    /// 아무것도 고르지 않고 닫음.
    Dismissed,
    /// 명령을 실행함 (`verb` = 정식 동사, 처리기가 알려 주지 않으면 `None`).
    Invoked {
        /// 정식 동사 (`open` · `delete` · `properties` 등).
        verb: Option<String>,
    },
    /// 앱 처리 동사를 골랐음 (실행하지 않음, 화면 계층이 처리, BR-O-26 · 27).
    App(AppVerb),
}

/// 메뉴 내용 요약 (debug 검증 TV-03: 하위 메뉴 채움 · 타사 확장 확인).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuSummary {
    /// 명령 수 (하위 메뉴 안 포함).
    pub commands: usize,
    /// 하위 메뉴 수.
    pub submenus: usize,
    /// 처리기가 알려 준 정식 동사 (중복 포함, 메뉴 순서).
    pub verbs: Vec<String>,
}

struct Active {
    menu2: Option<IContextMenu2>,
    menu3: Option<IContextMenu3>,
}

thread_local! {
    /// 지금 열려 있는 메뉴 (UI 스레드 전용, 인터페이스는 스레드 이동 불가).
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

/// 메뉴를 연 대상 (앱 처리 동사 판별용).
enum MenuScope {
    /// 항목 메뉴 (같은 폴더의 항목들).
    Items(Vec<ItemId>),
    /// 빈 공간 메뉴 (폴더).
    Background(ItemId),
}

/// 만든 셸 메뉴 (처리기 + 팝업 메뉴). UI 스레드 전용, 버리면 팝업 메뉴를 없앤다.
pub struct ContextMenu {
    menu: IContextMenu,
    hmenu: HMENU,
    scope: MenuScope,
}

/// 대기 커서를 보이고, 끝나면 이전 커서로 돌린다 (NFR-03 메뉴 예외 구간).
struct WaitCursor(Option<windows::Win32::UI::WindowsAndMessaging::HCURSOR>);

impl WaitCursor {
    fn show() -> Self {
        // SAFETY: 시스템 커서 (모듈 없음) 를 읽어 이 스레드 커서로 지정한다.
        let previous = unsafe { LoadCursorW(None, IDC_WAIT) }
            .ok()
            .map(|wait| unsafe { SetCursor(Some(wait)) });
        Self(previous)
    }
}

impl Drop for WaitCursor {
    fn drop(&mut self) {
        if let Some(previous) = self.0 {
            // SAFETY: 앞에서 SetCursor 가 돌려준 이전 커서로 되돌린다.
            unsafe { SetCursor(Some(previous)) };
        }
    }
}

fn key_down(key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY) -> bool {
    // SAFETY: 가상 키 번호로 이 스레드 키 상태 조회.
    unsafe { GetKeyState(i32::from(key.0)) < 0 }
}

impl ContextMenu {
    /// 항목 메뉴 (같은 폴더의 항목 1개 이상). 대기 커서를 보이며 만든다.
    pub fn for_items(owner: HWND, items: &[ItemId]) -> AppResult<Self> {
        if items.is_empty() {
            return Err(AppError::not_found("메뉴를 열 항목이 없습니다"));
        }
        let _cursor = WaitCursor::show();
        let pidls = items
            .iter()
            .map(Pidl::from_item_id)
            .collect::<AppResult<Vec<Pidl>>>()?;
        let parent_bytes = |pidl: &Pidl| -> Vec<u8> {
            // SAFETY: 소유한 올바른 PIDL, 마지막 항목 위치는 같은 블록 안.
            let last = unsafe { ILFindLastID(pidl.as_ptr()) };
            let offset = (last as usize).saturating_sub(pidl.as_ptr() as usize);
            pidl.to_bytes()[..offset].to_vec()
        };
        let parent_of_first = parent_bytes(&pidls[0]);
        if pidls.iter().any(|p| parent_bytes(p) != parent_of_first) {
            return Err(AppError::unsupported(
                "같은 폴더의 항목만 함께 메뉴를 열 수 있습니다",
            ));
        }
        let mut first_last: *mut ITEMIDLIST = std::ptr::null_mut();
        // SAFETY: 소유한 올바른 절대 PIDL, `first_last` 는 그 블록 안을 가리킨다 (해제 안 함).
        let parent: IShellFolder =
            unsafe { SHBindToParent(pidls[0].as_ptr(), Some(&mut first_last)) }
                .or_shell("상위 폴더 열기")?;
        let children: Vec<*const ITEMIDLIST> = pidls
            .iter()
            // SAFETY: 소유한 올바른 PIDL, 마지막 항목 = 같은 상위 폴더 기준 상대 PIDL (pidls 가 살아 있는 동안).
            .map(|p| unsafe { ILFindLastID(p.as_ptr()) }.cast_const())
            .collect();
        // SAFETY: 같은 상위 폴더의 상대 PIDL 목록 (위에서 확인), 소유 창은 UI 스레드 창.
        let menu: IContextMenu = unsafe { parent.GetUIObjectOf(owner, &children, None) }
            .or_shell("항목 메뉴 처리기 열기")?;
        Self::build(menu, CMF_ITEMMENU, MenuScope::Items(items.to_vec()))
    }

    /// 빈 공간 (폴더 배경) 메뉴. 대기 커서를 보이며 만든다.
    pub fn for_background(owner: HWND, folder: &ItemId) -> AppResult<Self> {
        let _cursor = WaitCursor::show();
        let pidl = Pidl::from_item_id(folder)?;
        // SAFETY: 소유한 올바른 절대 PIDL, 바인드 문맥 없음.
        let shell_folder: IShellFolder =
            unsafe { SHBindToObject(None, pidl.as_ptr(), None) }.or_shell("폴더 열기")?;
        // SAFETY: 살아 있는 폴더, 소유 창은 UI 스레드 창.
        let menu: IContextMenu =
            unsafe { shell_folder.CreateViewObject(owner) }.or_shell("배경 메뉴 처리기 열기")?;
        Self::build(menu, 0, MenuScope::Background(folder.clone()))
    }

    fn build(menu: IContextMenu, extra: u32, scope: MenuScope) -> AppResult<Self> {
        // SAFETY: 인수 없는 생성, Drop 에서 DestroyMenu.
        let hmenu = unsafe { CreatePopupMenu() }.or_shell("메뉴 만들기")?;
        let mut flags = CMF_NORMAL | CMF_EXPLORE | CMF_CANRENAME | extra;
        if key_down(VK_SHIFT) {
            flags |= CMF_EXTENDEDVERBS;
        }
        // SAFETY: 방금 만든 메뉴, 명령 ID 범위, 문서화된 플래그. 성공 코드 = 명령 수.
        let hr = unsafe { menu.QueryContextMenu(hmenu, 0, ID_FIRST, ID_LAST, flags) };
        if hr.is_err() {
            // SAFETY: 위에서 만든 메뉴.
            let _ = unsafe { DestroyMenu(hmenu) };
            return Err(shell_error(hr, "메뉴 항목 채우기"));
        }
        Ok(Self { menu, hmenu, scope })
    }

    /// 명령 위치의 정식 동사.
    pub fn verb(&self, offset: u32) -> Option<String> {
        let mut buffer = [0u16; 256];
        // SAFETY: 버퍼 길이 (UTF-16 글자 수) 를 함께 넘긴다 (GCS_VERBW: PSTR 자리에 UTF-16).
        unsafe {
            self.menu.GetCommandString(
                offset as usize,
                GCS_VERBW,
                None,
                PSTR(buffer.as_mut_ptr().cast::<u8>()),
                buffer.len() as u32,
            )
        }
        .ok()?;
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        (len > 0).then(|| String::from_utf16_lossy(&buffer[..len]))
    }

    /// 메뉴 내용 요약. 늦게 채우는 하위 메뉴는 `WM_INITMENUPOPUP` 을 처리기에 넘겨 채운 뒤 센다.
    pub fn summary(&self) -> MenuSummary {
        let menu2 = self.menu.cast::<IContextMenu2>().ok();
        let menu3 = self.menu.cast::<IContextMenu3>().ok();
        let mut summary = MenuSummary::default();
        self.walk(self.hmenu, menu2.as_ref(), menu3.as_ref(), &mut summary);
        summary
    }

    fn walk(
        &self,
        hmenu: HMENU,
        menu2: Option<&IContextMenu2>,
        menu3: Option<&IContextMenu3>,
        summary: &mut MenuSummary,
    ) {
        // SAFETY: 이 메뉴 (또는 그 하위 메뉴) 핸들.
        let count = unsafe { GetMenuItemCount(Some(hmenu)) }.max(0);
        for position in 0..count {
            let mut info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU,
                ..Default::default()
            };
            // SAFETY: 크기를 채운 구조체, 위치는 항목 수 안.
            if unsafe { GetMenuItemInfoW(hmenu, position as u32, true, &mut info) }.is_err()
                || info.fType.contains(MFT_SEPARATOR)
            {
                continue;
            }
            if info.hSubMenu.is_invalid() {
                summary.commands += 1;
                if (ID_FIRST..=ID_LAST).contains(&info.wID)
                    && let Some(verb) = self.verb(info.wID - ID_FIRST)
                {
                    summary.verbs.push(verb);
                }
                continue;
            }
            summary.submenus += 1;
            let (wparam, lparam) = (WPARAM(info.hSubMenu.0 as usize), LPARAM(position as isize));
            if let Some(menu3) = menu3 {
                let mut result = LRESULT(0);
                // SAFETY: 이 메뉴의 하위 메뉴 핸들 · 위치, 결과 변수는 지역.
                let _ = unsafe {
                    menu3.HandleMenuMsg2(WM_INITMENUPOPUP, wparam, lparam, Some(&mut result))
                };
            } else if let Some(menu2) = menu2 {
                // SAFETY: 위와 같음.
                let _ = unsafe { menu2.HandleMenuMsg(WM_INITMENUPOPUP, wparam, lparam) };
            }
            self.walk(info.hSubMenu, menu2, menu3, summary);
        }
    }

    /// 화면 좌표 `point` 에 띄우고, 고른 명령을 실행한다 (UI 스레드, 소유 창 프로시저는 메뉴가 열려 있는
    /// 동안 [`handle_menu_message`] 를 먼저 불러야 함).
    pub fn track(self, owner: HWND, point: POINT) -> AppResult<MenuOutcome> {
        ACTIVE.with(|active| {
            *active.borrow_mut() = Some(Active {
                menu2: self.menu.cast::<IContextMenu2>().ok(),
                menu3: self.menu.cast::<IContextMenu3>().ok(),
            });
        });
        // SAFETY: 이 메뉴, 소유 창은 UI 스레드 창. TPM_RETURNCMD = 고른 명령 ID 를 돌려받는다.
        let picked = unsafe {
            TrackPopupMenuEx(
                self.hmenu,
                (TPM_RETURNCMD | TPM_RIGHTBUTTON).0,
                point.x,
                point.y,
                owner,
                None,
            )
        };
        ACTIVE.with(|active| active.borrow_mut().take());
        let id = picked.0 as u32;
        if !(ID_FIRST..=ID_LAST).contains(&id) {
            return Ok(MenuOutcome::Dismissed);
        }
        let offset = id - ID_FIRST;
        let verb = self.verb(offset);
        if let Some(app) = verb.as_deref().and_then(|v| self.app_verb(v)) {
            return Ok(MenuOutcome::App(app));
        }
        self.invoke(owner, offset, point)?;
        Ok(MenuOutcome::Invoked { verb })
    }

    /// 정식 동사 → 앱 처리 동사 (BR-O-26 · 27). 해당 없음 = `None` (셸 실행).
    pub fn app_verb(&self, verb: &str) -> Option<AppVerb> {
        let is = |name: &str| verb.eq_ignore_ascii_case(name);
        match &self.scope {
            MenuScope::Background(folder) => is(NEW_FOLDER_VERB)
                .then(|| Pidl::from_item_id(folder).ok())
                .flatten()
                .map(|pidl| AppVerb::NewFolder(pidl.to_location())),
            MenuScope::Items(items) => {
                let first = items.first()?;
                if is("rename") {
                    return Some(AppVerb::Rename(first.clone()));
                }
                // 열기 계열은 항목 1개만 (여러 항목 열기 = 셸).
                let [item] = items.as_slice() else {
                    return None;
                };
                if is("open") {
                    return folder_to_open(item).map(AppVerb::OpenFolder);
                }
                if is("opennewwindow") {
                    return Some(AppVerb::OpenInNewWindow(
                        folder_to_open(item).unwrap_or_else(|| item.clone()),
                    ));
                }
                if is("openfilelocation") {
                    // 바로 가기 = 대상의 위치, 그 밖 (검색 결과 등) = 항목 자신의 위치.
                    return Some(AppVerb::OpenFileLocation(
                        link_target(item).unwrap_or_else(|| item.clone()),
                    ));
                }
                None
            }
        }
    }

    /// 정식 동사 문자열로 실행 (`properties` 등). 처리기가 문자열 동사를 모르면 오류.
    pub fn invoke_verb(&self, owner: HWND, verb: &str) -> AppResult<()> {
        let ansi: Vec<u8> = verb.bytes().chain(std::iter::once(0)).collect();
        let wide = HSTRING::from(verb);
        let info = CMINVOKECOMMANDINFOEX {
            cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            fMask: CMIC_MASK_UNICODE,
            hwnd: owner,
            lpVerb: PCSTR(ansi.as_ptr()),
            lpVerbW: PCWSTR(wide.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: 크기를 채운 확장 구조체 (기본 구조체 포인터로 넘기는 문서화된 방식), 동사 문자열은 이 호출
        // 동안 유효 (ansi · wide 지역).
        unsafe {
            self.menu.InvokeCommand(
                (&info as *const CMINVOKECOMMANDINFOEX).cast::<CMINVOKECOMMANDINFO>(),
            )
        }
        .or_shell("메뉴 동사 실행")
    }

    /// 명령 위치 실행 (확장 구조체: 유니코드 · 실행 위치 · 수정 키 상태).
    pub fn invoke(&self, owner: HWND, offset: u32, point: POINT) -> AppResult<()> {
        let mut mask = CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE;
        if key_down(VK_SHIFT) {
            mask |= CMIC_MASK_SHIFT_DOWN;
        }
        if key_down(VK_CONTROL) {
            mask |= CMIC_MASK_CONTROL_DOWN;
        }
        let info = CMINVOKECOMMANDINFOEX {
            cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            fMask: mask,
            hwnd: owner,
            // MAKEINTRESOURCE(offset): 명령 위치를 포인터 자리에 넣는 문서화된 방식.
            lpVerb: PCSTR(offset as usize as *const u8),
            lpVerbW: PCWSTR(offset as usize as *const u16),
            nShow: SW_SHOWNORMAL.0,
            ptInvoke: point,
            ..Default::default()
        };
        // SAFETY: 크기를 채운 확장 구조체 (기본 구조체 포인터로 넘기는 문서화된 방식), 명령 위치는
        // QueryContextMenu 범위 안.
        unsafe {
            self.menu.InvokeCommand(
                (&info as *const CMINVOKECOMMANDINFOEX).cast::<CMINVOKECOMMANDINFO>(),
            )
        }
        .or_shell("메뉴 명령 실행")
    }
}

impl Drop for ContextMenu {
    fn drop(&mut self) {
        // SAFETY: build 에서 만든 팝업 메뉴, 1번만 없앤다.
        let _ = unsafe { DestroyMenu(self.hmenu) };
    }
}

/// 항목 메뉴를 만들어 띄우고 실행 (경계 = `guard`, NFR-03 예외 구간).
pub fn show_for_items(owner: HWND, items: &[ItemId], point: POINT) -> AppResult<MenuOutcome> {
    guard("항목 컨텍스트 메뉴", || {
        ContextMenu::for_items(owner, items)?.track(owner, point)
    })
}

/// 빈 공간 메뉴를 만들어 띄우고 실행.
pub fn show_for_background(owner: HWND, folder: &ItemId, point: POINT) -> AppResult<MenuOutcome> {
    guard("배경 컨텍스트 메뉴", || {
        ContextMenu::for_background(owner, folder)?.track(owner, point)
    })
}

/// 메뉴가 열려 있는 동안 소유 창 프로시저가 먼저 부른다: 하위 메뉴 채우기 · 그리기 · 바로 가기 글자
/// 메시지를 처리기에 넘긴다. `Some` = 처리됨 (그 값을 창 프로시저 결과로).
pub fn handle_menu_message(msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if !matches!(
        msg,
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR
    ) {
        return None;
    }
    // 처리기가 메시지를 돌리며 다시 들어올 수 있어 인터페이스를 복사해 빌림을 먼저 놓는다.
    let (menu2, menu3) = ACTIVE.with(|active| {
        active
            .try_borrow()
            .ok()?
            .as_ref()
            .map(|a| (a.menu2.clone(), a.menu3.clone()))
    })?;
    if let Some(menu3) = menu3 {
        let mut result = LRESULT(0);
        // SAFETY: 열려 있는 메뉴의 처리기, 받은 메시지 그대로, 결과 변수는 지역.
        unsafe { menu3.HandleMenuMsg2(msg, wparam, lparam, Some(&mut result)) }.ok()?;
        return Some(result);
    }
    let menu2 = menu2?;
    if msg == WM_MENUCHAR {
        return None;
    }
    // SAFETY: 위와 같음 (IContextMenu2 는 결과 값이 없다).
    unsafe { menu2.HandleMenuMsg(msg, wparam, lparam) }.ok()?;
    Some(LRESULT(if msg == WM_INITMENUPOPUP { 0 } else { 1 }))
}

/// 셸 항목 속성 (`SFGAO_*` 요청 비트 중 있는 것). 실패 = 0.
fn attributes_of(item: &IShellItem, mask: SFGAO_FLAGS) -> u32 {
    // SAFETY: 살아 있는 셸 항목, 요청 비트만 돌려받는다 (S_FALSE = 일부만 있음).
    unsafe { item.GetAttributes(mask) }.map_or(0, |flags| flags.0)
}

/// 바로 가기 (`SFGAO_LINK`) 면 대상 항목 (`BHID_LinkTargetItem`).
fn link_target(id: &ItemId) -> Option<ItemId> {
    let item = Pidl::from_item_id(id).ok()?.shell_item().ok()?;
    if attributes_of(&item, SFGAO_LINK) & SFGAO_LINK.0 == 0 {
        return None;
    }
    // SAFETY: 살아 있는 셸 항목, 바인드 문맥 없음 (대상이 없으면 오류).
    let target: IShellItem = unsafe { item.BindToHandler(None, &BHID_LinkTargetItem) }.ok()?;
    // SAFETY: 살아 있는 셸 항목.
    let raw = unsafe { SHGetIDListFromObject(&target) }.ok()?;
    // SAFETY: SHGetIDListFromObject 가 돌려준 CoTaskMemAlloc PIDL (소유권 받음).
    unsafe { Pidl::from_raw(raw) }.map(|pidl| pidl.to_item_id())
}

/// "열기" 로 Winder 가 이동할 폴더 (BR-O-27): 폴더 · zip (`SFGAO_FOLDER`) 이면 그 항목, 폴더를 가리키는
/// 바로 가기면 대상. 그 밖 (파일 · 프로그램) = `None` (셸 실행).
fn folder_to_open(id: &ItemId) -> Option<ItemId> {
    let item = Pidl::from_item_id(id).ok()?.shell_item().ok()?;
    let attributes = attributes_of(&item, SFGAO_FOLDER | SFGAO_LINK);
    if attributes & SFGAO_LINK.0 != 0 {
        let target = link_target(id)?;
        let target_item = Pidl::from_item_id(&target).ok()?.shell_item().ok()?;
        return (attributes_of(&target_item, SFGAO_FOLDER) & SFGAO_FOLDER.0 != 0).then_some(target);
    }
    (attributes & SFGAO_FOLDER.0 != 0).then(|| id.clone())
}

/// 속성 창 (BR-O-28, AC-08-2, UI 스레드, 경계 = `guard`). 항목 1개 · 폴더 = 셸 `properties` 동사, 여러 항목 =
/// 합친 속성 창 (`SHMultiFileProperties`). 창은 셸이 따로 띄운다 (이 함수는 기다리지 않음).
pub fn show_properties(owner: HWND, target: &PropertiesTarget) -> AppResult<()> {
    guard("속성 창", || match target {
        PropertiesTarget::Items(items) if items.len() > 1 => {
            let data = crate::clipboard::create_data_object(items, None)?;
            // SAFETY: 살아 있는 데이터 객체 (셸 항목 목록 형식), 예약 플래그 0.
            unsafe { SHMultiFileProperties(&data, 0) }.or_shell("여러 항목 속성 창")
        }
        PropertiesTarget::Items(items) => {
            let item = items
                .first()
                .ok_or_else(|| AppError::not_found("속성을 볼 항목이 없습니다"))?;
            ContextMenu::for_items(owner, std::slice::from_ref(item))?
                .invoke_verb(owner, "properties")
        }
        PropertiesTarget::Folder(location) => {
            let pidl = Pidl::from_location(location)?;
            if pidl.is_desktop() {
                return Err(AppError::unsupported("바탕 화면 루트는 속성 창이 없습니다"));
            }
            ContextMenu::for_items(owner, &[pidl.to_item_id()])?.invoke_verb(owner, "properties")
        }
    })
}
