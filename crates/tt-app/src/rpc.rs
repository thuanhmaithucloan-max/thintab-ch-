//! Discord Rich Presence - client named pipe tự viết (Win32 thuần, 0 dependency).
//!
//! Nói chuyện thẳng với Discord qua `\\.\pipe\discord-ipc-0..9` đúng chuẩn game:
//! không cần bot, không cần Discord app, không cần thư viện ngoài.
//!
//! Thiết kế "cực nhẹ mà đẹp":
//!   - 1 luồng duy nhất, tick 15 giây (CPU gần như 0% giữa 2 lần cập nhật)
//!   - I/O chồng lấn (overlapped) trên pipe: đọc không khóa luồng,
//!     Ping của Discord được đáp Pong ngay trong tick
//!   - Chỉ gửi lại khi nội dung đổi (hoặc giữ liên lạc mỗi ~5 phút)
//!   - Mọi lỗi đều "fail-soft": mất kết nối thì thử lại tick sau, app không bao giờ chết
//!   - OVERLAPPED đọc được cấp phát heap vì phải sống lâu hơn lời gọi hàm

#![cfg(windows)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tt_core::rpc::{
    details_line, encode_packet, handshake_json, set_activity_json, Activity, FrameReader,
    OP_CLOSE, OP_FRAME, OP_HANDSHAKE, OP_PING, OP_PONG,
};
use tt_core::state::AppState;

use crate::Shared;

/// Chu kỳ cập nhật presence - an toàn dưới rate limit Discord
const TICK: Duration = Duration::from_secs(15);
/// Số pipe Discord tối đa (discord-ipc-0 .. discord-ipc-9)
const MAX_PIPE: u32 = 9;
/// Gửi lại giữ liên lạc sau N tick không đổi nội dung (~5 phút)
const KEEPALIVE_TICKS: u32 = 20;

/// Khởi động luồng Discord RPC (gọi một lần từ main)
pub fn spawn_rpc_thread(
    state: Arc<Mutex<AppState>>,
    shared: Arc<Mutex<Shared>>,
    running: Arc<AtomicBool>,
) {
    std::thread::Builder::new()
        .name("discord-rpc".into())
        .spawn(move || rpc_loop(state, shared, running))
        .ok();
}

fn rpc_loop(state: Arc<Mutex<AppState>>, shared: Arc<Mutex<Shared>>, running: Arc<AtomicBool>) {
    // mốc "đã chạy" để Discord đếm giờ (unix giây)
    let start_ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    // COM cho luồng này (WMI nhiệt độ cần)
    unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(
            std::ptr::null_mut(),
            windows_sys::Win32::System::Com::COINIT_MULTITHREADED as u32,
        );
    }

    let mut pipe = PipeClient::new();
    let mut temp_reader = super::temp::TempReader::new();
    let mut last_key = String::new();
    let mut ticks_since_send: u32 = u32::MAX;

    while running.load(Ordering::Relaxed) {
        let t_tick = Instant::now();

        // --- chụp nhanh cấu hình + số liệu (lock cực ngắn) ---
        let (enabled, client_id, thresholds, lang, snap) = {
            let st = state.lock().unwrap();
            let sh = shared.lock().unwrap();
            (
                st.cfg.discord_enabled,
                st.cfg.discord_client_id.clone(),
                st.cfg.discord_thresholds,
                st.cfg.lang,
                sh.stats.clone(),
            )
        };

        if enabled {
            if !pipe.connected() {
                pipe.connect(&client_id);
            }
            if pipe.connected() {
                let temp = temp_reader.read_cpu_temp();
                let level = thresholds.level(temp);
                let act = Activity {
                    details: details_line(temp, snap.ram_used_mb, snap.ram_total_mb),
                    state: level.state_text(lang, temp),
                    start_ts: Some(start_ts),
                    large_image: level.asset().into(),
                    large_text: level.large_text(lang).into(),
                    small_image: "victory_cat".into(),
                    small_text: "victory_vn".into(),
                };
                // chỉ gửi khi đổi nội dung; định kỳ gửi lại để Discord không "quên"
                let key = format!("{}|{}|{}", act.details, act.state, act.large_image);
                let want_send = key != last_key || ticks_since_send >= KEEPALIVE_TICKS;
                if want_send {
                    if pipe.send_activity(Some(&act)) {
                        last_key = key;
                        ticks_since_send = 0;
                    } else {
                        pipe.reset(); // lỗi ghi -> ngắt, tick sau nối lại
                    }
                } else {
                    ticks_since_send += 1;
                }
            }
        } else if pipe.connected() {
            // tắt qua menu: xóa presence rồi đóng pipe
            pipe.send_activity(None);
            pipe.reset();
            last_key.clear();
        }

        // --- ngủ nốt tick, chia nhỏ 1 giây để thoát nhanh khi app tắt ---
        let mut left = TICK.saturating_sub(t_tick.elapsed());
        while left > Duration::ZERO && running.load(Ordering::Relaxed) {
            let step = left.min(Duration::from_secs(1));
            std::thread::sleep(step);
            left = TICK.saturating_sub(t_tick.elapsed());
        }
    }

    pipe.reset();
    unsafe {
        windows_sys::Win32::System::Com::CoUninitialize();
    }
}

// ---------------------------------------------------------------------------
// Pipe client: overlapped I/O, tự phục hồi
// ---------------------------------------------------------------------------

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_IO_PENDING, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
    WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
};
use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

struct PipeClient {
    handle: HANDLE,
    read_evt: HANDLE,
    write_evt: HANDLE,
    reader: FrameReader,
    /// OVERLAPPED của lần ReadFile đang chờ (heap, null khi rảnh)
    read_ol: *mut OVERLAPPED,
    read_buf: [u8; 8192],
    nonce: u64,
}

fn make_event() -> HANDLE {
    unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) }
}

impl PipeClient {
    fn new() -> Self {
        Self {
            handle: INVALID_HANDLE_VALUE,
            read_evt: INVALID_HANDLE_VALUE,
            write_evt: INVALID_HANDLE_VALUE,
            reader: FrameReader::default(),
            read_ol: std::ptr::null_mut(),
            read_buf: [0u8; 8192],
            nonce: 0,
        }
    }

    fn connected(&self) -> bool {
        self.handle != INVALID_HANDLE_VALUE
    }

    /// Thử nối lần lượt discord-ipc-0..9 rồi bắt tay
    fn connect(&mut self, client_id: &str) {
        for i in 0..=MAX_PIPE {
            let path: Vec<u16> = format!("\\\\.\\pipe\\discord-ipc-{i}\0")
                .encode_utf16()
                .collect();
            let h = unsafe {
                CreateFileW(
                    path.as_ptr(),
                    windows_sys::Win32::Foundation::GENERIC_READ
                        | windows_sys::Win32::Foundation::GENERIC_WRITE,
                    0,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED,
                    std::ptr::null_mut(),
                )
            };
            if h == INVALID_HANDLE_VALUE {
                continue; // pipe này không có, thử số kế
            }
            self.handle = h;
            if self.read_evt == INVALID_HANDLE_VALUE {
                self.read_evt = make_event();
                self.write_evt = make_event();
            }
            // bắt tay ngay; Discord trả READY không đồng bộ (ta không cần chờ)
            let hs = handshake_json(client_id);
            if self.write_packet(OP_HANDSHAKE, &hs) {
                self.start_read();
                return; // nối xong
            }
            self.reset(); // pipe hỏng -> thử số kế
        }
    }

    /// Đưa ra một ReadFile chồng lấn - không khóa luồng
    fn start_read(&mut self) {
        if self.read_ol != std::ptr::null_mut() || !self.connected() {
            return; // đã có lần đọc đang chờ
        }
        let ol = Box::new(OVERLAPPED {
            hEvent: self.read_evt,
            ..unsafe { std::mem::zeroed() }
        });
        let ol_raw = Box::into_raw(ol);
        let mut read = 0u32;
        let ok = unsafe {
            ResetEvent(self.read_evt);
            ReadFile(
                self.handle,
                self.read_buf.as_mut_ptr().cast(),
                self.read_buf.len() as u32,
                &mut read,
                ol_raw,
            )
        };
        if ok != 0 {
            // dữ liệu có sẵn, đọc xong ngay trong lời gọi
            unsafe { drop(Box::from_raw(ol_raw)) };
            self.reader.push(&self.read_buf[..read as usize]);
            self.pump_read();
            self.start_read(); // đọc tiếp
        } else if unsafe { GetLastError() } == ERROR_IO_PENDING {
            self.read_ol = ol_raw; // chờ hoàn tất
        } else {
            unsafe { drop(Box::from_raw(ol_raw)) };
            self.reset(); // pipe gãy
        }
    }

    /// Xử lý các gói đã đủ: đáp Pong, nhận CLOSE / READY
    fn pump_read(&mut self) {
        // tách khung ra trước để không mượn `reader` khi ghi Pong
        let mut frames = Vec::with_capacity(4);
        while let Some(f) = self.reader.next_frame() {
            frames.push(f);
        }
        for (op, body) in frames {
            match op {
                // đáp Pong bằng đúng payload nhận được
                OP_PING => {
                    let _ = self.write_packet(OP_PONG, &body);
                }
                OP_CLOSE => {
                    self.reset();
                    return;
                }
                // READY (bắt tay xong) - không cần làm gì thêm
                _ => {
                    let _ = (OP_FRAME, &body);
                }
            }
        }
    }

    /// Hút dữ liệu đã tới (nếu có), gọi mỗi tick - không khóa
    fn poll_read(&mut self) {
        if self.read_ol == std::ptr::null_mut() {
            self.pump_read();
            self.start_read();
            return;
        }
        let r = unsafe { WaitForSingleObject(self.read_evt, 0) };
        if r == WAIT_TIMEOUT {
            return; // chưa có dữ liệu mới
        }
        let ol = self.read_ol;
        self.read_ol = std::ptr::null_mut();
        let mut transferred = 0u32;
        let ok = unsafe { GetOverlappedResult(self.handle, ol, &mut transferred, 0) };
        unsafe { drop(Box::from_raw(ol)) };
        if ok == 0 {
            self.reset(); // Discord đóng pipe
            return;
        }
        if transferred > 0 {
            self.reader.push(&self.read_buf[..transferred as usize]);
            self.pump_read();
        }
        self.start_read(); // đọc tiếp
    }

    /// Ghi một gói [opcode][len][json] - chờ hoàn tất tối đa 3 giây
    fn write_packet(&mut self, opcode: i32, json: &str) -> bool {
        if !self.connected() {
            return false;
        }
        let mut wire = Vec::with_capacity(8 + json.len());
        encode_packet(opcode, json, &mut wire);
        // OVERLAPPED trên stack: an toàn vì chờ xong mới trả về
        let mut ol: OVERLAPPED = unsafe { std::mem::zeroed() };
        ol.hEvent = self.write_evt;
        let mut written = 0u32;
        let ok = unsafe {
            ResetEvent(self.write_evt);
            WriteFile(
                self.handle,
                wire.as_ptr().cast(),
                wire.len() as u32,
                &mut written,
                &mut ol,
            )
        };
        if ok == 0 {
            if unsafe { GetLastError() } != ERROR_IO_PENDING {
                self.reset();
                return false;
            }
            let r = unsafe { WaitForSingleObject(self.write_evt, 3000) };
            if r != WAIT_OBJECT_0 {
                // quá hạn: hủy rồi CHỜ hoàn tất thật sự mới được bỏ OVERLAPPED
                unsafe {
                    CancelIoEx(self.handle, std::ptr::null_mut());
                    let mut t = 0u32;
                    GetOverlappedResult(self.handle, &mut ol, &mut t, 1);
                }
                self.reset();
                return false;
            }
            let mut transferred = 0u32;
            let ok2 = unsafe { GetOverlappedResult(self.handle, &mut ol, &mut transferred, 0) };
            if ok2 == 0 {
                self.reset();
                return false;
            }
        }
        true
    }

    /// Gửi SET_ACTIVITY (activity = None để xóa trạng thái)
    fn send_activity(&mut self, activity: Option<&Activity>) -> bool {
        self.nonce += 1;
        let nonce = format!("t{:x}", self.nonce);
        let body = set_activity_json(activity, std::process::id(), &nonce);
        let ok = self.write_packet(OP_FRAME, &body);
        self.poll_read(); // nhân tiện hút dữ liệu tới
        ok
    }

    /// Ngắt sạch: hủy I/O đang chờ, CHỜ kết thúc thật sự, đóng handle
    fn reset(&mut self) {
        if self.connected() {
            unsafe {
                CancelIoEx(self.handle, std::ptr::null_mut());
                if !self.read_ol.is_null() {
                    let mut n = 0u32;
                    GetOverlappedResult(self.handle, self.read_ol, &mut n, 1);
                    drop(Box::from_raw(self.read_ol));
                    self.read_ol = std::ptr::null_mut();
                }
                CloseHandle(self.handle);
            }
        }
        self.handle = INVALID_HANDLE_VALUE;
        self.reader = FrameReader::default();
    }
}

impl Drop for PipeClient {
    fn drop(&mut self) {
        self.reset();
        for evt in [self.read_evt, self.write_evt] {
            if evt != INVALID_HANDLE_VALUE {
                unsafe { CloseHandle(evt) };
            }
        }
    }
}
