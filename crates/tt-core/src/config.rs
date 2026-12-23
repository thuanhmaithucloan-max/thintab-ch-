//! Cấu hình ThinTab - file INI tự viết (không thư viện ngoài, cực nhẹ).
//! Giao diện file giữ tinh thần thintab.ini gốc: [section] + key=value.

use crate::i18n::Lang;
use crate::rpc::TempThresholds;

/// Vị trí thanh DeskBar
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarAlign {
    Center,
    Left,
    Right,
}

/// Chất liệu hiển thị
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Kính mờ bán trong suốt (mặc định - đẹp như ThinTab glass)
    Glass,
    /// Đặc, tối đa độ tương phản
    Solid,
}

/// Chế độ visualizer (kế thừa Novata)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisMode {
    /// Cột phổ trắng trong suốt
    Bars,
    /// Sóng liên tục: viền trên + thân trong (viền đỏ, thân cam của Novata)
    Wave,
}

/// Cấu hình toàn bộ ứng dụng
#[derive(Debug, Clone)]
pub struct Config {
    // --- [ui] ---
    pub lang: Lang,
    /// Màu nhấn 0xRRGGBB (mặc định: periwinkle của ThinTab)
    pub accent: u32,
    pub look: Look,
    /// Chiều cao DeskBar (px logic, tự nhân DPI)
    pub bar_height: u32,
    pub bar_align: BarAlign,
    /// Khoảng cách từ mép trên màn hình
    pub bar_margin_y: u32,

    // --- [visual] ---
    pub vis_mode: VisMode,
    /// Màu cột phổ (mặc định trắng thuần khiết như Novata)
    pub vis_color: u32,
    pub wave_border: u32,
    pub wave_inner: u32,
    pub vis_bars: usize,
    pub sensitivity: f32,

    // --- [perf] ---
    /// FPS khi thanh đang tĩnh (không nhạc) - giữ CPU gần 0%
    pub fps_idle: u32,
    /// FPS khi có nhạc / đang hoạt động
    pub fps_active: u32,

    // --- [behavior] ---
    pub click_through: bool,
    pub autostart: bool,

    // --- [discord] ---
    /// Bật Discord Rich Presence (hiện trạng thái máy trên Discord kiểu game)
    pub discord_enabled: bool,
    /// Application ID (Client ID) của Discord app tự tạo - không cần bot
    pub discord_client_id: String,
    /// Ngưỡng nhiệt chia 4 mức icon (mát/bình thường/ấm/nóng)
    pub discord_thresholds: TempThresholds,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            lang: Lang::Vi,
            accent: 0x8B_93_FF, // periwinkle - màu chủ đạo ThinTab
            look: Look::Glass,
            bar_height: 44,
            bar_align: BarAlign::Center,
            bar_margin_y: 8,
            vis_mode: VisMode::Bars,
            vis_color: 0xFF_FF_FF,
            wave_border: 0xEF_44_44, // đỏ Novata
            wave_inner: 0xF9_7316,   // cam Novata
            vis_bars: 64,
            sensitivity: 1.3,
            fps_idle: 2,
            fps_active: 60,
            click_through: false,
            autostart: false,
            discord_enabled: true,
            // app "Thin remake" sẵn có của chủ nhân ThinTab (đã có asset mèo);
            // đổi thành Application ID của bạn sau khi upload 5 asset mới
            discord_client_id: "807774172574253056".into(),
            discord_thresholds: TempThresholds::default(),
        }
    }
}

impl Config {
    /// Đọc chuỗi INI thành cấu hình. Giá trị sai giữ mặc định, không bao giờ panic.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut cfg = Config::default();
        let mut section = String::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].trim().to_ascii_lowercase();
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match (section.as_str(), key.as_str()) {
                ("ui", "lang") => {
                    if let Some(l) = Lang::parse(val) {
                        cfg.lang = l;
                    }
                }
                ("ui", "accent") => cfg.accent = parse_hex(val).unwrap_or(cfg.accent),
                ("ui", "look") => {
                    cfg.look = match val.to_ascii_lowercase().as_str() {
                        "solid" => Look::Solid,
                        _ => Look::Glass,
                    };
                }
                ("ui", "bar_height") => {
                    cfg.bar_height = val.parse().unwrap_or(cfg.bar_height).clamp(32, 72)
                }
                ("ui", "bar_align") => {
                    cfg.bar_align = match val.to_ascii_lowercase().as_str() {
                        "left" => BarAlign::Left,
                        "right" => BarAlign::Right,
                        _ => BarAlign::Center,
                    }
                }
                ("ui", "bar_margin_y") => {
                    cfg.bar_margin_y = val.parse().unwrap_or(cfg.bar_margin_y).min(200)
                }
                ("visual", "mode") => {
                    cfg.vis_mode = match val.to_ascii_lowercase().as_str() {
                        "wave" => VisMode::Wave,
                        _ => VisMode::Bars,
                    }
                }
                ("visual", "color") => cfg.vis_color = parse_hex(val).unwrap_or(cfg.vis_color),
                ("visual", "wave_border") => {
                    cfg.wave_border = parse_hex(val).unwrap_or(cfg.wave_border)
                }
                ("visual", "wave_inner") => {
                    cfg.wave_inner = parse_hex(val).unwrap_or(cfg.wave_inner)
                }
                ("visual", "bars") => {
                    cfg.vis_bars =
                        val.parse().unwrap_or(cfg.vis_bars as u32).clamp(16, 128) as usize
                }
                ("visual", "sensitivity") => {
                    cfg.sensitivity = val.parse().unwrap_or(cfg.sensitivity).clamp(0.2, 4.0)
                }
                ("perf", "fps_idle") => {
                    cfg.fps_idle = val.parse().unwrap_or(cfg.fps_idle).clamp(1, 30)
                }
                ("perf", "fps_active") => {
                    cfg.fps_active = val.parse().unwrap_or(cfg.fps_active).clamp(24, 144)
                }
                ("behavior", "click_through") => {
                    cfg.click_through =
                        val.eq_ignore_ascii_case("1") || val.eq_ignore_ascii_case("true")
                }
                ("behavior", "autostart") => {
                    cfg.autostart =
                        val.eq_ignore_ascii_case("1") || val.eq_ignore_ascii_case("true")
                }
                ("discord", "enabled") => {
                    cfg.discord_enabled =
                        val.eq_ignore_ascii_case("1") || val.eq_ignore_ascii_case("true")
                }
                ("discord", "client_id") => {
                    let id = val.trim();
                    if (17..=20).contains(&id.len()) && id.chars().all(|c| c.is_ascii_digit()) {
                        cfg.discord_client_id = id.to_string();
                    }
                }
                ("discord", "th_normal") => {
                    cfg.discord_thresholds.normal = val
                        .parse()
                        .unwrap_or(cfg.discord_thresholds.normal)
                        .clamp(20.0, 90.0)
                }
                ("discord", "th_warm") => {
                    cfg.discord_thresholds.warm = val
                        .parse()
                        .unwrap_or(cfg.discord_thresholds.warm)
                        .clamp(40.0, 95.0)
                }
                ("discord", "th_hot") => {
                    cfg.discord_thresholds.hot = val
                        .parse()
                        .unwrap_or(cfg.discord_thresholds.hot)
                        .clamp(50.0, 105.0)
                }
                _ => {}
            }
        }
        cfg
    }

    /// Xuất lại thành chuỗi INI (đủ mọi khóa để người dùng tự sửa)
    #[must_use]
    pub fn to_ini(&self) -> String {
        let mut s = String::with_capacity(1024);
        s.push_str("; ThinTab - cấu hình (sửa file này rồi chạy lại app)\n");
        s.push_str("[ui]\n");
        s.push_str(&format!("lang={}\n", self.lang.code()));
        s.push_str(&format!("accent=#{:06X}\n", self.accent & 0xFF_FFFF));
        s.push_str(&format!(
            "look={}\n",
            if self.look == Look::Solid {
                "solid"
            } else {
                "glass"
            }
        ));
        s.push_str(&format!("bar_height={}\n", self.bar_height));
        s.push_str(&format!(
            "bar_align={}\n",
            match self.bar_align {
                BarAlign::Left => "left",
                BarAlign::Right => "right",
                BarAlign::Center => "center",
            }
        ));
        s.push_str(&format!("bar_margin_y={}\n", self.bar_margin_y));
        s.push_str("[visual]\n");
        s.push_str(&format!(
            "mode={}\n",
            if self.vis_mode == VisMode::Wave {
                "wave"
            } else {
                "bars"
            }
        ));
        s.push_str(&format!("color=#{:06X}\n", self.vis_color & 0xFF_FFFF));
        s.push_str(&format!(
            "wave_border=#{:06X}\n",
            self.wave_border & 0xFF_FFFF
        ));
        s.push_str(&format!(
            "wave_inner=#{:06X}\n",
            self.wave_inner & 0xFF_FFFF
        ));
        s.push_str(&format!("bars={}\n", self.vis_bars));
        s.push_str(&format!("sensitivity={:.2}\n", self.sensitivity));
        s.push_str("[perf]\n");
        s.push_str(&format!("fps_idle={}\n", self.fps_idle));
        s.push_str(&format!("fps_active={}\n", self.fps_active));
        s.push_str("[behavior]\n");
        s.push_str(&format!("click_through={}\n", u8::from(self.click_through)));
        s.push_str(&format!("autostart={}\n", u8::from(self.autostart)));
        s.push_str("[discord]\n");
        s.push_str(&format!("enabled={}\n", u8::from(self.discord_enabled)));
        s.push_str(&format!("client_id={}\n", self.discord_client_id));
        s.push_str(&format!(
            "th_normal={}\n",
            self.discord_thresholds.normal as u32
        ));
        s.push_str(&format!(
            "th_warm={}\n",
            self.discord_thresholds.warm as u32
        ));
        s.push_str(&format!("th_hot={}\n", self.discord_thresholds.hot as u32));
        s
    }
}

/// Đọc "#RRGGBB" hoặc "RRGGBB"
fn parse_hex(s: &str) -> Option<u32> {
    let h = s.trim_start_matches('#').trim();
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(h, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vong_lap_ini() {
        let cfg = Config {
            lang: Lang::En,
            accent: 0xEF_44_44,
            vis_mode: VisMode::Wave,
            vis_bars: 96,
            sensitivity: 2.0,
            fps_active: 90,
            click_through: true,
            discord_enabled: false,
            discord_client_id: "111122223333444455".into(),
            discord_thresholds: TempThresholds {
                normal: 40.0,
                warm: 60.0,
                hot: 75.0,
            },
            ..Config::default()
        };
        let ini = cfg.to_ini();
        let back = Config::parse(&ini);
        assert_eq!(back.lang, Lang::En);
        assert_eq!(back.accent, 0xEF_44_44);
        assert_eq!(back.vis_mode, VisMode::Wave);
        assert_eq!(back.vis_bars, 96);
        assert!((back.sensitivity - 2.0).abs() < 1e-6);
        assert_eq!(back.fps_active, 90);
        assert!(back.click_through);
        assert_eq!(back.bar_height, 44);
        assert!(!back.discord_enabled);
        assert_eq!(back.discord_client_id, "111122223333444455");
        assert_eq!(back.discord_thresholds.hot, 75.0);
    }

    #[test]
    fn gia_tri_sai_khong_panic() {
        let cfg = Config::parse("bar_height=abc\n[visual]\nbars=99999\nsensitivity=-5\n");
        assert_eq!(cfg.bar_height, 44); // giữ mặc định
        assert_eq!(cfg.vis_bars, 128); // kẹp về max
        assert!((cfg.sensitivity - 0.2).abs() < 1e-6); // kẹp về min
    }

    #[test]
    fn comment_va_trong_trang() {
        let cfg = Config::parse("; dòng chú thích\n\n# chú thích khác\n[ui]\nlang=en\n");
        assert_eq!(cfg.lang, Lang::En);
    }

    #[test]
    fn discord_id_rac_khong_nhan() {
        let cfg = Config::parse("[discord]\nclient_id=abc\nenabled=0\n");
        // id rác -> giữ mặc định, nhưng enabled=0 vẫn ăn
        assert_eq!(cfg.discord_client_id, "807774172574253056");
        assert!(!cfg.discord_enabled);
    }
}
