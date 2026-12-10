//! S4 / TV-04: startup timing (design order vs deferred creation, 10 runs each) and memory (one pane
//! after 60 s idle, four views at once). Every `--measure` run appends one line to
//! results/s4-runs.csv; `--s4-summary <tag>` turns one batch into a results.md section.

use std::fs::{self, OpenOptions};
use std::io::Write as _;

use crate::checks::Timings;
use crate::record::{self, Section, verdict};
use crate::sys;

const CSV: &str = "s4-runs.csv";
const HEADER: &str = "utc,tag,profile,mode,order,views,items,main_ms,window_ms,hosts_ms,first_frame_ms,full_frame_ms,nav_complete_ms,ready_ms,ready_window_ms,content_frame_ms,pws_mb,private_mb";

/// NFR-01: first frame median <= 300 ms (design order). NFR-04: one pane PrivateWorkingSetSize <= 100 MB.
const FIRST_FRAME_LIMIT_MS: f64 = 300.0;
const PWS_LIMIT_MB: f64 = 100.0;

fn order_name(deferred: bool) -> &'static str {
    if deferred { "deferred" } else { "eager" }
}

/// One measurement line. Returns false when the line could not be written or ready was never reached.
pub fn append_row(tag: &str, mode: &str, deferred: bool, t: &Timings, views: usize, items: i32) -> bool {
    let ms = |at: u64| if at == 0 { String::new() } else { format!("{:.1}", sys::ms_between(t.created, at)) };
    let window = if t.ready != 0 && t.last_not_ready != 0 {
        format!("{:.2}", sys::ms_between(t.last_not_ready, t.ready))
    } else {
        String::new()
    };
    let (pws, private) = sys::private_memory();
    let line = [
        record::utc_now(),
        tag.replace(',', "_"),
        record::profile().to_string(),
        mode.to_string(),
        order_name(deferred).to_string(),
        views.to_string(),
        items.to_string(),
        ms(t.main),
        ms(t.window),
        ms(t.hosts),
        ms(t.first_frame),
        ms(t.full_frame),
        ms(t.nav_complete),
        ms(t.ready),
        window,
        ms(t.content_frame),
        format!("{:.1}", sys::mb(pws)),
        format!("{:.1}", sys::mb(private)),
    ]
    .join(",");
    let path = record::artifacts_dir().join(CSV);
    let new = !path.exists();
    let written = OpenOptions::new().create(true).append(true).open(&path).and_then(|mut f| {
        if new {
            writeln!(f, "{HEADER}")?;
        }
        writeln!(f, "{line}")
    });
    record::log(format_args!("s4 {mode} {} -> {line}", order_name(deferred)));
    written.is_ok() && t.ready != 0
}

struct Stats {
    n: usize,
    median: f64,
    min: f64,
    max: f64,
}

fn stats(mut v: Vec<f64>) -> Option<Stats> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    let median = if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 };
    Some(Stats { n, median, min: v[0], max: v[n - 1] })
}

fn show(s: &Stats, unit: &str) -> String {
    format!("중앙값 {:.1} {unit} (최소 {:.1}, 최대 {:.1}, n={})", s.median, s.min, s.max, s.n)
}

fn group_label(mode: &str, order: &str) -> String {
    match (mode, order) {
        ("startup", "eager") => "시작 · 설계 순서 (보기 · 트리 생성 후 첫 프레임)".into(),
        ("startup", "deferred") => "시작 · 지연 생성 (첫 프레임 후 보기 · 트리)".into(),
        ("idle60", _) => "보기 1개 · 60초 유휴".into(),
        ("quad", _) => "보기 4개 동시 (2 x 2, 트리 없음)".into(),
        _ => format!("{mode} · {order}"),
    }
}

/// results.md section for one batch.
pub fn summary(tag: &str) -> Section {
    let mut sec = Section::new(format!("S4 TV-04 시작 시간 · 메모리 (묶음 {tag})"));
    let text = fs::read_to_string(record::artifacts_dir().join(CSV)).unwrap_or_default();
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap_or("").split(',').collect();
    let col = |name: &str| header.iter().position(|h| *h == name);
    let rows: Vec<Vec<&str>> = lines
        .map(|l| l.split(',').collect::<Vec<_>>())
        .filter(|r| col("tag").and_then(|i| r.get(i)).is_some_and(|t| *t == tag))
        .collect();
    if rows.is_empty() {
        sec.row("측정 행", format!("묶음 {tag} 없음"), verdict::FAIL);
        return sec;
    }
    let field = |r: &Vec<&str>, name: &str| col(name).and_then(|i| r.get(i).copied()).unwrap_or("").to_string();
    let mut groups: Vec<(String, String)> = Vec::new();
    for r in &rows {
        let key = (field(r, "mode"), field(r, "order"));
        if !groups.contains(&key) {
            groups.push(key);
        }
    }
    for (mode, order) in &groups {
        let g: Vec<&Vec<&str>> = rows.iter().filter(|r| field(r, "mode") == *mode && field(r, "order") == *order).collect();
        let values = |name: &str| -> Vec<f64> { g.iter().filter_map(|r| field(r, name).parse::<f64>().ok()).collect() };
        let label = group_label(mode, order);
        let profile = g.first().map(|r| field(r, "profile")).unwrap_or_default();
        sec.row(format!("[{label}] 측정 횟수 ({profile})"), g.len(), verdict::OBSERVED);
        if mode == "startup" {
            let metrics: [(&str, &str); 7] = [
                ("first_frame_ms", "첫 프레임 (NFR-01 정의)"),
                ("full_frame_ms", "창 전체 첫 그리기 (참고)"),
                ("nav_complete_ms", "탐색 완료 이벤트"),
                ("ready_ms", "항목 처음 확인 (ready)"),
                ("content_frame_ms", "항목 그리기 끝"),
                ("ready_window_ms", "ready 감지 구간 폭"),
                ("pws_mb", "시작 직후 PrivateWorkingSetSize"),
            ];
            for (name, what) in metrics {
                let unit = if name.ends_with("_mb") { "MB" } else { "ms" };
                match stats(values(name)) {
                    Some(s) => {
                        let v = if name == "first_frame_ms" {
                            if s.median <= FIRST_FRAME_LIMIT_MS { verdict::PASS } else { verdict::FAIL }
                        } else {
                            verdict::OBSERVED
                        };
                        sec.row(format!("[{label}] {what}"), show(&s, unit), v);
                    }
                    None => sec.row(format!("[{label}] {what}"), "값 없음", verdict::OBSERVED),
                }
            }
        } else {
            for (name, what) in [("pws_mb", "PrivateWorkingSetSize"), ("private_mb", "PrivateUsage (커밋)")] {
                match stats(values(name)) {
                    Some(s) => {
                        let v = if mode == "idle60" && name == "pws_mb" {
                            if s.median <= PWS_LIMIT_MB { verdict::PASS } else { verdict::FAIL }
                        } else {
                            verdict::OBSERVED
                        };
                        sec.row(format!("[{label}] {what}"), show(&s, "MB"), v);
                    }
                    None => sec.row(format!("[{label}] {what}"), "값 없음", verdict::OBSERVED),
                }
            }
        }
    }
    sec.note("판정: 첫 프레임 중앙값 300 ms 이하 (NFR-01), 보기 1개 60초 유휴 PrivateWorkingSetSize 100 MB 이하 (NFR-04). 나머지는 관찰");
    sec.note("매회 새 프로세스로 시작 (release). OS 파일 캐시는 따뜻한 상태라 재부팅 직후의 완전한 콜드 스타트 값은 아님. 설계 순서와 지연 생성은 번갈아 실행");
    sec.note("창 전체 첫 그리기 · 항목 그리기 끝 = 이 스레드에 그릴 창이 남지 않은 첫 시점 (GDI 그리기 완료, 화면 합성은 다음 프레임 안). 강제로 그리지 않고 관찰만 함");
    sec.note(format!("원본: results/{CSV} (git 제외)"));
    sec
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_odd_even_and_empty() {
        let s = stats(vec![3.0, 1.0, 2.0]).unwrap();
        assert_eq!((s.median, s.min, s.max, s.n), (2.0, 1.0, 3.0, 3));
        let s = stats(vec![4.0, 1.0, 3.0, 2.0]).unwrap();
        assert_eq!(s.median, 2.5);
        assert!(stats(Vec::new()).is_none());
    }
}
