//! Ngôn ngữ giao diện: Tiếng Việt (mặc định) + English.
//! Kế thừa nguyên tắc "Việt hóa 100%" của ThinTab gốc.

/// Ngôn ngữ UI
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Vi,
    En,
}

impl Lang {
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "vi" | "vn" | "viet" => Some(Lang::Vi),
            "en" | "eng" => Some(Lang::En),
            _ => None,
        }
    }
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Lang::Vi => "vi",
            Lang::En => "en",
        }
    }
    #[must_use]
    pub fn is_en(self) -> bool {
        self == Lang::En
    }
}

/// Khóa chuỗi giao diện - thêm mục mới tại đây, đủ cả 2 ngôn ngữ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StrId {
    // DeskBar
    DashOpen,    // nhãn mở bảng điều khiển
    SystemAudio, // nhãn khi không có bài hát
    NoAudio,     // đang im lặng
    Cpu,
    Ram,
    Down,
    Up,
    Battery,
    Charging,
    // Dashboard
    MediaTitle,
    Volume,
    NowPlaying,
    Settings,
    Quit,
    Dashboard,
    LaunchAtStartup,
    ClickThrough,
    Language,
    VisualizerMode,
    ModeBars,
    ModeWave,
    HotkeyHint,
    GlassMode,
    NetTile,
    BatteryFull,
    OnBattery,
    DiscordRpc,
}

/// Bản dịch vi / en cho từng khóa.
#[must_use]
pub fn t(lang: Lang, id: StrId) -> &'static str {
    let (vi, en) = match id {
        StrId::DashOpen => ("Bảng điều khiển", "Dashboard"),
        StrId::SystemAudio => ("Âm thanh hệ thống", "System audio"),
        StrId::NoAudio => ("Đang im lặng", "Silent"),
        StrId::Cpu => ("CPU", "CPU"),
        StrId::Ram => ("RAM", "RAM"),
        StrId::Down => ("Tải xuống", "Down"),
        StrId::Up => ("Tải lên", "Up"),
        StrId::Battery => ("Pin", "Battery"),
        StrId::Charging => ("Đang sạc", "Charging"),
        StrId::MediaTitle => ("Đang phát", "Now playing"),
        StrId::Volume => ("Âm lượng", "Volume"),
        StrId::NowPlaying => ("Đang phát", "Playing"),
        StrId::Settings => ("Cài đặt", "Settings"),
        StrId::Quit => ("Thoát", "Quit"),
        StrId::Dashboard => ("ThinTab", "ThinTab"),
        StrId::LaunchAtStartup => ("Khởi động cùng Windows", "Launch at startup"),
        StrId::ClickThrough => ("Cho chuột xuyên qua thanh", "Click through the bar"),
        StrId::Language => ("Ngôn ngữ / Language", "Language / Ngôn ngữ"),
        StrId::VisualizerMode => ("Chế độ hiển thị", "Visualizer mode"),
        StrId::ModeBars => ("Thanh phổ", "Bars"),
        StrId::ModeWave => ("Dạng sóng", "Wave"),
        StrId::HotkeyHint => (
            "Ctrl+Alt+Space: mở/đóng  •  Chuột phải: menu",
            "Ctrl+Alt+Space: toggle  •  Right-click: menu",
        ),
        StrId::GlassMode => ("Chất liệu kính mờ", "Frosted glass"),
        StrId::NetTile => ("Mạng", "Network"),
        StrId::BatteryFull => ("Đầy", "Full"),
        StrId::OnBattery => ("Đang dùng pin", "On battery"),
        StrId::DiscordRpc => ("Discord Rich Presence", "Discord Rich Presence"),
    };
    match lang {
        Lang::Vi => vi,
        Lang::En => en,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn song_ngu() {
        assert_eq!(t(Lang::Vi, StrId::Quit), "Thoát");
        assert_eq!(t(Lang::En, StrId::Quit), "Quit");
        assert_eq!(t(Lang::Vi, StrId::VisualizerMode), "Chế độ hiển thị");
    }

    #[test]
    fn parse_lang() {
        assert_eq!(Lang::parse("vi"), Some(Lang::Vi));
        assert_eq!(Lang::parse(" EN "), Some(Lang::En));
        assert_eq!(Lang::parse("jp"), None);
    }
}
