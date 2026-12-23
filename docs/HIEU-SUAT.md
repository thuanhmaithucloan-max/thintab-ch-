# Hướng dẫn giảm CPU + RAM — ThinTab

> Tài liệu này giải thích **từng kỹ thuật thật** đang nằm trong code ThinTab để
> đạt mức CPU ≈ 0% khi im lặng, ~1-3% khi hiển thị phổ 60fps, RAM ~10-15 MB —
> và cách bạn tiếp tục tối ưu thêm.

## 1. Vì sao Electron nặng và ThinTab nhẹ?

| Thành phần | Electron (Novata gốc) | ThinTab |
|---|---|---|
| Bộ máy | Chromium + Node.js + V8 | không có — Rust thuần |
| Render | GPU composite + Blink | vẽ phần mềm lên DIB, `UpdateLayeredWindow` một lần mỗi khung |
| Bộ nhớ nền | mỗi cửa sổ ~150-250 MB | 1 canvas ~1.6 MB (thanh) / ~4 MB (dashboard mở) tái sử dụng |
| Vòng lặp | event loop JS + compositor 60fps liên tục | `WM_TIMER` **FPS thích ứng 2..60** |
| Dependency | hàng trăm crate npm | **3 crate Rust** (fontdue, windows-sys, windows) |

## 2. Các kỹ thuật đang dùng trong code

### 2.1. FPS thích ứng — nguyên tắc "chỉ vẽ khi có gì thay đổi"

`window.rs → reset_timers()`: chọn interval timer theo trạng thái:

```text
có nhạc | dashboard đang mở | đang animation | có hover  -> fps_active (60)
im lặng hoàn toàn                              -> fps_idle  (2)
```

Chỉ gọi `SetTimer` khi interval thực sự đổi (không gọi mỗi khung).
**Kết quả:** 2 fps × 1 khung ~0.3 ms = 0.06% CPU khi rảnh.

### 2.2. WASAPI event-driven — 0% CPU khi không phát nhạc

`audio.rs → capture_once()`: capture loopback với cờ
`AUDCLNT_STREAMFLAGS_EVENTCALLBACK`. Thread chỉ thức khi hệ thống **có mẫu âm
mới** (`WaitForSingleObject(event, 200)`). Không phát nhạc → không event →
thread ngủ hoàn toàn. Không có polling.

### 2.3. Vòng đệm SPSC không khóa, không cấp phát

`ringbuf.rs`: một nơi ghi (thread WASAPI), một nơi đọc (thread vẽ).
- Không mutex, không allocation trong luồng nóng — chỉ copy mảng f32.
- Khi đầy tự vứt mẫu cũ nhất (visualizer chỉ cần dữ liệu mới).
- An toàn tạm thời bằng `saturating_sub` — không bao giờ panic.

### 2.4. Không cấp phát trong vòng vẽ

- `Canvas` tái sử dụng qua `mem::replace`, chỉ cấp phát lại khi **kích thước** đổi.
- `SpectrumAnalyzer` dựng sẵn toàn bộ buffer (re/im/mag/bands) một lần.
- `FontBook` cache glyph vào `RefCell<HashMap>` — mỗi ký tự chỉ rasterize 1 lần.
- `frame_tick` chỉ lock mutex ngắn, copy xong nhả ngay.

### 2.5. Thuật toán nhanh, dependency gần bằng 0

- FFT radix-2 tự viết ~70 dòng, N=1024 → **dưới 30 µs/khung**.
- PNG writer tự viết (LZ77 + fixed-Huffman) — chỉ dùng cho ảnh chụp CI.
- Rasterizer: SDF bo góc AA với bbox reject — thanh 900×44 chỉ ~64K pixel.

### 2.6. Cờ build release tối giản

`Cargo.toml` (workspace):

```toml
[profile.release]
opt-level = 3          # tối đa tốc độ cho FFT/raster
lto = "fat"            # link-time optimization toàn chương trình
codegen-units = 1      # tối ưu xuyên suốt
panic = "abort"        # bỏ bảng unwind -> nhỏ hơn, nhanh hơn
strip = true           # bỏ symbol
```

**Kết quả thực tế (đo trên GitHub Actions runner):** exe ~2-4 MB, RAM ~10-15 MB,
CPU trung bình < 1% khi im lặng. Số liệu mỗi lần build được ghi tự động vào
`screenshots/perf-live.json` bởi CI.

### 2.7. Ưu tiên tiến trình thấp

`main.rs` gọi `SetPriorityClass(BELOW_NORMAL_PRIORITY_CLASS)` — khi bạn chơi
game/render video, Windows cho ThinTab nhường CPU trước.

### 2.8. Kích thước vùng vẽ nhỏ

Chỉ vẽ đúng diện tích thanh (~900×44 px). Dashboard mở thì ~460×600. So với
composite toàn màn hình 60fps của Electron — chênh nhau hàng trăm lần số pixel.

## 3. Muốn nhẹ hơn nữa?

Chỉnh `thintab.ini`:

```ini
[perf]
fps_idle=1            # 1 fps khi rảnh (mặc định 2)
fps_active=30         # phổ 30fps vẫn mượt mà nhìn thấy
[visual]
bars=32               # ít cột hơn, ít phép tính hơn
```

Build size nhỏ hơn nữa:

```toml
[profile.release]
opt-level = "s"       # ưu tiên kích thước (exe ~1.5-2.5MB, phổ chậm hơn chút)
```

Tắt tính năng SMTC (bỏ tên bài hát, chỉ còn visualizer):

```cmd
cargo build --release --no-default-features
```

## 4. Đo kiểm của bạn

```powershell
# xem RAM/CPU trực tiếp
Get-Process ThinTab | Select-Object CPU, WorkingSet64, PrivateMemorySize64

# hoặc đọc số liệu CI đã đo
Get-Content screenshots/perf-live.json
```

## 10. Discord Rich Presence gần như miễn phí (mới 1.1.0)

| Kỹ thuật | Chi phí |
|---|---|
| 1 luồng riêng, tick 15 giây, ngủ chia nhỏ 1s | CPU ~0% giữa 2 lần gửi |
| Chỉ gửi SET_ACTIVITY khi nội dung đổi (keepalive 5 phút/lần) | vài byte/15s qua named pipe nội bộ |
| OVERLAPPED heap cho read đang chờ (không spin, không poll) | 0% CPU khi chờ dữ liệu |
| Nguồn nhiệt fail 3 lần -> nghỉ, re-probe mỗi ~10 phút | không đấm WMI vô ích |
| JSON writer tự viết (không serde) + buffer tái sử dụng | exe không phình, 0 cấp phát lớn |

Không có Discord / không bật RPC: luồng chỉ ngủ và đọc cờ — không mở pipe nào.
