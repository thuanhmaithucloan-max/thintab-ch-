//! Thông tin bài hát đang phát qua SMTC (System Media Transport Controls).
//!
//! Đọc metadata của mọi app phát nhạc (Spotify, Chrome/Edge, YouTube Music,
//! Zing MP3, foobar2000...) mà KHÔNG cần hook cửa sổ nào.
//!
//! Chạy trên luồng riêng 3 giây/lần, fail-safe: API lỗi -> giữ nguyên nhãn
//! "Âm thanh hệ thống", ứng dụng không bao giờ chết vì WinRT.

#![cfg(windows)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::Shared;

/// Khởi động luồng SMTC (chỉ khi build với feature "smtc")
pub fn spawn_smtc_thread(shared: Arc<Mutex<Shared>>, running: Arc<AtomicBool>) {
    std::thread::Builder::new()
        .name("thintab-smtc".into())
        .stack_size(512 * 1024)
        .spawn(move || {
            #[cfg(feature = "smtc")]
            smtc_loop(&shared, &running);
            #[cfg(not(feature = "smtc"))]
            {
                let _ = (&shared, &running);
            }
        })
        .expect("không tạo được luồng smtc");
}

#[cfg(feature = "smtc")]
fn smtc_loop(shared: &Arc<Mutex<Shared>>, running: &Arc<AtomicBool>) {
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager as SmtcManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlayStatus,
    };
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    // WinRT cần apartment riêng
    unsafe {
        let hr = RoInitialize(RO_INIT_MULTITHREADED);
        if hr.is_err() {
            return; // không có WinRT -> bỏ qua, UI vẫn chạy bình thường
        }
    }

    while running.load(Ordering::Acquire) {
        // RequestAsync().get() chặn tới khi xong (vài chục ms)
        let manager = SmtcManager::RequestAsync().and_then(|op| op.get());
        if let Ok(mgr) = manager {
            if let Ok(session) = mgr.GetCurrentSession() {
                let mut title: Option<String> = None;
                let mut artist: Option<String> = None;
                let mut playing = false;
                if let Ok(props) = session.TryGetMediaPropertiesAsync().and_then(|op| op.get()) {
                    let t = props.Title().unwrap_or_default().to_string_lossy();
                    let a = props.Artist().unwrap_or_default().to_string_lossy();
                    if !t.trim().is_empty() {
                        title = Some(t.trim().to_string());
                    }
                    if !a.trim().is_empty() {
                        artist = Some(a.trim().to_string());
                    }
                }
                if let Ok(info) = session.GetPlaybackInfo() {
                    if let Ok(status) = info.PlaybackStatus() {
                        playing = status == PlayStatus::Playing;
                    }
                }
                if let Ok(mut sh) = shared.try_lock() {
                    sh.media.title = title;
                    sh.media.artist = artist;
                    sh.media.playing = playing;
                }
            } else if let Ok(mut sh) = shared.try_lock() {
                // không có session media nào đang hoạt động
                sh.media.title = None;
                sh.media.artist = None;
                sh.media.playing = false;
            }
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}
