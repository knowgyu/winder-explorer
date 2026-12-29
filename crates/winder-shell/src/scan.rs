//! check:worker-module — 이 모듈의 함수는 작업 스레드 (STA) 에서만 부른다 (AC-33-4, BR-F-82).
//!
//! 이름 검색 ([`SearchSource::Names`](winder_core::search::SearchSource), BR-N-33): 폴더 목록 (`FindFirstFileEx`) 만
//! 읽어 이름을 맞춘다. 보안 프로그램은 파일을 열 때 검사하므로 어떤 파일도 열지 않는다 (이름은 목록에 이미
//! 있음). 크기 · 날짜도 목록에 있는 값으로 항목을 만든다.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use winder_core::error::{AppError, AppResult};
use winder_core::path::fold_case;
use winder_core::search::{NameQuery, SCAN_LIMIT, SearchSpec};
use winder_core::task::{ItemId, TaskOutcome};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT,
    FIND_FIRST_EX_FLAGS, FIND_FIRST_EX_LARGE_FETCH, FindClose, FindExInfoBasic,
    FindExSearchNameMatch, FindFirstFileExW, FindNextFileW, WIN32_FIND_DATAW,
};
use windows::Win32::System::Com::{BIND_OPTS, CreateBindCtx, IBindCtx, STGM_CREATE};
use windows::Win32::System::SystemServices::{IO_REPARSE_TAG_MOUNT_POINT, IO_REPARSE_TAG_SYMLINK};
use windows::Win32::UI::Shell::{
    IFileSystemBindData, IFileSystemBindData_Impl, SHParseDisplayName, STR_FILE_SYS_BIND_DATA,
};
use windows::core::{HSTRING, implement};

use crate::boundary::ShellResultExt;
use crate::com::ComApartment;
use crate::pidl::Pidl;
use crate::task::{CancelToken, TaskContext};

/// 동시에 읽는 폴더 수.
const READERS: usize = 8;
/// 한 번에 화면으로 보내는 항목 수 · 시간 (항목 추가는 UI 스레드가 하므로 작게).
const BATCH: usize = 200;
const BATCH_EVERY: Duration = Duration::from_millis(100);

/// 맞는 항목 1개 (폴더 목록에 있던 값).
struct Found {
    path: String,
    data: WIN32_FIND_DATAW,
}

/// 읽을 폴더 줄 (가까운 폴더 먼저). `open` = 줄에 있거나 읽고 있는 폴더 수, 0 이면 끝.
struct Folders {
    state: Mutex<(VecDeque<String>, usize)>,
    wake: Condvar,
}

impl Folders {
    fn lock(&self) -> MutexGuard<'_, (VecDeque<String>, usize)> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn next(&self, stop: &CancelToken) -> Option<String> {
        let mut state = self.lock();
        loop {
            if stop.is_cancelled() || state.1 == 0 {
                return None;
            }
            if let Some(folder) = state.0.pop_front() {
                return Some(folder);
            }
            state = self
                .wake
                .wait_timeout(state, Duration::from_millis(50))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// 폴더 1개를 다 읽음: 하위 폴더를 줄 끝에.
    fn finished(&self, children: Vec<String>) {
        let mut state = self.lock();
        state.1 = state.1 + children.len() - 1;
        state.0.extend(children);
        drop(state);
        self.wake.notify_all();
    }
}

/// 범위 아래의 이름이 맞는 항목을 묶음으로 보낸다. 반환 = 끝 표시 (빈 묶음). 읽을 수 없는 하위 폴더는 건너뛴다.
pub fn scan_names(
    spec: &SearchSpec,
    show_hidden: bool,
    ctx: &TaskContext<'_>,
) -> AppResult<TaskOutcome> {
    let query =
        NameQuery::parse(&spec.query).ok_or_else(|| AppError::unsupported("이름 검색어가 아님"))?;
    let root = Pidl::from_location(&spec.scope)?
        .file_system_path()
        .ok_or_else(|| AppError::unsupported("파일 시스템 폴더가 아님"))?;
    let more = collect(
        vec![root],
        Vec::new(),
        &query,
        show_hidden,
        ctx.cancel_token(),
        |items| {
            ctx.emit(TaskOutcome::Found {
                items,
                last: false,
                more: false,
            });
        },
    )?;
    if ctx.is_cancelled() {
        return Err(AppError::cancelled());
    }
    Ok(TaskOutcome::Found {
        items: Vec::new(),
        last: true,
        more,
    })
}

/// 결과 화면을 보는 동안 생긴 경로를 [`scan_names`] 와 같은 조건으로 확인한다: 있는지, 이름이 맞는지, 숨긴 폴더나 연결
/// 폴더 안이 아닌지. 폴더면 그 아래도 찾는다. 맞는 항목을 `emit` 에 묶음으로 넘긴다.
pub fn check_names(
    spec: &SearchSpec,
    show_hidden: bool,
    made: &[String],
    cancel: &CancelToken,
    emit: impl FnMut(Vec<ItemId>),
) -> AppResult<()> {
    let _com = ComApartment::sta()?;
    let query =
        NameQuery::parse(&spec.query).ok_or_else(|| AppError::unsupported("이름 검색어가 아님"))?;
    let root = Pidl::from_location(&spec.scope)?
        .file_system_path()
        .ok_or_else(|| AppError::unsupported("파일 시스템 폴더가 아님"))?;
    let mut entries = HashMap::new();
    let (mut roots, mut first) = (Vec::new(), Vec::new());
    for path in made {
        if cancel.is_cancelled() {
            return Ok(());
        }
        if below(path, &root).is_some() {
            // 범위 자신이나 그 상위가 다시 생김.
            roots = vec![root];
            first.clear();
            break;
        }
        let Some(rest) = below(&root, path) else {
            continue;
        };
        let Some(found) = reach(&root, rest, show_hidden, &mut entries) else {
            continue;
        };
        if is_open_folder(&found.data) {
            roots.push(found.path.clone());
        }
        if query.matches(&file_name(&found.data)) {
            first.push(found);
        }
    }
    collect(roots, first, &query, show_hidden, cancel, emit).map(|_| ())
}

/// `path` 가 `folder` 와 같거나 그 아래면 나머지 경로 (대소문자 무시).
fn below<'a>(folder: &str, path: &'a str) -> Option<&'a str> {
    let folder = folder.trim_end_matches('\\');
    let head = path.get(..folder.len())?;
    let rest = &path[folder.len()..];
    (fold_case(head) == fold_case(folder) && (rest.is_empty() || rest.starts_with('\\')))
        .then(|| rest.trim_matches('\\'))
}

/// `root` 에서 `rest` 까지 한 단계씩 내려간다. 검색이 들어가지 않는 폴더를 지나거나 항목이 없으면 `None`.
fn reach(
    root: &str,
    rest: &str,
    show_hidden: bool,
    entries: &mut HashMap<String, Option<WIN32_FIND_DATAW>>,
) -> Option<Found> {
    let mut found: Option<Found> = None;
    for name in rest.split('\\') {
        if found.as_ref().is_some_and(|f| !is_open_folder(&f.data)) {
            return None;
        }
        let path = join(found.as_ref().map_or(root, |f| &f.path), name);
        let data = (*entries
            .entry(fold_case(&path))
            .or_insert_with(|| read_entry(&path)))?;
        if !show_hidden && has(&data, FILE_ATTRIBUTE_HIDDEN.0) {
            return None;
        }
        // 짧은 이름 (8.3) · 다른 대소문자로 온 경로는 목록의 이름으로 고친다.
        let parent = found.as_ref().map_or(root, |f| &f.path);
        let path = join(parent, &file_name(&data));
        found = Some(Found { path, data });
    }
    found
}

/// 항목 1개의 목록 값 (파일은 열지 않음).
fn read_entry(path: &str) -> Option<WIN32_FIND_DATAW> {
    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: NUL 로 끝나는 경로, 지역 결과 버퍼 (호출 동안 유효), 연 핸들은 바로 한 번 닫는다.
    unsafe {
        let handle = FindFirstFileExW(
            &HSTRING::from(long_path(path)),
            FindExInfoBasic,
            (&raw mut data).cast(),
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_FLAGS(0),
        )
        .ok()?;
        let _ = FindClose(handle);
    }
    Some(data)
}

fn has(data: &WIN32_FIND_DATAW, flag: u32) -> bool {
    data.dwFileAttributes & flag != 0
}

fn file_name(data: &WIN32_FIND_DATAW) -> String {
    let end = data
        .cFileName
        .iter()
        .position(|c| *c == 0)
        .unwrap_or(data.cFileName.len());
    String::from_utf16_lossy(&data.cFileName[..end])
}

/// 안을 찾을 폴더인지. 연결 폴더는 다른 곳을 가리켜 되풀이될 수 있다. 클라우드 폴더도 재분석 지점이라 종류까지 본다.
fn is_open_folder(data: &WIN32_FIND_DATAW) -> bool {
    let link = has(data, FILE_ATTRIBUTE_REPARSE_POINT.0)
        && [IO_REPARSE_TAG_MOUNT_POINT, IO_REPARSE_TAG_SYMLINK].contains(&data.dwReserved0);
    has(data, FILE_ATTRIBUTE_DIRECTORY.0) && !link
}

/// `first` 와 `roots` 아래의 맞는 항목을 묶음으로 넘긴다. 반환 = [`SCAN_LIMIT`] 에 걸려 그만둠.
fn collect(
    roots: Vec<String>,
    first: Vec<Found>,
    query: &NameQuery,
    show_hidden: bool,
    cancel: &CancelToken,
    mut emit: impl FnMut(Vec<ItemId>),
) -> AppResult<bool> {
    let binder = Binder::new()?;
    let mut items: Vec<ItemId> = Vec::new();
    let mut sent = Instant::now();
    let mut total = 0;
    let mut take = |found: Option<Found>| {
        if let Some(found) = found {
            if total == SCAN_LIMIT {
                return false;
            }
            // 너무 긴 경로처럼 셸이 받지 못하는 항목은 화면에도 놓을 수 없어 넘긴다.
            if let Ok(pidl) = binder.pidl(&found) {
                items.push(pidl.to_item_id());
                total += 1;
            }
        }
        if !items.is_empty() && (items.len() >= BATCH || sent.elapsed() >= BATCH_EVERY) {
            emit(std::mem::take(&mut items));
            sent = Instant::now();
        }
        true
    };
    let more = !first.into_iter().all(|found| take(Some(found)))
        || walk(roots, query, show_hidden, cancel, take);
    // 끝나면 화면이 정렬하므로 (약 40 ms) 남은 항목 더하기와 다른 메시지로 나눈다.
    if !items.is_empty() && !cancel.is_cancelled() {
        emit(items);
    }
    Ok(more)
}

/// 폴더 여러 개를 함께 읽는다. `take` = 찾은 항목 (`None` = 잠시 찾은 것이 없음), `false` 면 그만둔다. 반환 = 그만둠.
fn walk(
    roots: Vec<String>,
    query: &NameQuery,
    show_hidden: bool,
    cancel: &CancelToken,
    mut take: impl FnMut(Option<Found>) -> bool,
) -> bool {
    let count = roots.len();
    let folders = Folders {
        state: Mutex::new((VecDeque::from(roots), count)),
        wake: Condvar::new(),
    };
    let stop = CancelToken::new();
    std::thread::scope(|scope| {
        let (sender, receiver) = sync_channel(1024);
        for _ in 0..READERS {
            let (folders, stop, sender) = (&folders, &stop, sender.clone());
            scope.spawn(move || {
                while let Some(folder) = folders.next(stop) {
                    let children = read_folder(&folder, query, show_hidden, stop, &sender);
                    folders.finished(children);
                }
            });
        }
        drop(sender);
        let stopped = drain(&receiver, cancel, &mut take);
        stop.cancel();
        folders.wake.notify_all();
        // 보내려고 기다리는 스레드가 끝나게 받는 쪽을 먼저 닫는다.
        drop(receiver);
        stopped
    })
}

fn drain(
    receiver: &Receiver<Found>,
    cancel: &CancelToken,
    take: &mut impl FnMut(Option<Found>) -> bool,
) -> bool {
    loop {
        if cancel.is_cancelled() {
            return false;
        }
        let found = match receiver.recv_timeout(BATCH_EVERY / 2) {
            Ok(found) => Some(found),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return false,
        };
        if !take(found) {
            return true;
        }
    }
}

/// 폴더 1개의 목록을 읽어 맞는 항목을 보내고 하위 폴더를 돌려준다.
fn read_folder(
    folder: &str,
    query: &NameQuery,
    show_hidden: bool,
    stop: &CancelToken,
    sender: &SyncSender<Found>,
) -> Vec<String> {
    let mut children = Vec::new();
    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: NUL 로 끝나는 검색 경로, 지역 결과 버퍼 (호출 동안 유효).
    let Ok(handle) = (unsafe {
        FindFirstFileExW(
            &HSTRING::from(long_path(&join(folder, "*"))),
            FindExInfoBasic,
            (&raw mut data).cast(),
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        )
    }) else {
        return children;
    };
    loop {
        let name = file_name(&data);
        if name != "." && name != ".." && (show_hidden || !has(&data, FILE_ATTRIBUTE_HIDDEN.0)) {
            let path = join(folder, &name);
            if is_open_folder(&data) {
                children.push(path.clone());
            }
            if query.matches(&name) && sender.send(Found { path, data }).is_err() {
                break;
            }
        }
        // SAFETY: 위에서 연 찾기 핸들, 지역 버퍼.
        if stop.is_cancelled() || unsafe { FindNextFileW(handle, &raw mut data) }.is_err() {
            break;
        }
    }
    // SAFETY: 위에서 연 찾기 핸들을 한 번 닫는다.
    let _ = unsafe { FindClose(handle) };
    children
}

fn join(folder: &str, name: &str) -> String {
    let separator = if folder.ends_with('\\') { "" } else { "\\" };
    format!("{folder}{separator}{name}")
}

/// 260자를 넘는 경로도 읽는 모양.
fn long_path(path: &str) -> String {
    if path.starts_with(r"\\?\") {
        path.to_owned()
    } else if let Some(share) = path.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{share}")
    } else {
        format!(r"\\?\{path}")
    }
}

/// 목록에서 읽은 값으로 셸 식별자를 만든다 (셸이 파일을 다시 찾아보지 않음).
struct Binder {
    context: IBindCtx,
    data: IFileSystemBindData,
}

impl Binder {
    fn new() -> AppResult<Self> {
        // SAFETY: 이 스레드에서만 쓰는 문맥, 지역 옵션.
        let context = unsafe { CreateBindCtx(0) }.or_shell("이름 검색 문맥 만들기")?;
        let options = BIND_OPTS {
            cbStruct: size_of::<BIND_OPTS>() as u32,
            grfMode: STGM_CREATE.0,
            ..Default::default()
        };
        let data: IFileSystemBindData = ListedData::default().into();
        // SAFETY: 살아 있는 문맥 · 개체, 상수 이름.
        unsafe {
            context
                .SetBindOptions(&raw const options)
                .or_shell("이름 검색 문맥 설정")?;
            context
                .RegisterObjectParam(STR_FILE_SYS_BIND_DATA, &data)
                .or_shell("이름 검색 문맥 설정")?;
        }
        Ok(Self { context, data })
    }

    fn pidl(&self, found: &Found) -> AppResult<Pidl> {
        let mut raw = std::ptr::null_mut();
        // SAFETY: 지역 값 · NUL 로 끝나는 경로 (호출 동안 유효), out 포인터는 지역 변수.
        unsafe {
            self.data
                .SetFindData(&raw const found.data)
                .or_shell("이름 검색 항목 정보")?;
            SHParseDisplayName(
                &HSTRING::from(&found.path),
                &self.context,
                &raw mut raw,
                0,
                None,
            )
            .or_shell("이름 검색 항목 만들기")?;
            Pidl::from_raw(raw).ok_or_else(|| AppError::not_found("이름 검색 항목 없음"))
        }
    }
}

#[implement(IFileSystemBindData)]
#[derive(Default)]
struct ListedData(Mutex<WIN32_FIND_DATAW>);

impl IFileSystemBindData_Impl for ListedData_Impl {
    fn SetFindData(&self, data: *const WIN32_FIND_DATAW) -> windows::core::Result<()> {
        // SAFETY: 호출 측이 유효한 값을 준다 (`Binder::pidl`).
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = unsafe { *data };
        Ok(())
    }

    fn GetFindData(&self, data: *mut WIN32_FIND_DATAW) -> windows::core::Result<()> {
        // SAFETY: 셸이 유효한 out 버퍼를 준다.
        unsafe { *data = *self.0.lock().unwrap_or_else(PoisonError::into_inner) };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_paths_keep_drive_and_share_roots() {
        assert_eq!(long_path(r"C:\a\*"), r"\\?\C:\a\*");
        assert_eq!(long_path(r"\\server\share\*"), r"\\?\UNC\server\share\*");
        assert_eq!(join(r"C:\", "a"), r"C:\a");
        assert_eq!(join(r"C:\a", "b"), r"C:\a\b");
    }

    /// 시간 기록용: `WINDER_SCAN=<폴더> cargo test --release -p winder-shell --lib scan_timing -- --ignored --nocapture`.
    #[test]
    #[ignore = "시간 측정"]
    fn scan_timing() {
        let root = std::env::var("WINDER_SCAN").expect("WINDER_SCAN");
        let query = NameQuery::parse("measure-notes").expect("검색어");
        for _ in 0..3 {
            let (started, mut first, mut count) = (Instant::now(), None, 0);
            walk(
                vec![root.clone()],
                &query,
                true,
                &CancelToken::new(),
                |found| {
                    if found.is_some() {
                        first.get_or_insert(started.elapsed());
                        count += 1;
                    }
                    true
                },
            );
            println!("{count}개, 첫 결과 {first:?}, 끝 {:?}", started.elapsed());
        }
    }
}
