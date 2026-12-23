//! tt-render: vẽ ảnh giao diện mẫu (golden renders) ra thư mục chỉ định.
//!
//! Mục đích:
//!  - Con người xem nhanh giao diện khi phát triển (không cần chạy app)
//!  - CI (GitHub Actions) tạo ảnh UI tự động sau mỗi lần build
//!  - Kiểm thử hồi quy thị giác: đổi code mà UI xấu đi sẽ thấy ngay
//!
//! Dùng: tt-render [thư_mục_đầu_ra]

use std::path::PathBuf;

use tt_core::config::{Config, VisMode};
use tt_core::dsp::SpectrumAnalyzer;
use tt_core::png::Rgba;
use tt_core::state::{AppState, Clock, MediaInfo};
use tt_core::stats::fake::FakeStats;
use tt_core::stats::StatsSource;
use tt_core::views::{render_bar, render_dashboard};

fn main() {
    let out_dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "screenshots".to_string());
    let dir = PathBuf::from(&out_dir);
    std::fs::create_dir_all(&dir).unwrap();
    let fonts = tt_core::FontBook::from_bytes(tt_core::fonts::REGULAR, tt_core::fonts::SEMIBOLD)
        .expect("font nhúng bị hỏng");

    // --- ảnh 1: DeskBar đang phát nhạc (phổ cột) ---
    let png = render_scene(&fonts, Scene::BarPlaying);
    let p = dir.join("thintab-bar.png");
    std::fs::write(&p, &png).unwrap();
    println!("[+] {} ({} bytes)", p.display(), png.len());

    // --- ảnh 2: Dashboard mở (chế độ phổ cột) ---
    let png = render_scene(&fonts, Scene::DashboardBars);
    let p = dir.join("thintab-dashboard.png");
    std::fs::write(&p, &png).unwrap();
    println!("[+] {} ({} bytes)", p.display(), png.len());

    // --- ảnh 3: Dashboard chế độ sóng Novata (viền đỏ + thân cam) ---
    let png = render_scene(&fonts, Scene::DashboardWave);
    let p = dir.join("thintab-wave.png");
    std::fs::write(&p, &png).unwrap();
    println!("[+] {} ({} bytes)", p.display(), png.len());

    // --- ảnh 4: thanh tĩnh lặng (trạng thái idle) ---
    let png = render_scene(&fonts, Scene::BarIdle);
    let p = dir.join("thintab-idle.png");
    std::fs::write(&p, &png).unwrap();
    println!("[+] {} ({} bytes)", p.display(), png.len());
}

enum Scene {
    BarPlaying,
    BarIdle,
    DashboardBars,
    DashboardWave,
}

/// Vẽ một cảnh thành PNG (nền gradient desktop giả lập cho dễ nhìn)
fn render_scene(fonts: &tt_core::FontBook, scene: Scene) -> Vec<u8> {
    let mut cfg = Config::default();
    let mut dash_open = false;
    let playing = match scene {
        Scene::BarPlaying => true,
        Scene::BarIdle => false,
        Scene::DashboardBars => {
            dash_open = true;
            true
        }
        Scene::DashboardWave => {
            dash_open = true;
            cfg.vis_mode = VisMode::Wave;
            true
        }
    };
    let mut st = AppState::new(cfg);
    st.scale = 2.0; // nét như DPI 200%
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
        title: Some("Giữa Những Rừng Sao".to_string()),
        artist: Some("Vũ.".to_string()),
        playing,
    };
    st.volume = 0.65;
    if dash_open {
        st.dash.t = 1.0;
        st.dash.open = true;
    }
    if playing {
        // nạp phổ giả lập: nhạc tổng hợp nhiều tầng tần số
        let mut an = SpectrumAnalyzer::new(st.cfg.vis_bars, 1024, 48_000.0);
        let n = 1024;
        let samples: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / 48_000.0;
                // nhạc giả lập nhiều tầng tần số + nhiễu nhẹ để phổ trông tự nhiên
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

    // khung: thanh + dashboard, đệm quanh
    let margin = 28.0 * st.scale;
    let mut probe = tt_core::Canvas::new(8, 8);
    let bar_w = render_bar(&mut probe, fonts, &mut st, 0.0, 0.0);
    let dash_w = 460.0 * st.scale;
    let dash_h = 584.0 * st.scale;
    let content_w = if dash_open { bar_w.max(dash_w) } else { bar_w };
    let content_h = if dash_open {
        44.0 * st.scale + 8.0 * st.scale + dash_h
    } else {
        44.0 * st.scale
    };
    let width = (content_w + margin * 2.0) as u32;
    let height = (content_h + margin * 2.0) as u32;

    let mut cv = tt_core::Canvas::new(width, height);
    // nền desktop giả: gradient xanh đêm -> tím nhạt
    paint_desktop(&mut cv);
    let x0 = ((width as f32 - content_w) * 0.5).floor();
    let scale = st.scale;
    let y0 = margin;
    render_bar(&mut cv, fonts, &mut st, x0, y0);
    if dash_open {
        render_dashboard(&mut cv, fonts, &mut st, x0, y0 + 44.0 * scale + 8.0 * scale);
    }

    // Canvas ARGB premultiplied -> RGBA thẳng cho PNG
    let mut img = Rgba {
        w: width,
        h: height,
        px: vec![0; (width as usize) * (height as usize) * 4],
    };
    for (i, &p) in cv.px.iter().enumerate() {
        let a = ((p >> 24) & 0xFF) as f32 / 255.0;
        let r = ((p >> 16) & 0xFF) as f32 / 255.0;
        let g = ((p >> 8) & 0xFF) as f32 / 255.0;
        let b = (p & 0xFF) as f32 / 255.0;
        let un = |v: f32| {
            if a > 0.0 {
                (v / a * 255.0).min(255.0) as u8
            } else {
                0
            }
        };
        img.px[i * 4] = un(r);
        img.px[i * 4 + 1] = un(g);
        img.px[i * 4 + 2] = un(b);
        img.px[i * 4 + 3] = (a * 255.0) as u8;
    }
    tt_core::png::encode(&img)
}

/// Nền desktop giả lập: gradient dọc + vài đốm sáng để thấy hiệu ứng kính
fn paint_desktop(cv: &mut tt_core::Canvas) {
    use tt_core::raster::{Color, Rect};
    let (w, h) = (cv.w as f32, cv.h as f32);
    cv.gradient_v_round_rect(
        Rect::new(0.0, 0.0, w, h),
        0.0,
        Color::rgb(0.078, 0.094, 0.157), // xanh đêm
        Color::rgb(0.145, 0.106, 0.204), // tím
    );
    // đốm sáng trang trí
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
