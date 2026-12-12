//! check:graphics-module — 그래픽 장치 · 팩터리 · 렌더 대상 생성은 이 표시가 있는 모듈에서만 (U4 LC-37, NFR Design Q6-A).
//! 렌더링 문맥 (C-34 RenderContext, LC-09, BR-F-71 · 74, NFR-15).
//!
//! - DirectWrite 팩터리는 그리기 문맥을 만들 때, Direct2D 팩터리는 대체 그리기 대상이 처음 필요할 때 만든다
//!   (LC-08 지연 초기화)
//! - 그리기 대상 2가지 (U4 LC-09 · LC-37, 계획 Step C13): (1) 스왑 체인 경로 = 작업 스레드가 만든 Direct2D 장치
//!   (`win::column::graphics`) 로 UI 스레드에서 장치 컨텍스트 + DXGI 플립 스왑 체인 (버퍼 2) 을 만들어 그리고
//!   `Present` ([`RenderContext::with_devices`]), (2) 대체 경로 = U1 `ID2D1HwndRenderTarget` (UI 스레드에서 첫 그리기
//!   때 1회 생성, [`RenderContext::new`]). 그리는 함수는 두 경로 모두 공통 `ID2D1RenderTarget` 으로 그린다.
//!   좌표 = 물리 픽셀 (렌더 대상 DPI 96 고정): 행 · 아이콘 위치가 정수 픽셀에 맞아 흐리지 않고, DPI 가 바뀌면
//!   글꼴 크기 · 행 높이를 픽셀로 다시 계산한다 (NFR-15)
//! - 그래픽 장치 손실 (`D2DERR_RECREATE_TARGET`) → 렌더 대상 · 붓을 버리고 장치 세대를 올린다. 다음 그리기에서
//!   다시 만들고, 세대가 바뀐 비트맵 캐시는 비운다 (BR-F-74)
//! - 글꼴 = 시스템 기본 글꼴 (메시지 글꼴 이름 · 크기), 색 = 호출 측이 넘긴 팔레트 색만 (BR-F-63)

use winder_core::error::{AppError, AppResult};
use winder_core::theme::Rgb;
use winder_shell::boundary::ShellResultExt;
use winder_shell::log_warn;
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
    D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES, D2D1_BITMAP_PROPERTIES1,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1CreateFactory, ID2D1Bitmap,
    ID2D1DeviceContext, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget,
    ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_METRICS, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
    IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_PRESENT, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGISurface,
    IDXGISwapChain1,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::core::{HSTRING, Interface, w};

use super::column::graphics::GraphicsDevices;
use super::{client_rect, system_font};
use crate::geometry::{BASE_DPI, Rect, scale_f32};

/// 팔레트 색 → Direct2D 색 (불투명).
fn color_f(color: Rgb) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: f32::from(color.r) / 255.0,
        g: f32::from(color.g) / 255.0,
        b: f32::from(color.b) / 255.0,
        a: 1.0,
    }
}

fn rect_f(rect: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: rect.left as f32,
        top: rect.top as f32,
        right: rect.right as f32,
        bottom: rect.bottom as f32,
    }
}

/// [`RenderContext::end_draw`] 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawOutcome {
    /// 그림.
    Drawn,
    /// 그래픽 장치 손실: 자원을 버렸으니 다시 그려야 함 (BR-F-74).
    DeviceLost,
}

/// 그리기 대상 종류 (U4 LC-37).
enum Surface {
    /// 대체 경로: U1 `ID2D1HwndRenderTarget` (첫 그리기 때 UI 스레드에서 만듦).
    Hwnd(Option<ID2D1HwndRenderTarget>),
    /// 스왑 체인 경로: 장치 컨텍스트 + 플립 스왑 체인 (장치 손실 = `None`, 다시 준비는 호출 측).
    Swap(Option<SwapTarget>),
}

/// 스왑 체인 경로의 자원.
struct SwapTarget {
    dc: ID2D1DeviceContext,
    chain: IDXGISwapChain1,
}

/// 스왑 체인 버퍼 수 (LC-37: 플립 모델 최소 2).
const SWAP_BUFFERS: u32 = 2;

/// Direct2D · DirectWrite 자원 묶음 (창 1개).
pub struct RenderContext {
    hwnd: HWND,
    d2d: Option<ID2D1Factory>,
    dwrite: IDWriteFactory,
    wic: Option<IWICImagingFactory>,
    surface: Surface,
    /// 지금 그리기 대상 (두 경로 공통 인터페이스).
    target: Option<ID2D1RenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    size: (u32, u32),
    device: u64,
    font: (String, f32),
    format: Option<(u32, IDWriteTextFormat)>,
}

impl RenderContext {
    /// 대체 경로 문맥 (U1): DirectWrite 팩터리만 만든다 (Direct2D 팩터리 · 렌더 대상은 첫 그리기 때).
    pub fn new(hwnd: HWND) -> AppResult<Self> {
        Self::make(hwnd, Surface::Hwnd(None))
    }

    fn make(hwnd: HWND, surface: Surface) -> AppResult<Self> {
        // SAFETY: 공유 팩터리 (문서화된 형식).
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
            .or_shell("DirectWrite 팩터리 만들기")?;
        let client = client_rect(hwnd);
        Ok(Self {
            hwnd,
            d2d: None,
            dwrite,
            wic: None,
            surface,
            target: None,
            brush: None,
            size: (client.width().max(1) as u32, client.height().max(1) as u32),
            device: 0,
            font: system_font(),
            format: None,
        })
    }

    /// 스왑 체인 경로 문맥 (U4 LC-37 UI 스레드 단계): 작업 스레드가 만든 장치로 장치 컨텍스트 + DXGI 플립 스왑
    /// 체인 (버퍼 2) 을 만든다. 실패 = 호출 측이 대체 경로 ([`RenderContext::new`]).
    pub(crate) fn with_devices(hwnd: HWND, devices: &GraphicsDevices) -> AppResult<Self> {
        let mut context = Self::make(hwnd, Surface::Swap(None))?;
        let (width, height) = context.size;
        // SAFETY: 작업 스레드에서 만든 다중 스레드 팩터리의 Direct2D 장치 (스레드 무관), 옵션 없음.
        let dc = unsafe {
            devices
                .d2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
        }
        .or_shell("Direct2D 장치 컨텍스트 만들기")?;
        let dxgi: IDXGIDevice = devices.d3d.cast().or_shell("DXGI 장치 얻기")?;
        // SAFETY: 살아 있는 DXGI 장치에서 어댑터 · 그 팩터리를 얻는다 (인수 없음).
        let factory: IDXGIFactory2 = unsafe {
            let adapter: IDXGIAdapter = dxgi.GetAdapter().or_shell("DXGI 어댑터 얻기")?;
            adapter.GetParent().or_shell("DXGI 팩터리 얻기")?
        };
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: SWAP_BUFFERS,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: 0,
        };
        // SAFETY: 살아 있는 D3D11 장치 · 우리 칼럼뷰 창, 지역 설명 구조체, 전체 화면 · 출력 제한 없음.
        let chain =
            unsafe { factory.CreateSwapChainForHwnd(&devices.d3d, hwnd, &desc, None, None) }
                .or_shell("스왑 체인 만들기")?;
        bind_back_buffer(&dc, &chain)?;
        let target: ID2D1RenderTarget = dc.cast().or_shell("그리기 대상 얻기")?;
        // SAFETY: 방금 만든 장치 컨텍스트, 지역 색 값.
        let brush = unsafe { target.CreateSolidColorBrush(&color_f(Rgb::default()), None) }
            .or_shell("Direct2D 붓 만들기")?;
        context.surface = Surface::Swap(Some(SwapTarget { dc, chain }));
        context.target = Some(target);
        context.brush = Some(brush);
        Ok(context)
    }

    /// 스왑 체인 경로인지 (장치 손실 뒤 다시 준비가 필요한 경로).
    pub(crate) fn is_swap_chain(&self) -> bool {
        matches!(self.surface, Surface::Swap(_))
    }

    /// 창 크기 변경.
    pub fn resize(&mut self, width: i32, height: i32) {
        self.size = (width.max(1) as u32, height.max(1) as u32);
        match &self.surface {
            Surface::Hwnd(Some(target)) => {
                let size = D2D_SIZE_U {
                    width: self.size.0,
                    height: self.size.1,
                };
                // SAFETY: 살아 있는 렌더 대상, 지역 크기 값.
                let _ = unsafe { target.Resize(&size) };
            }
            Surface::Swap(Some(swap)) => {
                // SAFETY: 백 버퍼 비트맵을 장치 컨텍스트에서 떼고 (버퍼 참조 해제) 버퍼 크기를 바꾼 뒤 다시 붙인다.
                let resized = unsafe {
                    swap.dc.SetTarget(None);
                    swap.chain.ResizeBuffers(
                        0,
                        self.size.0,
                        self.size.1,
                        DXGI_FORMAT_UNKNOWN,
                        DXGI_SWAP_CHAIN_FLAG(0),
                    )
                };
                let bound = resized
                    .or_shell("스왑 체인 크기 바꾸기")
                    .and_then(|()| bind_back_buffer(&swap.dc, &swap.chain));
                if let Err(error) = bound {
                    log_warn!("스왑 체인 크기를 바꾸지 못해 장치를 다시 준비합니다: {error}");
                    self.handle_device_lost();
                }
            }
            _ => {}
        }
    }

    /// 장치 세대 (손실마다 +1). 비트맵 캐시가 자기 세대와 다르면 비운다.
    pub fn device_generation(&self) -> u64 {
        self.device
    }

    /// 그래픽 장치 손실 처리 (BR-F-74): 장치 자원을 버리고 다음 그리기에서 다시 만든다.
    pub fn handle_device_lost(&mut self) {
        self.target = None;
        self.brush = None;
        self.surface = match self.surface {
            Surface::Hwnd(_) => Surface::Hwnd(None),
            Surface::Swap(_) => Surface::Swap(None),
        };
        self.device += 1;
    }

    fn ensure_target(&mut self) -> AppResult<()> {
        if self.target.is_some() {
            return Ok(());
        }
        if matches!(self.surface, Surface::Swap(_)) {
            // 스왑 체인 경로의 장치를 잃었다: 장치 다시 준비는 호출 측 (작업 스레드, LC-37).
            return Err(AppError::unsupported("그래픽 장치를 다시 준비해야 합니다"));
        }
        let d2d = match &self.d2d {
            Some(d2d) => d2d.clone(),
            None => {
                // SAFETY: 단일 스레드 팩터리 (UI 스레드에서만 사용), 옵션 없음.
                let d2d: ID2D1Factory =
                    unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
                        .or_shell("Direct2D 팩터리 만들기")?;
                self.d2d = Some(d2d.clone());
                d2d
            }
        };
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            dpiX: BASE_DPI as f32,
            dpiY: BASE_DPI as f32,
            ..Default::default()
        };
        let hwnd_properties = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd: self.hwnd,
            pixelSize: D2D_SIZE_U {
                width: self.size.0,
                height: self.size.1,
            },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        // SAFETY: 살아 있는 팩터리, 지역 속성 구조체 (창 = 우리 칼럼뷰 시험 패널).
        let hwnd_target = unsafe { d2d.CreateHwndRenderTarget(&properties, &hwnd_properties) }
            .or_shell("Direct2D 렌더 대상 만들기")?;
        let target: ID2D1RenderTarget = hwnd_target.cast().or_shell("그리기 대상 얻기")?;
        // SAFETY: 방금 만든 렌더 대상, 지역 색 값.
        let brush = unsafe { target.CreateSolidColorBrush(&color_f(Rgb::default()), None) }
            .or_shell("Direct2D 붓 만들기")?;
        self.surface = Surface::Hwnd(Some(hwnd_target));
        self.target = Some(target);
        self.brush = Some(brush);
        Ok(())
    }

    /// 그리기 대상을 지금 만든다 (대체 경로 1회 생성 시간을 재려고, U4 LC-37).
    pub(crate) fn prepare_target(&mut self) -> AppResult<()> {
        self.ensure_target()
    }

    /// 그리기 시작 (렌더 대상이 없으면 만든다).
    pub fn begin_draw(&mut self) -> AppResult<()> {
        self.ensure_target()?;
        if let Some(target) = &self.target {
            // SAFETY: 살아 있는 렌더 대상, EndDraw 와 짝을 맞춘다.
            unsafe { target.BeginDraw() };
        }
        Ok(())
    }

    /// 그리기 끝. 장치 손실이면 자원을 버리고 [`DrawOutcome::DeviceLost`].
    pub fn end_draw(&mut self) -> DrawOutcome {
        let Some(target) = &self.target else {
            return DrawOutcome::Drawn;
        };
        // SAFETY: BeginDraw 와 짝, 태그 없음.
        let drawn = unsafe { target.EndDraw(None, None) };
        let presented = match (&drawn, &self.surface) {
            // SAFETY: 살아 있는 스왑 체인, 수직 동기 1 (플립 모델), 플래그 없음.
            (Ok(()), Surface::Swap(Some(swap))) => unsafe {
                swap.chain.Present(1, DXGI_PRESENT(0)).ok()
            },
            _ => Ok(()),
        };
        match drawn.and(presented) {
            Ok(()) => DrawOutcome::Drawn,
            Err(error)
                if [
                    D2DERR_RECREATE_TARGET,
                    DXGI_ERROR_DEVICE_REMOVED,
                    DXGI_ERROR_DEVICE_RESET,
                ]
                .contains(&error.code()) =>
            {
                self.handle_device_lost();
                DrawOutcome::DeviceLost
            }
            Err(error) => {
                log_warn!("Direct2D 그리기 실패: {}", error.message());
                DrawOutcome::Drawn
            }
        }
    }

    fn brush(&self, color: Rgb) -> Option<&ID2D1SolidColorBrush> {
        let brush = self.brush.as_ref()?;
        // SAFETY: 살아 있는 붓, 지역 색 값.
        unsafe { brush.SetColor(&color_f(color)) };
        Some(brush)
    }

    /// 전체를 한 색으로.
    pub fn clear(&self, color: Rgb) {
        if let Some(target) = &self.target {
            // SAFETY: 그리는 중인 렌더 대상, 지역 색 값.
            unsafe { target.Clear(Some(&color_f(color))) };
        }
    }

    /// 사각형 칠하기.
    pub fn fill(&self, rect: Rect, color: Rgb) {
        if rect.is_empty() {
            return;
        }
        if let (Some(target), Some(brush)) = (&self.target, self.brush(color)) {
            // SAFETY: 그리는 중인 렌더 대상, 지역 사각형, 같은 대상에서 만든 붓.
            unsafe { target.FillRectangle(&rect_f(rect), brush) };
        }
    }

    /// 반투명 칠하기 (`opacity` 0 ~ 1, 사각형 끌기 선택).
    pub fn fill_translucent(&self, rect: Rect, color: Rgb, opacity: f32) {
        let Some(brush) = self.brush(color) else {
            return;
        };
        // SAFETY: 살아 있는 붓의 불투명도만 바꿨다가 되돌린다.
        unsafe { brush.SetOpacity(opacity) };
        self.fill(rect, color);
        // SAFETY: 위와 같음.
        unsafe { brush.SetOpacity(1.0) };
    }

    /// 1 픽셀 테두리 (포커스 표시).
    pub fn outline(&self, rect: Rect, color: Rgb) {
        let Rect {
            left,
            top,
            right,
            bottom,
        } = rect;
        self.fill(Rect::new(left, top, right, top + 1), color);
        self.fill(Rect::new(left, bottom - 1, right, bottom), color);
        self.fill(Rect::new(left, top, left + 1, bottom), color);
        self.fill(Rect::new(right - 1, top, right, bottom), color);
    }

    /// 시스템 기본 글꼴 글자 형식 (`dpi` 픽셀 크기, 한 줄 · 말줄임 · 세로 가운데). DPI 마다 1개 보관.
    pub fn text_format(&mut self, dpi: u32) -> AppResult<IDWriteTextFormat> {
        if let Some((cached, format)) = &self.format
            && *cached == dpi
        {
            return Ok(format.clone());
        }
        let (family, size) = self.font.clone();
        // SAFETY: 살아 있는 팩터리, 글꼴 이름 · 지역 이름은 호출 동안 유효한 HSTRING.
        let format = unsafe {
            self.dwrite.CreateTextFormat(
                &HSTRING::from(family),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                scale_f32(size, dpi),
                w!("ko-KR"),
            )
        }
        .or_shell("글자 형식 만들기")?;
        let trimming = DWRITE_TRIMMING {
            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
            delimiter: 0,
            delimiterCount: 0,
        };
        // SAFETY: 방금 만든 형식에 한 줄 · 세로 가운데 · 말줄임 표시를 지정한다.
        unsafe {
            format
                .SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)
                .or_shell("글자 형식 줄바꿈")?;
            format
                .SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)
                .or_shell("글자 형식 정렬")?;
            let sign = self
                .dwrite
                .CreateEllipsisTrimmingSign(&format)
                .or_shell("말줄임 표시 만들기")?;
            format
                .SetTrimming(&trimming, &sign)
                .or_shell("글자 형식 말줄임")?;
        }
        self.format = Some((dpi, format.clone()));
        Ok(format)
    }

    /// 텍스트 배치 (장치와 무관해 장치 손실에도 보관 가능, LC-09).
    pub fn text_layout(
        &self,
        value: &str,
        format: &IDWriteTextFormat,
        width: f32,
        height: f32,
    ) -> AppResult<IDWriteTextLayout> {
        let wide: Vec<u16> = value.encode_utf16().collect();
        // SAFETY: 살아 있는 팩터리 · 형식, 문자열은 호출 동안 유효한 지역 버퍼.
        unsafe {
            self.dwrite
                .CreateTextLayout(&wide, format, width.max(1.0), height.max(1.0))
        }
        .or_shell("텍스트 배치 만들기")
    }

    /// 텍스트 배치 그리기 (`x`, `y` = 왼쪽 위).
    pub fn draw_layout(&self, x: f32, y: f32, layout: &IDWriteTextLayout, color: Rgb) {
        if let (Some(target), Some(brush)) = (&self.target, self.brush(color)) {
            // SAFETY: 그리는 중인 렌더 대상, 살아 있는 배치 · 붓.
            unsafe {
                target.DrawTextLayout(Vector2 { x, y }, layout, brush, D2D1_DRAW_TEXT_OPTIONS_CLIP)
            };
        }
    }

    /// 한 번 쓰는 글자 (상태 안내 등).
    pub fn draw_text(&self, value: &str, rect: Rect, format: &IDWriteTextFormat, color: Rgb) {
        if rect.is_empty() || value.is_empty() {
            return;
        }
        let wide: Vec<u16> = value.encode_utf16().collect();
        if let (Some(target), Some(brush)) = (&self.target, self.brush(color)) {
            // SAFETY: 그리는 중인 렌더 대상, 지역 문자열 · 사각형, 살아 있는 형식 · 붓.
            unsafe {
                target.DrawText(
                    &wide,
                    format,
                    &rect_f(rect),
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                )
            };
        }
    }

    /// 비트맵 그리기 (`rect` 크기로 늘이거나 줄임).
    pub fn draw_bitmap(&self, bitmap: &ID2D1Bitmap, rect: Rect) {
        if let Some(target) = &self.target {
            // SAFETY: 그리는 중인 렌더 대상, 같은 대상에서 만든 비트맵, 지역 사각형.
            unsafe {
                target.DrawBitmap(
                    bitmap,
                    Some(&rect_f(rect)),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                )
            };
        }
    }

    /// 아이콘 → 비트맵 (WIC 로 premultiplied BGRA 변환, 렌더 대상 장치 자원). 아이콘은 호출 측이 없앤다.
    pub fn bitmap_from_icon(&mut self, icon: HICON) -> AppResult<ID2D1Bitmap> {
        self.ensure_target()?;
        let wic = match &self.wic {
            Some(wic) => wic.clone(),
            None => {
                // SAFETY: 등록된 WIC COM 클래스를 이 STA (UI 스레드) 에서 만든다.
                let wic: IWICImagingFactory = unsafe {
                    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                }
                .or_shell("WIC 팩터리 만들기")?;
                self.wic = Some(wic.clone());
                wic
            }
        };
        let target = self
            .target
            .as_ref()
            .ok_or_else(|| AppError::unsupported("렌더 대상 없음"))?;
        // SAFETY: 살아 있는 WIC 팩터리 · 아이콘 (호출 측 소유), 변환기는 지역 값, 렌더 대상은 살아 있음.
        unsafe {
            let source = wic
                .CreateBitmapFromHICON(icon)
                .or_shell("아이콘 비트맵 읽기")?;
            let converter = wic.CreateFormatConverter().or_shell("비트맵 형식 변환기")?;
            converter
                .Initialize(
                    &source,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeMedianCut,
                )
                .or_shell("비트맵 형식 변환")?;
            target
                .CreateBitmapFromWicBitmap(&converter, None)
                .or_shell("Direct2D 비트맵 만들기")
        }
    }

    /// premultiplied BGRA 픽셀 (위에서 아래, 줄 간격 = 너비 x 4) → 비트맵 (U4 미리보기 열 썸네일, 장치 자원).
    pub(crate) fn bitmap_from_bgra(
        &mut self,
        width: u32,
        height: u32,
        bgra: &[u8],
    ) -> AppResult<ID2D1Bitmap> {
        self.ensure_target()?;
        let stride = width.saturating_mul(4);
        if width == 0 || height == 0 || bgra.len() < (stride as usize) * (height as usize) {
            return Err(AppError::unsupported("썸네일 픽셀 크기가 맞지 않습니다"));
        }
        let target = self
            .target
            .as_ref()
            .ok_or_else(|| AppError::unsupported("렌더 대상 없음"))?;
        let properties = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: BASE_DPI as f32,
            dpiY: BASE_DPI as f32,
        };
        // SAFETY: 살아 있는 그리기 대상, 픽셀 버퍼 길이는 위에서 확인 (호출 동안 유효, 복사됨).
        unsafe {
            target.CreateBitmap(
                D2D_SIZE_U { width, height },
                Some(bgra.as_ptr().cast()),
                stride,
                &properties,
            )
        }
        .or_shell("썸네일 비트맵 만들기")
    }

    /// 글자 배치의 실제 글자 폭 (픽셀, 맞춤 폭 측정 BR-C-25).
    pub(crate) fn layout_width(layout: &IDWriteTextLayout) -> f32 {
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: 살아 있는 배치, 지역 구조체에 받는다.
        match unsafe { layout.GetMetrics(&mut metrics) } {
            Ok(()) => metrics.widthIncludingTrailingWhitespace,
            Err(_) => 0.0,
        }
    }

    /// 창 핸들 (진단용).
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// 렌더 대상이 있는지 (진단용).
    pub fn has_target(&self) -> bool {
        self.target.is_some()
    }
}

/// 스왑 체인 백 버퍼를 장치 컨텍스트의 그리기 대상으로 (DPI 96 고정 = 물리 픽셀 좌표, NFR-15).
fn bind_back_buffer(dc: &ID2D1DeviceContext, chain: &IDXGISwapChain1) -> AppResult<()> {
    let properties = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_IGNORE,
        },
        dpiX: BASE_DPI as f32,
        dpiY: BASE_DPI as f32,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        ..Default::default()
    };
    // SAFETY: 살아 있는 스왑 체인의 버퍼 0 · 장치 컨텍스트, 지역 속성 구조체.
    unsafe {
        let surface: IDXGISurface = chain.GetBuffer(0).or_shell("스왑 체인 버퍼 얻기")?;
        let bitmap = dc
            .CreateBitmapFromDxgiSurface(&surface, Some(&properties))
            .or_shell("스왑 체인 비트맵 만들기")?;
        dc.SetTarget(&bitmap);
    }
    Ok(())
}
