<div align="center">

# ThinTab

**DeskBar + Dashboard + Visualizer + Discord Rich Presence cho Windows — 100% Rust, 1 file exe siêu nhẹ**

*Độ chế lại từ **victory_vn** · credit **ThinBel** · hợp nhất **ThinTab** (C++ 46.000 dòng) + **Novata** (Electron 12.000 dòng)*

![DeskBar](screenshots/thintab-bar.png)

</div>

---

## Tại sao là ThinTab?

| | ThinTab (gốc) | Novata (gốc) | **ThinTab (Rust)** |
|---|---|---|---|
| Ngôn ngữ | C++ 46K dòng | JavaScript (Electron) 12K dòng | **Rust ~4.5K dòng** |
| RAM | ~40-80 MB | ~250-400 MB (Chromium) | **~10-15 MB** |
| File exe | ~1-2 MB | ~150-250 MB (installer) | **~2-4 MB** |
| CPU khi im lặng | ~0-1% | ~1-3% | **~0%** (FPS tự hạ xuống 2) |
| Thời gian khởi động | ~0.3s | ~2-5s | **< 0.1s** |
| Visualizer | Không có | Có (chỉ nhạc trong app) | **Có (bắt TOÀN BỘ âm thanh hệ thống)** |
| Discord RPC | Không | Có (qua Electron) | **Có (pipe thuần Rust, không cần bot)** |

ThinTab **gộp 2 ứng dụng thành 1**: thanh DeskBar kính mờ kiểu ThinTab (đồng hồ, CPU, RAM, pin, mạng, media) + visualizer phổ/sóng kiểu Novata — phản ứng theo **mọi âm thanh đang phát trên máy** (Spotify, YouTube, Zing MP3, game...), không cần mở nhạc trong app.

## Tính năng

- **DeskBar nổi trên đỉnh màn hình** — viên thuốc kính mờ bo tròn, kéo thả di chuyển, tự ẩn khi app fullscreen (alpha từng pixel)
- **Dashboard thả xuống** (`Ctrl+Alt+Space` hoặc bấm mũi tên) — thẻ media với nút điều khiển (play/pause/next/prev điều khiển MỌI trình phát qua SMTC + phím media), phổ âm 48+ cột, thanh trượt âm lượng hệ thống, đồng hồ đo CPU/RAM, tốc độ mạng, pin
- **Visualizer 2 chế độ** kế thừa Novata: `Thanh phổ` trắng thuần khiết và `Dạng sóng` viền đỏ + thân cam
- **Tên bài hát + nghệ sĩ tự động** từ SMTC (System Media Transport Controls) — hiểu Spotify, Chrome/Edge, YouTube Music, foobar2000...
- **Discord Rich Presence kiểu game** *(mới)* — xem chi tiết bên dưới: icon anime đổi theo nhiệt độ CPU, **không cần bot, không cần Discord app**
- **Việt hóa 100%** (đổi English trong menu chuột phải)
- **Kính mờ thật** — layered window alpha từng pixel, viền tóc sáng, đổ bóng mềm
- **Nhúng font Nunito đầy đủ dấu tiếng Việt** (938 glyphs) — không phụ thuộc font hệ thống
- **Icon khay hệ thống** + menu chuột phải đầy đủ (chế độ hiển thị, chất liệu kính/đặc, ngôn ngữ, click-through, Discord RPC, tự khởi động)
- **Portable** — 1 file exe, cấu hình `thintab.ini` nằm cạnh exe (mặc định), không cài đặt

## Discord Rich Presence — hiện trạng thái máy như một game

ThinTab tự kiểm tra **nhiệt độ CPU + RAM + thời gian chạy** rồi đẩy lên Discord profile của bạn
qua named pipe `discord-ipc-0..9` — đúng cách một game hiện "Đang chơi...". **Không bot, không
token, không cần mời bot vào server.**

| Nhiệt độ CPU | Icon lớn (tự đổi) | Dòng trạng thái |
|---|---|---|
| < 45°C | `thintab_cool` (girl mùa đông) | Mát lạnh như tuyết |
| 45–64°C | `thintab_normal` (girl mùa xuân) | Nhiệt độ ổn định |
| 65–79°C | `thintab_warm` (girl mùa thu) | Đang ấm lên rồi nhé |
| ≥ 80°C | `thintab_hot` (girl biển nắng) | Nóng quá, hạ nhiệt thôi! |

- Dòng chi tiết: `CPU 55°C • RAM 46%` — cập nhật mỗi 15 giây
- Icon nhỏ góc: mèo biển **victory_cat**, di chuột vào hiện **`victory_vn`** (credit nguồn độ chế)
- Di chuột icon lớn: `ThinTab · <mức nhiệt>`
- Thời gian chạy tự đếm từ lúc mở app
- Bật/tắt ngay trong menu chuột phải (mục **Discord Rich Presence**)

**Nhiệt độ đọc từ đâu?** ThinTab thử lần lượt: `LibreHardwareMonitor` (chính xác nhất, nếu bạn
đang chạy app đó) → `OpenHardwareMonitor` → ACPI thermal zone của Windows. Máy không đo được
nhiệt thì vẫn hiện CPU/RAM + dòng gợi ý. Muốn số liệu chuẩn: cài
[LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) và để nó
chạy nền — ThinTab tự nhận.

**Bật trong 2 phút:** xem [discord-icons/README.md](discord-icons/README.md) (tải 5 ảnh lên
Discord Developer Portal, dán Application ID vào `thintab.ini`). Bộ icon có sẵn trong repo.

## Ảnh chụp

| DeskBar đang phát nhạc | Dashboard mở |
|---|---|
| ![](screenshots/thintab-bar.png) | ![](screenshots/thintab-dashboard.png) |

| Chế độ sóng Novata (viền đỏ/thân cam) | Trạng thái im lặng |
|---|---|
| ![](screenshots/thintab-wave.png) | ![](screenshots/thintab-idle.png) |

*Ảnh trên được CI (GitHub Actions) **tự render sau mỗi lần build** và **tự commit về repo** — kèm ảnh chụp màn hình desktop thật sau khi chạy exe tại `screenshots/desktop-live.png` và số liệu CPU/RAM thật tại `screenshots/perf-live.json`.*

## Sử dụng

```text
ThinTab.exe                # chạy bình thường
ThinTab.exe --boot         # chạy lặng khi Windows khởi động (menu Tự khởi động tự thêm)
ThinTab.exe --selftest [thư_mục]   # render ảnh UI rồi thoát (dùng cho CI)
```

**Phím tắt & chuột**
- `Ctrl+Alt+Space` — mở/đóng Dashboard
- Bấm mũi tên cuối thanh — mở/đóng Dashboard
- Kéo nền thanh — di chuyển DeskBar
- Bấm trái icon khay — mở/đóng Dashboard; chuột phải — menu
- Kéo thanh trượt âm lượng — chỉnh âm lượng hệ thống thật

**Cấu hình** `thintab.ini` (tự tạo lần chạy đầu):

```ini
[ui]
lang=vi
accent=#8B93FF        ; màu nhấn (periwinkle của ThinTab)
look=glass            ; glass = kính mờ, solid = đặc
bar_height=44

[visual]
mode=bars             ; bars = cột phổ trắng, wave = sóng viền đỏ thân cam
color=#FFFFFF
wave_border=#EF4444
wave_inner=#F97316
sensitivity=1.30

[perf]
fps_idle=2            ; FPS khi im lặng (CPU ~0%)
fps_active=60         ; FPS khi có nhạc / đang mở dashboard

[discord]
enabled=1             ; Discord Rich Presence
client_id=807774172574253056   ; Application ID của bạn (xem discord-icons/README.md)
th_normal=45          ; ngưỡng "bình thường" (°C)
th_warm=65            ; ngưỡng "ấm"
th_hot=80             ; ngưỡng "nóng"
```

## Build từ mã nguồn

**Yêu cầu:** Rust stable ([rustup.rs](https://rustup.rs)), Windows 10+.

```cmd
:: cách 1: script có sẵn
build.cmd

:: cách 2: lệnh cargo trực tiếp
cargo build --release
:: exe: target\release\ThinTab.exe
```

**Trên Linux/CI:** logic UI hoàn toàn chạy thử được không cần Windows:
```bash
cargo test --workspace                              # 42 bài test
cargo run -p tt-core --bin tt-render -- screenshots  # render ảnh UI
cargo check --target x86_64-pc-windows-msvc          # kiểm tra biên dịch Windows
```

## Kiến trúc

```text
thintab/
├── crates/
│   ├── tt-core/          # lõi thuần Rust, chạy mọi nền tảng, 42 bài test
│   │   ├── config.rs     #   parser INI tự viết (0 dependency)
│   │   ├── i18n.rs       #   Việt/Anh
│   │   ├── dsp.rs        #   FFT radix-2 tự viết + phân tích phổ log-bands
│   │   ├── rpc.rs        #   giao thức Discord IPC: đóng gói khung + JSON + ngưỡng nhiệt
│   │   ├── ringbuf.rs    #   vòng đệm SPSC không khóa
│   │   ├── stats.rs      #   CPU/RAM/pin/mạng (Win32 API hoặc /proc)
│   │   ├── raster.rs     #   rasterizer: bo góc AA-SDF, gradient, cung tròn, chữ fontdue
│   │   ├── png.rs        #   PNG writer tự viết (zlib fixed-Huffman + LZ77)
│   │   ├── theme.rs      #   bảng màu kính mờ kế thừa ThinTab
│   │   ├── views.rs      #   vẽ DeskBar + Dashboard
│   │   └── bin/tt-render #   công cụ render ảnh UI
│   └── tt-app/           # lớp Windows (Win32 qua windows-sys / windows)
│       ├── main.rs       #   entry, vòng lặp sự kiện, FPS thích ứng
│       ├── window.rs     #   cửa sổ layered, khay hệ thống, menu, phím tắt
│       ├── audio.rs      #   WASAPI loopback, âm lượng master, phím media
│       ├── media.rs      #   SMTC: tên bài hát đang phát
│       ├── rpc.rs        #   Discord RPC: named pipe overlapped I/O, tự reconnect
│       ├── temp.rs       #   nhiệt độ CPU qua WMI (LHM → OHM → ACPI)
│       └── render.rs     #   compose khung hình + UpdateLayeredWindow
├── discord-icons/        # 5 icon RPC tải lên Discord Developer Portal
└── .github/workflows/thintab.yml   # CI duy nhất: test → build → chạy exe → chụp ảnh → commit
```

Chi tiết: [docs/KIEN-TRUC.md](docs/KIEN-TRUC.md) • Hướng dẫn tối ưu CPU/RAM: [docs/HIEU-SUAT.md](docs/HIEU-SUAT.md)

## CI / Workflow tự động (1 workflow duy nhất: `thintab`)

Mỗi lần `git push`, GitHub Actions workflow **thintab** (file `.github/workflows/thintab.yml`)
tự động:

1. **Test** (ubuntu): rustfmt + clippy + 42 bài test + cross-check biên dịch Windows + render 4 ảnh golden UI + kiểm tra đủ 5 icon Discord
2. **Build** (windows): build ThinTab.exe release tối ưu, xuất artifact + `build-info.json`
3. **Smoke test** (windows): chạy exe thật **8 giây và KIỂM TRA CÒN SỐNG (exe chết = job FAIL ngay)** → đo CPU/RAM thật → chụp desktop (best-effort) → **tự commit** ảnh + `perf-live.json` về repo (kèm `[skip ci]`)
4. **Release**: đăng GitHub Release kèm exe — xem điều kiện bên dưới

Xem hành động: tab **Actions** của repo.

### ❓ Job Release bị "skipped"?

**Đây là chủ ý, không phải lỗi.** Job Release chỉ chạy khi có **tag `v*`**:

```bash
git tag v1.1.1
git push origin v1.1.1     # -> workflow chạy lại từ đầu + job Release chạy
```

Hoặc chạy tay không cần tag: **Actions → ThinTab → Run workflow → bật "Đăng GitHub Release..." → Run**.

### ❓ Ảnh trong screenshots/ không thấy đổi?

- 4 ảnh `thintab-*.png` là **ảnh golden UI** — deterministic, chỉ đổi khi UI/code đổi. Nếu không đổi tức là UI giữ nguyên đúng thiết kế.
- `desktop-live.png`: runner GitHub chạy **session không tương tác** (không có desktop thật) nên nhiều khi không chụp được — workflow tự bỏ qua, ghi nhận trong `perf-live.json` (`"desktop_screenshot": false`).
- `perf-live.json` **luôn được cập nhật mỗi lần CI chạy** (kèm `run_number`, RAM, CPU) — file này là bằng chứng workflow đã chạy và commit về repo.

## Lịch sử sửa lỗi

- **v1.1.1** — fix bug chết máy thật: v1.1.0 để `Wnd` trên stack của `Wnd::create()` kèm con trỏ tĩnh toàn cục — hàm trả về là con trỏ chết ngay, WndProc deref rác → app tự thoát sau ~0.5s. Giờ làm đúng chuẩn Win32 như bản gốc C++ (board.cpp/stage.cpp): `Wnd` cấp phát heap (Box), con trỏ truyền qua `lpParam` của `CreateWindowExW`, lưu vào `GWLP_USERDATA` lúc `WM_NCCREATE`, WndProc đọc lại mỗi tin nhắn — không còn biến toàn cục. CI: thêm bước kiểm tra "exe còn sống sau 8 giây" (trước đây exe chết vẫn hiện xanh), clippy chạy cả target Windows (bắt thêm 7 lỗi), chụp desktop chống ảnh trắng, job Release chạy được bằng tay qua `workflow_dispatch`.

## Giấy phép & ghi nguồn

- Mã nguồn ThinTab (bản Rust): **MIT** — *độ chế lại từ victory_vn, credit ThinBel*
- Gốc: ThinTab © "Tổ ấm của Thin", Novata © "Antigravity Team" — cảm ơn hai dự án gốc cho ngôn ngữ thiết kế
- Font: [Nunito](https://fonts.google.com/specimen/Nunito) (OFL), Icon RPC: ảnh anime tìm kiếm công khai + mèo biển victory_cat, Icon app: vẽ vector riêng trong code
