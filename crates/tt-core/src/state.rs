//! Trạng thái ứng dụng chia sẻ giữa luồng vẽ và luồng nền.
//! Luồng WASAPI / thống kê ghi qua atomic + mutex ngắn, luồng vẽ đọc ra
//! `AppState` rồi gọi views::render.

use crate::config::Config;
use crate::stats::StatsSnapshot;
use crate::theme::Theme;

/// Thông tin đồng hồ (đã địa phương hoá bởi app)
#[derive(Debug, Clone, Copy, Default)]
pub struct Clock {
    pub h: u32,
    pub m: u32,
    pub s: u32,
    /// 0 = Chủ nhật
    pub wd: u32,
    pub d: u32,
    pub mo: u32,
    pub y: u32,
}

/// Thông tin media (tốt nhất có từ SMTC, không có thì None)
#[derive(Debug, Clone, Default)]
pub struct MediaInfo {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub playing: bool,
}

/// Vùng bấm được trên UI
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    /// Vào vùng trống thanh -> kéo di chuyển
    BarDrag,
    /// Vào vùng logo/chính giữa -> mở dashboard
    OpenDash,
    /// Nút đóng dashboard
    CloseDash,
    Prev,
    PlayPause,
    Next,
    /// Thanh âm lượng (kéo để chỉnh)
    VolumeSlider,
    /// Nút menu
    Menu,
}

/// Trạng thái con trỏ
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerKind {
    None,
    Hover(Region),
    Press(Region),
}

/// Trạng thái animation dashboard: 0 = đóng, 1 = mở hoàn toàn
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DashAnim {
    /// tiến trình 0..1
    pub t: f32,
    pub open: bool,
}

impl DashAnim {
    pub fn tick(&mut self, dt: f32) {
        let target = f32::from(self.open);
        const SPEED: f32 = 7.0; // ~140ms trọn vẹn
        let d = target - self.t;
        if d.abs() < 0.001 {
            self.t = target;
        } else {
            self.t += d.signum() * (d.abs() * SPEED * dt).min(d.abs());
        }
    }
}

/// Trạng thái UI đầy đủ cho một khung hình
pub struct AppState {
    pub cfg: Config,
    pub theme: Theme,
    pub clock: Clock,
    pub stats: StatsSnapshot,
    pub media: MediaInfo,
    /// Các cột phổ đã làm mượt (0..1) - chiều dài = cfg.vis_bars
    pub bands: Vec<f32>,
    /// Đỉnh trôi
    pub peaks: Vec<f32>,
    /// Năng lượng nhịp (0..1) để nhấp nháy chấm nhấn
    pub beat: f32,
    /// Mức âm tổng (0..1)
    pub level: f32,
    /// Có âm thanh đang phát không (điều khiển FPS)
    pub audio_active: bool,
    /// Âm lượng hệ thống 0..1
    pub volume: f32,
    /// Chữ nhật vùng bấm được (app ghi vào sau khi render lần đầu)
    pub regions: Vec<(Region, crate::raster::Rect)>,
    /// Animation dashboard
    pub dash: DashAnim,
    /// Con trỏ hiện tại
    pub pointer: PointerKind,
    /// Vị trí con trỏ (px logic, để hover)
    pub mouse: (f32, f32),
    /// Tỉ lệ DPI (1.0 = 100%)
    pub scale: f32,
}

impl AppState {
    #[must_use]
    pub fn new(cfg: Config) -> Self {
        let theme = Theme::from_config(&cfg);
        let bands = vec![0.0; cfg.vis_bars];
        let peaks = vec![0.0; cfg.vis_bars];
        Self {
            theme,
            cfg,
            clock: Clock::default(),
            stats: StatsSnapshot::default(),
            media: MediaInfo::default(),
            bands,
            peaks,
            beat: 0.0,
            level: 0.0,
            audio_active: false,
            volume: 0.65,
            regions: Vec::new(),
            dash: DashAnim {
                t: 0.0,
                open: false,
            },
            pointer: PointerKind::None,
            mouse: (0.0, 0.0),
            scale: 1.0,
        }
    }

    /// Có đang animation (cần FPS cao)?
    #[must_use]
    pub fn animating(&self) -> bool {
        self.dash.t > 0.001 && (self.dash.t < 0.999 || self.dash.open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dash_anim_mo_dong() {
        let mut a = DashAnim { t: 0.0, open: true };
        for _ in 0..120 {
            a.tick(1.0 / 60.0);
        }
        assert!((a.t - 1.0).abs() < 0.001, "phải mở hết: {}", a.t);
        a.open = false;
        for _ in 0..120 {
            a.tick(1.0 / 60.0);
        }
        assert!(a.t.abs() < 0.001, "phải đóng hết: {}", a.t);
    }
}
