//! 화면 쪽 TV: TV-01 (라이트 일관 · 제목 표시줄), TV-03 (기본 보기 · 메뉴 · 콜백 패닉 격리, U2 새 COM 콜백 ·
//! U3 새 콜백 · 경계 패닉 주입, U4 미리보기 오류 주입), TV-05 (U4: 칼럼뷰 열 1개 대용량, U1 시험 패널 대체), TV-07
//! (응답 없는 경로, U2 확장: 해석 중 기본 보기 안 이동 · 교체 보기 4회 강제 해제, U3 확장: 응답 없는 주소로 복사 중
//! 이동 · 다른 조작 · 새 창, U4 확장: 응답 없는 폴더를 칼럼뷰 열로). U4 몫은 `super::column`. TV-01 · 03 · 05 는 자동 실행 가능 (실제 시스템 설정 · 파일을 바꾸지 않고, 시스템
//! 입력을 보내지 않음). TV-07 은 응답 없는 네트워크 경로에 수 분 동안 연결을 시도해 PC 가 버벅일 수 있어 검증
//! 메뉴에서 사용자가 직접 시작할 때만 실행한다. 눈으로 볼 항목은 확인 목록으로 남긴다 (business-logic-model
//! 6절).

use std::path::Path;
use std::time::{Duration, Instant};

use winder_core::state::Command;
use winder_core::task::Location;
use winder_core::verify::{TvId, VerificationResult};
use winder_shell::probe::{self, ResponsivenessProbe};
use winder_shell::registry::read_dword;
use winder_shell::theme;

use winder_ui::nav::RETIRED_BROWSER_CAP;

use super::runner::{
    Runner, TempDir, file_system_path, log_text, memory_mb, ms, own_log_lines, pass, same_folder,
    verdict,
};

const PERSONALIZE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
/// `DWMWA_SYSTEMBACKDROP_TYPE` 값: 없음 · Mica.
const BACKDROP_NONE: i32 = 1;
const BACKDROP_MICA: i32 = 2;

fn on_off(value: Option<u32>, on: &str, off: &str) -> String {
    match value {
        Some(0) => off.to_owned(),
        Some(_) => on.to_owned(),
        None => format!("값 없음 ({on})"),
    }
}

/// TV-01: 다크 모드에서 라이트 일관 · 제목 표시줄 (BR-F-60 ~ 62, AC-25-1 · AC-25-3).
pub fn tv01(runner: &Runner<'_>) -> VerificationResult {
    let mut result = VerificationResult::new(TvId::Tv01);
    let mut failures = 0;
    let apps_light = read_dword(PERSONALIZE_KEY, "AppsUseLightTheme");
    result.measure(
        "Windows 앱 모드 (AppsUseLightTheme)",
        on_off(apps_light, "라이트", "다크"),
    );
    result.measure(
        "투명 효과 (EnableTransparency)",
        on_off(
            read_dword(PERSONALIZE_KEY, "EnableTransparency"),
            "켜짐",
            "꺼짐",
        ),
    );
    let info = theme::current_theme();
    result.measure(
        "제목 표시줄 · 창 테두리 강조색 표시 (ColorPrevalence)",
        if info.accent_on_title_bar {
            "켜짐"
        } else {
            "꺼짐"
        },
    );
    result.measure(
        "고대비",
        if info.high_contrast {
            "켜짐"
        } else {
            "꺼짐"
        },
    );
    let snapshot = runner.snapshot();
    match probe::frame_attributes(snapshot.hwnd) {
        Ok(frame) => {
            let light = !frame.dark_title_bar;
            result.measure(
                "주 창 다크 모드 제목 표시줄 (DWMWA_USE_IMMERSIVE_DARK_MODE = FALSE, BR-F-60)",
                format!("{} ({})", frame.dark_title_bar, pass(light)),
            );
            let expected = if info.high_contrast {
                BACKDROP_NONE
            } else {
                BACKDROP_MICA
            };
            let backdrop_ok = frame.backdrop == expected;
            result.measure(
                "주 창 배경 종류 (DWMWA_SYSTEMBACKDROP_TYPE: Mica = 2, 고대비 = 1, BR-F-62)",
                format!("{} ({})", frame.backdrop, pass(backdrop_ok)),
            );
            failures += usize::from(!light) + usize::from(!backdrop_ok);
        }
        Err(error) => {
            result.measure("주 창 DWM 속성", format!("읽기 실패: {}", error.summary()));
            failures += 1;
        }
    }
    result.measure(
        "그리는 팔레트",
        if snapshot.test_palette {
            "시험용 팔레트 (TV-05 전환 중, 라이트로 되돌린 뒤 다시 실행)"
        } else {
            "라이트 팔레트"
        },
    );
    failures += usize::from(snapshot.test_palette);
    if apps_light != Some(0) {
        result.note("Windows 앱 모드가 다크가 아님: 설정 > 개인 설정 > 색 > 앱 모드 = 어둡게 로 바꾼 뒤 다시 실행해야 TV-01 조건");
    }
    result.note("확인 목록 (눈으로, 다크 모드): 기본 보기 목록 · 열 머리글 · 빈 영역 · 스크롤 막대, 폴더 트리, 툴바, 배너, 상태 표시줄, 칼럼뷰가 모두 라이트");
    result.note("확인 목록: 제목 표시줄 · 창 테두리 = 강조색 표시 켜기면 강조색, 끄기면 라이트 (설정을 바꾸면 창이 바로 따라감, BR-F-61)");
    result.note("확인 목록: Mica 는 제목 표시줄 · 창 테두리에만 보임 (클라이언트 영역은 불투명), 투명 효과를 끄면 단색");
    result.outcome = verdict(failures, true);
    result
}

/// TV-03: 기본 보기 이동, 클래식 전체 메뉴, COM 콜백 의도적 패닉 격리 (BR-F-11 · 80 ~ 83, NFR-08, AC-31-2).
pub fn tv03(runner: &Runner<'_>) -> VerificationResult {
    let mut result = VerificationResult::new(TvId::Tv03);
    let mut failures = 0;
    let dir = match TempDir::new("tv03") {
        Ok(dir) => dir,
        Err(error) => {
            result.note(format!("임시 폴더를 만들지 못함: {error}"));
            result.outcome = verdict(1, true);
            return result;
        }
    };
    for (name, text) in [("a.txt", "a"), ("b.txt", "b")] {
        if let Err(error) = dir.write(name, text) {
            result.note(format!("시험 파일 {name} 을 만들지 못함: {error}"));
        }
    }
    let _ = std::fs::create_dir(dir.path().join("sub"));
    let probe = runner.probe(&mut result);

    // 1. 기본 보기 이동 (경로 해석 = 작업 스레드, BR-F-82 → 비동기 이동, BR-F-83).
    let mark = runner.span_start(probe.as_ref());
    match runner.go_to(dir.path(), Duration::from_secs(20)) {
        Ok(elapsed) => result.measure("기본 보기 이동 (경로 해석 → 도착)", ms(elapsed)),
        Err(error) => {
            result.measure("기본 보기 이동", format!("실패: {}", error.summary()));
            failures += 1;
        }
    }
    let span = runner.span_end(mark, probe.as_ref());
    result.measure(
        format!("이동 중 UI 응답 (NFR-03, {})", pass(span.ok())),
        span.describe(),
    );
    failures += usize::from(!span.ok());

    // 2. 클래식 전체 메뉴 (화면에 띄우지 않고 만들기 · 요약).
    match menu_check(runner, dir.path()) {
        Ok((line, ok)) => {
            result.measure(format!("클래식 전체 메뉴 (a.txt, {})", pass(ok)), line);
            failures += usize::from(!ok);
        }
        Err(text) => {
            result.measure("클래식 전체 메뉴", text);
            failures += 1;
        }
    }

    // 3. COM 콜백 (OnNavigationComplete) 의도적 패닉 → 프로세스 유지 · Error 1줄 · 다음 이동 정상.
    let marker = "검증용 의도적 패닉";
    let before = log_text().matches(marker).count();
    winder_ui::arm_callback_panic();
    runner.send(Command::NavigateRequested(runner.pane(), Location::ThisPc));
    let _ = runner.sleep(Duration::from_millis(1500));
    let after = log_text().matches(marker).count();
    let logged = after > before;
    result.measure(
        format!("콜백 패닉 기록 (Error 로그, {})", pass(logged)),
        format!("{}건", after.saturating_sub(before)),
    );
    // 패닉으로 잃은 완료 이벤트 때문에 상태는 이전 폴더에 머물러 있으므로, 다른 폴더 (하위 폴더) 로 이동해 본다.
    let next = runner.go_to(&dir.path().join("sub"), Duration::from_secs(20));
    let recovered = next.is_ok();
    result.measure(
        format!(
            "콜백 패닉 뒤 프로세스 유지 · 다음 이동 ({})",
            pass(recovered)
        ),
        match next {
            Ok(elapsed) => format!("이동 {}", ms(elapsed)),
            Err(error) => error.summary(),
        },
    );
    failures += usize::from(!logged) + usize::from(!recovered);

    // 4. (U2) 새 COM 콜백 · 연동 경계마다 의도적 패닉 1회 (NFR-08).
    let (inject_failures, inject_manual) = super::system::panic_injection(runner, &mut result);
    failures += inject_failures;
    if inject_manual > 0 {
        result.note(format!("확인 목록 (NFR-08): 불리지 않은 주입 지점 {inject_manual}개는 계기를 직접 만들어 확인 (트리: 처음 펼치는 폴더, 메뉴 알림: 기본 보기 우클릭, 셸 변경 알림: 보는 폴더의 하위 폴더 삭제)"));
    }

    // 5. (U3) 클립보드 변경 알림 · breadcrumb 드롭 대상 · Winder 화면 메뉴 경계 패닉 주입 (NFR-08, AC-08-4).
    let (u3_failures, u3_manual) = super::system::u3_panic_injection(runner, &mut result);
    failures += u3_failures;
    if u3_manual > 0 {
        result.note(format!("확인 목록 (NFR-08, U3): 불리지 않은 주입 지점 {u3_manual}개는 직접 확인 (드롭 대상: 탐색기에서 breadcrumb 구간 위로 끌기, 메뉴: 칼럼뷰 우클릭). 진행 알림 지점은 TV-06 (4)"));
    }
    // 6. (U4) 미리보기 오류 주입 Panic · ComError · Hang (NFR-08, AC-15-4, LC-46).
    let (u4_failures, u4_manual) =
        super::column::preview_faults(runner, probe.as_ref(), &mut result);
    failures += u4_failures;
    if u4_manual > 0 {
        result.note(format!("확인 목록 (NFR-08, U4): 미리보기 주입 {u4_manual}건은 직접 확인 (새 창에서 TV-03 다시 실행, .txt 처리기가 있는 PC)"));
    }
    result.note("확인 목록 (AC-08-4): 오류를 내는 타사 셸 확장이 있는 항목 우클릭 → 메뉴만 닫히고 Warn, 앱 유지");

    runner.go_home(&mut result);
    drop(probe);
    drop(dir);
    result.note("자동 확인: 이동 · 메뉴 만들기 · 콜백 패닉 격리. 메뉴는 검증 작업 스레드에서 소유 창 없이 만듦 (실제 우클릭은 UI 스레드, NFR-03 예외 구간)");
    result.note("확인 목록 (직접 조작): 트리 항목 클릭 · 키 입력 → 기본 보기 이동, 시작 직후 트리 자동 선택은 무시, 보기 이동 → 트리 선택 동기화 (BR-F-80 · 81)");
    result.note("확인 목록: 기본 보기 · 트리 우클릭 → 대기 커서 뒤 클래식 전체 메뉴 (하위 메뉴 · 타사 확장 항목) 표시 · 실행");
    result.note("확인 목록: 기본 보기 안 F2 (이름 바꾸기) · Del (휴지통) · Ctrl+C · Ctrl+V · Ctrl+Z (실행 취소) 가속키 동작 (시험 폴더에서)");
    result.outcome = verdict(failures, true);
    result
}

/// 메뉴 요약 1줄 + 기대 동사 포함 여부.
fn menu_check(runner: &Runner<'_>, dir: &Path) -> Result<(String, bool), String> {
    let location = runner.resolve(dir).map_err(|e| e.summary())?;
    let items = runner.items(&location).map_err(|e| e.summary())?;
    let file = items
        .iter()
        .find(|item| {
            file_system_path(item).is_some_and(|p| p.file_name().is_some_and(|n| n == "a.txt"))
        })
        .ok_or("열거 결과에 a.txt 없음")?;
    let (summary, elapsed) =
        probe::menu_summary(std::slice::from_ref(&file.id)).map_err(|e| e.summary())?;
    let has = |verb: &str| summary.verbs.iter().any(|v| v.eq_ignore_ascii_case(verb));
    let ok = summary.commands > 0 && has("delete") && has("copy") && has("properties");
    let verbs: Vec<&str> = summary.verbs.iter().map(String::as_str).take(24).collect();
    Ok((
        format!(
            "명령 {} · 하위 메뉴 {} · 만들기 {} · 동사: {}",
            summary.commands,
            summary.submenus,
            ms(elapsed),
            verbs.join(" ")
        ),
        ok,
    ))
}

/// TV-05: 칼럼뷰 열 1개 1천 · 1만 항목 (U4 계획 C19: U1 시험 패널 대신 실제 칼럼뷰, BR-C-58, BR-F-70 ~ 74,
/// NFR-02 · 03 · 15).
pub fn tv05(runner: &Runner<'_>) -> VerificationResult {
    let mut result = VerificationResult::new(TvId::Tv05);
    let probe = runner.probe(&mut result);
    let mut failures = 0;
    for count in [1_000, 10_000] {
        failures += super::column::column_case(runner, probe.as_ref(), count, &mut result);
        if runner.cancelled() {
            break;
        }
    }
    runner.go_home(&mut result);
    drop(probe);
    result.note("대상 = 실제 칼럼뷰 (보기 전환 Ctrl+Shift+9 와 같은 `SetViewMode(Column)`, 뿌리 = 시험 폴더, 열 0 = 1개 열). 스크롤 = 열 이동 명령 (`ColumnMove` PageDown · End · Home · ↓, 키 입력과 같은 명령, 시스템 입력 아님). 첫 전환의 그래픽 장치 준비 (작업 스레드 · UI 스레드 단계) 는 열기 구간에 들어가 판정에서 뺌. 열 아이콘은 열거 결과에 함께 와 아이콘 대기 확인은 없음 (U1 시험 패널 전용)");
    result.note("확인 목록: 검증 메뉴 '시험용 팔레트' 전환 → 툴바 · 배너 · 상태 표시줄 · 칼럼뷰 색이 모두 바뀌고 되돌리면 라이트 (AC-25-2)");
    result.note("확인 목록: 칼럼뷰에서 F2 → 한글 이름 입력 (조합 중 글자 표시 · 확정), Enter = 로그 기록, Esc = 취소 (BR-F-73)");
    result.note(
        "확인 목록: 행 아이콘 · 폴더 화살표 표시, 배율 다른 모니터로 옮겨도 흐림 없음 (NFR-15)",
    );
    result.outcome = verdict(failures, true);
    result
}

/// TV-07 (2) 이동 대기 구간 관찰 시간.
const OBSERVE_PENDING: Duration = Duration::from_secs(15);
/// TV-07 (3) 교체된 보기의 이전 이동이 끝나기를 기다리는 한도 (S6 실측 75 s 뒤 실패 이벤트).
const RETIRED_WAIT: Duration = Duration::from_secs(150);

/// TV-07 응답 없는 주소 (TEST-NET-1, RFC 5737: 라우팅되지 않음). 단계마다 다른 주소 (캐시된 실패 방지).
fn unreachable(host: u8) -> String {
    format!(r"\\192.0.2.{host}\winder-verify")
}

/// TV-07: 응답 없는 경로의 UI 스레드 차단 (BR-F-82 · 83, NFR-03 · 06).
pub fn tv07(runner: &Runner<'_>) -> VerificationResult {
    if runner.auto {
        return super::system::on_demand_only(
            TvId::Tv07,
            "응답 없는 네트워크 경로 연결 시도 (수 분, PC 가 버벅일 수 있음)",
        );
    }
    let mut result = VerificationResult::new(TvId::Tv07);
    let mut failures = 0;
    let probe = runner.probe(&mut result);
    let pane = runner.pane();
    // 같은 프로세스에서 다시 실행해도 캐시된 실패를 쓰지 않게 주소를 바꾼다 (단계마다 base + 0 ~ 8).
    let base = 20 + (std::process::id() % 20) as u8 * 10;

    // (1) 경로 해석 (주소 입력과 같은 흐름, 작업 스레드, BR-F-82).
    let path = unreachable(base);
    let mark = runner.span_start(probe.as_ref());
    let started = Instant::now();
    runner.send(Command::OpenPathRequested(pane, path.clone()));
    let began = runner.wait_for(Duration::from_secs(3), |s| s.resolving.is_some());
    let slow_shown = runner
        .wait_for(Duration::from_secs(2), |s| {
            s.resolving.as_ref().is_some_and(|(_, slow)| *slow)
        })
        .is_some();
    let ended = runner.wait_for(Duration::from_secs(150), |s| s.resolving.is_none());
    let resolve_took = ended.as_ref().map(|_| started.elapsed());
    let span = runner.span_end(mark, probe.as_ref());
    result.measure(
        format!("(1) 경로 해석 {path}: 결과 · 걸린 시간"),
        match (&began, &ended) {
            (None, _) => "해석 시작을 보지 못함".to_owned(),
            (_, None) => "150초 안에 끝나지 않음".to_owned(),
            (_, Some(s)) => format!(
                "{} 뒤 끝 (위치 {})",
                ms(started.elapsed()),
                s.location
                    .as_ref()
                    .map(|l| l.display_name().to_owned())
                    .unwrap_or_default()
            ),
        },
    );
    result.measure(
        "(1) 300ms 대기 표시 (BR-F-35 · 82)",
        if slow_shown {
            "표시됨"
        } else {
            "보지 못함"
        },
    );
    result.measure(
        format!("(1) 해석 중 UI 응답 (NFR-03, {})", pass(span.ok())),
        span.describe(),
    );
    failures += usize::from(!span.ok()) + usize::from(ended.is_none());

    // (2) 기본 보기 이동 (검사하지 않은 PIDL → 비동기 이동, BR-F-83): 이동 대기 구간의 UI 응답 · 대기 띠.
    // 이동이 저절로 끝나는 시간 (S6 75 s) 은 판정 기준이 아니다 (TV-07 첫 실행은 150 s 안에 끝나지 않음).
    let dead = runner.send_dead_navigation(pane, &unreachable(base + 1));
    let started = match dead {
        Ok(started) => Some(started),
        Err(error) => {
            result.measure("(2) 기본 보기 이동", error);
            failures += 1;
            None
        }
    };
    if started.is_some() {
        let mark = runner.span_start(probe.as_ref());
        let strip = runner
            .wait_for(Duration::from_secs(2), |s| s.wait_strip || !s.navigating)
            .is_some_and(|s| s.wait_strip);
        runner.sleep(OBSERVE_PENDING);
        let span = runner.span_end(mark, probe.as_ref());
        let still = runner.snapshot().navigating;
        result.measure(
            format!(
                "(2) 기본 보기 이동 {}: 이동 대기 구간",
                unreachable(base + 1)
            ),
            if still {
                format!(
                    "{} 동안 대기 중 (저절로 끝나기를 기다리지 않고 (3) 에서 취소)",
                    ms(OBSERVE_PENDING)
                )
            } else {
                "관찰 구간 안에 끝남".to_owned()
            },
        );
        result.measure(
            format!("(2) 300ms 대기 띠 (BR-F-83, {})", pass(strip)),
            if strip { "표시됨" } else { "보지 못함" },
        );
        result.measure(
            format!("(2) 이동 대기 중 UI 응답 (NFR-03, {})", pass(span.ok())),
            span.describe(),
        );
        failures += usize::from(!span.ok()) + usize::from(!strip);
    }

    // (3) 대기 중 다른 폴더로 이동 = 취소 (BR-F-83). 보기가 새 이동을 거절 (ERROR_BUSY) 하면 새 보기로 바꿔
    // 이동하고, 교체된 보기는 이전 이동이 끝나면 없앤다.
    let mut dead_started = started;
    if !runner.snapshot().navigating {
        dead_started = runner
            .send_dead_navigation(pane, &unreachable(base + 3))
            .ok();
    }
    match (TempDir::new("tv07"), dead_started) {
        (Ok(dir), Some(dead_started)) => {
            let target = runner.resolve(dir.path());
            match target {
                Ok(target) => {
                    let mark = runner.span_start(probe.as_ref());
                    let arrived = runner.navigate(target, Duration::from_secs(15));
                    let strip_gone = runner
                        .wait_for(Duration::from_secs(1), |s| !s.wait_strip)
                        .is_some();
                    let span = runner.span_end(mark, probe.as_ref());
                    let ok = arrived.is_ok() && strip_gone;
                    result.measure(
                        format!(
                            "(3) 대기 중 다른 폴더로 이동 = 취소 (BR-F-83, {})",
                            pass(ok)
                        ),
                        match &arrived {
                            Ok(elapsed) => format!(
                                "{} 뒤 도착 · 대기 띠 {}",
                                ms(*elapsed),
                                if strip_gone { "사라짐" } else { "남음" }
                            ),
                            Err(error) => error.summary(),
                        },
                    );
                    let hung = !span.response.longest_stall.is_zero() || span.response.hung;
                    result.measure(
                        format!(
                            "(3) 취소 중 UI 응답 (응답 없음 {}, 50ms 초과는 기록: 새 보기 만들기 포함)",
                            pass(!hung)
                        ),
                        span.describe(),
                    );
                    failures += usize::from(!ok) + usize::from(hung);

                    // 교체된 보기: 이전 이동이 끝나면 (실패 이벤트) 해제. 걸린 시간은 S6 (75 s) 비교용 기록.
                    let mark = runner.span_start(probe.as_ref());
                    let released = runner.wait_for(RETIRED_WAIT, |s| s.retired_browsers == 0);
                    let span = runner.span_end(mark, probe.as_ref());
                    result.measure(
                        "(3) 교체된 보기 해제 (이전 이동 끝 → 없앰, 기록)",
                        match released {
                            Some(_) => {
                                format!("이동 시작부터 {} 뒤 해제", ms(dead_started.elapsed()))
                            }
                            None => format!(
                                "{} 안에 이전 이동이 끝나지 않음 (창을 닫을 때 정리)",
                                ms(RETIRED_WAIT)
                            ),
                        },
                    );
                    result.measure(
                        format!(
                            "(3) 해제 기다리는 동안 UI 응답 (NFR-03, {})",
                            pass(span.ok())
                        ),
                        span.describe(),
                    );
                    failures += usize::from(!span.ok());
                }
                Err(error) => {
                    result.measure("(3) 취소 대상 폴더 해석", error.summary());
                    failures += 1;
                }
            }
            runner.go_home(&mut result);
            drop(dir);
        }
        (Err(error), _) => {
            result.measure("(3) 취소 대상 임시 폴더", format!("만들지 못함: {error}"));
            failures += 1;
            runner.go_home(&mut result);
        }
        (_, None) => {
            result.measure(
                "(3) 대기 중 다른 폴더로 이동",
                "응답 없는 경로 이동을 시작하지 못함",
            );
            failures += 1;
            runner.go_home(&mut result);
        }
    }

    // (4) 메뉴 만들기 (이 작업 스레드, 참고).
    let path = unreachable(base + 2);
    match probe::simple_item_id(&path).and_then(|id| probe::menu_summary(&[id])) {
        Ok((summary, elapsed)) => result.measure(
            format!("(4) 메뉴 만들기 {path} (작업 스레드, 참고)"),
            format!("{} (명령 {})", ms(elapsed), summary.commands),
        ),
        Err(error) => result.measure(
            format!("(4) 메뉴 만들기 {path} (작업 스레드, 참고)"),
            format!("실패: {}", error.summary()),
        ),
    }

    // (5) (U2) 경로 해석 중 기본 보기 안 이동 = 해석 취소 · 늦은 결과 폐기 (BR-N-45, U1 core 미결 2 회귀).
    failures +=
        resolve_then_view_navigation(runner, &unreachable(base + 4), resolve_took, &mut result);
    // (6) (U2) 다른 폴더로 이동 4회 → 4번째 강제 해제 시간 · 보기당 메모리 (BR-N-47, LC-17, NFR-04 (2)).
    failures += retire_moves(runner, probe.as_ref(), base, &mut result);
    runner.go_home(&mut result);
    // (7) (U3) 응답 없는 주소로 Winder 복사 중 같은 창 이동 · 다른 조작 · 새 창 (NFR-06 · 07).
    failures +=
        super::system::stuck_copy(runner, probe.as_ref(), &unreachable(base + 9), &mut result);
    // (8) (U4) 응답 없는 폴더를 칼럼뷰 열로 엶 → 그 열만 대기 · 다른 동작 · 다른 열 지연 없음 · 중지 (NFR-06).
    failures += super::column::unresponsive_column(
        runner,
        probe.as_ref(),
        &unreachable(230 + (std::process::id() % 20) as u8),
        &mut result,
    );

    drop(probe);
    result.note("응답 없는 서버 = TEST-NET-1 (192.0.2.x, 라우팅되지 않는 문서용 주소). 끊긴 매핑 드라이브는 이 PC 에 있을 때만 수동 확인");
    result.note("UI 응답 = 주 창 메시지 처리 시간 감시 (50ms 초과 수) + 다른 스레드의 WM_NULL 확인 (250ms 제한, 50ms 간격, 근사)");
    result.note("확인 목록: (3) 폴더 트리에 응답 없는 경로가 보일 때 펼치기 중 창 이동 · 메뉴 조작 가능 (S6 실측 UI 정지 0 ms)");
    result.note("확인 목록: (4) 응답 없는 경로 항목 우클릭 = 대기 커서, '응답 없음' 상태 없음 (NFR-03 예외, S6 실측 0.46 s)");
    result.note("(3) 자동 확인은 이동 요청 명령으로 함. 확인 목록: 대기 중 폴더 트리에서 다른 폴더를 클릭해도 취소되고 대기 띠가 사라짐 (BR-F-83)");
    result.note("(5) 기본 보기 안 이동 = 기본 보기 항목 창에 Home → Enter 게시 (사용자가 키로 하위 폴더를 여는 것과 같은 창 메시지, 시스템 입력 아님). 늦은 결과 = 해석이 원래 끝났을 시간 ((1) 걸린 시간 + 5 s, 상한 150 s) 까지 위치 · 배너 · 해석 상태가 그대로인지");
    result.note("(7) 막힌 복사 = 응답 없는 주소 폴더로 Winder 복사 (조작 스레드 1개가 SMB 연결을 기다림, Windows 오류 대화상자가 뜰 수 있음). 확인 목록 (NFR-07): 창을 닫아 숨김 프로세스가 남은 동안 실행 단축키 · Ctrl+N 새 창 2개 정상 동작, 숨김 프로세스 강제 종료 시 다른 창 유지 (`tools/measure-ops.ps1 -Scenario closewait` 가 숨김 → 종료 시간을 잼)");
    result.note("(8) (U4) 칼럼뷰 열 = 응답 없는 주소로 `NavigateRequested` (뿌리 밖 = 새 뿌리 열 0), 다른 동작 = 오른쪽 패널 켜고 끄기, 다른 열 = 로컬 시험 폴더로 이동 → 열 0 · 하위 열 (막힌 열거 작업은 교체, BR-F-39), 중지 = `StopLoading` → 열 `Stopped`. 주소는 192.0.2.230 ~ 249 (다른 단계와 겹치지 않음)");
    result.note("(6) 강제 해제 시간 = UI 스레드 Warn 로그 '교체된 기본 보기 강제 해제' 의 단계별 시간 (QPC). 1회 > 50ms 이면 결정 지점 (FD Q12-B 전환은 사용자 승인 필요, 설계는 바꾸지 않음). 남은 교체 보기는 이전 이동이 끝나거나 창을 닫을 때 정리");
    result.outcome = verdict(failures, true);
    result
}

/// (5) 늦은 결과를 기다리는 한도 상한.
const LATE_RESULT_CAP: Duration = Duration::from_secs(150);

/// 도착한 위치가 `target` 과 같은 폴더인지 (요약 기준).
fn at(snapshot: &winder_ui::UiSnapshot, target: &Location) -> bool {
    snapshot
        .location
        .as_ref()
        .is_some_and(|l| same_folder(l, target))
}

/// TV-07 (5): 응답 없는 주소 해석 중 기본 보기 안에서 하위 폴더를 열면 해석이 취소되고 (대기 띠 사라짐),
/// 해석이 원래 끝났을 시간까지 늦은 결과가 위치 · 배너를 바꾸지 않는다 (BR-N-45, U1 core 미결 2). 반환 = 실패 수.
fn resolve_then_view_navigation(
    runner: &Runner<'_>,
    path: &str,
    resolve_took: Option<Duration>,
    result: &mut VerificationResult,
) -> usize {
    let dir = match TempDir::new("tv07-bn45") {
        Ok(dir) => dir,
        Err(error) => {
            result.measure("(5) 시험 폴더", format!("만들지 못함: {error}"));
            return 1;
        }
    };
    let _ = std::fs::create_dir(dir.path().join("sub"));
    let sub = match runner.resolve(&dir.path().join("sub")) {
        Ok(sub) => sub,
        Err(error) => {
            result.measure("(5) 시험 하위 폴더 해석", error.summary());
            return 1;
        }
    };
    if let Err(error) = runner.go_to(dir.path(), Duration::from_secs(20)) {
        result.measure("(5) 시험 폴더로 이동", error.summary());
        return 1;
    }
    let pane = runner.pane();
    let notices_before = runner.snapshot().notices;
    let started = Instant::now();
    runner.send(Command::OpenPathRequested(pane, path.to_owned()));
    if runner
        .wait_for(Duration::from_secs(3), |s| s.resolving.is_some())
        .is_none()
    {
        result.measure(format!("(5) 경로 해석 {path}"), "해석 시작을 보지 못함");
        runner.go_home(result);
        return 1;
    }
    let mut failures = 0;
    let opened = super::system::open_first_item(runner);
    let moved = Instant::now();
    let cancelled = runner.wait_for(Duration::from_secs(10), |s| {
        s.resolving.is_none() && !s.navigating && at(s, &sub)
    });
    let strip_gone = runner
        .wait_for(Duration::from_secs(1), |s| !s.wait_strip)
        .is_some();
    let ok = opened.is_ok() && cancelled.is_some() && strip_gone;
    result.measure(
        format!(
            "(5) 해석 중 기본 보기 안 이동 = 해석 취소 (BR-N-45, U1 core 미결 2, {})",
            pass(ok)
        ),
        match (&opened, &cancelled) {
            (Err(text), _) => format!("기본 보기 안 이동 계기 실패: {text}"),
            (Ok(()), None) => {
                let s = runner.snapshot();
                format!(
                    "10초 안에 하위 폴더 도착 · 해석 끝을 보지 못함 (해석 중 {}, 이동 중 {}, 위치 {})",
                    s.resolving.is_some(),
                    s.navigating,
                    s.location
                        .as_ref()
                        .map(|l| l.display_name().to_owned())
                        .unwrap_or_default()
                )
            }
            (Ok(()), Some(_)) => format!(
                "Home → Enter 뒤 {} 에 하위 폴더 도착 · 해석 끝 (취소) · 대기 띠 {}",
                ms(moved.elapsed()),
                if strip_gone { "사라짐" } else { "남음" }
            ),
        },
    );
    failures += usize::from(!ok);

    if ok {
        // 늦은 결과 폐기: 해석이 원래 끝났을 시간까지 위치 · 배너 · 해석 상태가 그대로.
        let late = resolve_took
            .map_or(Duration::from_secs(60), |d| d + Duration::from_secs(5))
            .min(LATE_RESULT_CAP);
        let remaining = late.saturating_sub(started.elapsed());
        let deviated = runner.wait_for(remaining, |s| {
            !at(s, &sub)
                || s.resolving.is_some()
                || s.notices.iter().any(|n| !notices_before.contains(n))
        });
        let stayed = deviated.is_none() && !runner.cancelled();
        result.measure(
            format!(
                "(5) 늦은 해석 결과 폐기 (위치 · 배너 변화 없음, {})",
                pass(stayed)
            ),
            match deviated {
                None => format!("해석 시작부터 {} 동안 변화 없음", ms(started.elapsed())),
                Some(s) => format!(
                    "{} 에 변화: 위치 {}, 해석 중 {}, 새 배너 {:?}",
                    ms(started.elapsed()),
                    s.location
                        .as_ref()
                        .map(|l| l.display_name().to_owned())
                        .unwrap_or_default(),
                    s.resolving.is_some(),
                    s.notices
                        .iter()
                        .filter(|n| !notices_before.contains(n))
                        .collect::<Vec<_>>()
                ),
            },
        );
        failures += usize::from(!stayed);
    }
    runner.go_home(result);
    drop(dir);
    failures
}

/// (6) 다른 폴더로 이동 횟수 (교체 보기가 상한 3 을 넘는 4번째에서 강제 해제, BR-N-47).
const RETIRE_MOVES: usize = 4;
/// 강제 해제 1회 UI 스레드 시간 기준 (결정 지점, NFR-04 교체 보기 해제).
const RELEASE_LIMIT_MS: f64 = 50.0;
/// 교체 보기 3개 상태 개인 작업 집합 (NFR-04 (2)).
const RETIRED_MEMORY_LIMIT_MB: f64 = 100.0;
/// 강제 해제 로그 줄 (winder-ui `release_retired`).
const FORCED_RELEASE: &str = "교체된 기본 보기 강제 해제";

/// 강제 해제 단계별 시간 (ms).
#[derive(Debug, Clone, Copy, PartialEq)]
struct ReleaseTimes {
    unadvise: f64,
    destroy: f64,
    release: f64,
    total: f64,
}

/// 줄에서 `label` 바로 뒤 `<숫자> ms` 의 숫자.
fn ms_after(line: &str, label: &str) -> Option<f64> {
    let start = line.find(label)? + label.len();
    let rest = &line[start..];
    rest[..rest.find(" ms")?].trim().parse().ok()
}

/// 강제 해제 Warn 줄 → 단계별 시간.
fn release_times(line: &str) -> Option<ReleaseTimes> {
    Some(ReleaseTimes {
        unadvise: ms_after(line, "수신 해제 ")?,
        destroy: ms_after(line, "파괴 ")?,
        release: ms_after(line, "참조 해제 ")?,
        total: ms_after(line, "합계 ")?,
    })
}

fn mb(value: Option<f64>) -> String {
    value.map_or_else(|| "?".to_owned(), |v| format!("{v:.1} MB"))
}

/// TV-07 (6): 응답 없는 주소로 이동 → 다른 폴더로 이동을 4회 (매번 교체 보기 +1) → 상한 초과 강제 해제의 UI
/// 스레드 시간 · 응답, 교체 보기 1개당 메모리, 교체 보기 3개 상태 메모리 (BR-N-47, LC-17, NFR-04 (2)). 반환 = 실패 수.
fn retire_moves(
    runner: &Runner<'_>,
    probe: Option<&ResponsivenessProbe>,
    base: u8,
    result: &mut VerificationResult,
) -> usize {
    let dir = match TempDir::new("tv07-moves") {
        Ok(dir) => dir,
        Err(error) => {
            result.measure("(6) 시험 폴더", format!("만들지 못함: {error}"));
            return 1;
        }
    };
    let mut targets = Vec::new();
    for n in 1..=RETIRE_MOVES {
        let path = dir.path().join(format!("m{n}"));
        let _ = std::fs::create_dir(&path);
        match runner.resolve(&path) {
            Ok(target) => targets.push(target),
            Err(error) => {
                result.measure(format!("(6) 시험 폴더 m{n} 해석"), error.summary());
                return 1;
            }
        }
    }
    let pane = runner.pane();
    let forced_before = own_log_lines(&log_text())
        .filter(|l| l.contains(FORCED_RELEASE))
        .count();
    let start = runner.snapshot().retired_browsers;
    result.measure(
        "(6) 시작 상태",
        format!("교체 보기 {start}개, 개인 작업 집합 {}", mb(memory_mb())),
    );
    let mut failures = 0;
    let mut increments: Vec<f64> = Vec::new();
    let mut at_cap: Option<f64> = None;
    for (index, target) in targets.into_iter().enumerate() {
        let n = index + 1;
        if runner.cancelled() {
            break;
        }
        let before_memory = memory_mb();
        let before = runner.snapshot().retired_browsers;
        let host = base + 4 + n as u8;
        if let Err(error) = runner.send_dead_navigation(pane, &unreachable(host)) {
            result.measure(format!("(6) {n}번째: 응답 없는 주소 이동"), error);
            failures += 1;
            break;
        }
        let mark = runner.span_start(probe);
        let arrived = runner.navigate(target, Duration::from_secs(15));
        // 교체 → 상한 확인 메시지 (WM_APP_RETIRE, 메시지 1회에 1개) 처리까지.
        let expected = (before + 1).min(RETIRED_BROWSER_CAP);
        let settled = runner
            .wait_for(Duration::from_secs(3), |s| s.retired_browsers == expected)
            .is_some();
        let _ = runner.sleep(Duration::from_millis(300));
        let span = runner.span_end(mark, probe);
        let after_memory = memory_mb();
        let after = runner.snapshot().retired_browsers;
        if after > before
            && let (Some(a), Some(b)) = (after_memory, before_memory)
        {
            increments.push(a - b);
        }
        if after >= RETIRED_BROWSER_CAP && at_cap.is_none() {
            at_cap = after_memory;
        }
        let hung = !span.response.longest_stall.is_zero() || span.response.hung;
        let ok = arrived.is_ok() && settled && !hung;
        result.measure(
            format!(
                "(6) {n}번째 이동 {} → m{n} ({}, 응답 없음 판정 · 50ms 초과는 기록)",
                unreachable(host),
                pass(ok)
            ),
            format!(
                "{} · 교체 보기 {before} → {after}개 · 개인 작업 집합 {} → {} · UI: {}",
                match &arrived {
                    Ok(elapsed) => format!("도착 {}", ms(*elapsed)),
                    Err(error) => error.summary(),
                },
                mb(before_memory),
                mb(after_memory),
                span.describe()
            ),
        );
        failures += usize::from(!ok);
    }

    // 강제 해제 시간 (UI 스레드 Warn 줄).
    let log = log_text();
    let forced: Vec<&str> = own_log_lines(&log)
        .filter(|l| l.contains(FORCED_RELEASE))
        .skip(forced_before)
        .collect();
    if forced.is_empty() {
        result.measure(
            "(6) 강제 해제 (BR-N-47, 실패)",
            "일어나지 않음 (교체 보기가 상한을 넘지 않음: 이전 이동이 먼저 끝났을 수 있음)",
        );
        failures += 1;
    }
    let mut over = false;
    for (k, line) in forced.iter().enumerate() {
        match release_times(line) {
            Some(t) => {
                let ok = t.total <= RELEASE_LIMIT_MS;
                over |= !ok;
                result.measure(
                    format!(
                        "(6) 강제 해제 {} UI 스레드 시간 (해제 1회 ≤ 50ms, {})",
                        k + 1,
                        pass(ok)
                    ),
                    format!(
                        "합계 {:.1} ms (수신 해제 {:.1} · 파괴 {:.1} · 참조 해제 {:.1})",
                        t.total, t.unadvise, t.destroy, t.release
                    ),
                );
            }
            None => {
                result.measure(
                    format!("(6) 강제 해제 {}", k + 1),
                    format!("시간을 읽지 못함: {line}"),
                );
                failures += 1;
            }
        }
    }
    if over {
        failures += 1;
        result.note("결정 지점 (계획 N25 · BR-N-47): 강제 해제 1회 > 50ms. FD Q12-B (상한 없음 + 3개 초과 배너) 로 바꾸려면 사용자 승인 · BR-N-47 · 계획 수정이 필요함. 이 검증은 설계를 바꾸지 않음");
    }
    if !increments.is_empty() {
        let mean = increments.iter().sum::<f64>() / increments.len() as f64;
        result.measure(
            "(6) 교체 보기 1개당 개인 작업 집합 증가 (기록, 교체 보기가 늘어난 이동만)",
            format!(
                "평균 {mean:.1} MB ({})",
                increments
                    .iter()
                    .map(|v| format!("{v:.1}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
    }
    match at_cap {
        Some(value) => {
            let ok = value <= RETIRED_MEMORY_LIMIT_MB;
            result.measure(
                format!(
                    "(6) 교체 보기 {RETIRED_BROWSER_CAP}개 상태 개인 작업 집합 (NFR-04 (2) ≤ 100MB, 빌드 {}, {})",
                    crate::measure::profile(),
                    pass(ok)
                ),
                format!("{value:.1} MB"),
            );
            failures += usize::from(!ok);
        }
        None => result.measure(
            format!("(6) 교체 보기 {RETIRED_BROWSER_CAP}개 상태 개인 작업 집합"),
            "그 상태를 보지 못함",
        ),
    }
    runner.go_home(result);
    drop(dir);
    failures
}

#[cfg(test)]
mod tests {
    use super::*;

    /// winder-ui `release_retired` 의 강제 해제 Warn 줄 형식에서 단계별 시간을 읽는다.
    #[test]
    fn forced_release_line_times_are_parsed() {
        let line = "2026-12-08T03:38:14.444Z WARN pid=1 tid=2 [app.rs:1] 교체된 기본 보기 강제 해제 (상한 3개 초과): pane 0 보기 2 (수신 해제 0.4 ms, 파괴 12.5 ms, 참조 해제 3.0 ms, 합계 15.9 ms), 남은 교체 보기 3개, 개인 작업 집합 61.2 MB";
        assert!(line.contains(FORCED_RELEASE));
        assert_eq!(
            release_times(line),
            Some(ReleaseTimes {
                unadvise: 0.4,
                destroy: 12.5,
                release: 3.0,
                total: 15.9,
            })
        );
        assert_eq!(release_times("합계 x ms"), None);
    }
}
