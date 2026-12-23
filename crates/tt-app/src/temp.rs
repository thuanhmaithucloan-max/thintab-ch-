//! Đọc nhiệt độ CPU qua WMI (COM thuần, không spawn process con).
//!
//! Thứ tự ưu tiên - nguồn nào cho số liệu thì dùng nguồn đó:
//!   1. `root\LibreHardwareMonitor`  - chính xác nhất (cần app LHM đang chạy)
//!   2. `root\OpenHardwareMonitor`   - bản cũ OHM
//!   3. `root\wmi` MSAcpi_ThermalZoneTemperature - có sẵn của Windows,
//!      nhiều main không hỗ trợ hoặc trả giá trị rác (đã lọc)
//!
//! Nguồn hỏng 3 lần liền được "nghỉ" và thỉnh thoảng thử lại - mỗi tick 15s
//! chỉ tốn vài ms COM, giữa 2 tick CPU bằng 0.

#![cfg(windows)]

use tt_core::rpc::{plausible_cpu_temp, tenths_kelvin_to_celsius};

use windows::core::{BSTR, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoSetProxyBlanket, CLSCTX_INPROC_SERVER, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::RPC_C_AUTHN_WINNT;
use windows::Win32::System::Variant::{
    VariantClear, VARIANT, VT_BSTR, VT_I4, VT_R4, VT_R8, VT_UI4,
};
use windows::Win32::System::Wmi::{
    IEnumWbemClassObject, IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator,
    WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
};

/// Số nguồn đọc nhiệt
const N_SRC: usize = 3;
/// Số lần fail liên tiếp để một nguồn "đi nghỉ"
const FAIL_LIMIT: u32 = 3;
/// Mỗi N lần đọc, đánh thức các nguồn đang nghỉ để thử lại (~10 phút)
const REPROBE_EVERY: u32 = 40;

/// Nguồn: root\LibreHardwareMonitor
const SRC_LHM: usize = 0;
/// Nguồn: root\OpenHardwareMonitor
const SRC_OHM: usize = 1;
/// Nguồn: ACPI thermal zone của Windows
const SRC_ACPI: usize = 2;

/// Bộ đọc nhiệt độ CPU (dùng trong luồng Discord RPC)
pub struct TempReader {
    /// nguồn cho kết quả gần nhất (thử trước)
    preferred: usize,
    /// đếm fail liên tiếp của từng nguồn
    fails: [u32; N_SRC],
    /// tổng số lần gọi (để định kỳ re-probe)
    calls: u32,
}

impl TempReader {
    #[must_use]
    pub fn new() -> Self {
        Self {
            preferred: SRC_LHM,
            fails: [0; N_SRC],
            calls: 0,
        }
    }

    /// Đọc nhiệt độ CPU (°C). None = không đo được lần này.
    pub fn read_cpu_temp(&mut self) -> Option<f32> {
        self.calls += 1;
        if self.calls.is_multiple_of(REPROBE_EVERY) {
            self.fails = [0; N_SRC]; // đánh thức các nguồn đang nghỉ
        }
        for k in 0..N_SRC {
            let src = (self.preferred + k) % N_SRC;
            if self.fails[src] >= FAIL_LIMIT {
                continue; // đang nghỉ
            }
            match query_source(src) {
                Some(t) if plausible_cpu_temp(t) => {
                    self.preferred = src;
                    self.fails = [0; N_SRC];
                    return Some(t);
                }
                _ => self.fails[src] += 1,
            }
        }
        None
    }
}

impl Default for TempReader {
    fn default() -> Self {
        Self::new()
    }
}

/// Cách đọc từng loại nguồn
enum Mode {
    /// bảng Sensor của LHM/OHM: Name (chuỗi) + Value (số)
    Sensor,
    /// MSAcpi: CurrentTemperature (0.1 Kelvin)
    Acpi,
}

/// Truy vấn một nguồn WMI, trả về nhiệt độ (°C) nếu đọc được
fn query_source(src: usize) -> Option<f32> {
    // (namespace, câu WQL, cách đọc)
    let (namespace, query, mode) = if src == SRC_LHM {
        (
            "root\\LibreHardwareMonitor",
            "SELECT Name,Value FROM Sensor WHERE SensorType='Temperature'",
            Mode::Sensor,
        )
    } else if src == SRC_OHM {
        (
            "root\\OpenHardwareMonitor",
            "SELECT Name,Value FROM Sensor WHERE SensorType='Temperature'",
            Mode::Sensor,
        )
    } else if src == SRC_ACPI {
        (
            "root\\wmi",
            "SELECT CurrentTemperature FROM MSAcpi_ThermalZoneTemperature",
            Mode::Acpi,
        )
    } else {
        return None; // không có nguồn này
    };
    let svc = connect_wmi(namespace)?;
    let enumerator = {
        let lang = BSTR::from("WQL");
        let q = BSTR::from(query);
        unsafe {
            svc.ExecQuery(
                &lang,
                &q,
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .ok()?
        }
    };

    match mode {
        Mode::Sensor => {
            // max nhiệt các sensor tên chứa "CPU", ưu tiên "CPU Package"/"Tctl"
            let mut best: Option<f32> = None;
            let mut best_pkg: Option<f32> = None;
            while let Some(obj) = next_object(&enumerator) {
                let Some(name) = get_prop_str(&obj, "Name") else {
                    continue;
                };
                let Some(val) = get_prop_num(&obj, "Value") else {
                    continue;
                };
                let lower = name.to_ascii_lowercase();
                if !lower.contains("cpu") || !plausible_cpu_temp(val as f32) {
                    continue;
                }
                best = Some(best.map_or(val as f32, |b: f32| b.max(val as f32)));
                if lower.contains("package") || lower.contains("tctl") {
                    best_pkg = Some(best_pkg.map_or(val as f32, |b: f32| b.max(val as f32)));
                }
            }
            best_pkg.or(best)
        }
        Mode::Acpi => {
            // nhiều thermal zone -> lấy max, đổi 0.1 K -> °C
            let mut best: Option<f32> = None;
            while let Some(obj) = next_object(&enumerator) {
                let Some(raw) = get_prop_num(&obj, "CurrentTemperature") else {
                    continue;
                };
                let t = tenths_kelvin_to_celsius(raw as i32);
                if plausible_cpu_temp(t) {
                    best = Some(best.map_or(t, |b: f32| b.max(t)));
                }
            }
            best
        }
    }
}

/// Nối WMI namespace + đặt blanket cho proxy (quyền người dùng hiện tại)
fn connect_wmi(namespace: &str) -> Option<IWbemServices> {
    unsafe {
        let locator: IWbemLocator =
            CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let ns = BSTR::from(namespace);
        let empty = BSTR::new();
        let svc = locator
            .ConnectServer(&ns, &empty, &empty, &empty, 0, &empty, None)
            .ok()?;
        CoSetProxyBlanket(
            &svc,
            RPC_C_AUTHN_WINNT,
            0, // RPC_C_AUTHZ_NONE
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
        .ok()?;
        Some(svc)
    }
}

/// Lấy đối tượng kế tiếp trong kết quả truy vấn (None = hết)
fn next_object(enumerator: &IEnumWbemClassObject) -> Option<IWbemClassObject> {
    let mut objs: [Option<IWbemClassObject>; 1] = [None];
    let mut ret = 0u32;
    let hr = unsafe { enumerator.Next(WBEM_INFINITE, &mut objs, &mut ret) };
    if hr.is_err() || ret == 0 {
        return None;
    }
    objs[0].take()
}

/// Đọc một property kiểu chuỗi
fn get_prop_str(obj: &IWbemClassObject, name: &str) -> Option<String> {
    let mut v = VARIANT::default();
    let wide: Vec<u16> = format!("{name}\0").encode_utf16().collect();
    let ok = unsafe {
        obj.Get(PCWSTR::from_raw(wide.as_ptr()), 0, &mut v, None, None)
            .is_ok()
    };
    let out = if ok {
        unsafe {
            let inner = &v.Anonymous.Anonymous;
            if inner.vt == VT_BSTR {
                let bstr = &inner.Anonymous.bstrVal;
                Some(bstr.to_string())
            } else {
                None
            }
        }
    } else {
        None
    };
    unsafe { VariantClear(&mut v).ok() };
    out
}

/// Đọc một property kiểu số (R4/R8/I4/UI4; BSTR số cũng chấp nhận)
fn get_prop_num(obj: &IWbemClassObject, name: &str) -> Option<f64> {
    let mut v = VARIANT::default();
    let wide: Vec<u16> = format!("{name}\0").encode_utf16().collect();
    let ok = unsafe {
        obj.Get(PCWSTR::from_raw(wide.as_ptr()), 0, &mut v, None, None)
            .is_ok()
    };
    let out = if ok {
        unsafe {
            let inner = &v.Anonymous.Anonymous;
            if inner.vt == VT_R4 {
                Some(inner.Anonymous.fltVal as f64)
            } else if inner.vt == VT_R8 {
                Some(inner.Anonymous.dblVal)
            } else if inner.vt == VT_I4 {
                Some(inner.Anonymous.lVal as f64)
            } else if inner.vt == VT_UI4 {
                Some(inner.Anonymous.ulVal as f64)
            } else if inner.vt == VT_BSTR {
                // LHM đôi khi trả Value dạng chuỗi
                let bstr = &inner.Anonymous.bstrVal;
                bstr.to_string().trim().parse::<f64>().ok()
            } else {
                None
            }
        }
    } else {
        None
    };
    unsafe { VariantClear(&mut v).ok() };
    out
}
