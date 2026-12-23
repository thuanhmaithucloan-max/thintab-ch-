# Kiến trúc ThinTab — Bản đồ port từ ThinTab (C++) & Novata (Electron) sang Rust

> Mục tiêu: **mọi thứ đều Rust**, không mất cái đẹp, cực nhẹ.
> Tài liệu này cho biết từng phần của 2 app gốc tương ứng với file nào trong bản Rust.

## 1. Tổng quan kiến trúc

```text
┌────────────────────────── tt-app (Windows) ───────────────────────────┐
│  main.rs      entry + vòng lặp WM_TIMER, FPS thích ứng                │
│  window.rs    cửa sổ layered / tray / menu / hotkey / autostart       │
│  audio.rs     WASAPI loopback + âm lượng master + phím media          │
│  media.rs     SMTC (tên bài hát) — luồng riêng 3s/lần                 │
│  rpc.rs       Discord RPC: named pipe overlapped, tick 15s            │
│  temp.rs      nhiệt độ CPU qua WMI (LHM → OHM → ACPI)                │
│  render.rs    soạn khung hình -> UpdateLayeredWindow                  │
└──────────────────────────────────┬────────────────────────────────────┘
                                   │ gọi
┌──────────────────────────▼─── tt-core (thuần Rust, mọi nền tảng) ─────┐
│  views.rs → theme.rs → raster.rs (SDF/AA/gradient/font) → fontdue     │
│  dsp.rs (FFT tự viết) ← ringbuf.rs (SPSC) ← thread WASAPI            │
│  rpc.rs (giao thức Discord IPC + ngưỡng nhiệt)                        │
│  config.rs (INI) • i18n.rs (vi/en) • stats.rs • png.rs • state.rs    │
└───────────────────────────────────────────────────────────────────────┘
```

**Nguyên tắc vàng:** mọi thứ có thể test mà không cần Windows nằm trong
`tt-core` (vẽ UI ra buffer -> PNG, chạy test trên Linux). `tt-app` chỉ là
lớp keo Win32 mỏng (~1.100 dòng) — nên CI test trên ubuntu nhanh và rẻ.

### Discord Rich Presence (mới trong 1.1.0)

Kế thừa `discordRpc.js` của Novata nhưng viết lại hoàn toàn bằng Rust, không
Electron:

| Novata (Electron) | ThinTab (Rust) | Ghi chú |
|---|---|---|
| `discordRpc.js` (Node `net`) | `tt-app/src/rpc.rs` | named pipe Win32 overlapped I/O |
| thư viện JSON sẵn có | `tt-core/src/rpc.rs` | JSON writer tự viết 60 dòng, escape đầy đủ |
| cập nhật mỗi khi đổi bài | tick 15s, chỉ gửi khi đổi nội dung | an toàn rate limit, CPU ~0% |
| asset mèo thin_remake_cat | 4 icon nhiệt độ + victory_cat | hover icon nhỏ: `victory_vn` |
| không đọc nhiệt độ | `tt-app/src/temp.rs` qua WMI | LHM → OHM → ACPI, fail-soft |

## 2. Bảng ánh xạ port — ThinTab (C++ 46K dòng → Rust)

| ThinTab gốc | Chức năng | ThinTab (Rust) | Ghi chú thu gọn |
|---|---|---|---|
| `main.cpp` | vòng lặp, timer, đơn-instance, logon task | `window.rs` + `main.rs` | bỏ log file; mutex đơn giản |
| `drawer*.cpp` (80K) | bảng thả xuống, glass, animation | `views.rs::render_dashboard` | 1 file ~400 dòng thay 8 file |
| `theme.cpp/h` | Seed/Theme, glass, starfall, chrome | `theme.rs` | giữ đúng bảng màu #121826 + periwinkle |
| `gfx.cpp` + D2D/DComp | vẽ Direct2D, acrylic | `raster.rs` | SDF software, không GPU dependency |
| `sys_stats.cpp` (PDH) | CPU/RAM | `stats.rs::win` | GetSystemTimes + GlobalMemoryStatusEx (nhẹ hơn PDH) |
| `sys_battery.cpp` | pin | `stats.rs::win::battery` | GetSystemPowerStatus |
| `sys_net.cpp` | mạng | `stats.rs::win::net` | GetIfEntry2, tự dò interface |
| `media.cpp` (51K) | SMTC media + điều khiển | `media.rs` + `audio.rs::media_key` | SMTC qua crate `windows`; điều khiển bằng phím media tổng hệ thống |
| `tray.cpp` | khay hệ thống | `window.rs::tray_add/show_menu` | icon từ ICO nhúng |
| `config.cpp` (thintab.ini) | cấu hình | `config.rs` | parser INI tự viết 0 dependency |
| `i18n.h` (54K) | chuỗi vi/en | `i18n.rs` | giữ đủ chuỗi cho UI ThinTab |
| `board/faces/feeds/...` | bảng widget, mặt đồng hồ, feed... | — | ngoài phạm vi v1 (xem roadmap) |
| `fonts/Outfit*.ttf` | font (subset thiếu dấu VI) | `Nunito-400/600` từ google/fonts (938 glyph, đủ 100% dấu) | **vá lỗi font gốc: Outfit trong repo gốc thiếu 45 ký tự dấu tiếng Việt** |

## 3. Bảng ánh xạ port — Novata / "Thin remake" (Electron 12K dòng → Rust)

| Novata gốc | Chức năng | ThinTab (Rust) |
|---|---|---|
| `visualizer.js` | phổ cột + dạng sóng, 2 chất liệu | `views.rs::draw_bars/draw_wave` + `dsp.rs` |
| — bắt âm thanh trong app (WebAudio) | chỉ nhạc của app | **WASAPI loopback: theo TOÀN BỘ hệ thống** (`audio.rs`) |
| `app.js` (player) | phát nhạc, playlist, tìm kiếm | — (xem roadmap: app gốc kèm cả trình phát; ThinTab tách vai: trình phát bất kỳ, visualizer toàn cục) |
| `style.css` (glass card) | thẻ kính mờ, viền 0.16, bóng 40px | `theme.rs` + `raster.rs` (hairline, soft shadow) |
| chế độ wave viền đỏ `#ef4444` + thân cam `#f97316` | nhãn đặc trưng Novata | `config.rs: wave_border/wave_inner` — **giữ nguyên 2 màu này** |
| `main.js` (Electron main) | BrowserWindow, always-on-top | `window.rs` WS_EX_LAYERED/TOPMOST/TOOLWINDOW |
| `discordRpc.js` | Discord Rich Presence | — (roadmap) |
| `mediaServer.ps1` (PowerShell!) | điều khiển media qua script ngoài | `audio.rs::media_key` SendInput trực tiếp (không cần PowerShell) |

## 4. Vì sao chọn vẽ phần mềm thay vì Direct2D như ThinTab gốc?

- **Không phụ thuộc driver GPU** — chạy cả máy ảo, remote desktop, máy tính yếu.
- RAM chiếm **1 DIB nhỏ** thay vì swap-chain + device D2D.
- Diện tích vẽ rất nhỏ (thanh 900×44) → CPU vô tư.
- Đổi lại: không có blur acrylic THẬT của compositor (chỉ translucency +
  gradient mô phỏng). Đây là đánh đổi có chủ đích. Lộ trình thêm blur thật:
  dùng `Windows.UI.Composition` (DesktopWindowTarget + backdrop brush) sau
  `v1.1` — kiến trúc render đã tách sẵn để cắm vào.

## 5. Dòng chảy một khung hình (60 fps khi có nhạc)

```text
WASAPI event (mỗi ~10ms khi có âm thanh)
  └─ thread audio: GetBuffer -> chuyển float mono -> ring.push()
WM_TIMER (16ms)
  └─ frame_tick():
       ring.read_latest(1024 mẫu)
       analyzer.process(FFT 1024) -> bands/peaks/beat
       đồng hồ + stats(1Hz) + media(3Hz) + volume(1Hz)
       st.dash.tick(dt)  // animation
       render::compose_and_blit:
           render_bar()        -> Canvas ARGB premultiplied
           render_dashboard()  -> cùng Canvas
           UpdateLayeredWindow(DIB)  -> 1 lần, không GPU
```

## 6. Roadmap (theo thứ tự ưu tiên)

1. **Blur acrylic thật** qua Windows.UI.Composition (Win11) — giữ fallback cho Win10
2. **Widget DeskPill tùy biến** kéo-thả như ThinTab (nhiều pill, ghim màn hình)
3. **Thời tiết** open-meteo (HTTP client tự viết, cache 10 phút)
4. **Lyrics đồng bộ** (đàn ca từ file .lrc — ThinTab có `sys_lyrics.cpp`)
5. **Discord RPC** (port từ Novata `discordRpc.js`)
6. **Trình phát nhạc cục bộ** (mp3/flac qua symphonia, playlist m3u)
7. **Sparkline CPU/RAM** từng giây trên tile
