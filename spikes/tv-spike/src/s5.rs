//! S5 / TV-06: recycle and restore through IFileOperation, and how the default view's Ctrl+Z (the
//! shell's undo) relates to operations Winder performs itself (FOFX_ADDUNDORECORD off / on).
//! Runs inside the spike window (`--auto s5`), on files in a temp folder only. Anything that ends
//! up in the Recycle Bin and is not restored by a test is deleted permanently at the end.
//!
//! Rename / delete + Ctrl+Z inside the default view itself were verified in S3 (TV-03 rows).

use std::fs;
use std::path::Path;
use std::time::Instant;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::IShellItem;

use crate::record::{Section, verdict};
use crate::s3::{files_in, ms_since, press, shown};
use crate::win::{self, Handles};
use crate::{fileop, host};

/// What Winder would use for a user delete.
const PLAIN: fileop::UndoFlags = fileop::UndoFlags { allow_undo: true, add_record: false };

fn pass_if(ok: bool) -> &'static str {
    if ok { verdict::PASS } else { verdict::FAIL }
}

fn item(path: &Path) -> Option<IShellItem> {
    host::item_from_path(&path.display().to_string()).ok()
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|_| "(없음)".into())
}

/// Recycles one file; returns its Recycle Bin item PIDL bytes when PostDeleteItem reported one.
fn recycle_one(hwnd: HWND, path: &Path, undo: fileop::UndoFlags) -> std::result::Result<Vec<u8>, String> {
    let it = item(path).ok_or("항목 만들기 실패")?;
    let deleted = fileop::recycle(hwnd, &[it], undo).map_err(|e| e.to_string())?;
    match deleted.as_slice() {
        [d] if d.hr.is_ok() => d.bin_pidl.clone().ok_or_else(|| "휴지통 항목 없음 (영구 삭제됨)".to_string()),
        [d] => Err(format!("PostDeleteItem hr={:?}", d.hr)),
        other => Err(format!("PostDeleteItem {}회", other.len())),
    }
}

/// Restores through the Recycle Bin item ("undelete" verb) and waits until the file is back.
/// Ok(how it was invoked), Err(reason).
fn restore_and_wait(hwnd: HWND, bin: &[u8], path: &Path) -> std::result::Result<String, String> {
    // PostDeleteItem gives the physical $R file; "Restore" lives on the Recycle Bin namespace entry.
    let physical = fileop::item_from_pidl(bin).map_err(|e| format!("휴지통 항목 다시 만들기 실패: {e}"))?;
    let r_path = fileop::fs_path(&physical).ok_or("휴지통 데이터 파일 경로 없음")?;
    let item = fileop::find_bin_entry(&r_path).ok_or_else(|| format!("휴지통 목록에 {} 없음", tail(&r_path)))?;
    let how = fileop::restore_by_verb(hwnd, &item).map_err(|e| format!("undelete 실행 실패: {e}"))?;
    if win::pump_until(8_000, || path.exists()) {
        Ok(how.to_string())
    } else {
        Err(format!("undelete 실행 ({how}) 뒤 8초 안에 파일이 돌아오지 않음"))
    }
}

/// Last path component ($Rxxxxxx.ext): the $Recycle.Bin folder carries the user SID.
fn tail(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Restore by moving the Recycle Bin item back into the folder of `path` under its file name.
fn move_back_and_wait(hwnd: HWND, bin: &[u8], path: &Path) -> std::result::Result<(), String> {
    let bin_item = fileop::item_from_pidl(bin).map_err(|e| format!("휴지통 항목 다시 만들기 실패: {e}"))?;
    let folder = path.parent().and_then(item).ok_or("폴더 항목 없음")?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    fileop::restore_by_move(hwnd, &bin_item, &folder, &name).map_err(|e| format!("MoveItem 실패: {e}"))?;
    if win::pump_until(8_000, || path.exists()) { Ok(()) } else { Err("이동 뒤 파일 없음".into()) }
}

fn ctrl_z_in_view(h: &Handles) -> bool {
    let Some(eb) = &h.eb else {
        return false;
    };
    host::focus_view(eb);
    win::pump_for(150);
    press(b'Z' as u16, true)
}

pub fn run(hwnd: HWND) -> Section {
    let mut sec = Section::new("S5 TV-06 휴지통 삭제 · 복원 · 실행 취소");
    let h = win::handles();
    let dir = std::env::temp_dir().join(format!("winder-tv-spike-s5-{}", std::process::id()));
    let (x1, x2, x3) = (dir.join("x1.txt"), dir.join("x2.txt"), dir.join("x3.txt"));
    let made = (|| -> std::io::Result<()> {
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        fs::write(&x1, "one")?;
        fs::write(&x2, "two")?;
        fs::write(&x3, "v1")
    })();
    if let Err(e) = made {
        sec.row("시험 폴더 만들기", e, verdict::FAIL);
        return sec;
    }
    sec.row("시험 폴더 (파일 3개)", shown(&dir), verdict::OBSERVED);
    // The default view shows the folder: its Ctrl+Z is the shell undo a user would press.
    let shown_ok = match (&h.eb, item(&dir)) {
        (Some(eb), Some(folder)) => {
            host::browse_to(eb, &folder).is_ok()
                && win::pump_until(5_000, || host::view_state(eb).is_some_and(|(n, _)| n == 3))
        }
        _ => false,
    };
    sec.row("기본 보기가 시험 폴더 표시 (항목 3개)", shown_ok, pass_if(shown_ok));
    let mut leftovers: Vec<Vec<u8>> = Vec::new();

    // T1: recycle without an undo record, restore through PostDeleteItem's Recycle Bin item.
    let t0 = Instant::now();
    match recycle_one(hwnd, &x1, PLAIN) {
        Ok(bin) => {
            let gone = !x1.exists();
            sec.row("T1 휴지통 삭제 (FOF_ALLOWUNDO): PostDeleteItem 휴지통 항목", format!("받음, 원본 사라짐 {gone}, {}", ms_since(t0)), pass_if(gone));
            let t0 = Instant::now();
            let result = restore_and_wait(hwnd, &bin, &x1);
            let back = result.is_ok() && read(&x1) == "one";
            sec.row(
                "T1 그 휴지통 항목으로 복원 (\"undelete\") → 원래 경로 · 내용",
                match &result {
                    Ok(how) if back => format!("{how}, {}", ms_since(t0)),
                    Ok(how) => format!("{how}, 내용 다름: {}", read(&x1)),
                    Err(e) => e.clone(),
                },
                pass_if(back),
            );
            if result.is_err() {
                // Why the verb failed: what the Recycle Bin item's classic menu offers.
                if let Ok(bin_item) = fileop::item_from_pidl(&bin) {
                    match crate::menu::inspect(&bin_item) {
                        Ok(r) => {
                            let _ = fs::write(crate::record::artifacts_dir().join("s5-bin-menu.txt"), r.lines.join("
"));
                            sec.row(
                                "T1 진단: 휴지통 항목의 클래식 메뉴 (명령 · 동사)",
                                format!("명령 {}, 동사 [{}], 전체 results/s5-bin-menu.txt", r.commands, r.verbs.join(", ")),
                                verdict::OBSERVED,
                            );
                        }
                        Err(e) => sec.row("T1 진단: 휴지통 항목 메뉴", e, verdict::OBSERVED),
                    }
                }
                // Clean up through the move path so later tests start from the same state.
                let moved = move_back_and_wait(hwnd, &bin, &x1);
                sec.row("T1 정리: 이동으로 복원", format!("{moved:?}"), pass_if(moved.is_ok()));
                if moved.is_err() {
                    leftovers.push(bin);
                }
            }
        }
        Err(e) => sec.row("T1 휴지통 삭제 (FOF_ALLOWUNDO)", e, verdict::FAIL),
    }

    // T2 / T3: does the default view's Ctrl+Z undo a delete Winder performed itself?
    let cases = [
        ("T2 FOF_ALLOWUNDO 만", fileop::UndoFlags { allow_undo: true, add_record: false }),
        ("T2b 두 플래그 모두 없음", fileop::UndoFlags { allow_undo: false, add_record: false }),
        ("T3 FOF_ALLOWUNDO + FOFX_ADDUNDORECORD", fileop::UndoFlags { allow_undo: true, add_record: true }),
    ];
    for (label, undo) in cases {
        match recycle_one(hwnd, &x2, undo) {
            Ok(bin) => {
                let before = files_in(&dir);
                let t0 = Instant::now();
                let pressed = ctrl_z_in_view(&h);
                let undone = pressed && win::pump_until(6_000, || x2.exists());
                win::pump_for(300);
                let after = files_in(&dir);
                sec.row(
                    format!("{label} 휴지통 삭제 → 기본 보기 Ctrl+Z"),
                    format!(
                        "{} ({}), 파일 {} → {}",
                        if undone { "복원됨" } else { "복원 안 됨" },
                        if undone { ms_since(t0) } else { "대기 끝".to_string() },
                        before.join(" "),
                        after.join(" ")
                    ),
                    verdict::OBSERVED,
                );
                if !undone {
                    let back = restore_and_wait(hwnd, &bin, &x2).or_else(|_| move_back_and_wait(hwnd, &bin, &x2).map(|()| "이동".to_string()));
                    sec.row(format!("{label} 정리: 휴지통 항목으로 복원"), format!("{back:?}"), pass_if(back.is_ok()));
                    if back.is_err() {
                        leftovers.push(bin);
                    }
                }
            }
            Err(e) => sec.row(format!("{label} 휴지통 삭제"), e, verdict::FAIL),
        }
    }

    // T4: the same path deleted twice; each Recycle Bin item restores its own content.
    let first = recycle_one(hwnd, &x3, PLAIN);
    let wrote = fs::write(&x3, "v2").is_ok();
    let second = recycle_one(hwnd, &x3, PLAIN);
    match (first, wrote, second) {
        (Ok(b1), true, Ok(b2)) => {
            let r1 = restore_and_wait(hwnd, &b1, &x3).or_else(|e| move_back_and_wait(hwnd, &b1, &x3).map(|()| format!("이동 ({e})")));
            let v1 = r1.is_ok() && read(&x3) == "v1";
            sec.row("T4 같은 경로 두 번 삭제 → 첫 번째 휴지통 항목 복원 = 첫 내용 (v1)", format!("내용 {}, 방법 {r1:?}", read(&x3)), pass_if(v1));
            if r1.is_err() {
                leftovers.push(b1);
            }
            let cleared = fs::remove_file(&x3).is_ok();
            let r2 = if cleared {
                restore_and_wait(hwnd, &b2, &x3).or_else(|e| move_back_and_wait(hwnd, &b2, &x3).map(|()| format!("이동 ({e})")))
            } else {
                Err("첫 복원 파일 지우기 실패".to_string())
            };
            let v2 = r2.is_ok() && read(&x3) == "v2";
            sec.row("T4 두 번째 휴지통 항목 복원 = 둘째 내용 (v2)", format!("내용 {}, 방법 {r2:?}", read(&x3)), pass_if(v2));
            if r2.is_err() {
                leftovers.push(b2);
            }
        }
        (first, wrote, second) => {
            sec.row("T4 같은 경로 두 번 삭제", format!("첫 삭제 {:?}, 다시 쓰기 {wrote}, 둘째 삭제 {:?}", first.is_ok(), second.is_ok()), verdict::FAIL);
            leftovers.extend(first.ok());
            leftovers.extend(second.ok());
        }
    }

    // T5: restore by moving the Recycle Bin item back with IFileOperation (alternative to the verb).
    let x5 = dir.join("x5.txt");
    let wrote5 = fs::write(&x5, "five").is_ok();
    match (wrote5, recycle_one(hwnd, &x5, PLAIN)) {
        (true, Ok(bin)) => {
            let r_path = fileop::item_from_pidl(&bin).ok().and_then(|i| fileop::fs_path(&i)).unwrap_or_default();
            let info = fileop::info_file_for(&r_path);
            let t0 = Instant::now();
            let result = move_back_and_wait(hwnd, &bin, &x5);
            let back = result.is_ok() && read(&x5) == "five";
            sec.row(
                "T5 IFileOperation::MoveItem 으로 휴지통 항목을 원래 폴더 · 이름으로 이동 (복원 대안)",
                match &result {
                    Ok(()) => ms_since(t0),
                    Err(e) => e.clone(),
                },
                pass_if(back),
            );
            if result.is_err() {
                leftovers.push(bin);
            } else {
                // Moving only the $R data file out may leave its $I info file and a bin entry behind.
                let info_left = info.as_deref().is_some_and(|p| Path::new(p).exists());
                let entry_left = !r_path.is_empty() && fileop::find_bin_entry(&r_path).is_some();
                sec.row(
                    "T5 이동 복원 뒤 휴지통 정보 파일 ($I) · 휴지통 목록 항목",
                    format!("$I 남음 {info_left}, 목록 항목 남음 {entry_left}"),
                    verdict::OBSERVED, // judging the alternative: a leftover $I makes it unfit as the restore path
                );
                if info_left && let Some(p) = &info {
                    let removed = fs::remove_file(p).is_ok();
                    sec.row("T5 정리: 남은 $I 정보 파일 삭제 (시험 파일 것만)", removed, pass_if(removed));
                }
            }
        }
        (wrote, deleted) => sec.row("T5 준비 (x5.txt 쓰기 · 휴지통 삭제)", format!("쓰기 {wrote}, 삭제 {:?}", deleted.err()), verdict::FAIL),
    }

    // Cleanup: purge what is still in the Recycle Bin, leave the folder, delete it.
    let mut purged = 0;
    for bin in &leftovers {
        if fileop::item_from_pidl(bin).and_then(|i| fileop::delete_permanently(hwnd, &i)).is_ok() {
            purged += 1;
        }
    }
    sec.row("정리: 휴지통에 남은 시험 파일 영구 삭제", format!("{purged} / {}", leftovers.len()), pass_if(purged == leftovers.len()));
    if let (Some(eb), Ok(pc)) = (&h.eb, host::this_pc()) {
        let _ = host::browse_to(eb, &pc);
        win::pump_for(500);
    }
    let removed = fs::remove_dir_all(&dir).is_ok() || !dir.exists();
    sec.row("정리: 시험 폴더 삭제", removed, pass_if(removed));
    sec.note("탐색기 (다른 프로세스) 의 Ctrl+Z 는 그 프로세스에 실제 키 입력이 필요해 자동 시험에서 제외");
    sec
}
