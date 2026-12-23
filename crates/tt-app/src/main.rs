//! ThinTab - thanh tiện ích DeskBar + Dashboard cho Windows, viết 100% bằng Rust.
//!
//! Gộp hai ứng dụng gốc thành một file exe siêu nhẹ:
//!   ThinTab (C++ 46K dòng)  -> dashboard kính mờ, thống kê, pin, mạng
//!   Novata  (Electron 12K dòng) -> visualizer phổ/sóng theo âm thanh hệ thống
//!
//! Giảm CPU/RAM nhờ:
//!   - Vòng lặp sự kiện Win32 (không poll), FPS thích ứng 2..60
//!   - WASAPI loopback event-driven (0% CPU khi im lặng)
//!   - Vẽ phần mềm lên layered window (không D2D/D3D, không GPU)
//!   - Không cấp phát bộ nhớ trong vòng vẽ (canvas/analysis tái sử dụng)
//!   - panic=abort + LTO fat + strip: exe ~2-4MB, RAM ~10-15MB

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod media;
mod render;
mod rpc;
mod temp;
mod window;

use tt_core::stats::StatsSnapshot;

#[cfg(windows)]
use std::sync::atomic::AtomicBool;
#[cfg(windows)]
use std::sync::{Arc, Mutex};
#[cfg(windows)]
use tt_core::config::Config;
#[cfg(windows)]
use window::Wnd;

/// Dữ liệu chung giữa các luồng (ghi bởi luồng nền, đọc bởi luồng vẽ)
pub struct Shared {
    pub stats: StatsSnapshot,
    pub media: tt_core::state::MediaInfo,
    pub volume: f32,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            stats: StatsSnapshot::default(),
            media: tt_core::state::MediaInfo::default(),
            volume: 0.65,
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // --- chế độ render ảnh golden (CI / dev): vẽ UI rồi thoát ---
    if args.iter().any(|a| a == "--selftest") {
        #[cfg(windows)]
        {
            let dir = args
                .iter()
                .position(|a| a == "--selftest")
                .and_then(|i| args.get(i + 1))
                .cloned();
            render::selftest(dir.as_deref());
            return;
        }
        #[cfg(not(windows))]
        {
            eprintln!("--selftest chỉ dùng trên Windows; trên Linux hãy chạy: cargo run -p tt-core --bin tt-render");
            std::process::exit(1);
        }
    }

    #[cfg(windows)]
    {
        if !window::create_single_instance_mutex() {
            window::message_box_duplicated();
            return;
        }
        window::enable_dpi_awareness();
        window::lower_priority();
        // COM cho luồng UI (endpoint volume)
        unsafe {
            windows_sys::Win32::System::Com::CoInitializeEx(
                std::ptr::null_mut(),
                windows_sys::Win32::System::Com::COINIT_MULTITHREADED as u32,
            );
        }
        run_app();
    }
    #[cfg(not(windows))]
    {
        eprintln!("ThinTab chỉ chạy trên Windows. Dùng `cargo run -p tt-core --bin tt-render` để xem ảnh UI.");
        std::process::exit(1);
    }
}

#[cfg(windows)]
fn run_app() {
    // ---- cấu hình (portable: cạnh exe, fallback %APPDATA%) ----
    let cfg_path = window::config_path();
    let cfg = std::fs::read_to_string(&cfg_path)
        .map(|s| Config::parse(&s))
        .unwrap_or_default();

    // ---- trạng thái dùng chung ----
    let state = Arc::new(Mutex::new(tt_core::state::AppState::new(cfg)));
    let shared = Arc::new(Mutex::new(Shared::default()));
    let running = Arc::new(AtomicBool::new(true));
    let ring = Arc::new(tt_core::ringbuf::SpscRing::new(8192));

    // ---- luồng WASAPI loopback (bắt âm thanh hệ thống) ----
    audio::spawn_capture_thread(Arc::clone(&ring), Arc::clone(&running));

    // ---- luồng SMTC (tên bài hát đang phát, feature "smtc") ----
    media::spawn_smtc_thread(Arc::clone(&shared), Arc::clone(&running));

    // ---- luồng Discord Rich Presence (nhiệt độ CPU + RAM -> Discord) ----
    rpc::spawn_rpc_thread(
        Arc::clone(&state),
        Arc::clone(&shared),
        Arc::clone(&running),
    );

    // ---- cửa sổ + vòng lặp sự kiện ----
    // Wnd nằm trên heap (Box); WndProc tìm lại qua GWLP_USERDATA (chuẩn Win32)
    let mut wnd = Wnd::create(state, shared, ring, running, cfg_path);
    window::message_loop(wnd.as_mut());
    drop(wnd); // drop sau khi message_loop đã DestroyWindow hết tin nhắn

    unsafe {
        windows_sys::Win32::System::Com::CoUninitialize();
    }
}

/// Vẽ một khung hình: kéo dữ liệu mới từ các luồng nền -> cập nhật AppState -> render + blit
#[cfg(windows)]
pub fn frame_tick(wnd: &mut Wnd) -> bool {
    let t0 = std::time::Instant::now();
    let dt = t0
        .duration_since(wnd.last_frame)
        .as_secs_f32()
        .clamp(0.001, 0.25);
    wnd.last_frame = t0;

    let st_arc = wnd.state.clone();
    let mut st = st_arc.lock().unwrap();
    let shared_arc = wnd.shared.clone();
    let shared = shared_arc.lock().unwrap();

    // 1) đồng hồ
    let mut sys_time = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut sys_time) };
    st.clock.h = sys_time.wHour as u32;
    st.clock.m = sys_time.wMinute as u32;
    st.clock.s = sys_time.wSecond as u32;
    st.clock.wd = sys_time.wDayOfWeek as u32;
    st.clock.d = sys_time.wDay as u32;
    st.clock.mo = sys_time.wMonth as u32;
    st.clock.y = sys_time.wYear as u32;

    // 2) thống kê + media + âm lượng từ luồng nền
    st.stats = shared.stats.clone();
    st.media = shared.media.clone();
    st.volume = shared.volume;

    // 3) phổ âm: kéo mẫu mới nhất từ vòng đệm (analyzer là của luồng vẽ)
    let mut buf = [0.0f32; 1024];
    let got = wnd.ring.read_latest(&mut buf);
    if got > 0 {
        let n_bands = st.bands.len();
        let sens = st.cfg.sensitivity;
        wnd.analyzer.process(&buf, dt, sens);
        sync_bands(&mut st, &wnd.analyzer);
        let _ = n_bands;
        st.audio_active = true;
        wnd.last_audio = t0;
    } else if t0.duration_since(wnd.last_audio).as_secs_f32() > 2.5 {
        // hết nhạc: phổ tự rơi về 0 rồi hạ FPS
        let zeros = [0.0f32; 1024];
        wnd.analyzer.process(&zeros, dt, 0.0);
        sync_bands(&mut st, &wnd.analyzer);
        st.audio_active = false;
    }

    // 4) animation dashboard
    st.dash.tick(dt);

    // 5) vẽ + blit
    drop(shared);
    drop(st);
    render::compose_and_blit(wnd)
}

#[cfg(windows)]
fn sync_bands(st: &mut tt_core::state::AppState, an: &tt_core::dsp::SpectrumAnalyzer) {
    let n = st.bands.len().min(an.bands.len());
    let m = st.peaks.len().min(an.peaks.len());
    st.bands[..n].copy_from_slice(&an.bands[..n]);
    st.peaks[..m].copy_from_slice(&an.peaks[..m]);
    st.beat = an.beat;
    st.level = an.level;
}

/// Xử lý bấm vào một vùng tương tác
#[cfg(windows)]
pub fn activate_region(wnd: &mut Wnd, region: tt_core::state::Region) {
    use tt_core::state::Region;
    match region {
        Region::OpenDash | Region::CloseDash => {
            let mut st = wnd.state.lock().unwrap();
            st.dash.open = !st.dash.open;
            drop(st);
            wnd.sync_click_through();
        }
        Region::PlayPause => audio::media_key(audio::MediaKey::PlayPause),
        Region::Next => audio::media_key(audio::MediaKey::Next),
        Region::Prev => audio::media_key(audio::MediaKey::Prev),
        Region::VolumeSlider | Region::BarDrag | Region::Menu => {}
    }
}

/// Cập nhật con trỏ hover từ tọa độ chuột; trả về true nếu đổi (cần vẽ lại)
#[cfg(windows)]
pub fn update_hover(wnd: &mut Wnd, x: i32, y: i32) -> bool {
    use tt_core::state::PointerKind;
    let mut st = wnd.state.lock().unwrap();
    st.mouse = (x as f32, y as f32);
    let mut found = PointerKind::None;
    for (reg, rect) in &st.regions {
        if rect.contains(x as f32, y as f32) {
            found = PointerKind::Hover(*reg);
            break;
        }
    }
    if found != st.pointer {
        st.pointer = found;
        true
    } else {
        false
    }
}
