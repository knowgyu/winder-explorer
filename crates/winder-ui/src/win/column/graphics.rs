//! check:graphics-module — 그래픽 장치 · 팩터리 · 그리기 대상 생성은 이 표시가 있는 winder-ui 모듈에서만 (U4 NFR
//! Design Q6-A, LC-37, `tools/check.ps1`).
//!
//! 칼럼뷰 그래픽 장치 (LC-37 GraphicsDevice, 계획 Step C13).
//!
//! - 작업 스레드 준비 ([`prepare`], `TaskKind::PrepareGraphics` 의 준비 함수 = `app/column_ui.rs`
//!   `graphics_preparer`): Direct3D 11 장치 (BGRA, 하드웨어 → 안 되면 WARP) → 다중 스레드 Direct2D 팩터리 →
//!   Direct2D 장치. 결과는 창당 공유 자리 ([`GraphicsSlot`]) 에 넣고 성공 여부만 돌려준다
//! - UI 스레드 단계 = 장치 컨텍스트 + 플립 스왑 체인 (`win::render::RenderContext::with_devices`, 시간 기록 = 측정
//!   지점 `GraphicsUi`). 준비 전 = GDI 배경 (`win/column/paint.rs`)
//! - 장치 손실 = 그리기 대상 버림 → [`reprepare`] (작업 스레드 1개를 잠깐 띄워 같은 [`prepare`], 끝나면 칼럼뷰 창에
//!   알림 메시지). 연속 [`RETRY_LIMIT`] 회 실패 = 대체 경로 (`ID2D1HwndRenderTarget`, UI 스레드 1회, 걸린 시간 Info,
//!   상한 [`FALLBACK_LIMIT`] 넘으면 Warn)
//!
//! 장치는 작업 스레드에서 만들고 UI 스레드가 쓴다: Direct3D 11 장치는 다중 스레드 안전 (기본 생성 플래그),
//! Direct2D 장치는 다중 스레드 팩터리에서 만들어 생성 스레드와 달라도 안전 (logical-components 3절).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use winder_core::error::{AppError, AppResult};
use winder_shell::boundary::ShellResultExt;
use winder_shell::{log_info, log_warn};
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Direct2D::{
    D2D1_FACTORY_TYPE_MULTI_THREADED, D2D1CreateFactory, ID2D1Device, ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::Interface;

/// 장치 손실 뒤 다시 준비 연속 실패 한도 (넘으면 대체 경로, `GRAPHICS_RETRY_LIMIT`).
pub(crate) const RETRY_LIMIT: u32 = 3;
/// 대체 경로 UI 스레드 1회 생성 상한 (넘으면 Warn, `GRAPHICS_FALLBACK_LIMIT`).
pub(crate) const FALLBACK_LIMIT: Duration = Duration::from_millis(150);

/// 작업 스레드가 만든 장치 묶음.
pub(crate) struct GraphicsDevices {
    pub(crate) d3d: ID3D11Device,
    pub(crate) d2d: ID2D1Device,
    /// Direct2D 장치를 만든 팩터리 (장치와 수명을 같이 함).
    _factory: ID2D1Factory1,
    /// WARP (소프트웨어) 장치인지.
    pub(crate) warp: bool,
    /// 작업 스레드 준비 시간.
    pub(crate) prepared_in: Duration,
}

// SAFETY: D3D11 장치는 다중 스레드 안전 (D3D11_CREATE_DEVICE_SINGLETHREADED 없이 만듦), Direct2D 장치 · 팩터리는
// D2D1_FACTORY_TYPE_MULTI_THREADED 팩터리 것이라 어느 스레드에서 써도 된다. 이 묶음은 작업 스레드 → UI 스레드로
// 한 번 넘어가고, 그 뒤 COM 포인터 복제만 한다.
unsafe impl Send for GraphicsDevices {}

impl GraphicsDevices {
    /// 같은 장치를 가리키는 복제 (창 안 여러 칼럼뷰 창이 나눠 씀).
    pub(crate) fn share(&self) -> Self {
        Self {
            d3d: self.d3d.clone(),
            d2d: self.d2d.clone(),
            _factory: self._factory.clone(),
            warp: self.warp,
            prepared_in: self.prepared_in,
        }
    }
}

impl std::fmt::Debug for GraphicsDevices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GraphicsDevices")
            .field("warp", &self.warp)
            .field("prepared_in", &self.prepared_in)
            .finish()
    }
}

/// 창당 장치 자리 (작업 스레드 준비 함수 ↔ UI 스레드 칼럼뷰). 잠금 = 넣기 · 복제 순간만.
pub(crate) type GraphicsSlot = Arc<Mutex<Option<GraphicsDevices>>>;

/// 자리에 든 장치 복제 (없으면 `None`).
pub(crate) fn take_shared(slot: &GraphicsSlot) -> Option<GraphicsDevices> {
    slot.lock()
        .ok()
        .and_then(|s| s.as_ref().map(GraphicsDevices::share))
}

/// 작업 스레드 장치 준비 (LC-37): 하드웨어 → WARP 순서로 D3D11 장치, 다중 스레드 Direct2D 팩터리 · 장치를 만들어
/// `slot` 에 넣는다 (이전 장치 대체).
pub(crate) fn prepare(slot: &GraphicsSlot) -> AppResult<()> {
    let started = Instant::now();
    let (d3d, warp) = match create_d3d(D3D_DRIVER_TYPE_HARDWARE) {
        Ok(device) => (device, false),
        Err(error) => {
            log_warn!("하드웨어 Direct3D 장치를 만들지 못해 WARP 로 만듭니다: {error}");
            (create_d3d(D3D_DRIVER_TYPE_WARP)?, true)
        }
    };
    // SAFETY: 다중 스레드 팩터리 (작업 스레드에서 만들고 UI 스레드에서 씀), 옵션 없음.
    let factory: ID2D1Factory1 =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None) }
            .or_shell("Direct2D 팩터리 만들기")?;
    let dxgi: IDXGIDevice = d3d.cast().or_shell("DXGI 장치 얻기")?;
    // SAFETY: 살아 있는 팩터리 · DXGI 장치.
    let d2d = unsafe { factory.CreateDevice(&dxgi) }.or_shell("Direct2D 장치 만들기")?;
    let prepared_in = started.elapsed();
    log_info!(
        "그래픽 장치 준비 (작업 스레드, {}): {:.1}ms (LC-37)",
        if warp { "WARP" } else { "하드웨어" },
        prepared_in.as_secs_f64() * 1000.0
    );
    let devices = GraphicsDevices {
        d3d,
        d2d,
        _factory: factory,
        warp,
        prepared_in,
    };
    let mut guard = slot
        .lock()
        .map_err(|_| AppError::unsupported("그래픽 장치 자리 잠금 실패"))?;
    *guard = Some(devices);
    Ok(())
}

fn create_d3d(driver: D3D_DRIVER_TYPE) -> AppResult<ID3D11Device> {
    let levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];
    let mut device = None;
    // SAFETY: 기본 어댑터, 지역 기능 수준 배열 · out 변수, BGRA 지원 플래그 (Direct2D 필요).
    unsafe {
        D3D11CreateDevice(
            None,
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
    }
    .or_shell("Direct3D 11 장치 만들기")?;
    device.ok_or_else(|| AppError::unsupported("Direct3D 11 장치 없음"))
}

/// 장치 손실 뒤 다시 준비 (LC-37): 이름 있는 작업 스레드 1개에서 [`prepare`] 를 돌리고, 끝나면 `hwnd` (칼럼뷰
/// 창) 에 `message` (wParam = 성공 1 · 실패 0) 를 보낸다 (기다리지 않음). 스레드를 못 만들면 `false`.
pub(crate) fn reprepare(slot: &GraphicsSlot, hwnd: HWND, message: u32) -> bool {
    if let Ok(mut guard) = slot.lock() {
        *guard = None;
    }
    let slot = Arc::clone(slot);
    let raw = hwnd.0 as isize;
    std::thread::Builder::new()
        .name("winder-graphics".to_owned())
        .spawn(move || {
            let ok = match prepare(&slot) {
                Ok(()) => true,
                Err(error) => {
                    log_warn!("그래픽 장치 다시 준비 실패: {error}");
                    false
                }
            };
            let hwnd = super::super::hwnd_from(raw);
            // SAFETY: 칼럼뷰 창에 비동기 알림 (창이 이미 없으면 실패를 무시).
            let _ =
                unsafe { PostMessageW(Some(hwnd), message, WPARAM(usize::from(ok)), LPARAM(0)) };
        })
        .is_ok()
}

#[cfg(test)]
mod tests {
    //! 작업 스레드 장치 준비 → UI 스레드 스왑 체인 경로 실측 (계획 Step C13 결정 지점 5, LC-37).

    use std::sync::{Arc, Mutex};

    use windows::Win32::UI::WindowsAndMessaging::{
        DestroyWindow, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos, WINDOW_EX_STYLE, WS_POPUP,
    };

    use super::{GraphicsSlot, prepare, take_shared};
    use crate::win::create_window;
    use crate::win::render::{DrawOutcome, RenderContext};

    /// 장치를 다른 스레드에서 만들고, 이 스레드에서 장치 컨텍스트 + 플립 스왑 체인을 만들어 1번 그린다.
    #[test]
    fn devices_prepared_off_thread_draw_on_this_thread() {
        let slot: GraphicsSlot = Arc::new(Mutex::new(None));
        let worker = Arc::clone(&slot);
        std::thread::spawn(move || prepare(&worker))
            .join()
            .expect("준비 스레드")
            .expect("작업 스레드 장치 준비");
        let devices = take_shared(&slot).expect("장치 자리");
        let hwnd = create_window("Static", "", WS_POPUP, WINDOW_EX_STYLE::default(), None, 0)
            .expect("시험 창");
        // SAFETY: 방금 만든 보이지 않는 시험 창의 크기만 바꾼다.
        let _ = unsafe { SetWindowPos(hwnd, None, 0, 0, 64, 48, SWP_NOMOVE | SWP_NOZORDER) };
        let started = std::time::Instant::now();
        let result = RenderContext::with_devices(hwnd, &devices).map(|mut render| {
            let ui_step = started.elapsed();
            assert!(render.is_swap_chain());
            render.resize(80, 60);
            render.begin_draw().expect("그리기 시작");
            let outcome = render.end_draw();
            println!(
                "작업 스레드 준비 {:?} (WARP {}), UI 스레드 단계 {ui_step:?}",
                devices.prepared_in, devices.warp
            );
            outcome
        });
        // SAFETY: 우리 시험 창.
        let _ = unsafe { DestroyWindow(hwnd) };
        let outcome = result.expect("스왑 체인 경로");
        assert_ne!(outcome, DrawOutcome::DeviceLost);
    }
}
