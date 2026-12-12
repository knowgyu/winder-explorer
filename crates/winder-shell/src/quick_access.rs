//! check:worker-module
//! Windows 빠른 액세스 고정 폴더 (U17, FR-57 ~ 59).
//!
//! - 읽기 ([`pinned_folders`]): 빠른 액세스 이름 공간 (`shell:::{679f85cb-...}`) 을 열거해
//!   `System.Home.IsPinned` 가 참인 폴더만, 탐색기와 같은 순서로 돌려준다
//! - 고정 ([`set_pinned`] `true`): 폴더 항목의 `pintohome` 동사
//! - 해제 ([`set_pinned`] `false`): 빠른 액세스 목록 항목의 `unpinfromhome` 동사 (파일 시스템 항목에서는
//!   동작하지 않음, 2026-12-12 실측)
//!
//! 셸 이름 공간 열거 · 동사 실행이라 보조 스레드에서 부른다 (함수마다 STA 초기화).

use std::mem::size_of;

use winder_core::error::AppResult;
use winder_core::path::paths_equal;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::UI::Shell::PropertiesSystem::PSGetPropertyKeyFromName;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, BHID_SFUIObject, CMF_NORMAL, CMINVOKECOMMANDINFO, IContextMenu,
    IEnumShellItems, IShellItem, IShellItem2, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY,
};
use windows::Win32::UI::WindowsAndMessaging::{CreatePopupMenu, DestroyMenu, SW_SHOWNORMAL};
use windows::core::{HSTRING, Interface, PCSTR, s, w};

use crate::boundary::{ShellResultExt, shell_error};
use crate::com::{ComApartment, take_co_string};
use crate::fileop::fs_path;

/// 빠른 액세스 이름 공간.
const QUICK_ACCESS: &str = "shell:::{679f85cb-0220-4080-b29b-5540cc05aab6}";

/// 빠른 액세스 고정 폴더 1개.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedFolder {
    /// 파일 시스템 경로 (네트워크 경로 포함).
    pub path: String,
    /// 셸 표시 이름.
    pub name: String,
}

/// 빠른 액세스 고정 폴더 (탐색기 순서). 파일 시스템 경로가 없는 항목은 빠진다.
pub fn pinned_folders() -> AppResult<Vec<PinnedFolder>> {
    let _com = ComApartment::sta()?;
    let mut key = PROPERTYKEY::default();
    // SAFETY: 정적 이름 문자열, 결과는 지역 변수에 쓴다.
    unsafe { PSGetPropertyKeyFromName(w!("System.Home.IsPinned"), &mut key) }
        .or_shell("고정 속성 이름 해석")?;
    Ok(items()?
        .into_iter()
        .filter(|item| {
            item.cast::<IShellItem2>()
                .ok()
                // SAFETY: 살아 있는 IShellItem2, 키는 지역 변수 주소.
                .and_then(|i| unsafe { i.GetBool(&key) }.ok())
                .is_some_and(|b| b.as_bool())
        })
        .filter_map(|item| {
            let path = fs_path(&item)?;
            // SAFETY: 살아 있는 셸 항목.
            let name = unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }
                .ok()
                // SAFETY: GetDisplayName 이 돌려준 CoTaskMemAlloc 문자열.
                .map(|raw| unsafe { take_co_string(raw) })
                .unwrap_or_else(|| winder_core::jump::leaf_name(&path).to_owned());
            Some(PinnedFolder { path, name })
        })
        .collect())
}

/// 빠른 액세스에 고정 (`pin`) 또는 해제. 해제할 항목이 목록에 없으면 성공 (할 일 없음).
pub fn set_pinned(path: &str, pin: bool) -> AppResult<()> {
    let _com = ComApartment::sta()?;
    if pin {
        // SAFETY: 경로 문자열은 호출 동안 유효, 바인드 문맥 없음.
        let item: IShellItem = unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }
            .or_shell("고정할 폴더 열기")?;
        return invoke(&item, s!("pintohome"));
    }
    match items()?
        .into_iter()
        .find(|item| fs_path(item).is_some_and(|p| paths_equal(&p, path)))
    {
        Some(item) => invoke(&item, s!("unpinfromhome")),
        None => Ok(()),
    }
}

/// 빠른 액세스 고정 정보 파일 (탐색기가 고정 · 해제 때 고쳐 씀, 2026-12-12 실측).
const PINS_FILE: &str = "f01b4d95cf55d32a.automaticDestinations-ms";

/// 고정 정보 파일이 바뀔 때마다 `on_change` 를 부르는 감시 스레드를 시작한다 (탐색기에서 바꾼 고정을 바로
/// 반영). 감시를 시작하지 못하면 오류 (화면 계층은 창 활성화 때 다시 읽기로 대신한다).
pub fn watch_pins(on_change: impl Fn() + Send + 'static) -> AppResult<()> {
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    use windows::Win32::Storage::FileSystem::{
        FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification, FindFirstChangeNotificationW,
        FindNextChangeNotification,
    };
    use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};

    let appdata = std::env::var_os("APPDATA")
        .ok_or_else(|| winder_core::error::AppError::not_found("APPDATA"))?;
    let dir =
        std::path::PathBuf::from(appdata).join(r"Microsoft\Windows\Recent\AutomaticDestinations");
    let file = dir.join(PINS_FILE);
    // SAFETY: 경로 문자열은 호출 동안 유효, 하위 폴더 감시 안 함.
    let handle = unsafe {
        FindFirstChangeNotificationW(
            &HSTRING::from(dir.as_os_str()),
            false,
            FILE_NOTIFY_CHANGE_LAST_WRITE,
        )
    }
    .or_shell("빠른 액세스 변경 감시 시작")?;
    // 핸들 값만 감시 스레드로 넘긴다 (이후 그 스레드만 씀).
    let raw = handle.0 as isize;
    let modified = move || std::fs::metadata(&file).and_then(|m| m.modified()).ok();
    std::thread::Builder::new()
        .name("winder-pins-watch".to_owned())
        .spawn(move || {
            let handle = windows::Win32::Foundation::HANDLE(raw as *mut core::ffi::c_void);
            let mut last = modified();
            loop {
                // SAFETY: 위에서 연 변경 알림 핸들 (이 스레드만 씀).
                if unsafe { WaitForSingleObject(handle, INFINITE) } != WAIT_OBJECT_0 {
                    break;
                }
                // 탐색기가 파일을 여러 번 나눠 쓰므로 잠시 모았다가 한 번만 알린다.
                std::thread::sleep(std::time::Duration::from_millis(250));
                let now = modified();
                if now != last {
                    last = now;
                    on_change();
                }
                // SAFETY: 같은 핸들로 다음 알림 대기.
                if unsafe { FindNextChangeNotification(handle) }.is_err() {
                    break;
                }
            }
            // SAFETY: 위에서 연 핸들 해제 (1회).
            let _ = unsafe { FindCloseChangeNotification(handle) };
        })
        .map_err(|e| winder_core::error::AppError::io(e.to_string()))?;
    Ok(())
}

/// 빠른 액세스 목록 항목 전체.
fn items() -> AppResult<Vec<IShellItem>> {
    // SAFETY: 정적 이름 문자열, 바인드 문맥 없음.
    let root: IShellItem =
        unsafe { SHCreateItemFromParsingName(&HSTRING::from(QUICK_ACCESS), None) }
            .or_shell("빠른 액세스 열기")?;
    // SAFETY: 살아 있는 셸 항목, 바인드 문맥 없음.
    let list: IEnumShellItems =
        unsafe { root.BindToHandler(None, &BHID_EnumItems) }.or_shell("빠른 액세스 열거 시작")?;
    let mut items = Vec::new();
    loop {
        let mut slot = [None];
        let mut fetched = 0u32;
        // SAFETY: 1칸 배열과 받은 개수 변수 (지역).
        unsafe { list.Next(&mut slot, Some(&mut fetched)) }.or_shell("빠른 액세스 열거")?;
        if fetched == 0 {
            break;
        }
        items.extend(slot[0].take());
    }
    Ok(items)
}

/// 항목의 문자열 동사 실행 (메뉴 준비 뒤 `InvokeCommand`).
fn invoke(item: &IShellItem, verb: PCSTR) -> AppResult<()> {
    // SAFETY: 살아 있는 셸 항목, 바인드 문맥 없음.
    let menu: IContextMenu =
        unsafe { item.BindToHandler(None, &BHID_SFUIObject) }.or_shell("폴더 메뉴 열기")?;
    // SAFETY: 인수 없는 생성, 아래에서 DestroyMenu.
    let hmenu = unsafe { CreatePopupMenu() }.or_shell("메뉴 만들기")?;
    // 많은 처리기가 QueryContextMenu 뒤에만 동사를 받는다.
    // SAFETY: 방금 만든 메뉴, 명령 ID 범위 1 ~ 0x7FFF.
    let prepared = unsafe { menu.QueryContextMenu(hmenu, 0, 1, 0x7FFF, CMF_NORMAL) };
    let result = if prepared.is_err() {
        Err(shell_error(prepared, "폴더 메뉴 준비"))
    } else {
        let info = CMINVOKECOMMANDINFO {
            cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
            lpVerb: verb,
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: 크기를 채운 구조체, 동사 문자열은 정적 상수.
        unsafe { menu.InvokeCommand(&info) }.or_shell("빠른 액세스 고정 명령 실행")
    };
    // SAFETY: 위에서 만든 메뉴 해제 (1회).
    let _ = unsafe { DestroyMenu(hmenu) };
    result
}
