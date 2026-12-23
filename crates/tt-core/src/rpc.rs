//! Discord Rich Presence - giao thức + dữ liệu presence (thuần Rust, 0 dependency).
//!
//! ThinTab tự nói chuyện với Discord qua named pipe `discord-ipc-0..9` đúng
//! chuẩn game (không cần bot, không cần Discord app). Module này gói phần
//! logic thuần: đóng gói khung nhị phân, viết JSON tối thiểu, chọn icon theo
//! nhiệt độ CPU. Phần pipe Win32 nằm ở `tt-app::rpc`.
//!
//! Giao thức Discord IPC (mỗi gói):
//! ```text
//! [i32 LE opcode][i32 LE độ_dài][thân JSON utf-8]
//! ```
//! Opcode: 0 Handshake, 1 Frame, 2 Close, 3 Ping, 4 Pong.

use crate::i18n::Lang;

/// Opcode Handshake - gói đầu tiên khi vừa nối pipe
pub const OP_HANDSHAKE: i32 = 0;
/// Opcode Frame - mang lệnh JSON (SET_ACTIVITY...)
pub const OP_FRAME: i32 = 1;
/// Opcode Close - Discord yêu cầu ngắt
pub const OP_CLOSE: i32 = 2;
/// Opcode Ping - Discord hỏi thăm, phải trả Pong
pub const OP_PING: i32 = 3;
/// Opcode Pong - đáp lại Ping
pub const OP_PONG: i32 = 4;

// ---------------------------------------------------------------------------
// Ngưỡng nhiệt độ -> trạng thái icon
// ---------------------------------------------------------------------------

/// Mức nhiệt của máy, tương ứng 1 icon anime trên Discord
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TempLevel {
    /// Mát (< 45°C) - girl mùa đông
    Cool,
    /// Bình thường (45-64°C) - girl mùa xuân
    Normal,
    /// Ấm (65-79°C) - girl mùa thu
    Warm,
    /// Nóng (>= 80°C) - girl biển nắng
    Hot,
}

/// Ngưỡng chia mức nhiệt (chỉnh được trong thintab.ini)
#[derive(Debug, Clone, Copy)]
pub struct TempThresholds {
    /// nhiệt độ trở lên là "bình thường" (dưới mức này = mát)
    pub normal: f32,
    /// nhiệt độ trở lên là "ấm"
    pub warm: f32,
    /// nhiệt độ trở lên là "nóng"
    pub hot: f32,
}

impl Default for TempThresholds {
    fn default() -> Self {
        Self {
            normal: 45.0,
            warm: 65.0,
            hot: 80.0,
        }
    }
}

impl TempThresholds {
    /// Chọn mức nhiệt từ số đo. Nhiệt độ không biết (None) -> Normal (an toàn).
    #[must_use]
    pub fn level(&self, temp: Option<f32>) -> TempLevel {
        let Some(t) = temp else {
            return TempLevel::Normal;
        };
        if t >= self.hot {
            TempLevel::Hot
        } else if t >= self.warm {
            TempLevel::Warm
        } else if t >= self.normal {
            TempLevel::Normal
        } else {
            TempLevel::Cool
        }
    }
}

impl TempLevel {
    /// Tên asset icon lớn đã tải lên Discord Developer Portal
    #[must_use]
    pub fn asset(self) -> &'static str {
        match self {
            TempLevel::Cool => "thintab_cool",
            TempLevel::Normal => "thintab_normal",
            TempLevel::Warm => "thintab_warm",
            TempLevel::Hot => "thintab_hot",
        }
    }

    /// Chú thích khi di chuột vào icon lớn
    #[must_use]
    pub fn large_text(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (TempLevel::Cool, Lang::Vi) => "ThinTab · Mát lạnh",
            (TempLevel::Cool, Lang::En) => "ThinTab · Cool",
            (TempLevel::Normal, Lang::Vi) => "ThinTab · Ổn định",
            (TempLevel::Normal, Lang::En) => "ThinTab · Normal",
            (TempLevel::Warm, Lang::Vi) => "ThinTab · Đang ấm",
            (TempLevel::Warm, Lang::En) => "ThinTab · Warming up",
            (TempLevel::Hot, Lang::Vi) => "ThinTab · Nóng máy!",
            (TempLevel::Hot, Lang::En) => "ThinTab · Overheating!",
        }
    }

    /// Dòng trạng thái (state) hiển thị dưới dòng chi tiết
    #[must_use]
    pub fn state_text(self, lang: Lang, temp: Option<f32>) -> String {
        let mood = match (self, lang) {
            (TempLevel::Cool, Lang::Vi) => "Mát lạnh như tuyết",
            (TempLevel::Cool, Lang::En) => "Cool as snow",
            (TempLevel::Normal, Lang::Vi) => "Nhiệt độ ổn định",
            (TempLevel::Normal, Lang::En) => "Temperature is stable",
            (TempLevel::Warm, Lang::Vi) => "Đang ấm lên rồi nhé",
            (TempLevel::Warm, Lang::En) => "Warming up",
            (TempLevel::Hot, Lang::Vi) => "Nóng quá, hạ nhiệt thôi!",
            (TempLevel::Hot, Lang::En) => "Too hot, time to cool down!",
        };
        match temp {
            // không đọc được nhiệt độ -> gợi ý cách khắc phục
            None if self == TempLevel::Normal => match lang {
                Lang::Vi => "Chạy LibreHardwareMonitor để xem nhiệt độ".into(),
                Lang::En => "Run LibreHardwareMonitor for CPU temp".into(),
            },
            _ => mood.into(),
        }
    }
}

/// Đổi 0.1 Kelvin (WMI MSAcpi) sang °C
#[must_use]
pub fn tenths_kelvin_to_celsius(tenths: i32) -> f32 {
    tenths as f32 / 10.0 - 273.15
}

/// Nhiệt độ hợp lệ của CPU (loại giá trị rác của một số main)
#[must_use]
pub fn plausible_cpu_temp(c: f32) -> bool {
    (-20.0..=120.0).contains(&c)
}

// ---------------------------------------------------------------------------
// Activity (nội dung hiển thị trên Discord)
// ---------------------------------------------------------------------------

/// Một lần cập nhật trạng thái lên Discord
#[derive(Debug, Clone, Default)]
pub struct Activity {
    /// Dòng 1: "CPU 42°C • RAM 38%"
    pub details: String,
    /// Dòng 2: mood / trạng thái
    pub state: String,
    /// Thời điểm bắt đầu đếm "đã chạy" (unix giây)
    pub start_ts: Option<u64>,
    /// Asset icon lớn (thintab_cool/normal/warm/hot)
    pub large_image: String,
    /// Hover icon lớn
    pub large_text: String,
    /// Asset icon nhỏ (victory_cat)
    pub small_image: String,
    /// Hover icon nhỏ - credit nguồn độ chế
    pub small_text: String,
}

/// Dòng chi tiết: "CPU 42°C • RAM 38%" (hoặc "--" khi không đo được nhiệt)
#[must_use]
pub fn details_line(temp: Option<f32>, ram_used_mb: f32, ram_total_mb: f32) -> String {
    let ram = if ram_total_mb > 0.0 {
        format!("{}%", (ram_used_mb / ram_total_mb * 100.0).round() as u32)
    } else {
        "?%".to_string()
    };
    match temp {
        Some(t) => format!("CPU {:.0}°C • RAM {}", t, ram),
        None => format!("CPU --°C • RAM {}", ram),
    }
}

// ---------------------------------------------------------------------------
// JSON tối thiểu (chỉ viết, không cần parser đầy đủ)
// ---------------------------------------------------------------------------

/// Escape một chuỗi sang JSON string (không kèm dấu ngoặc kép hai đầu)
pub fn json_escape(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
}

/// Thân JSON của gói Handshake
#[must_use]
pub fn handshake_json(client_id: &str) -> String {
    let mut s = String::with_capacity(64);
    s.push_str("{\"v\":1,\"client_id\":\"");
    json_escape(client_id, &mut s);
    s.push_str("\"}");
    s
}

/// Thân JSON của lệnh SET_ACTIVITY. `activity = None` để xóa trạng thái.
#[must_use]
pub fn set_activity_json(activity: Option<&Activity>, pid: u32, nonce: &str) -> String {
    let mut s = String::with_capacity(512);
    s.push_str("{\"cmd\":\"SET_ACTIVITY\",\"args\":{\"pid\":");
    s.push_str(&pid.to_string());
    s.push_str(",\"activity\":");
    if let Some(a) = activity {
        s.push_str("{\"details\":\"");
        json_escape(&a.details, &mut s);
        s.push_str("\",\"state\":\"");
        json_escape(&a.state, &mut s);
        s.push('"');
        if let Some(ts) = a.start_ts {
            s.push_str(",\"timestamps\":{\"start\":");
            s.push_str(&ts.to_string());
            s.push('}');
        }
        s.push_str(",\"assets\":{\"large_image\":\"");
        json_escape(&a.large_image, &mut s);
        s.push_str("\",\"large_text\":\"");
        json_escape(&a.large_text, &mut s);
        s.push_str("\",\"small_image\":\"");
        json_escape(&a.small_image, &mut s);
        s.push_str("\",\"small_text\":\"");
        json_escape(&a.small_text, &mut s);
        s.push_str("\"}}");
    } else {
        s.push_str("null");
    }
    s.push_str("},\"nonce\":\"");
    json_escape(nonce, &mut s);
    s.push_str("\"}");
    s
}

/// Discord có gửi sự kiện READY (bắt tay thành công)?
#[must_use]
pub fn is_ready_evt(body: &str) -> bool {
    body.contains("\"evt\":\"READY\"") || body.contains("\"evt\": \"READY\"")
}

// ---------------------------------------------------------------------------
// Đóng gói khung nhị phân
// ---------------------------------------------------------------------------

/// Ghi gói `[opcode][len][json]` vào cuối `out`
pub fn encode_packet(opcode: i32, json: &str, out: &mut Vec<u8>) {
    out.reserve(8 + json.len());
    out.extend_from_slice(&opcode.to_le_bytes());
    out.extend_from_slice(&(json.len() as i32).to_le_bytes());
    out.extend_from_slice(json.as_bytes());
}

/// Đọc lần lượt các gói từ luồng byte nhận được (chấp nhận gói bị cắt đôi)
#[derive(Default)]
pub struct FrameReader {
    buf: Vec<u8>,
}

impl FrameReader {
    /// Nạp thêm dữ liệu thô vừa đọc từ pipe
    pub fn push(&mut self, bytes: &[u8]) {
        // chống phình buf khi Discord gửi rác: giữ tối đa 1 MB
        if self.buf.len() > 1 << 20 {
            self.buf.clear();
        }
        self.buf.extend_from_slice(bytes);
    }

    /// Lấy gói hoàn chỉnh kế tiếp (opcode, thân JSON) nếu có
    #[must_use]
    pub fn next_frame(&mut self) -> Option<(i32, String)> {
        if self.buf.len() < 8 {
            return None;
        }
        let mut op = [0u8; 4];
        let mut len = [0u8; 4];
        op.copy_from_slice(&self.buf[0..4]);
        len.copy_from_slice(&self.buf[4..8]);
        let opcode = i32::from_le_bytes(op);
        let length = i32::from_le_bytes(len);
        // gói rác / âm -> vứt buffer để đồng bộ lại
        if !(0..=(1 << 20)).contains(&length) {
            self.buf.clear();
            return None;
        }
        let length = length as usize;
        if self.buf.len() < 8 + length {
            return None; // chưa đủ, chờ đọc tiếp
        }
        let body = String::from_utf8_lossy(&self.buf[8..8 + length]).into_owned();
        self.buf.drain(0..8 + length);
        Some((opcode, body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn khung_vong_lap() {
        let json = handshake_json("1234567890");
        let mut wire = Vec::new();
        encode_packet(OP_HANDSHAKE, &json, &mut wire);
        // cắt thành 3 mảnh bất kỳ để mô phỏng TCP/pipe đọc từng phần
        let mut rd = FrameReader::default();
        rd.push(&wire[0..3]);
        assert!(rd.next_frame().is_none());
        rd.push(&wire[3..10]);
        assert!(rd.next_frame().is_none());
        rd.push(&wire[10..]);
        let (op, body) = rd.next_frame().unwrap();
        assert_eq!(op, OP_HANDSHAKE);
        assert_eq!(body, json);
        assert!(rd.next_frame().is_none());
    }

    #[test]
    fn hai_goi_lien_tiep() {
        let mut wire = Vec::new();
        encode_packet(OP_FRAME, "{\"a\":1}", &mut wire);
        encode_packet(OP_PING, "{\"b\":2}", &mut wire);
        let mut rd = FrameReader::default();
        rd.push(&wire);
        assert_eq!(rd.next_frame().unwrap().0, OP_FRAME);
        assert_eq!(rd.next_frame().unwrap().0, OP_PING);
        assert!(rd.next_frame().is_none());
    }

    #[test]
    fn goi_rac_khong_khoa_vinh_vien() {
        // header có độ dài âm (rác) -> vứt buffer, không bị khóa vĩnh viễn
        let mut rd = FrameReader::default();
        let mut junk = Vec::new();
        junk.extend_from_slice(&1i32.to_le_bytes()); // opcode
        junk.extend_from_slice(&i32::MIN.to_le_bytes()); // len âm
        rd.push(&junk);
        assert!(rd.next_frame().is_none());
        // buffer đã vứt, gói hợp lý tiếp theo vẫn đọc được
        let mut ok = Vec::new();
        encode_packet(OP_FRAME, "{}", &mut ok);
        rd.push(&ok);
        assert_eq!(rd.next_frame().unwrap().0, OP_FRAME);
    }

    #[test]
    fn json_escape_day_du() {
        let mut s = String::new();
        json_escape("a\"b\\c\nd\te", &mut s);
        assert_eq!(s, "a\\\"b\\\\c\\nd\\te");
        let mut s2 = String::new();
        json_escape("\u{1}ké", &mut s2);
        assert_eq!(s2, "\\u0001ké");
        // dấu tiếng Việt giữ nguyên (utf-8 chuẩn của Discord)
        let mut s3 = String::new();
        json_escape("Nóng quá, hạ nhiệt thôi!", &mut s3);
        assert_eq!(s3, "Nóng quá, hạ nhiệt thôi!");
    }

    #[test]
    fn activity_json_dung_hinh_dang() {
        let a = Activity {
            details: "CPU 88°C • RAM 81%".into(),
            state: "Nóng \"quá\"!".into(),
            start_ts: Some(1_700_000_000),
            large_image: "thintab_hot".into(),
            large_text: "ThinTab · Nóng máy!".into(),
            small_image: "victory_cat".into(),
            small_text: "victory_vn".into(),
        };
        let j = set_activity_json(Some(&a), 42, "nonce1");
        assert!(j.starts_with("{\"cmd\":\"SET_ACTIVITY\",\"args\":{\"pid\":42"));
        assert!(j.contains("\"details\":\"CPU 88°C • RAM 81%\""));
        assert!(j.contains("\"state\":\"Nóng \\\"quá\\\"!\""));
        assert!(j.contains("\"timestamps\":{\"start\":1700000000}"));
        assert!(j.contains("\"large_image\":\"thintab_hot\""));
        assert!(j.contains("\"small_image\":\"victory_cat\""));
        assert!(j.contains("\"small_text\":\"victory_vn\""));
        assert!(j.ends_with(",\"nonce\":\"nonce1\"}"));
        // xóa trạng thái
        let clear = set_activity_json(None, 42, "n2");
        assert!(clear.contains("\"activity\":null"));
    }

    #[test]
    fn nguong_nhiet_4_muc() {
        let th = TempThresholds::default();
        assert_eq!(th.level(Some(30.0)), TempLevel::Cool);
        assert_eq!(th.level(Some(44.9)), TempLevel::Cool);
        assert_eq!(th.level(Some(45.0)), TempLevel::Normal);
        assert_eq!(th.level(Some(64.9)), TempLevel::Normal);
        assert_eq!(th.level(Some(65.0)), TempLevel::Warm);
        assert_eq!(th.level(Some(79.9)), TempLevel::Warm);
        assert_eq!(th.level(Some(80.0)), TempLevel::Hot);
        assert_eq!(th.level(Some(95.0)), TempLevel::Hot);
        // không đo được -> Normal an toàn
        assert_eq!(th.level(None), TempLevel::Normal);
    }

    #[test]
    fn doi_kelvin_sang_c() {
        let c = tenths_kelvin_to_celsius(3282); // 328.2 K
        assert!((c - 55.05).abs() < 0.01);
        assert!(plausible_cpu_temp(c));
        assert!(!plausible_cpu_temp(-60.0));
        assert!(!plausible_cpu_temp(150.0));
    }

    #[test]
    fn dong_chi_tiet() {
        let d = details_line(Some(42.4), 3800.0, 16000.0);
        assert_eq!(d, "CPU 42°C • RAM 24%");
        let n = details_line(None, 0.0, 0.0);
        assert_eq!(n, "CPU --°C • RAM ?%");
    }

    #[test]
    fn asset_theo_muc() {
        assert_eq!(TempLevel::Cool.asset(), "thintab_cool");
        assert_eq!(TempLevel::Normal.asset(), "thintab_normal");
        assert_eq!(TempLevel::Warm.asset(), "thintab_warm");
        assert_eq!(TempLevel::Hot.asset(), "thintab_hot");
    }

    #[test]
    fn nhan_evt_ready() {
        assert!(is_ready_evt(
            "{\"cmd\":null,\"data\":{\"v\":1},\"evt\":\"READY\"}"
        ));
        assert!(!is_ready_evt("{\"evt\":\"ERROR\"}"));
    }
}
