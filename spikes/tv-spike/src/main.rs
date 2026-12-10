//! tv-spike: throwaway technical-verification spike for Winder (Phase S). Not part of the product.
//!
//! Plan: aidlc-docs/construction/plans/foundation-code-generation-plan.md, section 3 (S1 - S7).
//! S1 = skeleton: Win32 window + IExplorerBrowser + INameSpaceTreeControl + test menu + result
//! recording (console, results.md), embedded manifest + /DEPENDENTLOADFLAG:0x800 (build.rs).
//!
//! Usage:
//!   tv-spike.exe               interactive window with the test menu
//!   tv-spike.exe --auto s1     run the S1 checks once the view is ready, append to results.md, exit
//!                              (exit code 0 = no failed row, 1 = some row failed, 3 = startup error,
//!                              4 = checks not run: window closed early)
//!   tv-spike.exe --auto s3     run the S3 tests (TV-01 light consistency, TV-03 tree -> view, classic
//!                              menu, accelerators, callback panic) once the view is ready, record, exit
//!                              (same exit codes as --auto s1)
//!   tv-spike.exe --auto s5     run the S5 tests (TV-06 recycle, restore, default-view Ctrl+Z with and
//!                              without FOFX_ADDUNDORECORD) in a temp folder, record, exit
//!   tv-spike.exe --auto s6     run the S6 tests (TV-07 unresponsive network path: UI thread block
//!                              time for parse / navigation / tree / menu, worker-thread check)
//!   tv-spike.exe --deferred    create view and tree after the first frame (S4 comparison)
//!   tv-spike.exe --measure startup|idle60|quad [--deferred] [--start <folder>] --tag <batch>
//!                              S4 / TV-04: one measurement, one line in results/s4-runs.csv, exit
//!   tv-spike.exe --s4-summary <batch>
//!                              S4: median / min / max of one batch as a results.md section
//!   tv-spike.exe --wine status|on|off|check
//!                              S2 / TV-02: Win+E redirection through HKCU and the processes it
//!                              starts (see wine.rs), no window. Exit code 0 = ok, 1 = failed, 2 = usage
//!   tv-spike.exe --hotkey probe [combo] | on [combo] | off | check [combo]
//!                              S2b / TV-02b: launch hotkey through a Start-menu shortcut key (replaces
//!                              Win+E, see hotkey.rs), no window. Same exit codes as --wine
//!   tv-spike.exe --hotkey-child default|swallow
//!                              S2b: the window the shortcut key starts (logs STARTUPINFO, WM_SETHOTKEY)
#![windows_subsystem = "windows"]

mod checks;
mod events;
mod fileop;
mod host;
mod hotkey;
mod menu;
mod record;
mod s3;
mod s4;
mod s5;
mod s6;
mod sys;
mod win;
mod wine;

fn main() {
    let t_main = sys::now_filetime();
    sys::attach_parent_console();
    std::panic::set_hook(Box::new(|info| record::log(format_args!("PANIC {info}"))));
    let args: Vec<String> = std::env::args().skip(1).collect();
    record::log(format_args!("start {} cmd={}", record::profile(), sys::command_line()));
    if args.first().map(String::as_str) == Some("--wine") {
        let code = wine::main(args.get(1).map(String::as_str));
        record::log(format_args!("exit code={code}"));
        std::process::exit(code);
    }
    if args.first().map(String::as_str) == Some("--hotkey") {
        let code = hotkey::main(&args[1..]);
        record::log(format_args!("exit code={code}"));
        std::process::exit(code);
    }
    if args.first().map(String::as_str) == Some("--s4-summary") {
        let section = s4::summary(args.get(1).map(String::as_str).unwrap_or(""));
        let code = if section.failures() == 0 { 0 } else { 1 };
        section.append_to_results();
        record::log(format_args!("exit code={code}"));
        std::process::exit(code);
    }
    let opts = win::Options::parse(&args);
    let code = match win::run(opts, t_main) {
        Ok(code) => code,
        Err(e) => {
            record::log(format_args!("startup error: {e}"));
            3
        }
    };
    record::log(format_args!("exit code={code}"));
    std::process::exit(code);
}
