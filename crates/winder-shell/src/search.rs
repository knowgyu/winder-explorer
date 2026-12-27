//! check:worker-module — 이 모듈의 함수는 작업 스레드 (STA) 에서만 부른다 (AC-33-4, BR-F-82).
//!
//! 색인 검색 준비 (LC-18 SearchPreparer, BR-N-31 ~ 33, AC-11-1 · AC-11-2, NFR-06 · NFR-13):
//!
//! 1. 검색어 해석: 탐색기와 같은 고급 구문 (`IQueryParserManager::CreateLoadedParser`, 카탈로그
//!    `SystemIndex`, 사용자 UI 언어, 자동 와일드카드). 해석기는 작업 스레드마다 처음 검색할 때 만들어 그
//!    스레드에 보관한다 (`thread_local`, STA 소속이라 스레드 간 이동 없음). 해석기를 만들 수 없거나 해석이
//!    실패하면 이름 포함 조건 (`System.ItemNameDisplay` 포함) 으로 대신한다 (검색 자체는 진행)
//! 2. 색인 범위 확인: 범위가 파일 시스템 경로일 때만 `CSearchManager` → `SystemIndex` 카탈로그 →
//!    `IncludedInCrawlScope`. 서비스 연결 실패 (꺼짐) · 확인 실패 = 색인 없음. 파일 시스템 경로가 아닌 범위 (내 PC
//!    등) 는 Windows 가 범위를 정하므로 확인하지 않고 색인 있음
//! 3. 검색 결과 위치: 색인 있음 = `ISearchFolderItemFactory` (범위 = 위치 1개 + 하위, 조건, 표시 이름) → 절대
//!    PIDL. 색인 없음 = 셸 결과 폴더에 [`crate::scan`] 이 찾은 항목을 넣음. 이름만으로 판정할 수 없는 검색어
//!    (`kind:` 등) 면 색인이 없어도 앞의 방식 (Windows 가 훑음, BR-N-33)
//!
//! 단계 사이마다 취소 토큰을 확인한다 (NFR-06). 모두 로컬 COM 호출 (Windows Search 서비스 = 로컬, 외부 통신
//! 없음, NFR-13). 결과 [`PreparedSearch`] 는 shell 지역 타입이고, Phase C 에서 core
//! `TaskOutcome::SearchReady { location, indexed }` 로 연결한다. 해석기 · 서비스 연결은 [`SearchSystem`] 으로
//! 바꿔 끼울 수 있어 시험이 생성 실패를 주입한다 (서비스 상태와 무관한 시험).

use std::cell::RefCell;

use winder_core::error::{AppError, AppResult};
use winder_core::search::{NameQuery, SearchSource};
use winder_core::task::Location;
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, CoCreateInstance};
use windows::Win32::System::Search::Common::COP_VALUE_CONTAINS;
use windows::Win32::System::Search::{
    CSearchManager, ConditionFactory, ICondition, IConditionFactory, IQueryParser,
    IQueryParserManager, ISearchManager, QueryParserManager, SQRO_DONT_SPLIT_WORDS,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::{
    ISearchFolderItemFactory, SHCreateShellItemArrayFromIDLists, SHParseDisplayName,
    SearchFolderItemFactory,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::boundary::ShellResultExt;
use crate::log_debug;
use crate::pidl::Pidl;
use crate::task::TaskContext;

/// 검색 준비 결과 (shell 지역 타입 → Phase C 에서 core `TaskOutcome::SearchReady`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedSearch {
    /// 검색 결과 위치 (셸 검색 폴더의 절대 PIDL, 이름 = 호출 측이 준 표시 이름).
    pub location: Location,
    /// 찾는 방법 (색인 범위 · 검색어에 따라).
    pub source: SearchSource,
}

/// 검색 준비가 쓰는 시스템 구성 요소. 실제 = [`SearchSystem::windows`], 시험 = 생성 실패 주입.
pub struct SearchSystem<'a> {
    /// 검색어 → 검색 조건 (실제 = [`parse_query`]).
    pub parse: &'a dyn Fn(&str) -> AppResult<ICondition>,
    /// 색인 관리자 연결 (실제 = [`connect_search_manager`], `CSearchManager` 생성).
    pub connect_index: &'a dyn Fn() -> AppResult<ISearchManager>,
}

impl SearchSystem<'static> {
    /// 실제 Windows 구성 요소.
    pub fn windows() -> Self {
        Self {
            parse: &parse_query,
            connect_index: &connect_search_manager,
        }
    }
}

/// 색인 검색 준비 (LC-18, key `Pane(pane)`). `display_name` = 검색 결과 위치 이름 (호출 측이 문자열 표에서
/// 만든 "검색 결과: <검색어>").
pub fn prepare_search(
    query: &str,
    scope: &Location,
    display_name: &str,
    ctx: &TaskContext<'_>,
) -> AppResult<PreparedSearch> {
    // 의도적 패닉 주입 지점 (debug, NFR-08: 작업 실행 경계가 잡아 이 검색만 실패).
    #[cfg(debug_assertions)]
    crate::probe::fire_panic(crate::probe::PanicSite::PrepareSearch);
    prepare_search_with(query, scope, display_name, &SearchSystem::windows(), ctx)
}

/// [`prepare_search`] 의 구성 요소 지정판 (시험용).
pub fn prepare_search_with(
    query: &str,
    scope: &Location,
    display_name: &str,
    system: &SearchSystem<'_>,
    ctx: &TaskContext<'_>,
) -> AppResult<PreparedSearch> {
    let query = query.trim();
    if query.is_empty() {
        return Err(AppError::not_found("빈 검색어"));
    }
    check_cancel(ctx)?;
    // 1. 검색어 해석
    let condition = match (system.parse)(query) {
        Ok(condition) => condition,
        Err(error) if error.is_cancelled() => return Err(error),
        Err(error) => {
            log_debug!("검색어 해석 실패, 이름 포함 조건으로 대신함: {error}");
            name_condition(query)?
        }
    };
    check_cancel(ctx)?;
    let scope_pidl = Pidl::from_location(scope)?;
    // 2. 색인 범위 확인
    let indexed = match scope_pidl.file_system_path() {
        None => true,
        Some(path) => match index_includes(system, &path) {
            Ok(included) => included,
            Err(error) => {
                log_debug!("색인 범위 확인 실패 (색인 없음으로 진행): {error}");
                false
            }
        },
    };
    check_cancel(ctx)?;
    let source = match (indexed, NameQuery::parse(query)) {
        (true, _) => SearchSource::Indexed,
        (false, Some(_)) => SearchSource::Names,
        (false, None) => SearchSource::Unindexed,
    };
    // 3. 검색 결과 위치
    let results = match source {
        SearchSource::Names => results_folder()?,
        _ => create_search_folder(&scope_pidl, &condition, display_name)?,
    };
    check_cancel(ctx)?;
    Ok(PreparedSearch {
        location: Location::Item {
            id: results.to_item_id(),
            name: display_name.to_owned(),
        },
        source,
    })
}

/// 셸 결과 폴더의 파싱 이름.
const RESULTS_FOLDER: &str = "::{2965E715-EB66-4719-B53F-1672673BBEFA}";

/// 셸 결과 폴더인지. 셸은 붙여넣을 수 있다고 답하지만 실제로는 놓을 곳이 없다 (`IDropTarget` 없음).
pub(crate) fn is_results_folder(pidl: &Pidl) -> bool {
    pidl.parsing_name().is_ok_and(|name| name == RESULTS_FOLDER)
}

/// 셸 결과 폴더: 항목을 직접 넣는 빈 폴더 (`IResultsFolder`, 이름 검색 결과 화면).
fn results_folder() -> AppResult<Pidl> {
    let mut raw = std::ptr::null_mut();
    // SAFETY: NUL 로 끝나는 이름 (HSTRING), out 포인터는 지역 변수.
    unsafe {
        SHParseDisplayName(
            &HSTRING::from(format!("shell:{RESULTS_FOLDER}")),
            None,
            &raw mut raw,
            0,
            None,
        )
    }
    .or_shell("검색 결과 폴더 찾기")?;
    // SAFETY: 위 호출이 돌려준 PIDL 의 소유권을 받는다.
    unsafe { Pidl::from_raw(raw) }.ok_or_else(|| AppError::not_found("검색 결과 폴더 없음"))
}

fn check_cancel(ctx: &TaskContext<'_>) -> AppResult<()> {
    if ctx.is_cancelled() {
        return Err(AppError::cancelled());
    }
    Ok(())
}

/// 작업 스레드별 검색어 해석기 (지연 생성).
struct ThreadParser(Option<IQueryParser>);

impl Drop for ThreadParser {
    fn drop(&mut self) {
        // 스레드 끝의 TLS 정리는 COM 해제 (CoUninitialize) 뒤일 수 있어 Release 를 부르지 않고 버린다.
        // 정상 경로 = 작업 스레드가 COM 해제 전에 부르는 release_thread_parser.
        if let Some(parser) = self.0.take() {
            std::mem::forget(parser);
        }
    }
}

thread_local! {
    static PARSER: RefCell<ThreadParser> = const { RefCell::new(ThreadParser(None)) };
}

/// 이 스레드의 검색어 해석기를 해제한다. 작업 스레드가 COM 을 해제하기 전에 부른다 (없으면 아무것도 안 함).
pub fn release_thread_parser() {
    let _ = PARSER.try_with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut() {
            slot.0 = None;
        }
    });
}

/// 검색어 → 확정된 검색 조건 (탐색기와 같은 구문, 상대 날짜는 지금 시각 기준). 이 스레드의 해석기를 쓰고,
/// 없으면 만든다.
pub fn parse_query(query: &str) -> AppResult<ICondition> {
    PARSER.with(|cell| {
        let mut slot = cell
            .try_borrow_mut()
            .map_err(|_| AppError::io("검색어 해석기를 이미 사용 중입니다"))?;
        let parser = match slot.0.take() {
            Some(parser) => parser,
            None => create_parser()?,
        };
        let result = parse_with(&parser, query);
        slot.0 = Some(parser);
        result
    })
}

fn create_parser() -> AppResult<IQueryParser> {
    // SAFETY: 문서화된 CLSID, 집합 없음, 프로세스 안 서버 (structuredquery). 이 STA 스레드에서만 쓴다.
    let manager: IQueryParserManager =
        unsafe { CoCreateInstance(&QueryParserManager, None, CLSCTX_INPROC_SERVER) }
            .or_shell("검색어 해석기 관리자 만들기")?;
    // SAFETY: 인수 없는 조회 함수.
    let language = unsafe { GetUserDefaultUILanguage() };
    // SAFETY: 상수 카탈로그 이름 (NUL 로 끝남), 언어 ID.
    let parser: IQueryParser = unsafe { manager.CreateLoadedParser(w!("SystemIndex"), language) }
        .or_shell("검색어 해석기 만들기")?;
    // SAFETY: 방금 만든 해석기. 자연어 구문 끔, 자동 와일드카드 켬 (탐색기처럼 앞부분 일치).
    unsafe { manager.InitializeOptions(false, true, &parser) }.or_shell("검색어 해석기 설정")?;
    Ok(parser)
}

fn parse_with(parser: &IQueryParser, query: &str) -> AppResult<ICondition> {
    // SAFETY: NUL 로 끝나는 검색어 (HSTRING), 사용자 정의 속성 없음.
    let solution = unsafe { parser.Parse(&HSTRING::from(query), None) }.or_shell("검색어 해석")?;
    let mut condition: Option<ICondition> = None;
    // SAFETY: out 조건은 지역 변수, 주 형식은 받지 않음.
    unsafe { solution.GetQuery(Some(&raw mut condition), None) }.or_shell("검색 조건 읽기")?;
    let condition = condition.ok_or_else(|| AppError::not_found("검색 조건 없음"))?;
    // SAFETY: 인수 없는 조회 함수.
    let now = unsafe { GetLocalTime() };
    // SAFETY: 방금 받은 조건, 기준 시각은 지역 변수 (호출 동안 유효).
    unsafe { solution.Resolve(&condition, SQRO_DONT_SPLIT_WORDS, Some(&raw const now)) }
        .or_shell("검색 조건 확정")
}

/// 이름 포함 조건 (해석기를 쓸 수 없을 때).
fn name_condition(query: &str) -> AppResult<ICondition> {
    // SAFETY: 문서화된 CLSID, 집합 없음, 프로세스 안 서버.
    let factory: IConditionFactory =
        unsafe { CoCreateInstance(&ConditionFactory, None, CLSCTX_INPROC_SERVER) }
            .or_shell("검색 조건 생성기 만들기")?;
    let value = PROPVARIANT::from(query);
    // SAFETY: 상수 속성 이름, 값은 지역 PROPVARIANT (호출 동안 유효), 원문 조각 없음.
    unsafe {
        factory.MakeLeaf(
            w!("System.ItemNameDisplay"),
            COP_VALUE_CONTAINS,
            PCWSTR::null(),
            &value,
            None,
            None,
            None,
            false,
        )
    }
    .or_shell("이름 검색 조건 만들기")
}

/// 검색 결과 위치 (셸 검색 폴더 절대 PIDL): 범위 = `scope` + 하위, 조건, 표시 이름.
fn create_search_folder(
    scope: &Pidl,
    condition: &ICondition,
    display_name: &str,
) -> AppResult<Pidl> {
    // SAFETY: 문서화된 CLSID, 집합 없음, 프로세스 안 서버. 이 STA 스레드에서만 쓴다.
    let factory: ISearchFolderItemFactory =
        unsafe { CoCreateInstance(&SearchFolderItemFactory, None, CLSCTX_INPROC_SERVER) }
            .or_shell("검색 폴더 생성기 만들기")?;
    if !display_name.is_empty() {
        // SAFETY: NUL 로 끝나는 이름 (HSTRING).
        unsafe { factory.SetDisplayName(&HSTRING::from(display_name)) }
            .or_shell("검색 폴더 이름 지정")?;
    }
    // SAFETY: 소유한 올바른 절대 PIDL 1개 (호출 동안 유효).
    let items = unsafe { SHCreateShellItemArrayFromIDLists(&[scope.as_ptr()]) }
        .or_shell("검색 범위 항목 만들기")?;
    // SAFETY: 방금 만든 항목 배열 · 조건 (살아 있는 COM 개체).
    unsafe { factory.SetScope(&items) }.or_shell("검색 범위 지정")?;
    // SAFETY: 같은 이유.
    unsafe { factory.SetCondition(condition) }.or_shell("검색 조건 지정")?;
    // SAFETY: 생성기가 CoTaskMemAlloc 으로 새 절대 PIDL 을 돌려준다.
    let raw = unsafe { factory.GetIDList() }.or_shell("검색 결과 위치 만들기")?;
    // SAFETY: 위 PIDL 의 소유권을 받는다.
    unsafe { Pidl::from_raw(raw) }.ok_or_else(|| AppError::not_found("검색 결과 위치 없음"))
}

/// Windows Search 색인 관리자 연결 (`CSearchManager`, 로컬 서비스). 서비스가 꺼져 있으면 실패.
pub fn connect_search_manager() -> AppResult<ISearchManager> {
    // SAFETY: 문서화된 CLSID, 집합 없음, 로컬 서버 (Windows Search 서비스, 같은 PC).
    unsafe { CoCreateInstance(&CSearchManager, None, CLSCTX_LOCAL_SERVER) }
        .or_shell("Windows Search 연결")
}

/// 파일 시스템 경로가 색인 범위에 들어 있는지 (`SystemIndex` 카탈로그 크롤 범위).
fn index_includes(system: &SearchSystem<'_>, path: &str) -> AppResult<bool> {
    let manager = (system.connect_index)()?;
    // SAFETY: 상수 카탈로그 이름.
    let catalog =
        unsafe { manager.GetCatalog(w!("SystemIndex")) }.or_shell("색인 카탈로그 열기")?;
    // SAFETY: 살아 있는 카탈로그 관리자.
    let scopes = unsafe { catalog.GetCrawlScopeManager() }.or_shell("색인 범위 관리자 열기")?;
    let url = HSTRING::from(crawl_scope_url(path));
    // SAFETY: NUL 로 끝나는 URL (HSTRING).
    let included = unsafe { scopes.IncludedInCrawlScope(&url) }.or_shell("색인 범위 확인")?;
    Ok(included.as_bool())
}

/// 크롤 범위 URL (`file:///C:\Users\me\`): 폴더라 끝에 `\` 를 붙인다.
pub fn crawl_scope_url(path: &str) -> String {
    let mut url = format!("file:///{path}");
    if !url.ends_with('\\') {
        url.push('\\');
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crawl_scope_urls_are_folder_urls() {
        assert_eq!(crawl_scope_url(r"C:\Users\me"), r"file:///C:\Users\me\");
        assert_eq!(crawl_scope_url(r"C:\"), r"file:///C:\");
        assert_eq!(
            crawl_scope_url(r"\\server\share"),
            r"file:///\\server\share\"
        );
    }
}
