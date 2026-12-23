//! Bảng màu ThinTab: kế thừa trực tiếp ngôn ngữ thị giác của ThinTab
//! (nền tối #121826, nhấn periwinkle, viền tóc, thẻ kính) và Novata
//! (sóng trắng thuần khiết, wave viền đỏ / thân cam).

use crate::config::{Config, Look};
use crate::raster::Color;

/// Toàn bộ màu dùng cho một khung hình
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    /// Màu nhấn chính (periwinkle mặc định)
    pub accent: Color,
    /// Bản sáng hơn của màu nhấn (đỉnh cột, viền active)
    pub accent_hi: Color,
    /// Chữ chính
    pub text: Color,
    /// chữ mờ phụ
    pub text_dim: Color,
    /// chữ rất mờ (nhãn nhỏ)
    pub text_low: Color,
    /// nền thân thanh/panel
    pub panel: Color,
    /// nền thẻ con (card)
    pub card: Color,
    /// rãnh thanh trượt / vòng đo nền
    pub track: Color,
    /// viền mặt trên (hairline sáng)
    pub hair_top: Color,
    /// viền dưới tối
    pub hair_bot: Color,
    /// đường phân cách dọc
    pub sep: Color,
    /// nền đồng hồ đo chưa tô
    pub ring_track: Color,
}

impl Theme {
    /// Dựng bảng màu từ cấu hình
    #[must_use]
    pub fn from_config(cfg: &Config) -> Self {
        let accent = Color::hex(cfg.accent);
        let glass = cfg.look == Look::Glass;
        Self {
            accent,
            accent_hi: accent.lift(0.25),
            text: Color::rgba(0.949, 0.965, 0.980, 1.0), // #F2F6FA
            text_dim: Color::rgba(0.62, 0.67, 0.76, 1.0), // #9EAABE
            text_low: Color::rgba(0.48, 0.53, 0.61, 1.0),
            // panel: nền navy #121826 của ThinTab, kính mờ bán trong suốt
            panel: if glass {
                Color::rgba(0.070, 0.094, 0.149, 0.78) // #121826 @ alpha ~199
            } else {
                Color::rgba(0.070, 0.094, 0.149, 0.98)
            },
            card: if glass {
                Color::rgba(1.0, 1.0, 1.0, 0.045)
            } else {
                Color::rgba(1.0, 1.0, 1.0, 0.07)
            },
            track: Color::rgba(1.0, 1.0, 1.0, 0.10),
            hair_top: Color::rgba(1.0, 1.0, 1.0, 0.14),
            hair_bot: Color::rgba(0.0, 0.0, 0.0, 0.45),
            sep: Color::rgba(1.0, 1.0, 1.0, 0.10),
            ring_track: Color::rgba(1.0, 1.0, 1.0, 0.09),
        }
    }

    /// Màu cột phổ: trắng Novata, chạm ngưỡng cao thì ánh theo màu nhấn
    #[must_use]
    pub fn bar_color(&self, v: f32, base: Color) -> Color {
        if v > 0.72 {
            base.lerp(self.accent_hi, ((v - 0.72) / 0.28).clamp(0.0, 1.0) * 0.8)
        } else {
            base
        }
    }
}

/// Hàm easing dùng cho animation
#[must_use]
#[inline]
pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t)
}

/// ease-in-out mượt cho đóng/mở
#[must_use]
#[inline]
pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        2.0 * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
    }
}
