//! Định dạng hiển thị: giờ, ngày, byte, phần trăm.
//! Tách riêng để dùng chung giữa DeskBar, Dashboard và bài test.

/// Số giây trong ngày -> "HH:MM"
#[must_use]
pub fn hhmm(h: u32, m: u32) -> String {
    format!("{:02}:{:02}", h, m)
}

/// Số giây trong ngày -> "HH:MM:SS"
#[must_use]
pub fn hhmmss(h: u32, m: u32, s: u32) -> String {
    format!("{:02}:{:02}:{:02}", h, m, s)
}

/// Tên thứ theo tiếng Việt (0 = Chủ nhật ... 6 = Thứ bảy)
#[must_use]
pub fn weekday_vi(wd: u32) -> &'static str {
    match wd {
        0 => "Chủ nhật",
        1 => "Thứ hai",
        2 => "Thứ ba",
        3 => "Thứ tư",
        4 => "Thứ năm",
        5 => "Thứ sáu",
        _ => "Thứ bảy",
    }
}

/// Tên thứ tiếng Việt dạng ngắn: "CN", "T2".."T7"
#[must_use]
pub fn weekday_vi_short(wd: u32) -> &'static str {
    match wd {
        0 => "CN",
        1 => "T2",
        2 => "T3",
        3 => "T4",
        4 => "T5",
        5 => "T6",
        _ => "T7",
    }
}

/// Tên thứ tiếng Anh ngắn: "Sun".."Sat"
#[must_use]
pub fn weekday_en_short(wd: u32) -> &'static str {
    match wd {
        0 => "Sun",
        1 => "Mon",
        2 => "Tue",
        3 => "Wed",
        4 => "Thu",
        5 => "Fri",
        _ => "Sat",
    }
}

/// Tên tháng tiếng Anh ngắn
#[must_use]
pub fn month_en_short(mo: u32) -> &'static str {
    match mo {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        _ => "Dec",
    }
}

/// Dòng ngày đầy đủ trên Dashboard: "Thứ hai, 23 tháng 12, 2026"
#[must_use]
pub fn date_full_vi(wd: u32, d: u32, mo: u32, y: u32) -> String {
    format!("{}, {} tháng {}, {}", weekday_vi(wd), d, mo, y)
}

/// Dòng ngày đầy đủ tiếng Anh: "Monday, Dec 23, 2026"
#[must_use]
pub fn date_full_en(wd: u32, d: u32, mo: u32, y: u32) -> String {
    format!(
        "{}, {} {}, {}",
        weekday_en_short(wd),
        month_en_short(mo),
        d,
        y
    )
}

/// Dòng ngày ngắn trên DeskBar: "T2 23/12" hoặc "Mon 12/23"
#[must_use]
pub fn date_short(wd: u32, d: u32, mo: u32, en: bool) -> String {
    if en {
        format!("{} {}/{}", weekday_en_short(wd), mo, d)
    } else {
        format!("{} {}/{}", weekday_vi_short(wd), d, mo)
    }
}

/// Tốc độ mạng dạng người đọc được: "1.2 MB/s", "356 KB/s"
#[must_use]
pub fn net_speed(bytes_per_sec: f64) -> String {
    if bytes_per_sec < 1024.0 {
        format!("{} B/s", bytes_per_sec as u64)
    } else if bytes_per_sec < 1024.0 * 1024.0 {
        format!("{:.1} KB/s", bytes_per_sec / 1024.0)
    } else {
        format!("{:.1} MB/s", bytes_per_sec / (1024.0 * 1024.0))
    }
}

/// Dung lượng RAM: "6.4 / 16.0 GB"
#[must_use]
pub fn gb_pair(used_mb: f32, total_mb: f32) -> String {
    format!("{:.1}/{:.1} GB", used_mb / 1024.0, total_mb / 1024.0)
}

/// Phần trăm làm tròn: "42%"
#[must_use]
pub fn pct(v: f32) -> String {
    format!("{}%", (v + 0.5) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gio_va_ngay() {
        assert_eq!(hhmm(9, 5), "09:05");
        assert_eq!(hhmmss(23, 59, 1), "23:59:01");
        assert_eq!(weekday_vi(0), "Chủ nhật");
        assert_eq!(weekday_vi_short(3), "T4");
        assert_eq!(date_short(2, 23, 12, false), "T3 23/12");
        assert_eq!(date_short(2, 23, 12, true), "Tue 12/23");
    }

    #[test]
    fn toc_do_mang() {
        assert_eq!(net_speed(512.0), "512 B/s");
        assert_eq!(net_speed(2048.0), "2.0 KB/s");
        assert_eq!(net_speed(2.5 * 1024.0 * 1024.0), "2.5 MB/s");
    }

    #[test]
    fn ram_va_phan_tram() {
        assert_eq!(gb_pair(6553.6, 16384.0), "6.4/16.0 GB");
        assert_eq!(pct(41.6), "42%");
    }
}
