//! Soạn khung hình (DeskBar + Dashboard) và đẩy lên cửa sổ layered.
//!
//! Mọi thứ vẽ bằng tt-core (rasterizer phần mềm) rồi UpdateLayeredWindow
//! một lần duy nhất mỗi khung - không GPU, không driver, không v-sync.

#![cfg(windows)]

use tt_core::views::{render_bar, render_dashboard};

use crate::window::Wnd;

/// compose + blit; trả về true nếu đã vẽ
pub fn compose_and_blit(wnd: &mut Wnd) -> bool {
    let (screen_w, _screen_h) = crate::window::screen_size();

    // --- 1) đo trước bề rộng thanh (canvas thăm dò 1x1, rẻ như không) ---
    let (probe_w, scale, bar_h_f, dash_t) = {
        let mut st = wnd.state.lock().unwrap();
        let mut probe = tt_core::Canvas::new(1, 1);
        let mut w = render_bar(&mut probe, &wnd.fonts, &mut st, 0.0, 0.0);
        let dash_w = tt_core::views::dim::DASH_W * st.scale;
        if st.dash.t > 0.002 {
            w = w.max(dash_w);
        }
        (w, st.scale, st.cfg.bar_height as f32 * st.scale, st.dash.t)
    };

    // --- 2) kích thước cửa sổ vật lý ---
    let bar_h = bar_h_f.ceil() as i32;
    let dash_h = (600.0 * scale).ceil() as i32;
    let gap_f = 6.0 * scale;
    let gap = gap_f.ceil() as i32;
    let need_h = if dash_t > 0.002 {
        bar_h + gap + dash_h
    } else {
        bar_h
    };
    let win_w = probe_w.ceil() as i32;
    let win_h = need_h.max(8);

    // --- 3) giữ vị trí: thanh nằm giữa ngang (hoặc theo offset kéo) ---
    let new_x = screen_w / 2 - win_w / 2 + wnd.win_offset_x;
    let new_y = wnd.win_y.max(0);

    // --- 4) vẽ ---
    let mut canvas = std::mem::replace(&mut wnd.canvas, tt_core::Canvas::new(1, 1));
    if canvas.w != win_w.max(1) as u32 || canvas.h != win_h.max(1) as u32 {
        canvas = tt_core::Canvas::new(win_w.max(1) as u32, win_h.max(1) as u32);
    }
    canvas.clear();
    {
        let mut st = wnd.state.lock().unwrap();
        let bar_w = render_bar(
            &mut canvas,
            &wnd.fonts,
            &mut st,
            ((win_w as f32 - probe_w) / 2.0).max(0.0),
            0.0,
        );
        if st.dash.t > 0.002 {
            let dash_w = tt_core::views::dim::DASH_W * st.scale;
            let x = (win_w as f32 - dash_w) / 2.0;
            render_dashboard(&mut canvas, &wnd.fonts, &mut st, x, bar_h_f + gap_f);
        }
        let _ = bar_w;
    }
    wnd.canvas = canvas;

    // --- 5) UpdateLayeredWindow ---
    blit(wnd, new_x, new_y, win_w, win_h);
    true
}

/// Đẩy bộ đệm premultiplied ARGB lên cửa sổ (ULW_ALPHA)
fn blit(wnd: &mut Wnd, x: i32, y: i32, w: i32, h: i32) {
    use windows_sys::Win32::Foundation::{POINT, SIZE};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject,
        BI_RGB, DIB_RGB_COLORS,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, UpdateLayeredWindow, ULW_ALPHA,
    };
    unsafe {
        // BITMAPINFO cho DIB 32bpp top-down (tên trường giữ chuẩn Win32)
        #[allow(non_snake_case)]
        #[repr(C)]
        struct BmiHeader {
            biSize: u32,
            biWidth: i32,
            biHeight: i32,
            biPlanes: u16,
            biBitCount: u16,
            biCompression: u32,
            biSizeImage: u32,
            biXPelsPerMeter: i32,
            biYPelsPerMeter: i32,
            biClrUsed: u32,
            biClrImportant: u32,
        }
        let bmi = BmiHeader {
            biSize: std::mem::size_of::<BmiHeader>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let hdc = CreateCompatibleDC(std::ptr::null_mut());
        let dib = CreateDIBSection(
            hdc,
            &bmi as *const BmiHeader as *const windows_sys::Win32::Graphics::Gdi::BITMAPINFO,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if dib.is_null() || bits.is_null() {
            DeleteDC(hdc);
            return;
        }
        let old = SelectObject(hdc, dib.cast());
        // sao chép pixel: canvas u32 0xAARRGGBB (LE bytes B,G,R,A) = đúng layout DIB
        let src = wnd.canvas.px.as_ptr();
        let dst = bits as *mut u32;
        let n = (w as usize) * (h as usize);
        std::ptr::copy_nonoverlapping(src, dst, n.min(wnd.canvas.px.len()));
        GdiFlush();

        let pt_dst = POINT { x, y };
        let sz = SIZE { cx: w, cy: h };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = windows_sys::Win32::Graphics::Gdi::BLENDFUNCTION {
            BlendOp: 0, // AC_SRC_OVER
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1, // AC_SRC_ALPHA
        };
        let ok = UpdateLayeredWindow(
            wnd.hwnd,
            std::ptr::null_mut(),
            &pt_dst,
            &sz,
            hdc,
            &pt_src,
            0,
            &blend,
            ULW_ALPHA,
        );
        let _ = ok;

        SelectObject(hdc, old);
        DeleteObject(dib.cast());
        DeleteDC(hdc);
        // giữ lại vị trí mới cho các lần kéo
        if ok != 0 {
            wnd.win_x = x;
            wnd.win_y = y;
            wnd.win_w = w;
            wnd.win_h = h;
        }
        let _ = SetWindowPos;
    }
}

/// Chế độ --selftest: render ảnh UI rồi thoát (dùng cho CI chụp ảnh)
pub fn selftest(dir: Option<&str>) {
    // tái dùng logic của tt-render (thuần tt-core, chạy mọi nền tảng)
    let out = dir.unwrap_or("screenshots");
    println!("--selftest: vẽ ảnh UI ra thư mục {out}");
    let made = golden_renders(out);
    for (name, bytes) in made {
        println!("[+] {name} ({} bytes)", bytes.len());
    }
}

/// Bộ ảnh golden (dùng chung cho selftest.exe và tt-render)
pub fn golden_renders(out_dir: &str) -> Vec<(String, Vec<u8>)> {
    use tt_core::config::{Config, VisMode};
    use tt_core::dsp::SpectrumAnalyzer;
    use tt_core::png::Rgba;
    use tt_core::state::{AppState, Clock, MediaInfo};
    use tt_core::stats::fake::FakeStats;
    use tt_core::stats::StatsSource;

    let fonts = tt_core::FontBook::from_bytes(tt_core::fonts::REGULAR, tt_core::fonts::SEMIBOLD)
        .expect("font nhúng");
    let mut out = Vec::new();

    let scene = |cfg: Config, dash_open: bool, playing: bool| -> Vec<u8> {
        let mut st = AppState::new(cfg);
        st.scale = 2.0;
        st.clock = Clock {
            h: 14,
            m: 23,
            s: 8,
            wd: 2,
            d: 23,
            mo: 12,
            y: 2026,
        };
        st.stats = FakeStats::typical().sample();
        st.media = MediaInfo {
            title: Some("Giữa Những Rừng Sao".into()),
            artist: Some("Vũ.".into()),
            playing,
        };
        st.volume = 0.65;
        if dash_open {
            st.dash.t = 1.0;
            st.dash.open = true;
        }
        if playing {
            let mut an = SpectrumAnalyzer::new(st.cfg.vis_bars, 1024, 48_000.0);
            // nhạc giả lập nhiều tầng tần số + nhiễu nhẹ để phổ trông tự nhiên
            let samples: Vec<f32> = (0..1024)
                .map(|i| {
                    let t = i as f32 / 48_000.0;
                    let mut v = 0.0f32;
                    for (f, a) in [
                        (55.0, 0.22),
                        (110.0, 0.34),
                        (165.0, 0.18),
                        (220.0, 0.26),
                        (330.0, 0.16),
                        (440.0, 0.24),
                        (660.0, 0.12),
                        (880.0, 0.17),
                        (1320.0, 0.09),
                        (1760.0, 0.12),
                        (2640.0, 0.07),
                        (3520.0, 0.08),
                        (5280.0, 0.04),
                        (7040.0, 0.03),
                    ] {
                        v += (std::f32::consts::TAU * f * t).sin() * a;
                    }
                    v += ((i * 2654435761usize % 1000) as f32 / 1000.0 - 0.5) * 0.06;
                    v * 0.55
                })
                .collect();
            for _ in 0..24 {
                an.process(&samples, 1.0 / 60.0, st.cfg.sensitivity);
            }
            st.bands.copy_from_slice(&an.bands);
            st.peaks.copy_from_slice(&an.peaks);
            st.beat = an.beat;
            st.level = an.level;
            st.audio_active = true;
        }
        // khung
        let margin = 28.0 * st.scale;
        let mut probe = tt_core::Canvas::new(1, 1);
        let bar_w = render_bar(&mut probe, &fonts, &mut st, 0.0, 0.0);
        let dash_w = tt_core::views::dim::DASH_W * st.scale;
        let content_w = if dash_open { bar_w.max(dash_w) } else { bar_w };
        let bar_h = st.cfg.bar_height as f32 * st.scale;
        let dash_h = 600.0 * st.scale;
        let content_h = if dash_open {
            bar_h + 8.0 * st.scale + dash_h
        } else {
            bar_h
        };
        let w = (content_w + margin * 2.0) as u32;
        let h = (content_h + margin * 2.0) as u32;
        let mut cv = tt_core::Canvas::new(w, h);
        paint_desktop(&mut cv);
        let x0 = ((w as f32 - content_w) * 0.5).floor();
        render_bar(&mut cv, &fonts, &mut st, x0, margin);
        if dash_open {
            let scale = st.scale;
            render_dashboard(
                &mut cv,
                &fonts,
                &mut st,
                x0 + (content_w - dash_w) / 2.0,
                margin + bar_h + 8.0 * scale,
            );
        }
        // ARGB premult -> RGBA
        let mut img = Rgba {
            w,
            h,
            px: vec![0; (w as usize) * (h as usize) * 4],
        };
        for (i, &p) in cv.px.iter().enumerate() {
            let a = ((p >> 24) & 0xFF) as f32 / 255.0;
            let un = |v: f32| {
                if a > 0.0 {
                    (v / a * 255.0).min(255.0) as u8
                } else {
                    0
                }
            };
            img.px[i * 4] = un(((p >> 16) & 0xFF) as f32 / 255.0);
            img.px[i * 4 + 1] = un(((p >> 8) & 0xFF) as f32 / 255.0);
            img.px[i * 4 + 2] = un((p & 0xFF) as f32 / 255.0);
            img.px[i * 4 + 3] = (a * 255.0) as u8;
        }
        tt_core::png::encode(&img)
    };

    std::fs::create_dir_all(out_dir).ok();
    let items = [
        ("thintab-bar.png", Config::default(), false, true),
        ("thintab-dashboard.png", Config::default(), true, true),
        (
            "thintab-wave.png",
            {
                let mut c = Config::default();
                c.vis_mode = VisMode::Wave;
                c
            },
            true,
            true,
        ),
        ("thintab-idle.png", Config::default(), false, false),
    ];
    for (name, cfg, dash, playing) in items {
        let bytes = scene(cfg, dash, playing);
        std::fs::write(std::path::Path::new(out_dir).join(name), &bytes).ok();
        out.push((name.to_string(), bytes));
    }
    out
}

/// Nền desktop giả lập để thấy hiệu ứng kính trong ảnh golden
fn paint_desktop(cv: &mut tt_core::Canvas) {
    use tt_core::raster::{Color, Rect};
    let (w, h) = (cv.w as f32, cv.h as f32);
    cv.gradient_v_round_rect(
        Rect::new(0.0, 0.0, w, h),
        0.0,
        Color::rgb(0.078, 0.094, 0.157),
        Color::rgb(0.145, 0.106, 0.204),
    );
    cv.fill_circle(
        w * 0.18,
        h * 0.9,
        h * 0.35,
        Color::rgba(0.29, 0.33, 0.55, 0.20),
    );
    cv.fill_circle(
        w * 0.85,
        h * 0.12,
        h * 0.3,
        Color::rgba(0.4, 0.27, 0.5, 0.22),
    );
}
