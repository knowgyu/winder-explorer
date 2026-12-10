//! System queries used by the checks: timing, memory, DPI, manifest, loaded modules, theme, capture.
//!
//! Signatures follow the windows 0.101.0 API scout (compile-verified snippets).

use std::ffi::c_void;
use std::io::Write as _;
use std::mem::size_of;
use std::path::Path;

use windows::Win32::Foundation::{ERROR_SUCCESS, FILETIME, HMODULE, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPFILEHEADER, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HDC, HGDIOBJ, ROP_CODE,
    ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::Environment::GetCommandLineW;
use windows::Win32::System::LibraryLoader::{
    FindResourceW, GetModuleFileNameW, GetModuleHandleW, LoadResource, LockResource, SizeofResource,
};
use windows::Win32::System::ProcessStatus::{
    K32EnumProcessModules, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_DWORD, REG_VALUE_TYPE, RegCloseKey, RegOpenKeyExW,
    RegQueryValueExW,
};
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::HiDpi::{
    AreDpiAwarenessContextsEqual, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATEPROCESS_MANIFEST_RESOURCE_ID, GetWindowRect, PW_RENDERFULLCONTENT, RT_MANIFEST, SPI_GETHIGHCONTRAST,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{HSTRING, PCWSTR};

// ---------- time (FILETIME ticks = 100 ns since 1601-01-01 UTC) ----------

pub fn ft_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
}

pub fn now_filetime() -> u64 {
    ft_to_u64(unsafe { GetSystemTimePreciseAsFileTime() })
}

/// Kernel's process creation time (before the image and its DLLs were loaded).
pub fn process_created_filetime() -> u64 {
    let (mut creation, mut exit, mut kernel, mut user) =
        (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    // GetCurrentProcess() is the pseudo handle -1: never is_invalid() / CloseHandle it.
    match unsafe { GetProcessTimes(GetCurrentProcess(), &mut creation, &mut exit, &mut kernel, &mut user) } {
        Ok(()) => ft_to_u64(creation),
        Err(_) => 0,
    }
}

/// Milliseconds between two FILETIME tick values (0 when either is missing).
pub fn ms_between(from: u64, to: u64) -> f64 {
    if from == 0 || to == 0 || to < from { 0.0 } else { (to - from) as f64 / 10_000.0 }
}

// ---------- memory ----------

/// (PrivateWorkingSetSize, PrivateUsage) in bytes.
pub fn private_memory() -> (usize, usize) {
    let mut pmc = PROCESS_MEMORY_COUNTERS_EX2 {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
        ..Default::default()
    };
    // The binding takes *mut PROCESS_MEMORY_COUNTERS: cast the EX2 pointer and pass the EX2 size.
    let ok = unsafe {
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX2 as *mut PROCESS_MEMORY_COUNTERS,
            size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
        )
    };
    if ok.as_bool() { (pmc.PrivateWorkingSetSize, pmc.PrivateUsage) } else { (0, 0) }
}

pub fn mb(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

// ---------- process / console ----------

pub fn attach_parent_console() {
    // Fails when started from Explorer or Win+E: ignore.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

pub fn command_line() -> String {
    // Process-owned buffer: never free it.
    unsafe { GetCommandLineW().to_string().unwrap_or_default() }
}

// ---------- DPI ----------

/// PerMonitorV2 cannot be told from PMv1 through DPI_AWARENESS: compare the contexts.
pub fn dpi_is_pmv2() -> bool {
    unsafe {
        AreDpiAwarenessContextsEqual(GetThreadDpiAwarenessContext(), DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
            .as_bool()
    }
}

// ---------- image: manifest, load config, modules ----------

/// Embedded RT_MANIFEST #1 of the exe (link.exe re-serializes it, so only search inside).
pub fn manifest_text() -> Option<String> {
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        let id = PCWSTR(CREATEPROCESS_MANIFEST_RESOURCE_ID as usize as *const u16);
        let hrsrc = FindResourceW(Some(module), id, RT_MANIFEST);
        if hrsrc.0.is_null() {
            return None;
        }
        let size = SizeofResource(Some(module), hrsrc) as usize;
        let hglobal = LoadResource(Some(module), hrsrc).ok()?; // never freed (mapped image)
        let ptr = LockResource(hglobal) as *const u8;
        if ptr.is_null() || size == 0 {
            return None;
        }
        Some(String::from_utf8_lossy(std::slice::from_raw_parts(ptr, size)).into_owned())
    }
}

/// IMAGE_LOAD_CONFIG_DIRECTORY64.DependentLoadFlags of the running exe (set by /DEPENDENTLOADFLAG).
pub fn own_dependent_load_flags() -> Option<u16> {
    unsafe {
        let base = GetModuleHandleW(None).ok()?.0 as *const u8;
        let rd16 = |off: usize| (base.add(off) as *const u16).read_unaligned();
        let rd32 = |off: usize| (base.add(off) as *const u32).read_unaligned();
        if rd16(0) != 0x5A4D {
            return None; // "MZ"
        }
        let nt = rd32(0x3C) as usize;
        if rd32(nt) != 0x0000_4550 {
            return None; // "PE\0\0"
        }
        let optional = nt + 24;
        if rd16(optional) != 0x20B {
            return None; // PE32+
        }
        let load_config_entry = optional + 112 + 10 * 8; // DataDirectory[IMAGE_DIRECTORY_ENTRY_LOAD_CONFIG]
        let rva = rd32(load_config_entry) as usize;
        if rva == 0 || rd32(load_config_entry + 4) == 0 {
            return None;
        }
        if (rd32(rva) as usize) < 0x50 {
            return None; // Size too small to hold DependentLoadFlags
        }
        Some(rd16(rva + 0x4E))
    }
}

fn module_file_name(module: Option<HMODULE>) -> Option<String> {
    let mut buf = vec![0u16; 1024];
    let len = unsafe { GetModuleFileNameW(module, &mut buf) } as usize;
    (len > 0 && len < buf.len()).then(|| String::from_utf16_lossy(&buf[..len]))
}

pub fn exe_path() -> String {
    module_file_name(None).unwrap_or_default()
}

/// Full path of a loaded module by name, if loaded.
pub fn module_path(name: &str) -> Option<String> {
    let module = unsafe { GetModuleHandleW(&HSTRING::from(name)) }.ok()?;
    module_file_name(Some(module))
}

/// Full paths of every module loaded in this process right now.
pub fn loaded_modules() -> Vec<String> {
    let mut modules = vec![HMODULE::default(); 2048];
    let mut needed = 0u32;
    let cb = (modules.len() * size_of::<HMODULE>()) as u32;
    let ok = unsafe { K32EnumProcessModules(GetCurrentProcess(), modules.as_mut_ptr(), cb, &mut needed) };
    if !ok.as_bool() {
        return Vec::new();
    }
    let n = (needed as usize / size_of::<HMODULE>()).min(modules.len());
    modules[..n].iter().filter_map(|m| module_file_name(Some(*m))).collect()
}

// ---------- theme / accessibility ----------

pub fn high_contrast() -> bool {
    let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let r = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size_of::<HIGHCONTRASTW>() as u32,
            Some(&mut hc as *mut HIGHCONTRASTW as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    r.is_ok() && hc.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Reads a REG_DWORD under HKCU (read only). None when the key or value is absent.
pub fn read_hkcu_dword(subkey: &str, name: &str) -> Option<u32> {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(subkey), None, KEY_QUERY_VALUE, &mut key) != ERROR_SUCCESS {
            return None;
        }
        let mut ty = REG_VALUE_TYPE::default();
        let mut data = 0u32;
        let mut cb = size_of::<u32>() as u32;
        let rc = RegQueryValueExW(
            key,
            &HSTRING::from(name),
            None,
            Some(&mut ty),
            Some(&mut data as *mut u32 as *mut u8),
            Some(&mut cb),
        );
        let _ = RegCloseKey(key);
        (rc == ERROR_SUCCESS && ty == REG_DWORD && cb == 4).then_some(data)
    }
}

pub const PERSONALIZE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

// ---------- capture ----------

fn as_bytes<T: Copy>(v: &T) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v as *const T as *const u8, size_of::<T>()) }
}

/// 32bpp top-down BGRA pixels.
pub struct Image {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

fn bitmap_info(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Fills a memory bitmap with `draw`, then reads it back as an Image.
fn grab(width: i32, height: i32, draw: impl FnOnce(HDC) -> bool) -> std::io::Result<Image> {
    if width <= 0 || height <= 0 {
        return Err(std::io::Error::other("empty rect"));
    }
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let mut bmi = bitmap_info(width, height);
    let lines = unsafe {
        let screen_dc = GetDC(None);
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        let bitmap = CreateCompatibleBitmap(screen_dc, width, height);
        let old: HGDIOBJ = SelectObject(mem_dc, bitmap.into());
        let drawn = draw(mem_dc);
        SelectObject(mem_dc, old); // deselect before GetDIBits
        let lines = if drawn {
            GetDIBits(
                mem_dc,
                bitmap,
                0,
                height as u32,
                Some(pixels.as_mut_ptr() as *mut c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        lines
    };
    if lines != height {
        return Err(std::io::Error::other(format!("capture failed: {lines} lines")));
    }
    Ok(Image { width, height, pixels })
}

/// The whole window (frame included, even if covered), as the window draws itself.
pub fn capture_window(hwnd: HWND) -> std::io::Result<Image> {
    let mut rc = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rc)? };
    grab(rc.right - rc.left, rc.bottom - rc.top, |dc| unsafe {
        PrintWindow(hwnd, dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool()
    })
}

/// What is on screen inside `rc` (screen coordinates), layered windows such as menus included.
pub fn capture_screen_rect(rc: RECT) -> std::io::Result<Image> {
    grab(rc.right - rc.left, rc.bottom - rc.top, |dc| unsafe {
        let screen = GetDC(None);
        let ok = BitBlt(dc, 0, 0, rc.right - rc.left, rc.bottom - rc.top, Some(screen), rc.left, rc.top, ROP_CODE(SRCCOPY.0 | CAPTUREBLT.0))
            .is_ok();
        ReleaseDC(None, screen);
        ok
    })
}

impl Image {
    pub fn write_bmp(&self, path: &Path) -> std::io::Result<()> {
        let bmi = bitmap_info(self.width, self.height);
        let header_len = size_of::<BITMAPFILEHEADER>() + size_of::<BITMAPINFOHEADER>();
        let file_header = BITMAPFILEHEADER {
            bfType: 0x4D42,
            bfSize: (header_len + self.pixels.len()) as u32,
            bfReserved1: 0,
            bfReserved2: 0,
            bfOffBits: header_len as u32,
        };
        let mut file = std::fs::File::create(path)?;
        file.write_all(as_bytes(&file_header))?;
        file.write_all(as_bytes(&bmi.bmiHeader))?;
        file.write_all(&self.pixels)?;
        Ok(())
    }

    /// Mean relative luminance (0 = black, 1 = white, Rec. 709 weights on sRGB values) inside `rc`
    /// (image coordinates, clipped). None when the clipped rect is empty.
    pub fn mean_luminance(&self, rc: RECT) -> Option<f64> {
        let (l, t) = (rc.left.max(0), rc.top.max(0));
        let (r, b) = (rc.right.min(self.width), rc.bottom.min(self.height));
        if r <= l || b <= t {
            return None;
        }
        let mut sum = 0.0;
        for y in t..b {
            for x in l..r {
                let i = (y as usize * self.width as usize + x as usize) * 4;
                let (bl, g, rd) = (self.pixels[i] as f64, self.pixels[i + 1] as f64, self.pixels[i + 2] as f64);
                sum += (0.2126 * rd + 0.7152 * g + 0.0722 * bl) / 255.0;
            }
        }
        Some(sum / ((r - l) as f64 * (b - t) as f64))
    }
}

/// Captures the whole window into a 32bpp top-down BMP.
pub fn capture_window_bmp(hwnd: HWND, path: &Path) -> std::io::Result<()> {
    capture_window(hwnd)?.write_bmp(path)
}
