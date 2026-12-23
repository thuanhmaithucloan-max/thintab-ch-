//! Âm thanh Windows: WASAPI loopback capture (visualizer theo TOÀN BỘ âm thanh hệ
//! thống - Spotify, YouTube, game...), âm lượng master, phím media.
//!
//! Thiết kế hiệu năng:
//!  - Capture theo sự kiện (WaitForSingleObject): 0% CPU khi không phát nhạc
//!  - Chỉ 1 luồng COM riêng, không chạm luồng UI
//!  - Bộ đệm vòng SPSC không khóa, không cấp phát trong luồng

#![cfg(windows)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tt_core::ringbuf::SpscRing;

/// Phím media cần gửi
pub enum MediaKey {
    PlayPause,
    Next,
    Prev,
}

// ---------------------------------------------------------------------------
// WASAPI loopback (crate `windows` - COM an toàn kiểu)
// ---------------------------------------------------------------------------

/// CLSID_MMDeviceEnumerator (không có sẵn trong crate windows 0.61)
const CLSID_MM_DEVICE_ENUMERATOR: windows::core::GUID =
    windows::core::GUID::from_u128(0xbcde_0395_e52f_467c_8e3d_c457_9291_692e);

/// Khởi động luồng capture. Tự khởi động lại nếu thiết bị âm thanh đổi.
pub fn spawn_capture_thread(ring: Arc<SpscRing>, running: Arc<AtomicBool>) {
    std::thread::Builder::new()
        .name("thintab-audio".into())
        .stack_size(256 * 1024) // luồng nhỏ cho nhẹ RAM
        .spawn(move || {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(
                    None,
                    windows::Win32::System::Com::COINIT_MULTITHREADED,
                );
            }
            while running.load(Ordering::Acquire) {
                capture_once(&ring);
                if !running.load(Ordering::Acquire) {
                    break;
                }
                // lỗi (đổi thiết bị...) -> thử lại sau 3 giây, gần như không tốn CPU
                std::thread::sleep(std::time::Duration::from_secs(3));
            }
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        })
        .expect("không tạo được luồng âm thanh");
}

/// Một phiên capture: mở loopback của thiết bị phát mặc định, chạy tới khi lỗi
fn capture_once(ring: &SpscRing) {
    use windows::Win32::Foundation::{CloseHandle, WAIT_FAILED};
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

    unsafe {
        // 1) Enumerator -> thiết bị phát mặc định -> IAudioClient
        let dev_enum: IMMDeviceEnumerator =
            match CoCreateInstance(&CLSID_MM_DEVICE_ENUMERATOR, None, CLSCTX_ALL) {
                Ok(e) => e,
                Err(_) => return,
            };
        let dev = match dev_enum.GetDefaultAudioEndpoint(eRender, eConsole) {
            Ok(d) => d,
            Err(_) => return,
        };
        let client: IAudioClient = match dev.Activate(CLSCTX_ALL, None) {
            Ok(c) => c,
            Err(_) => return,
        };
        // 2) Định dạng mix của máy
        let fmt = match client.GetMixFormat() {
            Ok(f) => f,
            Err(_) => return,
        };
        let wfx = &*fmt;
        let channels = wfx.nChannels.max(1) as usize;
        let bytes_per_sample = (wfx.wBitsPerSample / 8).max(1) as usize;
        // WAVEFORMATEXTENSIBLE là struct packed -> đọc SubFormat bằng read_unaligned
        let sub_is_float = if wfx.wFormatTag == 0xFFFE {
            let ext = fmt.cast::<windows::Win32::Media::Audio::WAVEFORMATEXTENSIBLE>();
            let sub: windows::core::GUID =
                std::ptr::read_unaligned(std::ptr::addr_of!((*ext).SubFormat));
            sub == windows::core::GUID::from_u128(0x0000_0003_0000_0010_8000_00aa_0038_9b71)
        } else {
            false
        };
        let is_float = wfx.wFormatTag == 3 || sub_is_float;
        // 3) Buffer 100ms + event-driven
        let event = CreateEventW(None, false, false, None).unwrap_or_default();
        if event.is_invalid() {
            CoTaskMemFree(Some(fmt.cast()));
            return;
        }
        let ok = client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                1_000_000, // 100ms (đơn vị 100ns)
                0,
                fmt,
                None,
            )
            .is_ok()
            && client.SetEventHandle(event).is_ok();
        if !ok {
            let _ = CloseHandle(event);
            CoTaskMemFree(Some(fmt.cast()));
            return;
        }
        // 4) Capture client + chạy
        let cap: IAudioCaptureClient = match client.GetService() {
            Ok(c) => c,
            Err(_) => {
                let _ = CloseHandle(event);
                CoTaskMemFree(Some(fmt.cast()));
                return;
            }
        };
        if client.Start().is_err() {
            let _ = CloseHandle(event);
            CoTaskMemFree(Some(fmt.cast()));
            return;
        }

        let mut mono: Vec<f32> = Vec::new();
        loop {
            let wr = WaitForSingleObject(event, 200);
            if wr == WAIT_FAILED {
                break;
            }
            loop {
                let packet = match cap.GetNextPacketSize() {
                    Ok(p) => p,
                    Err(_) => return,
                };
                if packet == 0 {
                    break;
                }
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut frames: u32 = 0;
                let mut flags: u32 = 0;
                if cap
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                    .is_err()
                {
                    break;
                }
                let n = frames as usize * channels;
                if flags & 0x2 /* AUDCLNT_BUFFERFLAGS_SILENT */ != 0 {
                    mono.clear();
                    mono.resize(n, 0.0);
                    ring.push(&mono);
                } else if n > 0 {
                    mono.clear();
                    mono.reserve(n);
                    match (is_float, bytes_per_sample) {
                        (true, 4) => {
                            let p = data as *const f32;
                            for i in 0..n {
                                mono.push(*p.add(i));
                            }
                        }
                        (false, 2) => {
                            let p = data as *const i16;
                            for i in 0..n {
                                mono.push(*p.add(i) as f32 / 32768.0);
                            }
                        }
                        (false, 3) => {
                            // 24-bit packed little-endian
                            for i in 0..n {
                                let b0 = *data.add(i * 3) as i32;
                                let b1 = *data.add(i * 3 + 1) as i32;
                                let b2 = *data.add(i * 3 + 2) as i8 as i32;
                                let v = (b2 << 16) | (b1 << 8) | b0;
                                mono.push(v as f32 / 8_388_608.0);
                            }
                        }
                        (false, 4) => {
                            let p = data as *const i32;
                            for i in 0..n {
                                mono.push(*p.add(i) as f32 / 2_147_483_648.0);
                            }
                        }
                        _ => {
                            mono.resize(n, 0.0);
                        }
                    }
                    ring.push(&mono);
                }
                let _ = cap.ReleaseBuffer(frames);
            }
        }

        // dọn dẹp
        let _ = client.Stop();
        let _ = CloseHandle(event);
        CoTaskMemFree(Some(fmt.cast()));
    }
}

// ---------------------------------------------------------------------------
// Âm lượng master (IAudioEndpointVolume qua crate windows)
// ---------------------------------------------------------------------------

/// Lấy âm lượng master hiện tại (0..1)
pub fn get_master_volume() -> Option<f32> {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
    unsafe {
        let dev_enum: IMMDeviceEnumerator =
            CoCreateInstance(&CLSID_MM_DEVICE_ENUMERATOR, None, CLSCTX_ALL).ok()?;
        let dev = dev_enum.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let vol: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
        vol.GetMasterVolumeLevelScalar()
            .ok()
            .map(|v| v.clamp(0.0, 1.0))
    }
}

/// Đặt âm lượng master (0..1)
pub fn set_master_volume(v: f32) {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
    unsafe {
        let Ok(dev_enum): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&CLSID_MM_DEVICE_ENUMERATOR, None, CLSCTX_ALL)
        else {
            return;
        };
        let Ok(dev) = dev_enum.GetDefaultAudioEndpoint(eRender, eConsole) else {
            return;
        };
        let Ok(vol): windows::core::Result<IAudioEndpointVolume> = dev.Activate(CLSCTX_ALL, None)
        else {
            return;
        };
        let _ = vol.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null());
    }
}

// ---------------------------------------------------------------------------
// Phím media (SendInput qua windows-sys)
// ---------------------------------------------------------------------------

pub fn media_key(key: MediaKey) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    };
    const VK_MEDIA_NEXT_TRACK: u16 = 0xB0;
    const VK_MEDIA_PREV_TRACK: u16 = 0xB1;
    const VK_MEDIA_PLAY_PAUSE: u16 = 0xB3;
    let vk = match key {
        MediaKey::PlayPause => VK_MEDIA_PLAY_PAUSE,
        MediaKey::Next => VK_MEDIA_NEXT_TRACK,
        MediaKey::Prev => VK_MEDIA_PREV_TRACK,
    };
    unsafe {
        let mk_input = |flags: u32| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: windows_sys::Win32::UI::Input::KeyboardAndMouse::INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let inputs = [mk_input(0), mk_input(KEYEVENTF_KEYUP)];
        SendInput(2, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
    }
}
