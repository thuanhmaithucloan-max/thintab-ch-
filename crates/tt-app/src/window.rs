//! Cửa sổ Win32 layered (kính trong suốt từng pixel), khay hệ thống, menu,
//! phím tắt toàn cục, tự khởi động, DPI - toàn bộ qua windows-sys thuần Rust.

#![cfg(windows)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tt_core::state::{AppState, PointerKind, Region};

use crate::audio;
use crate::frame_tick;
use crate::Shared;
use crate::{activate_region, update_hover};

/// ID lệnh menu
pub mod menu_cmd_id {
    pub const DASH: u32 = 100;
    pub const VIS_BARS: u32 = 101;
    pub const VIS_WAVE: u32 = 102;
    pub const LOOK_GLASS: u32 = 103;
    pub const LOOK_SOLID: u32 = 104;
    pub const LANG_VI: u32 = 105;
    pub const LANG_EN: u32 = 106;
    pub const CLICK_THROUGH: u32 = 107;
    pub const AUTOSTART: u32 = 108;
    pub const DISCORD_RPC: u32 = 109;
    pub const QUIT: u32 = 110;
}

/// ID timer
const TIMER_FRAME: usize = 1;
const TIMER_STATS: usize = 2;
const TIMER_TOPMOST: usize = 3;

/// Thông điệp khay hệ thống
const WM_TRAY: u32 = 0x8000; // WM_APP
const WM_NCLBUTTONDOWN: u32 = 0x00A1;

pub struct Wnd {
    pub hwnd: windows_sys::Win32::Foundation::HWND,
    pub state: Arc<Mutex<AppState>>,
    pub shared: Arc<Mutex<Shared>>,
    pub ring: Arc<tt_core::ringbuf::SpscRing>,
    pub running: Arc<AtomicBool>,
    pub cfg_path: std::path::PathBuf,
    /// thời điểm âm thanh cuối cùng
    pub last_audio: std::time::Instant,
    /// khoảng timer hiện tại (ms) để tránh gọi SetTimer lặp
    cur_interval: u32,
    /// đang kéo thanh trượt âm lượng
    dragging_volume: bool,
    drag_track: Option<tt_core::raster::Rect>,
    /// phông + canvas + analyzer (thuộc luồng vẽ, tái sử dụng)
    pub fonts: tt_core::FontBook,
    pub canvas: tt_core::Canvas,
    pub analyzer: tt_core::dsp::SpectrumAnalyzer,
    pub last_frame: std::time::Instant,
    /// vị trí cửa sổ (vật lý, px)
    pub win_x: i32,
    pub win_y: i32,
    pub win_w: i32,
    pub win_h: i32,
    /// offset ngang do người dùng kéo (px vật lý)
    pub win_offset_x: i32,
    taskbar_created_msg: u32,
    tray_added: bool,
}

/// Lấy Wnd gắn với cửa sổ — đúng chuẩn Win32 như bản gốc C++ ThinTab
/// (board.cpp / stage.cpp / drawer.cpp đều dùng GWLP_USERDATA):
/// con trỏ Wnd (heap) được truyền qua lpParam của CreateWindowExW,
/// lưu vào GWLP_USERDATA lúc WM_NCCREATE, WndProc đọc ra mỗi tin nhắn.
/// Không có biến toàn cục -> không bao giờ có con trỏ chết.
///
/// An toàn: Wnd được Box trước khi tạo cửa sổ, các tin nhắn phát sinh
/// trong lúc tạo (WM_NCCREATE/WM_CREATE...) chỉ dùng hwnd tham số.
unsafe fn wnd_ptr(hwnd: windows_sys::Win32::Foundation::HWND) -> Option<&'static mut Wnd> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, GWLP_USERDATA};
    let p = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut Wnd;
    if p.is_null() {
        None
    } else {
        Some(unsafe { &mut *p })
    }
}

// ---------------------------------------------------------------------------
// Khởi tạo cấp tiến trình
// ---------------------------------------------------------------------------

pub fn create_single_instance_mutex() -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let name: Vec<u16> = "Local\\ThinTab.SingleInstance\0".encode_utf16().collect();
    unsafe {
        let _h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        GetLastError() != ERROR_ALREADY_EXISTS
    }
}

pub fn message_box_duplicated() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};
    let msg: Vec<u16> =
        "ThinTab đang chạy rồi!\n\nKiểm tra biểu tượng khay hệ thống (góc phải dưới màn hình)."
            .encode_utf16()
            .chain([0])
            .collect();
    let title: Vec<u16> = "ThinTab".encode_utf16().chain([0]).collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            msg.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        )
    };
}

pub fn enable_dpi_awareness() {
    use windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext;
    // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = ((HANDLE)-4)
    let ctx = -4isize as *mut core::ffi::c_void;
    unsafe { SetProcessDpiAwarenessContext(ctx) };
}

/// Ưu tiên tiến trình thấp để không giành CPU của game/ứng dụng khác
pub fn lower_priority() {
    tt_core::stats::win::lower_process_priority();
}

/// Đường dẫn cấu hình: cạnh exe (portable) -> fallback %APPDATA%\ThinTab
pub fn config_path() -> std::path::PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    if let Some(dir) = exe.parent() {
        let ini = dir.join("thintab.ini");
        if ini.exists() {
            return ini;
        }
        if std::fs::write(&ini, b"").is_ok() {
            let _ = std::fs::remove_file(&ini);
            return ini;
        }
    }
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    let dir = std::path::PathBuf::from(appdata).join("ThinTab");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("thintab.ini")
}

// ---------------------------------------------------------------------------
// Tự khởi động (HKCU\...\Run)
// ---------------------------------------------------------------------------

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

#[allow(dead_code)] // dùng khi thêm mục hiển thị trạng thái autostart vào menu
pub fn autostart_enabled() -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let subkey: Vec<u16> = RUN_KEY.encode_utf16().collect();
    let value: Vec<u16> = "ThinTab".encode_utf16().chain([0]).collect();
    let mut buf = [0u16; 512];
    let mut cb = std::mem::size_of_val(&buf) as u32;
    let hr = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut cb,
        )
    };
    hr == 0
}

pub fn set_autostart(on: bool) -> bool {
    use windows_sys::Win32::System::Registry::{
        RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER,
    };
    let subkey: Vec<u16> = RUN_KEY.encode_utf16().collect();
    let value: Vec<u16> = "ThinTab".encode_utf16().chain([0]).collect();
    if on {
        let exe = std::env::current_exe().unwrap_or_default();
        let cmd = format!("\"{}\" --boot", exe.display());
        let data: Vec<u16> = cmd.encode_utf16().chain([0]).collect();
        let hr = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                value.as_ptr(),
                1, // REG_SZ
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        };
        hr == 0
    } else {
        let hr = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, subkey.as_ptr(), value.as_ptr()) };
        hr == 0 || hr == 2 // ERROR_FILE_NOT_FOUND coi như xong
    }
}

// ---------------------------------------------------------------------------
// Cửa sổ + vòng đời
// ---------------------------------------------------------------------------

impl Wnd {
    /// Tạo cửa sổ + trả về Wnd nằm trên HEAP (Box).
    /// Con trỏ Wnd được truyền qua lpParam của CreateWindowExW rồi lưu vào
    /// GWLP_USERDATA lúc WM_NCCREATE — đúng chuẩn Win32 như bản gốc C++
    /// (board.cpp / stage.cpp), không dùng biến toàn cục.
    /// (v1.1.0 từng để Wnd trên stack + con trỏ tĩnh: hàm create() trả về là
    /// con trỏ chết ngay -> WndProc deref rác -> app tự thoát sau ~0.5s.)
    pub fn create(
        state: Arc<Mutex<AppState>>,
        shared: Arc<Mutex<Shared>>,
        ring: Arc<tt_core::ringbuf::SpscRing>,
        running: Arc<AtomicBool>,
        cfg_path: std::path::PathBuf,
    ) -> Box<Wnd> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, RegisterClassExW, RegisterWindowMessageW, SetWindowPos, HWND_TOPMOST,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, WNDCLASSEXW, WS_EX_LAYERED,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        };
        let taskbar_created_msg = unsafe {
            let name: Vec<u16> = "TaskbarCreated\0".encode_utf16().collect();
            RegisterWindowMessageW(name.as_ptr())
        };

        let class_name: Vec<u16> = "ThinTabWnd\0".encode_utf16().collect();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: module_handle(),
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        unsafe { RegisterClassExW(&wc) };
        let (scale, bar_h) = {
            let st = state.lock().unwrap();
            let s = query_dpi_scale();
            (s, (st.cfg.bar_height as f32 * s).ceil() as i32)
        };
        let (screen_w, _screen_h) = screen_size();
        let probe_w = (900.0 * scale) as i32;
        let win_x = screen_w / 2 - probe_w / 2;
        let win_y = (8.0 * scale) as i32;

        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let title: Vec<u16> = "ThinTab\0".encode_utf16().collect();

        // CẤP PHÁT HEAP TRƯỚC KHI TẠO CỬA SỔ (chuẩn bản gốc C++):
        // con trỏ Wnd đi qua lpParam -> WM_NCCREATE lưu vào GWLP_USERDATA.
        // hwnd để null, gán lại ngay sau CreateWindowExW trả về.
        let mut wnd = Box::new(Wnd {
            hwnd: std::ptr::null_mut(),
            state,
            shared,
            ring,
            running,
            cfg_path,
            last_audio: std::time::Instant::now() - std::time::Duration::from_secs(10),
            cur_interval: 0,
            dragging_volume: false,
            drag_track: None,
            fonts: tt_core::FontBook::from_bytes(tt_core::fonts::REGULAR, tt_core::fonts::SEMIBOLD)
                .expect("font nhúng bị hỏng"),
            canvas: tt_core::Canvas::new(1, 1),
            analyzer: tt_core::dsp::SpectrumAnalyzer::new(64, 1024, 48_000.0),
            last_frame: std::time::Instant::now(),
            win_x,
            win_y,
            win_w: probe_w,
            win_h: bar_h,
            win_offset_x: 0,
            taskbar_created_msg,
            tray_added: false,
        });

        let hwnd = unsafe {
            CreateWindowExW(
                ex,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                win_x,
                win_y,
                probe_w,
                bar_h,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                module_handle(),
                &mut *wnd as *mut Wnd as *const core::ffi::c_void, // lpParam -> GWLP_USERDATA
            )
        };
        assert!(!hwnd.is_null(), "không tạo được cửa sổ ThinTab");
        wnd.hwnd = hwnd;
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }

        wnd.tray_add();
        wnd.register_hotkey();
        wnd.reset_timers(true);
        wnd
    }

    fn register_hotkey(&mut self) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            RegisterHotKey, MOD_ALT, MOD_CONTROL, VK_SPACE,
        };
        unsafe { RegisterHotKey(self.hwnd, 1, MOD_CONTROL | MOD_ALT, VK_SPACE as u32) };
    }

    /// FPS thích ứng: chọn interval theo trạng thái, chỉ SetTimer khi đổi
    pub fn reset_timers(&mut self, force: bool) {
        use windows_sys::Win32::UI::WindowsAndMessaging::SetTimer;
        let (fps,) = {
            let st = self.state.lock().unwrap();
            let active = st.audio_active
                || st.animating()
                || st.dash.open
                || st.pointer != PointerKind::None;
            (if active {
                st.cfg.fps_active
            } else {
                st.cfg.fps_idle
            },)
        };
        let interval = (1000 / fps.max(1)).clamp(8, 1000);
        if force || interval != self.cur_interval {
            unsafe { SetTimer(self.hwnd, TIMER_FRAME, interval as _, None) };
            self.cur_interval = interval;
        }
        unsafe {
            SetTimer(self.hwnd, TIMER_STATS, 1000, None);
            SetTimer(self.hwnd, TIMER_TOPMOST, 5000, None);
        }
    }

    // ---- khay hệ thống ----

    fn tray_add(&mut self) {
        use windows_sys::Win32::UI::Shell::{
            Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NOTIFYICONDATAW,
        };
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: window_icon(),
            ..unsafe { std::mem::zeroed() }
        };
        let tip: Vec<u16> = "ThinTab".encode_utf16().collect();
        for (i, c) in tip.iter().take(127).enumerate() {
            nid.szTip[i] = *c;
        }
        self.tray_added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) } != 0;
    }

    fn tray_remove(&mut self) {
        use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIM_DELETE, NOTIFYICONDATAW};
        if !self.tray_added {
            return;
        }
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            ..unsafe { std::mem::zeroed() }
        };
        unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
        self.tray_added = false;
    }

    /// Menu chuột phải / khay hệ thống
    pub fn show_menu(&mut self) {
        use tt_core::config::{Look, VisMode};
        use tt_core::i18n::{t, Lang, StrId};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, SetForegroundWindow,
            TrackPopupMenuEx, MF_CHECKED, MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
            TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
        };
        let (lang, vis, look, ct, auto, dash_open, rpc_on) = {
            let st = self.state.lock().unwrap();
            (
                st.cfg.lang,
                st.cfg.vis_mode,
                st.cfg.look,
                st.cfg.click_through,
                st.cfg.autostart,
                st.dash.open,
                st.cfg.discord_enabled,
            )
        };
        let menu = unsafe { CreatePopupMenu() };
        let item = |id: u32, text: &str, checked: bool| unsafe {
            let w: Vec<u16> = text.encode_utf16().chain([0]).collect();
            AppendMenuW(
                menu,
                MF_STRING | if checked { MF_CHECKED } else { 0 },
                id as usize,
                w.as_ptr(),
            );
        };
        let sep = |menu: windows_sys::Win32::UI::WindowsAndMessaging::HMENU| unsafe {
            let w: Vec<u16> = "-\0".encode_utf16().collect();
            AppendMenuW(menu, MF_SEPARATOR, 0, w.as_ptr());
        };

        item(
            menu_cmd_id::DASH,
            &format!("{}  (Ctrl+Alt+Space)", t(lang, StrId::DashOpen)),
            dash_open,
        );
        sep(menu);
        item(
            menu_cmd_id::VIS_BARS,
            t(lang, StrId::ModeBars),
            vis == VisMode::Bars,
        );
        item(
            menu_cmd_id::VIS_WAVE,
            t(lang, StrId::ModeWave),
            vis == VisMode::Wave,
        );
        item(
            menu_cmd_id::LOOK_GLASS,
            t(lang, StrId::GlassMode),
            look == Look::Glass,
        );
        item(
            menu_cmd_id::LOOK_SOLID,
            if lang == Lang::Vi {
                "Chất liệu đặc"
            } else {
                "Solid material"
            },
            look == Look::Solid,
        );
        sep(menu);
        item(menu_cmd_id::LANG_VI, "Tiếng Việt", lang == Lang::Vi);
        item(menu_cmd_id::LANG_EN, "English", lang == Lang::En);
        sep(menu);
        item(menu_cmd_id::CLICK_THROUGH, t(lang, StrId::ClickThrough), ct);
        item(
            menu_cmd_id::AUTOSTART,
            t(lang, StrId::LaunchAtStartup),
            auto,
        );
        item(menu_cmd_id::DISCORD_RPC, t(lang, StrId::DiscordRpc), rpc_on);
        sep(menu);
        item(menu_cmd_id::QUIT, t(lang, StrId::Quit), false);

        let mut pt = Default::default();
        unsafe {
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenuEx(
                menu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                self.hwnd,
                std::ptr::null_mut(),
            );
            DestroyMenu(menu);
            if cmd > 0 {
                self.on_menu(cmd as u32);
            }
        }
    }

    fn on_menu(&mut self, cmd: u32) {
        use tt_core::config::{Look, VisMode};
        use tt_core::i18n::Lang;
        use tt_core::theme::Theme;
        match cmd {
            menu_cmd_id::DASH => {
                let mut st = self.state.lock().unwrap();
                st.dash.open = !st.dash.open;
                drop(st);
                self.sync_click_through();
            }
            menu_cmd_id::VIS_BARS | menu_cmd_id::VIS_WAVE => {
                let mut st = self.state.lock().unwrap();
                st.cfg.vis_mode = if cmd == menu_cmd_id::VIS_BARS {
                    VisMode::Bars
                } else {
                    VisMode::Wave
                };
                drop(st);
                self.save_cfg();
            }
            menu_cmd_id::LOOK_GLASS | menu_cmd_id::LOOK_SOLID => {
                let mut st = self.state.lock().unwrap();
                st.cfg.look = if cmd == menu_cmd_id::LOOK_GLASS {
                    Look::Glass
                } else {
                    Look::Solid
                };
                st.theme = Theme::from_config(&st.cfg);
                drop(st);
                self.save_cfg();
            }
            menu_cmd_id::LANG_VI | menu_cmd_id::LANG_EN => {
                let mut st = self.state.lock().unwrap();
                st.cfg.lang = if cmd == menu_cmd_id::LANG_VI {
                    Lang::Vi
                } else {
                    Lang::En
                };
                drop(st);
                self.save_cfg();
            }
            menu_cmd_id::CLICK_THROUGH => {
                {
                    let mut st = self.state.lock().unwrap();
                    st.cfg.click_through = !st.cfg.click_through;
                }
                self.save_cfg();
                self.apply_click_through();
            }
            menu_cmd_id::AUTOSTART => {
                let on = {
                    let mut st = self.state.lock().unwrap();
                    st.cfg.autostart = !st.cfg.autostart;
                    st.cfg.autostart
                };
                set_autostart(on);
                self.save_cfg();
            }
            menu_cmd_id::DISCORD_RPC => {
                // luồng Discord RPC tự đọc cờ này trong tick kế tiếp (<=15s)
                let mut st = self.state.lock().unwrap();
                st.cfg.discord_enabled = !st.cfg.discord_enabled;
                drop(st);
                self.save_cfg();
            }
            menu_cmd_id::QUIT => self.quit(),
            _ => {}
        }
        self.reset_timers(true);
    }

    fn save_cfg(&self) {
        let st = self.state.lock().unwrap();
        let _ = std::fs::write(&self.cfg_path, st.cfg.to_ini());
    }

    fn apply_click_through(&mut self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_TRANSPARENT,
        };
        let through = {
            let st = self.state.lock().unwrap();
            st.cfg.click_through && !st.dash.open
        };
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let style = if through {
                style | WS_EX_TRANSPARENT as isize
            } else {
                style & !(WS_EX_TRANSPARENT as isize)
            };
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style);
        }
    }

    /// Gọi khi dashboard mở/đóng để cập nhật cờ xuyên chuột
    pub fn sync_click_through(&mut self) {
        self.apply_click_through();
    }

    pub fn quit(&mut self) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::UnregisterHotKey;
        use windows_sys::Win32::UI::WindowsAndMessaging::PostQuitMessage;
        self.tray_remove();
        unsafe {
            UnregisterHotKey(self.hwnd, 1);
            PostQuitMessage(0);
        }
        self.running.store(false, Ordering::Release);
    }
}

// ---------------------------------------------------------------------------
// Vòng lặp thông điệp
// ---------------------------------------------------------------------------

pub fn message_loop(wnd: &mut Wnd) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DestroyWindow, DispatchMessageW, GetMessageW, TranslateMessage, MSG,
    };
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        let r = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
        if r <= 0 {
            break;
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !wnd.running.load(Ordering::Acquire) {
            break;
        }
    }
    // Hủy cửa sổ TRƯỚC khi Wnd (heap) bị drop: thông điệp phát sinh lúc hủy
    // (WM_DESTROY...) vẫn đọc được Wnd còn sống qua S_WND.
    unsafe { DestroyWindow(wnd.hwnd) };
}

// ---------------------------------------------------------------------------
// WndProc
// ---------------------------------------------------------------------------

unsafe extern "system" fn wnd_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wp: windows_sys::Win32::Foundation::WPARAM,
    lp: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, GetWindowRect, SendMessageW, SetWindowLongPtrW, CREATESTRUCTW,
        GWLP_USERDATA, HTCAPTION, HTCLIENT, WM_DESTROY, WM_DPICHANGED, WM_HOTKEY, WM_LBUTTONDOWN,
        WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOVE, WM_NCCREATE, WM_NCHITTEST, WM_RBUTTONUP, WM_TIMER,
    };
    // chuẩn Win32 (như bản gốc C++): lần đầu tiên nhận được WM_NCCREATE,
    // lưu con trỏ Wnd (truyền qua lpParam) vào GWLP_USERDATA của cửa sổ
    if msg == WM_NCCREATE {
        let cs = lp as *const CREATESTRUCTW;
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
        }
    }
    match msg {
        WM_TIMER => {
            if let Some(w) = wnd_ptr(hwnd) {
                match wp {
                    TIMER_FRAME => {
                        frame_tick(w);
                        w.reset_timers(false);
                    }
                    TIMER_STATS => {
                        stats_tick(w);
                        volume_tick(w);
                    }
                    TIMER_TOPMOST => {
                        reassert_topmost(w);
                    }
                    _ => {}
                }
            }
            0
        }
        WM_HOTKEY => {
            if wp == 1 {
                if let Some(w) = wnd_ptr(hwnd) {
                    let mut st = w.state.lock().unwrap();
                    st.dash.open = !st.dash.open;
                    drop(st);
                    w.sync_click_through();
                    w.reset_timers(true);
                }
            }
            0
        }
        WM_NCHITTEST => {
            // vùng tương tác -> HTCLIENT; còn lại -> HTCAPTION (kéo thanh)
            let y = (lp as i32) as i16 as i32;
            let x = ((lp as u32) >> 16) as i16 as i32;
            let mut pt = windows_sys::Win32::Foundation::POINT { x, y };
            unsafe { ScreenToClient(hwnd, &mut pt) };
            if let Some(w) = wnd_ptr(hwnd) {
                let interactive = {
                    let st = w.state.lock().unwrap();
                    st.regions.iter().any(|(r, rect)| {
                        *r != Region::BarDrag && rect.contains(pt.x as f32, pt.y as f32)
                    })
                };
                if interactive {
                    return HTCLIENT as windows_sys::Win32::Foundation::LRESULT;
                }
            }
            HTCAPTION as windows_sys::Win32::Foundation::LRESULT
        }
        WM_MOUSEMOVE => {
            if let Some(w) = wnd_ptr(hwnd) {
                let x = (lp as i16) as i32;
                let y = ((lp as u32) >> 16) as i16 as i32;
                if w.dragging_volume {
                    if let Some(track) = w.drag_track {
                        let frac = ((x as f32 - track.x) / track.w.max(1.0)).clamp(0.0, 1.0);
                        audio::set_master_volume(frac);
                        let mut sh = w.shared.lock().unwrap();
                        sh.volume = frac;
                    }
                } else if update_hover(w, x, y) {
                    w.reset_timers(true);
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            if let Some(w) = wnd_ptr(hwnd) {
                let x = (lp as i16) as i32;
                let y = ((lp as u32) >> 16) as i16 as i32;
                let hit = {
                    let st = w.state.lock().unwrap();
                    st.regions
                        .iter()
                        .find(|(r, rect)| {
                            *r != Region::BarDrag && rect.contains(x as f32, y as f32)
                        })
                        .map(|(r, rect)| (*r, *rect))
                };
                match hit {
                    Some((Region::VolumeSlider, rect)) => {
                        w.dragging_volume = true;
                        w.drag_track = Some(rect);
                        unsafe { SetCapture(hwnd) };
                        let frac = ((x as f32 - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0);
                        audio::set_master_volume(frac);
                        let mut sh = w.shared.lock().unwrap();
                        sh.volume = frac;
                    }
                    Some((reg, _)) => activate_region(w, reg),
                    None => {
                        // nền thanh: kéo di chuyển
                        unsafe {
                            ReleaseCapture();
                            SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                        }
                    }
                }
            }
            0
        }
        WM_LBUTTONUP => {
            if let Some(w) = wnd_ptr(hwnd) {
                if w.dragging_volume {
                    w.dragging_volume = false;
                    unsafe {
                        if GetCapture() == hwnd {
                            ReleaseCapture();
                        }
                    }
                }
            }
            0
        }
        WM_RBUTTONUP => {
            if let Some(w) = wnd_ptr(hwnd) {
                w.show_menu();
            }
            0
        }
        WM_MOVE => {
            if let Some(w) = wnd_ptr(hwnd) {
                let mut rc = Default::default();
                unsafe { GetWindowRect(hwnd, &mut rc) };
                w.win_y = rc.top;
                // offset ngang so với vị trí giữa màn hình
                let (sw, _) = screen_size();
                w.win_offset_x = rc.left + w.win_w / 2 - sw / 2;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_DPICHANGED => {
            if let Some(w) = wnd_ptr(hwnd) {
                let dpi = wp as u32 & 0xFFFF;
                let mut st = w.state.lock().unwrap();
                st.scale = dpi as f32 / 96.0;
            }
            0
        }
        WM_DESTROY => {
            if let Some(w) = wnd_ptr(hwnd) {
                w.quit();
            }
            0
        }
        _ => {
            if let Some(w) = wnd_ptr(hwnd) {
                if msg == w.taskbar_created_msg {
                    w.tray_add(); // explorer khởi động lại
                    return 0;
                }
                if msg == WM_TRAY {
                    match lp as u32 {
                        0x0201 | 0x0202 => {
                            // bấm khay trái: mở/đóng dashboard
                            let mut st = w.state.lock().unwrap();
                            st.dash.open = !st.dash.open;
                            drop(st);
                            w.sync_click_through();
                            w.reset_timers(true);
                        }
                        0x0204 | 0x0205 => w.show_menu(),
                        _ => {}
                    }
                    return 0;
                }
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}

// ---------------------------------------------------------------------------
// Các hàm tiện ích
// ---------------------------------------------------------------------------

/// Lấy mẫu thống kê 1Hz (rẻ, chạy ngay trên luồng UI)
fn stats_tick(w: &mut Wnd) {
    use tt_core::stats::win::WinStats;
    use tt_core::stats::StatsSource;
    static mut STATS: Option<WinStats> = None;
    let snap = unsafe {
        let s = &mut *std::ptr::addr_of_mut!(STATS);
        s.get_or_insert_with(WinStats::new).sample()
    };
    let mut sh = w.shared.lock().unwrap();
    sh.stats = snap;
}

/// Đọc âm lượng master mỗi giây (đồng bộ khi người dùng đổi ở ngoài)
fn volume_tick(w: &mut Wnd) {
    if let Some(v) = audio::get_master_volume() {
        let mut sh = w.shared.lock().unwrap();
        sh.volume = v;
    }
}

fn reassert_topmost(w: &Wnd) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };
    unsafe {
        SetWindowPos(
            w.hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

pub fn module_handle() -> windows_sys::Win32::Foundation::HMODULE {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    static mut H: windows_sys::Win32::Foundation::HMODULE = std::ptr::null_mut();
    unsafe {
        if H.is_null() {
            H = GetModuleHandleW(std::ptr::null());
        }
        H
    }
}

/// DPI scale hệ thống (trước khi có cửa sổ)
pub fn query_dpi_scale() -> f32 {
    use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
    let dpi = unsafe { GetDpiForSystem() };
    if dpi == 0 {
        1.0
    } else {
        dpi as f32 / 96.0
    }
}

/// Kích thước màn hình chính (px vật lý)
pub fn screen_size() -> (i32, i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// Icon ứng dụng: parse file .ico nhúng -> HICON (chọn entry to nhất)
pub fn window_icon() -> windows_sys::Win32::UI::WindowsAndMessaging::HICON {
    use windows_sys::Win32::UI::WindowsAndMessaging::CreateIconFromResourceEx;
    static mut ICON: windows_sys::Win32::UI::WindowsAndMessaging::HICON = std::ptr::null_mut();
    unsafe {
        if !ICON.is_null() {
            return ICON;
        }
        let ico: &[u8] = include_bytes!("../assets/app.ico");
        if ico.len() < 22 {
            return std::ptr::null_mut();
        }
        let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
        let mut best_off = 0usize;
        let mut best_size = 0usize;
        for i in 0..count {
            let e = 6 + i * 16;
            if e + 16 > ico.len() {
                break;
            }
            let size =
                u32::from_le_bytes([ico[e + 8], ico[e + 9], ico[e + 10], ico[e + 11]]) as usize;
            let off =
                u32::from_le_bytes([ico[e + 12], ico[e + 13], ico[e + 14], ico[e + 15]]) as usize;
            if size >= best_size && off + size <= ico.len() {
                best_size = size;
                best_off = off;
            }
        }
        if best_size == 0 {
            return std::ptr::null_mut();
        }
        let data = &ico[best_off..best_off + best_size];
        ICON = CreateIconFromResourceEx(data.as_ptr(), data.len() as u32, 1, 0x0003_0000, 0, 0, 0);
        ICON
    }
}
