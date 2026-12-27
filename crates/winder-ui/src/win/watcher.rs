//! 위치 감시 (LC-19 LocationWatcher 의 등록 · 수신 부분, BR-N-16 · 48, AC-30-3, 계획 Step N20).
//!
//! - 창당 셸 변경 알림 1개: 바탕 화면 루트 + 하위 포함, 폴더 수준 이벤트 (폴더 삭제 · 폴더 이름 변경 ·
//!   드라이브 제거 · 미디어 제거 · 서버 연결 끊김) 만 (`SHChangeNotifyRegister`, 새 전달 방식)
//! - 알림 메시지마다 잠금 (`SHChangeNotification_Lock`) 안에서 PIDL 바이트만 복사하고 바로 잠금 해제
//! - 묶음 (500ms) · pane 영향 판정 (core `watch::location_change`) · 명령 (`LocationVanished` ·
//!   `LocationRenamed`) 은 주 창 (`win::app`) 이 한다. 존재 확인은 core 가 작업 스레드에 맡긴다
//!
//! 등록 · 해제는 UI 스레드 (주 창이 알림을 받음). 해제는 `Drop` (창을 닫는 정리에서).
//!
//! U4 열 폴더 감시 (LC-36, 계획 Step C14, [`FolderWatch`]): 칼럼뷰 열 폴더마다 등록 1개 (하위 제외, 항목 이벤트 =
//! 만들기 · 삭제 · 폴더 만들기 · 폴더 삭제 · 이름 변경 · 항목 갱신 · 폴더 전체 갱신), 알림 메시지 =
//! [`WM_APP_COLUMN_CHANGE`]. 수신 ([`FolderWatch::read`]) 은 같은 방식 (잠금 안 PIDL 복사만 + 패닉 경계) 으로 바뀐
//! 폴더 후보 (항목의 상위 · 폴더 자신) 만 돌려준다. 등록 표 · 묶음 · 다시 열거 간격은 `app/column_ui.rs`.
//!
//! 수신 진입점 ([`LocationWatcher::read`]) 은 자체 패닉 경계 (NFR-08, nfr-design 패턴 "새 COM 콜백 경계" 의
//! 셸 변경 알림 처리 진입점) 안에서 돈다: 패닉이면 Error 로그 1줄 + 그 알림만 버림. 경계가 없으면 패닉이
//! 창 프로시저 경계 (BR-F-14) 까지 올라가 창 전체가 닫힌다 (U2 N25 패닉 주입에서 확인 후 추가).

use winder_core::error::{AppError, AppResult};
use winder_core::task::ItemId;
use winder_core::watch::ChangeEvent;
use winder_shell::boundary::catch_panic;
use winder_shell::pidl::Pidl;
#[cfg(debug_assertions)]
use winder_shell::probe::PanicSite;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    ILGetSize, SHCNE_ATTRIBUTES, SHCNE_CREATE, SHCNE_DELETE, SHCNE_DRIVEREMOVED,
    SHCNE_MEDIAREMOVED, SHCNE_MKDIR, SHCNE_RENAMEFOLDER, SHCNE_RENAMEITEM, SHCNE_RMDIR,
    SHCNE_SERVERDISCONNECT, SHCNE_UPDATEDIR, SHCNE_UPDATEITEM, SHCNRF_InterruptLevel,
    SHCNRF_NewDelivery, SHCNRF_RecursiveInterrupt, SHCNRF_ShellLevel, SHChangeNotification_Lock,
    SHChangeNotification_Unlock, SHChangeNotifyDeregister, SHChangeNotifyEntry,
    SHChangeNotifyRegister,
};

/// 셸 변경 알림 메시지 (주 창). 다른 앱 메시지와 겹치지 않게 떨어진 값.
pub(crate) const WM_APP_SHELL_CHANGE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 0x40;

/// U4 칼럼뷰 열 폴더 변경 알림 메시지 (주 창, LC-36, 계획 Step C12 연결 → 트랙 UC Step C14 가 등록 · 수신).
/// 주 창은 이 메시지를 `app/column_ui.rs` `on_column_change` 로 넘기기만 한다 (위치 감시 [`WM_APP_SHELL_CHANGE`]
/// 와 다른 번호: 등록 · 묶음 · 판정이 따로).
pub(crate) const WM_APP_COLUMN_CHANGE: u32 = WM_APP_SHELL_CHANGE + 1;

/// 이름 검색 결과의 항목 변경 알림 메시지 (주 창, [`ResultsWatch`]).
pub(crate) const WM_APP_RESULTS_CHANGE: u32 = WM_APP_SHELL_CHANGE + 2;

/// 받는 이벤트 (폴더 수준만, LC-19).
const EVENTS: u32 = SHCNE_RMDIR.0
    | SHCNE_RENAMEFOLDER.0
    | SHCNE_DRIVEREMOVED.0
    | SHCNE_MEDIAREMOVED.0
    | SHCNE_SERVERDISCONNECT.0;

/// 이벤트 값의 상위 비트 (`SHCNE_INTERRUPT` 등 출처 표시) 를 뺀 종류 부분.
const EVENT_KIND_MASK: u32 = 0x07FF_FFFF;

/// 창당 셸 변경 알림 등록 1개.
#[derive(Debug)]
pub(crate) struct LocationWatcher {
    id: u32,
}

impl LocationWatcher {
    /// `hwnd` 로 알림을 받게 등록한다 (바탕 화면 루트, 하위 포함).
    pub(crate) fn register(hwnd: HWND) -> AppResult<Self> {
        let root = Pidl::from_item_id(&ItemId::desktop())?;
        let entry = SHChangeNotifyEntry {
            pidl: root.as_ptr().cast_mut(),
            fRecursive: true.into(),
        };
        // SAFETY: 살아 있는 주 창, 항목 1개 배열 (PIDL 은 호출 동안 유효, 셸이 복사), 새 전달 방식 메시지.
        let id = unsafe {
            SHChangeNotifyRegister(
                hwnd,
                SHCNRF_ShellLevel | SHCNRF_InterruptLevel | SHCNRF_NewDelivery,
                EVENTS as i32,
                WM_APP_SHELL_CHANGE,
                1,
                &entry,
            )
        };
        if id == 0 {
            return Err(AppError::io(
                "셸 변경 알림 등록 (SHChangeNotifyRegister) 실패",
            ));
        }
        Ok(Self { id })
    }

    /// 알림 메시지 1건 → 이벤트 (관심 없는 종류 · 읽기 실패 · 패닉 = `None`). 잠금 구간 = PIDL 복사만.
    pub(crate) fn read(wparam: WPARAM, lparam: LPARAM) -> Option<ChangeEvent> {
        catch_panic("LocationWatcher::read", || {
            Self::read_locked(wparam, lparam)
        })
        .ok()
        .flatten()
    }

    fn read_locked(wparam: WPARAM, lparam: LPARAM) -> Option<ChangeEvent> {
        let mut pidls: *mut *mut ITEMIDLIST = std::ptr::null_mut();
        let mut event = 0i32;
        // SAFETY: 새 전달 방식 알림의 wParam (잠금 핸들) · lParam (프로세스 ID) 을 그대로 넘기고, 결과는 지역
        // 변수로 받는다.
        let lock = unsafe {
            SHChangeNotification_Lock(
                HANDLE(wparam.0 as *mut _),
                lparam.0 as u32,
                Some(&mut pidls),
                Some(&mut event),
            )
        };
        if lock.is_invalid() {
            return None;
        }
        let (first, second) = if pidls.is_null() {
            (None, None)
        } else {
            // SAFETY: 잠금 동안 셸이 PIDL 2개 배열을 준다 (각 항목은 null 일 수 있음).
            unsafe { (copy_pidl(*pidls), copy_pidl(*pidls.add(1))) }
        };
        // SAFETY: 위 Lock 이 돌려준 잠금을 바로 푼다.
        let _ = unsafe { SHChangeNotification_Unlock(lock) };
        // 주입 지점은 잠금을 푼 뒤 (패닉으로 잠금이 남지 않게).
        #[cfg(debug_assertions)]
        super::probe::fire_callback_panic(PanicSite::ShellChange);
        let kind = event as u32 & EVENT_KIND_MASK;
        let first = first?;
        Some(match kind {
            k if k == SHCNE_RMDIR.0 => ChangeEvent::FolderDeleted(first),
            k if k == SHCNE_RENAMEFOLDER.0 => ChangeEvent::FolderRenamed {
                from: first,
                to: second?,
            },
            k if k == SHCNE_DRIVEREMOVED.0 => ChangeEvent::DriveRemoved(first),
            k if k == SHCNE_MEDIAREMOVED.0 => ChangeEvent::MediaRemoved(first),
            k if k == SHCNE_SERVERDISCONNECT.0 => ChangeEvent::ServerDisconnected(first),
            _ => return None,
        })
    }
}

impl Drop for LocationWatcher {
    fn drop(&mut self) {
        // SAFETY: 등록 때 받은 번호로 1번 해제한다.
        let _ = unsafe { SHChangeNotifyDeregister(self.id) };
    }
}

/// 알림 PIDL 복사 (null · 끝 표시만 있는 PIDL 도 바탕 화면으로 복사).
fn copy_pidl(pidl: *const ITEMIDLIST) -> Option<ItemId> {
    if pidl.is_null() {
        return None;
    }
    // SAFETY: 잠금 구간 안의 유효한 PIDL (null 은 위에서 걸렀음).
    let len = unsafe { ILGetSize(Some(pidl)) } as usize;
    if len < 2 {
        return None;
    }
    // SAFETY: ILGetSize 가 알려 준 길이 (끝 표시 포함) 만큼이 이 PIDL 블록이다.
    let bytes = unsafe { std::slice::from_raw_parts(pidl.cast::<u8>(), len) };
    let id = ItemId::new(bytes.to_vec());
    id.is_well_formed().then_some(id)
}

/// 열 폴더 감시 이벤트 (LC-36: 폴더 안 항목 변화, 하위 폴더 안은 제외).
const COLUMN_EVENTS: u32 = SHCNE_CREATE.0
    | SHCNE_DELETE.0
    | SHCNE_MKDIR.0
    | SHCNE_RMDIR.0
    | SHCNE_RENAMEITEM.0
    | SHCNE_RENAMEFOLDER.0
    | SHCNE_UPDATEITEM.0
    | SHCNE_UPDATEDIR.0
    | SHCNE_ATTRIBUTES.0;

/// 칼럼뷰 열 폴더 1개의 셸 변경 알림 등록 (U4 LC-36). 버리면 해제.
#[derive(Debug)]
pub(crate) struct FolderWatch {
    id: u32,
}

impl FolderWatch {
    /// `folder` 를 하위 제외로 등록한다 (알림 = `hwnd` 의 [`WM_APP_COLUMN_CHANGE`]).
    pub(crate) fn register(hwnd: HWND, folder: &ItemId) -> AppResult<Self> {
        let pidl = Pidl::from_item_id(folder)?;
        let entry = SHChangeNotifyEntry {
            pidl: pidl.as_ptr().cast_mut(),
            fRecursive: false.into(),
        };
        // SAFETY: 살아 있는 주 창, 항목 1개 배열 (PIDL 은 호출 동안 유효, 셸이 복사), 새 전달 방식 메시지.
        let id = unsafe {
            SHChangeNotifyRegister(
                hwnd,
                SHCNRF_ShellLevel | SHCNRF_InterruptLevel | SHCNRF_NewDelivery,
                COLUMN_EVENTS as i32,
                WM_APP_COLUMN_CHANGE,
                1,
                &entry,
            )
        };
        if id == 0 {
            return Err(AppError::io(
                "열 폴더 변경 알림 등록 (SHChangeNotifyRegister) 실패",
            ));
        }
        Ok(Self { id })
    }

    /// 알림 메시지 1건 → 바뀌었을 수 있는 폴더 후보 (항목 이벤트 = 항목의 상위, 폴더 전체 갱신 = 그 폴더, 이름
    /// 변경 = 옛 · 새 상위). 읽기 실패 · 패닉 = 빈 목록 (그 알림만 버림, NFR-08).
    pub(crate) fn read(wparam: WPARAM, lparam: LPARAM) -> Vec<ItemId> {
        catch_panic("FolderWatch::read", || read_column_locked(wparam, lparam)).unwrap_or_default()
    }
}

impl Drop for FolderWatch {
    fn drop(&mut self) {
        // SAFETY: 등록 때 받은 번호로 1번 해제한다.
        let _ = unsafe { SHChangeNotifyDeregister(self.id) };
    }
}

fn read_column_locked(wparam: WPARAM, lparam: LPARAM) -> Vec<ItemId> {
    let Some((kind, first, second)) = read_notification(wparam, lparam) else {
        return Vec::new();
    };
    let mut folders = Vec::new();
    if kind == SHCNE_UPDATEDIR.0 {
        folders.extend(first.clone());
    }
    for id in [first, second].into_iter().flatten() {
        if let Some(parent) = id.parent() {
            folders.push(parent);
        }
    }
    folders.dedup();
    folders
}

/// 이름 검색 결과가 받는 이벤트. 만들기 = 지웠다가 같은 이름으로 다시 만드는 저장 방식 · 실행 취소.
const RESULTS_EVENTS: u32 = SHCNE_CREATE.0
    | SHCNE_MKDIR.0
    | SHCNE_DELETE.0
    | SHCNE_RMDIR.0
    | SHCNE_RENAMEITEM.0
    | SHCNE_RENAMEFOLDER.0;

/// 이름 검색 결과를 보이는 동안의 검색 범위 감시 (하위 포함). 셸의 결과 폴더는 지우거나 이름을 바꾼 항목을 스스로
/// 고치지 않는다 (실측). 버리면 해제.
#[derive(Debug)]
pub(crate) struct ResultsWatch {
    id: u32,
}

/// 검색 범위 안의 항목 변화 1건.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ItemChange {
    /// 없어진 항목 (이름 변경 = 옛 항목).
    pub(crate) gone: Option<ItemId>,
    /// 생긴 항목 (이름 변경 = 새 항목).
    pub(crate) made: Option<ItemId>,
}

impl ResultsWatch {
    pub(crate) fn register(hwnd: HWND, scope: &ItemId) -> AppResult<Self> {
        let pidl = Pidl::from_item_id(scope)?;
        let entry = SHChangeNotifyEntry {
            pidl: pidl.as_ptr().cast_mut(),
            fRecursive: true.into(),
        };
        // SAFETY: 살아 있는 주 창, 항목 1개 배열 (PIDL 은 호출 동안 유효, 셸이 복사), 새 전달 방식 메시지.
        let id = unsafe {
            SHChangeNotifyRegister(
                hwnd,
                // 하위 폴더 알림까지 받아야 한다: 빠지면 폴더를 다시 만들 때 삭제만 오고 파일 생성은 오지 않는다 (실측).
                SHCNRF_ShellLevel
                    | SHCNRF_InterruptLevel
                    | SHCNRF_RecursiveInterrupt
                    | SHCNRF_NewDelivery,
                RESULTS_EVENTS as i32,
                WM_APP_RESULTS_CHANGE,
                1,
                &entry,
            )
        };
        if id == 0 {
            return Err(AppError::io(
                "검색 결과 변경 알림 등록 (SHChangeNotifyRegister) 실패",
            ));
        }
        Ok(Self { id })
    }

    /// 알림 메시지 1건 (읽기 실패 · 패닉 = `None`).
    pub(crate) fn read(wparam: WPARAM, lparam: LPARAM) -> Option<ItemChange> {
        catch_panic("ResultsWatch::read", || {
            let (kind, first, second) = read_notification(wparam, lparam)?;
            Some(match kind {
                k if k == SHCNE_CREATE.0 || k == SHCNE_MKDIR.0 => ItemChange {
                    gone: None,
                    made: first,
                },
                k if k == SHCNE_DELETE.0 || k == SHCNE_RMDIR.0 => ItemChange {
                    gone: first,
                    made: None,
                },
                k if k == SHCNE_RENAMEITEM.0 || k == SHCNE_RENAMEFOLDER.0 => ItemChange {
                    gone: first,
                    made: second,
                },
                _ => return None,
            })
        })
        .ok()
        .flatten()
    }
}

impl Drop for ResultsWatch {
    fn drop(&mut self) {
        // SAFETY: 등록 때 받은 번호로 1번 해제한다.
        let _ = unsafe { SHChangeNotifyDeregister(self.id) };
    }
}

/// 알림의 종류와 PIDL 2개. 잠금 구간 = PIDL 복사만.
fn read_notification(
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<(u32, Option<ItemId>, Option<ItemId>)> {
    let mut pidls: *mut *mut ITEMIDLIST = std::ptr::null_mut();
    let mut event = 0i32;
    // SAFETY: 새 전달 방식 알림의 wParam (잠금 핸들) · lParam (프로세스 ID) 을 그대로 넘기고, 결과는 지역 변수로.
    let lock = unsafe {
        SHChangeNotification_Lock(
            HANDLE(wparam.0 as *mut _),
            lparam.0 as u32,
            Some(&mut pidls),
            Some(&mut event),
        )
    };
    if lock.is_invalid() {
        return None;
    }
    let (first, second) = if pidls.is_null() {
        (None, None)
    } else {
        // SAFETY: 잠금 동안 셸이 PIDL 2개 배열을 준다 (각 항목은 null 일 수 있음).
        unsafe { (copy_pidl(*pidls), copy_pidl(*pidls.add(1))) }
    };
    // SAFETY: 위 Lock 이 돌려준 잠금을 바로 푼다.
    let _ = unsafe { SHChangeNotification_Unlock(lock) };
    Some((event as u32 & EVENT_KIND_MASK, first, second))
}
