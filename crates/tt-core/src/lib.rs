//! ThinTab - lõi dùng chung (giao diện + logic thuần Rust).
//!
//! Kiến trúc: crate này KHÔNG phụ thuộc GUI framework nào. `tt-app` (Win32)
//! gọi vào đây để vẽ từng khung hình và đọc trạng thái. Vì vậy toàn bộ UI
//! chạy được và test được trên mọi hệ điều hành (kể cả không màn hình).

pub mod config;
pub mod dsp;
pub mod fmt_util;
pub mod i18n;
pub mod png;
pub mod raster;
pub mod ringbuf;
pub mod rpc;
pub mod state;
pub mod stats;
pub mod theme;
pub mod views;

/// Font Nunito nhúng sẵn trong binary (font gốc trong bộ font ThinTab,
/// bản đầy đủ hỗ trợ 100% dấu tiếng Việt - 938 glyphs)
pub mod fonts {
    /// Nunito Regular 400
    pub const NUNITO_REGULAR: &[u8] = include_bytes!("../assets/fonts/Nunito-400.ttf");
    /// Nunito SemiBold 600
    pub const NUNITO_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Nunito-600.ttf");

    /// Bí danh ngắn (dùng trong app)
    pub const REGULAR: &[u8] = NUNITO_REGULAR;
    /// Bí danh ngắn (dùng trong app)
    pub const SEMIBOLD: &[u8] = NUNITO_SEMIBOLD;
}

pub use config::Config;
pub use raster::{Canvas, FontBook};
pub use state::AppState;
