# Bộ icon Discord Rich Presence của ThinTab

5 icon bắt buộc + 1 icon tùy chọn, đã đúng kích thước (1024x1024) và dưới 512KB/ảnh
— tải thẳng lên Discord Developer Portal là dùng được ngay.

| Tên asset khi upload | File | Hiện khi nào |
|---|---|---|
| `thintab_cool` | [thintab_cool.jpg](thintab_cool.jpg) | CPU mát (< 45°C) |
| `thintab_normal` | [thintab_normal.jpg](thintab_normal.jpg) | Bình thường (45–64°C) |
| `thintab_warm` | [thintab_warm.jpg](thintab_warm.jpg) | Đang ấm (65–79°C) |
| `thintab_hot` | [thintab_hot.jpg](thintab_hot.jpg) | Nóng máy (≥ 80°C) |
| `victory_cat` | [victory_cat.png](victory_cat.png) | Icon nhỏ ở góc — hover hiện `victory_vn` |
| `thintab_logo` (tùy chọn) | [thintab_logo.png](thintab_logo.png) | Logo TT dự phòng |

## Tải lên Discord (làm 1 lần, ~2 phút)

1. Mở <https://discord.com/developers/applications> → **New Application** → đặt tên `ThinTab`
   (hoặc dùng app có sẵn của bạn).
2. Vào **Rich Presence → Art Assets**, lần lượt upload từng file ở trên.
   **Tên asset phải đặt đúng** cột "Tên asset khi upload" (không có đuôi file).
3. Copy **Application ID** ở tab General, mở `thintab.ini` đặt vào:

   ```ini
   [discord]
   enabled=1
   client_id=111111111111111111   ; Application ID của bạn
   ```

4. Mở Discord (app desktop) + chạy `ThinTab.exe` — profile của bạn sẽ hiện
   trạng thái kiểu game: icon anime đổi theo nhiệt độ CPU, hover icon nhỏ hiện `victory_vn`.

**Lưu ý:** không cần bot, không cần token, không cần mời bot vào server —
ThinTab nói chuyện thẳng với Discord app qua named pipe như một trò chơi.
