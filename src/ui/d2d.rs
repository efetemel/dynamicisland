use crate::config::theme::Color;
use windows::core::{Interface, Result, HSTRING};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1,
    ID2D1RoundedRectangleGeometry, ID2D1SolidColorBrush, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_BITMAP_BRUSH_PROPERTIES1, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1, D2D1_BRUSH_PROPERTIES, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_INTERPOLATION_MODE_LINEAR, D2D1_LAYER_PARAMETERS1, D2D1_ROUNDED_RECT,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_11_0,
    D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_REGULAR,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeLinear, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

pub fn to_d2d_color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStyle {
    Caption,
    CaptionWrap,
    Body,
    BodyMedium,
    Subtitle,
    Title,
    HeroClock,
    HeroDay,
    MetricValue,
    Micro,
    SectionLabel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

pub struct D2DRenderer {
    _d3d_device: ID3D11Device,
    pub d2d_factory: ID2D1Factory1,
    _d2d_device: ID2D1Device,
    pub dc: ID2D1DeviceContext,
    pub dwrite: IDWriteFactory,
    wic: IWICImagingFactory,
    dcomp_device: IDCompositionDevice,
    _dcomp_target: IDCompositionTarget,
    _dcomp_visual: IDCompositionVisual,
    swap_chain: IDXGISwapChain1,
    pub brush: ID2D1SolidColorBrush,
    width: u32,
    height: u32,
    dpi_scale: f32,

    // Cached text formats
    fmt_caption: IDWriteTextFormat,
    fmt_caption_wrap: IDWriteTextFormat,
    fmt_body: IDWriteTextFormat,
    fmt_body_med: IDWriteTextFormat,
    fmt_subtitle: IDWriteTextFormat,
    fmt_title: IDWriteTextFormat,
    fmt_hero: IDWriteTextFormat,
    fmt_hero_day: IDWriteTextFormat,
    fmt_metric: IDWriteTextFormat,
    fmt_micro: IDWriteTextFormat,
    fmt_section: IDWriteTextFormat,
}

impl D2DRenderer {
    pub fn new(hwnd: HWND, width: u32, height: u32, dpi_scale: f32) -> Result<Self> {
        let width = width.max(1);
        let height = height.max(1);

        let feature_levels = [
            D3D_FEATURE_LEVEL_11_1,
            D3D_FEATURE_LEVEL_11_0,
            D3D_FEATURE_LEVEL_10_0,
        ];

        let mut d3d_device: Option<ID3D11Device> = None;
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&feature_levels),
                D3D11_SDK_VERSION,
                Some(&mut d3d_device),
                None,
                None,
            )?;
        }
        let d3d_device = d3d_device.ok_or_else(|| windows::core::Error::from_win32())?;
        let dxgi_device: IDXGIDevice = d3d_device.cast()?;

        let d2d_factory: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let d2d_device = unsafe { d2d_factory.CreateDevice(&dxgi_device)? };
        let dc = unsafe { d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)? };

        let dxgi_adapter = unsafe { dxgi_device.GetAdapter()? };
        let dxgi_factory: IDXGIFactory2 = unsafe { dxgi_adapter.GetParent()? };

        let sc_desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };

        let swap_chain =
            unsafe { dxgi_factory.CreateSwapChainForComposition(&dxgi_device, &sc_desc, None)? };

        let dcomp_device: IDCompositionDevice = unsafe { DCompositionCreateDevice(&dxgi_device)? };
        let dcomp_target = unsafe { dcomp_device.CreateTargetForHwnd(hwnd, true)? };
        let dcomp_visual = unsafe { dcomp_device.CreateVisual()? };
        unsafe {
            dcomp_visual.SetContent(&swap_chain)?;
            dcomp_target.SetRoot(&dcomp_visual)?;
            dcomp_device.Commit()?;
        }

        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };

        let brush = unsafe {
            dc.CreateSolidColorBrush(&to_d2d_color(Color::from_rgb(255, 255, 255)), None)?
        };

        let fmt_caption = create_text_format(&dwrite, 11.5, DWRITE_FONT_WEIGHT_REGULAR, false)?;
        let fmt_caption_wrap = create_text_format(&dwrite, 11.5, DWRITE_FONT_WEIGHT_REGULAR, true)?;
        let fmt_body = create_text_format(&dwrite, 13.0, DWRITE_FONT_WEIGHT_REGULAR, false)?;
        let fmt_body_med = create_text_format(&dwrite, 13.0, DWRITE_FONT_WEIGHT_MEDIUM, false)?;
        let fmt_subtitle = create_text_format(&dwrite, 14.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?;
        let fmt_title = create_text_format(&dwrite, 16.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?;
        let fmt_hero = create_text_format(&dwrite, 34.0, DWRITE_FONT_WEIGHT_BOLD, false)?;
        let fmt_hero_day = create_text_format(&dwrite, 46.0, DWRITE_FONT_WEIGHT_BOLD, false)?;
        let fmt_metric = create_text_format(&dwrite, 20.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?;
        let fmt_micro = create_text_format(&dwrite, 10.5, DWRITE_FONT_WEIGHT_MEDIUM, false)?;
        let fmt_section = create_text_format(&dwrite, 11.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?;

        let mut renderer = Self {
            _d3d_device: d3d_device,
            d2d_factory,
            _d2d_device: d2d_device,
            dc,
            dwrite,
            wic,
            dcomp_device,
            _dcomp_target: dcomp_target,
            _dcomp_visual: dcomp_visual,
            swap_chain,
            brush,
            width,
            height,
            dpi_scale,
            fmt_caption,
            fmt_caption_wrap,
            fmt_body,
            fmt_body_med,
            fmt_subtitle,
            fmt_title,
            fmt_hero,
            fmt_hero_day,
            fmt_metric,
            fmt_micro,
            fmt_section,
        };
        renderer.bind_swap_chain_target()?;
        Ok(renderer)
    }

    fn bind_swap_chain_target(&mut self) -> Result<()> {
        unsafe {
            let surface: IDXGISurface = self.swap_chain.GetBuffer(0)?;
            let dpi = 96.0 * self.dpi_scale;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi,
                dpiY: dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let bitmap = self.dc.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
            self.dc.SetTarget(&bitmap);
            self.dc.SetDpi(dpi, dpi);
            self.dc
                .SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.dc
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        Ok(())
    }

    pub fn resize(&mut self, width: u32, height: u32, dpi_scale: f32) -> Result<()> {
        let width = width.max(1);
        let height = height.max(1);
        if self.width == width
            && self.height == height
            && (self.dpi_scale - dpi_scale).abs() < 0.01
        {
            return Ok(());
        }
        self.width = width;
        self.height = height;
        self.dpi_scale = dpi_scale;
        unsafe {
            self.dc.SetTarget(None);
            self.swap_chain
                .ResizeBuffers(2, width, height, DXGI_FORMAT_B8G8R8A8_UNORM, Default::default())?;
        }
        self.bind_swap_chain_target()?;
        unsafe {
            self.dcomp_device.Commit()?;
        }
        Ok(())
    }

    pub fn begin_draw(&self) {
        unsafe {
            self.dc.BeginDraw();
            self.dc.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
        }
    }

    /// Ends draw and presents with VSync. Returns `true` if the D2D/DXGI target was lost.
    pub fn end_draw(&self) -> bool {
        const D2DERR_RECREATE_TARGET_HR: i32 = 0x8899000Cu32 as i32;
        const DXGI_ERROR_DEVICE_REMOVED_HR: i32 = 0x887A0005u32 as i32;
        const DXGI_ERROR_DEVICE_RESET_HR: i32 = 0x887A0007u32 as i32;
        unsafe {
            let res = self.dc.EndDraw(None, None);
            let phr = self.swap_chain.Present(1, Default::default());
            matches!(res, Err(ref e) if e.code().0 == D2DERR_RECREATE_TARGET_HR)
                || phr.0 == DXGI_ERROR_DEVICE_REMOVED_HR
                || phr.0 == DXGI_ERROR_DEVICE_RESET_HR
        }
    }

    /// Presents without blocking for VSync (used when externally paced by DwmFlush).
    /// Returns `true` if the D2D/DXGI target was lost.
    pub fn end_draw_immediate(&self) -> bool {
        const D2DERR_RECREATE_TARGET_HR: i32 = 0x8899000Cu32 as i32;
        const DXGI_ERROR_DEVICE_REMOVED_HR: i32 = 0x887A0005u32 as i32;
        const DXGI_ERROR_DEVICE_RESET_HR: i32 = 0x887A0007u32 as i32;
        unsafe {
            let res = self.dc.EndDraw(None, None);
            let phr = self.swap_chain.Present(0, Default::default());
            matches!(res, Err(ref e) if e.code().0 == D2DERR_RECREATE_TARGET_HR)
                || phr.0 == DXGI_ERROR_DEVICE_REMOVED_HR
                || phr.0 == DXGI_ERROR_DEVICE_RESET_HR
        }
    }

    pub fn set_brush(&self, color: Color) {
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
        }
    }

    pub fn fill_rounded_rect(&self, r: D2D_RECT_F, radius: f32, color: Color) {
        self.set_brush(color);
        let rr = D2D1_ROUNDED_RECT {
            rect: r,
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.dc.FillRoundedRectangle(&rr, &self.brush);
        }
    }

    pub fn stroke_rounded_rect(&self, r: D2D_RECT_F, radius: f32, width: f32, color: Color) {
        if width <= 0.05 {
            return;
        }
        self.set_brush(color);
        let rr = D2D1_ROUNDED_RECT {
            rect: r,
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.dc.DrawRoundedRectangle(&rr, &self.brush, width, None);
        }
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, radius: f32, color: Color) {
        self.set_brush(color);
        let el = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.dc.FillEllipse(&el, &self.brush);
        }
    }

    pub fn stroke_circle(&self, cx: f32, cy: f32, radius: f32, stroke: f32, color: Color) {
        self.set_brush(color);
        let el = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.dc.DrawEllipse(&el, &self.brush, stroke, None);
        }
    }

    pub fn draw_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Color) {
        self.set_brush(color);
        unsafe {
            self.dc.DrawLine(
                D2D_POINT_2F { x: x1, y: y1 },
                D2D_POINT_2F { x: x2, y: y2 },
                &self.brush,
                width,
                None,
            );
        }
    }

    pub fn draw_text(
        &self,
        text: &str,
        r: D2D_RECT_F,
        style: TextStyle,
        color: Color,
        align: TextAlign,
        v_center: bool,
    ) {
        if text.is_empty() {
            return;
        }
        let fmt = match style {
            TextStyle::Caption => &self.fmt_caption,
            TextStyle::CaptionWrap => &self.fmt_caption_wrap,
            TextStyle::Body => &self.fmt_body,
            TextStyle::BodyMedium => &self.fmt_body_med,
            TextStyle::Subtitle => &self.fmt_subtitle,
            TextStyle::Title => &self.fmt_title,
            TextStyle::HeroClock => &self.fmt_hero,
            TextStyle::HeroDay => &self.fmt_hero_day,
            TextStyle::MetricValue => &self.fmt_metric,
            TextStyle::Micro => &self.fmt_micro,
            TextStyle::SectionLabel => &self.fmt_section,
        };
        self.set_brush(color);
        let h_align = match align {
            TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
            TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
        };
        let v_align = if v_center {
            DWRITE_PARAGRAPH_ALIGNMENT_CENTER
        } else {
            DWRITE_PARAGRAPH_ALIGNMENT_NEAR
        };
        // Zero-allocation stack buffer for 99% of UI labels (<= 128 UTF-16 units)
        let mut stack_buf = [0u16; 128];
        let mut stack_len = 0usize;
        let mut overflow = false;
        for unit in text.encode_utf16() {
            if stack_len < stack_buf.len() {
                stack_buf[stack_len] = unit;
                stack_len += 1;
            } else {
                overflow = true;
                break;
            }
        }
        unsafe {
            let _ = fmt.SetTextAlignment(h_align);
            let _ = fmt.SetParagraphAlignment(v_align);
            if !overflow {
                self.dc.DrawText(
                    &stack_buf[..stack_len],
                    fmt,
                    &r,
                    &self.brush,
                    Default::default(),
                    Default::default(),
                );
            } else {
                let wide: Vec<u16> = text.encode_utf16().collect();
                self.dc.DrawText(
                    &wide,
                    fmt,
                    &r,
                    &self.brush,
                    Default::default(),
                    Default::default(),
                );
            }
        }
    }

    pub fn draw_sparkline(
        &self,
        r: D2D_RECT_F,
        values: &std::collections::VecDeque<f32>,
        min_max_floor: f32,
        color: Color,
    ) {
        let n = values.len();
        if n < 2 {
            return;
        }
        let max_v = values
            .iter()
            .copied()
            .fold(min_max_floor, f32::max)
            .max(0.001);
        let w = (r.right - r.left).max(1.0);
        let h = (r.bottom - r.top).max(1.0);
        let step_x = w / (n - 1) as f32;

        self.set_brush(color);
        for i in 0..(n - 1) {
            let v1 = (values[i] / max_v).clamp(0.0, 1.0);
            let v2 = (values[i + 1] / max_v).clamp(0.0, 1.0);
            let x1 = r.left + i as f32 * step_x;
            let y1 = r.bottom - v1 * h;
            let x2 = r.left + (i + 1) as f32 * step_x;
            let y2 = r.bottom - v2 * h;
            unsafe {
                self.dc.DrawLine(
                    D2D_POINT_2F { x: x1, y: y1 },
                    D2D_POINT_2F { x: x2, y: y2 },
                    &self.brush,
                    1.6,
                    None,
                );
            }
        }
    }

    pub fn decode_bitmap(&self, bytes: &[u8]) -> Option<ID2D1Bitmap1> {
        self.decode_bitmap_with_accent(bytes).map(|(bmp, _)| bmp)
    }

    pub fn decode_bitmap_with_accent(&self, bytes: &[u8]) -> Option<(ID2D1Bitmap1, Color)> {
        unsafe {
            let stream = self.wic.CreateStream().ok()?;
            stream.InitializeFromMemory(bytes).ok()?;
            let decoder = self
                .wic
                .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
                .ok()?;
            let frame = decoder.GetFrame(0).ok()?;
            let converter = self.wic.CreateFormatConverter().ok()?;
            converter
                .Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )
                .ok()?;

            let dominant = extract_dominant_color(&self.wic, &converter);
            let bmp = self.dc.CreateBitmapFromWicBitmap(&converter, None).ok()?;
            Some((bmp, dominant))
        }
    }

    pub fn create_bitmap_from_bgra(
        &self,
        width: u32,
        height: u32,
        bgra: &[u8],
    ) -> Option<ID2D1Bitmap1> {
        if width == 0 || height == 0 || bgra.len() < (width as usize) * (height as usize) * 4 {
            return None;
        }
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: Default::default(),
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            self.dc
                .CreateBitmap(
                    windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U { width, height },
                    Some(bgra.as_ptr() as *const _),
                    width * 4,
                    &props,
                )
                .ok()
        }
    }

    pub fn push_rounded_clip(&self, r: D2D_RECT_F, radius: f32) -> Option<ID2D1RoundedRectangleGeometry> {
        let rr = D2D1_ROUNDED_RECT {
            rect: r,
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            let geom = self.d2d_factory.CreateRoundedRectangleGeometry(&rr).ok()?;
            let params = D2D1_LAYER_PARAMETERS1 {
                contentBounds: r,
                geometricMask: std::mem::ManuallyDrop::new(Some(geom.cast().ok()?)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: windows_numerics_identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: Default::default(),
            };
            self.dc.PushLayer(&params, None);
            // Drop the ManuallyDrop reference count carefully by taking it back
            let _ = std::mem::ManuallyDrop::into_inner(params.geometricMask);
            Some(geom)
        }
    }

    pub fn pop_clip(&self) {
        unsafe {
            self.dc.PopLayer();
        }
    }

    pub fn push_rect_clip(&self, r: D2D_RECT_F) {
        unsafe {
            self.dc
                .PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
    }

    pub fn pop_rect_clip(&self) {
        unsafe {
            self.dc.PopAxisAlignedClip();
        }
    }

    /// Fast, zero-layer aspect-fill rounded bitmap draw via ID2D1BitmapBrush1.
    pub fn draw_bitmap_rounded(&self, bmp: &ID2D1Bitmap1, dst: D2D_RECT_F, radius: f32) {
        unsafe {
            let size = bmp.GetSize();
            let bw = size.width.max(1.0);
            let bh = size.height.max(1.0);
            let dw = (dst.right - dst.left).max(1.0);
            let dh = (dst.bottom - dst.top).max(1.0);
            let scale = (dw / bw).max(dh / bh);
            let tx = dst.left + (dw - bw * scale) * 0.5;
            let ty = dst.top + (dh - bh * scale) * 0.5;

            let bmp_props = D2D1_BITMAP_BRUSH_PROPERTIES1 {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
            };
            let brush_props = D2D1_BRUSH_PROPERTIES {
                opacity: 1.0,
                transform: windows::Foundation::Numerics::Matrix3x2 {
                    M11: scale,
                    M12: 0.0,
                    M21: 0.0,
                    M22: scale,
                    M31: tx,
                    M32: ty,
                },
            };
            if let Ok(bbrush) = self
                .dc
                .CreateBitmapBrush(bmp, Some(&bmp_props), Some(&brush_props))
            {
                let rr = D2D1_ROUNDED_RECT {
                    rect: dst,
                    radiusX: radius,
                    radiusY: radius,
                };
                self.dc.FillRoundedRectangle(&rr, &bbrush);
            }
        }
    }

    /// Stretch-to-fill rounded bitmap draw (1:1 UV mapping, ideal for SV/Hue color pickers).
    pub fn draw_bitmap_stretch_rounded(&self, bmp: &ID2D1Bitmap1, dst: D2D_RECT_F, radius: f32) {
        unsafe {
            let size = bmp.GetSize();
            let bw = size.width.max(1.0);
            let bh = size.height.max(1.0);
            let dw = (dst.right - dst.left).max(1.0);
            let dh = (dst.bottom - dst.top).max(1.0);
            let sx = dw / bw;
            let sy = dh / bh;

            let bmp_props = D2D1_BITMAP_BRUSH_PROPERTIES1 {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
            };
            let brush_props = D2D1_BRUSH_PROPERTIES {
                opacity: 1.0,
                transform: windows::Foundation::Numerics::Matrix3x2 {
                    M11: sx,
                    M12: 0.0,
                    M21: 0.0,
                    M22: sy,
                    M31: dst.left,
                    M32: dst.top,
                },
            };
            if let Ok(bbrush) = self
                .dc
                .CreateBitmapBrush(bmp, Some(&bmp_props), Some(&brush_props))
            {
                let rr = D2D1_ROUNDED_RECT {
                    rect: dst,
                    radiusX: radius,
                    radiusY: radius,
                };
                self.dc.FillRoundedRectangle(&rr, &bbrush);
            }
        }
    }

    /// Aspect-fit transparent bitmap draw with opacity (ideal for product PNGs).
    pub fn draw_bitmap_contain(&self, bmp: &ID2D1Bitmap1, dst: D2D_RECT_F, opacity: f32) {
        unsafe {
            let size = bmp.GetSize();
            let bw = size.width.max(1.0);
            let bh = size.height.max(1.0);
            let dw = (dst.right - dst.left).max(1.0);
            let dh = (dst.bottom - dst.top).max(1.0);
            let scale = (dw / bw).min(dh / bh);
            let fw = bw * scale;
            let fh = bh * scale;
            let fx = dst.left + (dw - fw) * 0.5;
            let fy = dst.top + (dh - fh) * 0.5;
            let fit = rect(fx, fy, fw, fh);
            self.dc.DrawBitmap(
                bmp,
                Some(&fit),
                opacity.clamp(0.0, 1.0),
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
    }
}

fn extract_dominant_color(
    wic: &IWICImagingFactory,
    converter: &windows::Win32::Graphics::Imaging::IWICFormatConverter,
) -> Color {
    unsafe {
        let mut orig_w = 0u32;
        let mut orig_h = 0u32;
        if converter.GetSize(&mut orig_w, &mut orig_h).is_err() || orig_w == 0 || orig_h == 0 {
            return Color::from_rgb(56, 169, 232);
        }
        // Downscale to <= 32x32 via WIC so we only allocate ~4 KB instead of up to 32 MB
        let sw = orig_w.min(32).max(1);
        let sh = orig_h.min(32).max(1);
        let stride = sw * 4;
        let total = (stride as usize).saturating_mul(sh as usize);
        let mut buf = vec![0u8; total];
        let copied = if let Ok(scaler) = wic.CreateBitmapScaler() {
            if scaler
                .Initialize(converter, sw, sh, WICBitmapInterpolationModeLinear)
                .is_ok()
            {
                scaler.CopyPixels(std::ptr::null(), stride, &mut buf).is_ok()
            } else {
                false
            }
        } else {
            false
        };
        if !copied {
            return Color::from_rgb(56, 169, 232);
        }
        let w = sw;
        let h = sh;
        let step_x = 1usize;
        let step_y = 1usize;
        let mut sum_r = 0.0f32;
        let mut sum_g = 0.0f32;
        let mut sum_b = 0.0f32;
        let mut sum_w = 0.0f32;

        let mut avg_r = 0.0f32;
        let mut avg_g = 0.0f32;
        let mut avg_b = 0.0f32;
        let mut avg_n = 0.0f32;

        let mut y = 0usize;
        while y < h as usize {
            let mut x = 0usize;
            while x < w as usize {
                let off = (y * (w as usize) + x) * 4;
                let b = buf[off] as f32 / 255.0;
                let g = buf[off + 1] as f32 / 255.0;
                let r = buf[off + 2] as f32 / 255.0;
                let a = buf[off + 3] as f32 / 255.0;
                if a > 0.5 {
                    avg_r += r;
                    avg_g += g;
                    avg_b += b;
                    avg_n += 1.0;

                    let max_c = r.max(g).max(b);
                    let min_c = r.min(g).min(b);
                    let sat = if max_c > 0.001 {
                        (max_c - min_c) / max_c
                    } else {
                        0.0
                    };
                    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    // Prefer colorful mid-tone pixels over black bars or pure white backgrounds
                    if lum > 0.08 && lum < 0.90 && sat > 0.14 {
                        let weight = sat * sat * (1.0 - (lum - 0.5).abs());
                        sum_r += r * weight;
                        sum_g += g * weight;
                        sum_b += b * weight;
                        sum_w += weight;
                    }
                }
                x += step_x;
            }
            y += step_y;
        }

        if sum_w > 0.01 {
            Color {
                r: (sum_r / sum_w).clamp(0.0, 1.0),
                g: (sum_g / sum_w).clamp(0.0, 1.0),
                b: (sum_b / sum_w).clamp(0.0, 1.0),
                a: 1.0,
            }
        } else if avg_n > 0.0 {
            Color {
                r: (avg_r / avg_n).clamp(0.0, 1.0),
                g: (avg_g / avg_n).clamp(0.0, 1.0),
                b: (avg_b / avg_n).clamp(0.0, 1.0),
                a: 1.0,
            }
        } else {
            Color::from_rgb(56, 169, 232)
        }
    }
}

fn windows_numerics_identity() -> windows::Foundation::Numerics::Matrix3x2 {
    windows::Foundation::Numerics::Matrix3x2 {
        M11: 1.0,
        M12: 0.0,
        M21: 0.0,
        M22: 1.0,
        M31: 0.0,
        M32: 0.0,
    }
}

fn create_text_format(
    dwrite: &IDWriteFactory,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
    wrap: bool,
) -> Result<IDWriteTextFormat> {
    unsafe {
        let fmt = dwrite.CreateTextFormat(
            &HSTRING::from("Segoe UI Variable Text"),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            &HSTRING::from("tr-TR"),
        )?;
        fmt.SetWordWrapping(if wrap {
            DWRITE_WORD_WRAPPING_WRAP
        } else {
            DWRITE_WORD_WRAPPING_NO_WRAP
        })?;
        let ellipsis = dwrite.CreateEllipsisTrimmingSign(&fmt)?;
        let trimming = DWRITE_TRIMMING {
            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
            delimiter: 0,
            delimiterCount: 0,
        };
        fmt.SetTrimming(&trimming, &ellipsis)?;
        Ok(fmt)
    }
}
