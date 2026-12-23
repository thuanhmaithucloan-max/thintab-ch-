//! Thống kê hệ thống: CPU, RAM, pin, mạng - đọc thẳng API hệ điều hành.
//!
//! Không dùng crate sysinfo (nặng): tự đọc GlobalMemoryStatusEx / GetSystemTimes /
//! GetSystemPowerStatus trên Windows và /proc trên Linux để cực nhẹ.

/// Ảnh chụp thống kê tại một thời điểm
#[derive(Debug, Clone, Default)]
pub struct StatsSnapshot {
    /// Phần trăm CPU toàn máy (0..100)
    pub cpu_usage: f32,
    /// RAM đã dùng (MB)
    pub ram_used_mb: f32,
    /// RAM tổng (MB)
    pub ram_total_mb: f32,
    /// Pin: (mức %, có đang sạc không)
    pub battery: Option<(u8, bool)>,
    /// Tốc độ tải xuống (byte/giây)
    pub net_down: f64,
    /// Tốc độ tải lên (byte/giây)
    pub net_up: f64,
}

/// Nguồn thống kê: gọi `sample()` mỗi giây (tick 1Hz là đủ cho UI).
pub trait StatsSource {
    fn sample(&mut self) -> StatsSnapshot;
}

// ---------------------------------------------------------------------------
// Windows: đọc thẳng Win32 API
// ---------------------------------------------------------------------------
#[cfg(windows)]
pub mod win {
    use super::StatsSnapshot;
    use windows_sys::Win32::Foundation::{FILETIME, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};
    use windows_sys::Win32::System::Power::GetSystemPowerStatus;
    use windows_sys::Win32::System::Power::SYSTEM_POWER_STATUS;
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetSystemTimes};

    /// Nguồn thống kê Windows (CPU/RAM/pin/mạng)
    pub struct WinStats {
        prev_idle: u64,
        prev_total: u64,
        prev_in: u64,
        prev_out: u64,
        /// chỉ số interface đang hoạt động (lấy khi sample đầu)
        ifaces: Vec<usize>,
        first: bool,
    }

    impl WinStats {
        #[must_use]
        pub fn new() -> Self {
            Self {
                prev_idle: 0,
                prev_total: 0,
                prev_in: 0,
                prev_out: 0,
                ifaces: Vec::new(),
                first: true,
            }
        }

        fn cpu(&mut self) -> f32 {
            let mut idle = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            let mut krn = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            let mut usr = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            unsafe {
                if GetSystemTimes(&mut idle, &mut krn, &mut usr) == 0 {
                    return 0.0;
                }
            }
            let f =
                |t: &FILETIME| (u64::from(t.dwLowDateTime)) | ((u64::from(t.dwHighDateTime)) << 32);
            let idle = f(&idle);
            let total = f(&krn) + f(&usr);
            let (di, dt) = (
                idle.saturating_sub(self.prev_idle),
                total.saturating_sub(self.prev_total),
            );
            self.prev_idle = idle;
            self.prev_total = total;
            if dt == 0 {
                return 0.0;
            }
            ((dt - di) as f32 / dt as f32 * 100.0).clamp(0.0, 100.0)
        }

        fn ram() -> (f32, f32) {
            let mut m = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            unsafe { GlobalMemoryStatusEx(&mut m) };
            let total = m.ullTotalPhys as f64 / (1024.0 * 1024.0);
            let avail = m.ullAvailPhys as f64 / (1024.0 * 1024.0);
            ((total - avail) as f32, total as f32)
        }

        fn battery() -> Option<(u8, bool)> {
            let mut s = SYSTEM_POWER_STATUS::default();
            unsafe { GetSystemPowerStatus(&mut s) };
            if s.BatteryFlag == 255 || s.BatteryLifePercent > 100 {
                return None; // không có pin (máy bàn)
            }
            let ac = s.ACLineStatus == 1;
            Some((s.BatteryLifePercent, ac))
        }

        fn net(&mut self) -> (f64, f64) {
            if self.first {
                // Lấy danh sách interface từ GetIfTable2 một lần là đủ phức tạp;
                // cách nhẹ nhất: quét chỉ số 1..64 và giữ lại interface có dữ liệu tăng.
                self.first = false;
            }
            let mut tot_in = 0u64;
            let mut tot_out = 0u64;
            let mut keep = Vec::new();
            for &idx in &self.ifaces.clone() {
                let mut row: MIB_IF_ROW2 = unsafe { std::mem::zeroed() };
                row.InterfaceIndex = u32::try_from(idx).unwrap_or(0);
                unsafe {
                    if GetIfEntry2(&mut row) == NO_ERROR {
                        let i = row.InOctets;
                        let o = row.OutOctets;
                        if i > 0 || o > 0 {
                            tot_in = tot_in.saturating_add(i);
                            tot_out = tot_out.saturating_add(o);
                            keep.push(idx);
                        }
                    }
                }
            }
            if keep.is_empty() {
                // lần đầu: dò các interface phổ biến
                for idx in 1..=40usize {
                    let mut row: MIB_IF_ROW2 = unsafe { std::mem::zeroed() };
                    row.InterfaceIndex = idx as u32;
                    unsafe {
                        if GetIfEntry2(&mut row) == NO_ERROR
                            && (row.InOctets > 0 || row.OutOctets > 0)
                            && row.OperStatus == 1
                        {
                            // OperStatus == 1 (IfOperStatusUp) và đã có lưu lượng
                            tot_in = tot_in.saturating_add(row.InOctets);
                            tot_out = tot_out.saturating_add(row.OutOctets);
                            keep.push(idx);
                        }
                    }
                }
                self.ifaces = keep;
                self.prev_in = tot_in;
                self.prev_out = tot_out;
                return (0.0, 0.0);
            }
            self.ifaces = keep;
            let din = tot_in.saturating_sub(self.prev_in) as f64;
            let dout = tot_out.saturating_sub(self.prev_out) as f64;
            self.prev_in = tot_in;
            self.prev_out = tot_out;
            (din, dout) // byte/giây vì sample 1 lần/giây
        }
    }

    impl Default for WinStats {
        fn default() -> Self {
            Self::new()
        }
    }

    impl super::StatsSource for WinStats {
        fn sample(&mut self) -> StatsSnapshot {
            let (ram_used, ram_total) = Self::ram();
            let (down, up) = self.net();
            StatsSnapshot {
                cpu_usage: self.cpu(),
                ram_used_mb: ram_used,
                ram_total_mb: ram_total,
                battery: Self::battery(),
                net_down: down,
                net_up: up,
            }
        }
    }

    /// Đánh dấu tiến trình là "background priority" để OS không ưu tiên sai chỗ
    pub fn lower_process_priority() {
        // BELOW_NORMAL_PRIORITY_CLASS = 0x4000
        unsafe {
            windows_sys::Win32::System::Threading::SetPriorityClass(GetCurrentProcess(), 0x4000);
        }
    }
}

// ---------------------------------------------------------------------------
// Linux: đọc /proc (chỉ để phát triển và chạy test trong CI ubuntu)
// ---------------------------------------------------------------------------
#[cfg(not(windows))]
pub mod linux {
    use super::StatsSnapshot;

    /// Nguồn thống kê Linux từ /proc
    pub struct ProcStats {
        prev_idle: u64,
        prev_total: u64,
        prev_in: u64,
        prev_out: u64,
        first: bool,
    }

    impl ProcStats {
        #[must_use]
        pub fn new() -> Self {
            Self {
                prev_idle: 0,
                prev_total: 0,
                prev_in: 0,
                prev_out: 0,
                first: true,
            }
        }
    }

    impl Default for ProcStats {
        fn default() -> Self {
            Self::new()
        }
    }

    impl super::StatsSource for ProcStats {
        fn sample(&mut self) -> StatsSnapshot {
            // CPU
            let mut cpu = 0.0f32;
            if let Ok(s) = std::fs::read_to_string("/proc/stat") {
                if let Some(line) = s.lines().next() {
                    let vals: Vec<u64> = line
                        .split_whitespace()
                        .skip(1)
                        .filter_map(|v| v.parse().ok())
                        .collect();
                    if vals.len() >= 4 {
                        let idle = vals[3] + vals.get(4).copied().unwrap_or(0);
                        let total: u64 = vals.iter().sum();
                        let dt = total.saturating_sub(self.prev_total);
                        let di = idle.saturating_sub(self.prev_idle);
                        if dt > 0 {
                            cpu = ((dt - di) as f32 / dt as f32 * 100.0).clamp(0.0, 100.0);
                        }
                        self.prev_idle = idle;
                        self.prev_total = total;
                    }
                }
            }
            // RAM
            let (mut used, mut total) = (0.0f32, 0.0f32);
            if let Ok(s) = std::fs::read_to_string("/proc/meminfo") {
                let mut mem = 0u64;
                let mut avail = 0u64;
                for line in s.lines() {
                    if let Some(v) = line.strip_prefix("MemTotal:") {
                        mem = v
                            .trim()
                            .split(' ')
                            .next()
                            .and_then(|x| x.parse().ok())
                            .unwrap_or(0);
                    }
                    if let Some(v) = line.strip_prefix("MemAvailable:") {
                        avail = v
                            .trim()
                            .split(' ')
                            .next()
                            .and_then(|x| x.parse().ok())
                            .unwrap_or(0);
                    }
                }
                total = mem as f32 / 1024.0;
                used = total - avail as f32 / 1024.0;
            }
            // Mạng
            let (mut down, mut up) = (0.0f64, 0.0f64);
            if let Ok(s) = std::fs::read_to_string("/proc/net/dev") {
                let mut tin = 0u64;
                let mut tout = 0u64;
                for line in s.lines().skip(2) {
                    if let Some((_, rest)) = line.split_once(':') {
                        let vals: Vec<u64> = rest
                            .split_whitespace()
                            .filter_map(|v| v.parse().ok())
                            .collect();
                        if vals.len() >= 9 {
                            tin += vals[0];
                            tout += vals[8];
                        }
                    }
                }
                if !self.first {
                    down = tin.saturating_sub(self.prev_in) as f64;
                    up = tout.saturating_sub(self.prev_out) as f64;
                }
                self.first = false;
                self.prev_in = tin;
                self.prev_out = tout;
            }
            StatsSnapshot {
                cpu_usage: cpu,
                ram_used_mb: used,
                ram_total_mb: total,
                battery: None,
                net_down: down,
                net_up: up,
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Nguồn giả lập cho test + ảnh golden
// ---------------------------------------------------------------------------
pub mod fake {
    use super::StatsSnapshot;

    /// Nguồn thống kê giả: đặt trước, đọc sau
    pub struct FakeStats {
        pub snap: StatsSnapshot,
    }

    impl FakeStats {
        #[must_use]
        pub fn typical() -> Self {
            Self {
                snap: StatsSnapshot {
                    cpu_usage: 23.0,
                    ram_used_mb: 6144.0,
                    ram_total_mb: 16384.0,
                    battery: Some((76, false)),
                    net_down: 1_800_000.0,
                    net_up: 96_000.0,
                },
            }
        }
        #[must_use]
        pub fn idle_desktop() -> Self {
            Self {
                snap: StatsSnapshot {
                    cpu_usage: 2.0,
                    ram_used_mb: 4200.0,
                    ram_total_mb: 16384.0,
                    battery: Some((100, true)),
                    net_down: 12_000.0,
                    net_up: 2_400.0,
                },
            }
        }
    }

    impl super::StatsSource for FakeStats {
        fn sample(&mut self) -> StatsSnapshot {
            self.snap.clone()
        }
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::linux::ProcStats;
    use super::*;

    #[test]
    fn doc_proc_hai_lan() {
        let mut st = ProcStats::new();
        let a = st.sample();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let b = st.sample();
        // CPU trong khoảng hợp lệ
        assert!((0.0..=100.0).contains(&a.cpu_usage));
        assert!((0.0..=100.0).contains(&b.cpu_usage));
        // RAM tổng > 0 trên máy thật
        assert!(b.ram_total_mb > 0.0);
    }
}
