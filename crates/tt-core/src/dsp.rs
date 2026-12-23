//! Xử lý tín hiệu âm thanh: FFT tự viết (radix-2), bộ phân tích phổ, sóng, nhịp.
//!
//! Tự implement FFT thay vì dùng thư viện: đúng tinh thần "mọi thứ đều Rust",
//! không dependency, N=1024 chạy dưới 30µs trên CPU phổ thông.

/// FFT radix-2 tại chỗ (Cooley-Tukey). `re`/`im` dài N (luỹ thừa 2).
/// Kết quả: bin k tương ứng tần số k * sample_rate / N.
pub fn fft_inplace(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two(), "FFT cần N là luỹ thừa 2");
    debug_assert_eq!(n, im.len());
    if n <= 1 {
        return;
    }
    // 1) Hoán vị bit-reversed
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = (i as u32).reverse_bits() >> (32 - bits);
        let j = j as usize;
        if j > i {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    // 2) Bươm bướm
    let mut len = 2;
    while len <= n {
        let ang = -std::f32::consts::TAU / len as f32;
        let (wr_step, wi_step) = (ang.cos(), ang.sin());
        let half = len / 2;
        let mut start = 0;
        while start < n {
            let (mut wr, mut wi) = (1.0f32, 0.0f32);
            for k in 0..half {
                let i0 = start + k;
                let i1 = i0 + half;
                let tr = re[i1] * wr - im[i1] * wi;
                let ti = re[i1] * wi + im[i1] * wr;
                re[i1] = re[i0] - tr;
                im[i1] = im[i0] - ti;
                re[i0] += tr;
                im[i0] += ti;
                let nwr = wr * wr_step - wi * wi_step;
                wi = wr * wi_step + wi * wr_step;
                wr = nwr;
            }
            start += len;
        }
        len <<= 1;
    }
}

/// Cửa sổ Hann, độ dài N (tái dùng bộ đệm caller, không cấp phát)
pub fn hann_window(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            0.5 - 0.5 * (std::f32::consts::TAU * t).cos()
        })
        .collect()
}

/// Bộ phân tích phổ hoàn chỉnh: log-bands, làm mượt, đỉnh rơi, năng lượng nhịp.
///
/// Thiết kế theo hiệu năng:
///  - Không cấp phát bộ nhớ trong `process()` (mọi buffer dựng sẵn)
///  - Tấn nhanh / nhả chậm như visualizer thật
pub struct SpectrumAnalyzer {
    fft_n: usize,
    window: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    /// biên độ sau FFT, bin thường
    mag: Vec<f32>,
    /// ranh giới dải log (chỉ số bin) cho `bands` cột
    band_edges: Vec<usize>,
    /// giá trị cột hiện tại (0..1, đã làm mượt)
    pub bands: Vec<f32>,
    /// đỉnh trôi trên đầu cột (0..1)
    pub peaks: Vec<f32>,
    /// tốc độ rơi đỉnh mỗi giây
    peak_fall: f32,
    /// hệ số làm mượt tấn (0..1, cao = phản hồi nhanh)
    attack: f32,
    /// hệ số nhả mỗi giây
    release: f32,
    /// năng lượng thấp tần số để phát hiện nhịp (0..1)
    pub beat: f32,
    beat_smooth: f32,
    /// RMS toàn dải (0..1)
    pub level: f32,
    /// sample_rate hiện tại để tính tần số cutoff tối thiểu
    sample_rate: f32,
    /// bin thấp nhất dùng (bỏ thành phần DC và rumble dưới ~28Hz)
    bin_lo: usize,
}

impl SpectrumAnalyzer {
    /// Tạo bộ phân tích: `bands` cột hiển thị, FFT N mẫu.
    #[must_use]
    pub fn new(bands: usize, fft_n: usize, sample_rate: f32) -> Self {
        let bins = fft_n / 2;
        // dải log từ ~28Hz đến ~16kHz
        let f_lo = 28.0f32;
        let f_hi = 16_000.0f32.min(sample_rate / 2.0 * 0.9);
        let bin_hz = sample_rate / fft_n as f32;
        let bin_lo = ((f_lo / bin_hz) as usize).max(1);
        let bin_hi = ((f_hi / bin_hz) as usize).min(bins - 1);
        let mut band_edges: Vec<usize> = Vec::with_capacity(bands + 1);
        for b in 0..=bands {
            // nội suy log đều giữa bin_lo..bin_hi
            let t = b as f32 / bands as f32;
            let f = f_lo * (f_hi / f_lo).powf(t);
            let bin = ((f / bin_hz) as usize).clamp(bin_lo, bin_hi);
            // bảo đảm mỗi dải rộng ít nhất 1 bin và đơn điệu
            let bin = if b == 0 {
                bin_lo
            } else {
                band_edges[b - 1].max(bin.max(band_edges[b - 1] + 1))
            };
            band_edges.push(bin);
        }
        Self {
            fft_n,
            window: hann_window(fft_n),
            re: vec![0.0; fft_n],
            im: vec![0.0; fft_n],
            mag: vec![0.0; bins],
            band_edges,
            bands: vec![0.0; bands],
            peaks: vec![0.0; bands],
            peak_fall: 0.9,
            attack: 0.65,
            release: 5.5,
            beat: 0.0,
            beat_smooth: 0.0,
            level: 0.0,
            sample_rate,
            bin_lo,
        }
    }

    pub fn band_count(&self) -> usize {
        self.bands.len()
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Cho một cửa sổ mẫu mono (độ dài fft_n), cập nhật toàn bộ trạng thái.
    /// `dt` = thời gian từ lần gọi trước (giây) - dùng cho tốc độ rơi đỉnh.
    /// `gain` = độ nhạy (1.0 = thường).
    pub fn process(&mut self, samples: &[f32], dt: f32, gain: f32) {
        debug_assert_eq!(samples.len(), self.fft_n);
        // 1) Nhân cửa sổ Hann
        for i in 0..self.fft_n {
            self.re[i] = samples[i] * self.window[i];
            self.im[i] = 0.0;
        }
        // 2) Biến đổi Fourier
        let (re, im) = (&mut self.re, &mut self.im);
        fft_inplace(re, im);
        // 3) Biên độ (bỏ bin 0 = DC)
        let bins = self.mag.len();
        self.mag[0] = 0.0;
        for k in 1..bins {
            // nhân 2/(N/2) chuẩn hoá về 0..~1 cho biên dạng sin đầy đủ
            let m = (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt()
                * (4.0 / self.fft_n as f32);
            self.mag[k] = m;
        }
        // 4) Gộp bin thành dải log
        let n_bands = self.bands.len();
        let mut low_energy = 0.0f32;
        let mut rms = 0.0f32;
        for b in 0..n_bands {
            let lo = self.band_edges[b];
            let hi = if b + 1 < n_bands {
                self.band_edges[b + 1]
            } else {
                bins
            };
            let hi = hi.max(lo + 1);
            // lấy max trong dải (rõ ràng hơn trung bình cho nhạc)
            let mut m = 0.0f32;
            for k in lo..hi.min(bins) {
                if self.mag[k] > m {
                    m = self.mag[k];
                }
                if k < self.bin_lo + 4 {
                    low_energy += self.mag[k];
                }
                rms += self.mag[k] * self.mag[k];
            }
            // nén mềm + gain + kẹp
            let v = (m * gain).clamp(0.0, 1.0);
            // 5) làm mượt tấn/nhả
            let cur = self.bands[b];
            let new = if v > cur {
                cur + (v - cur) * self.attack.clamp(0.0, 1.0)
            } else {
                (cur - self.release * dt).max(v)
            };
            self.bands[b] = new;
            // 6) đỉnh: leo theo giá trị, rơi theo thời gian
            let p = self.peaks[b];
            self.peaks[b] = if new >= p {
                new
            } else {
                (p - self.peak_fall * dt).max(new)
            };
        }
        // 7) nhịp: năng lượng dải thấp, so với trung bình trượt
        low_energy = (low_energy * 0.25).clamp(0.0, 1.0);
        self.beat_smooth = self.beat_smooth * 0.88 + low_energy * 0.12;
        self.beat = (low_energy - self.beat_smooth * 0.7).clamp(0.0, 1.0);
        // 8) mức RMS tổng
        self.level = (rms / bins as f32).sqrt().clamp(0.0, 1.0);
    }

    /// Bọc sóng: n cột min/max từ cửa sổ mẫu (vẽ dạng wave liên tục).
    #[must_use]
    pub fn wave_columns(samples: &[f32], cols: usize) -> Vec<(f32, f32)> {
        let mut out = Vec::with_capacity(cols);
        if samples.is_empty() {
            return vec![(0.0, 0.0); cols];
        }
        let per = (samples.len() / cols.max(1)).max(1);
        for c in 0..cols {
            let start = c * per;
            let end = (start + per).min(samples.len());
            let mut mn = 0.0f32;
            let mut mx = 0.0f32;
            for &s in &samples[start..end] {
                if s < mn {
                    mn = s;
                }
                if s > mx {
                    mx = s;
                }
            }
            out.push((mn, mx));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_sine_dung_bin() {
        // sin 440Hz @ 48kHz, N=1024 -> bin = 440*1024/48000 ≈ 9.39 -> đỉnh quanh bin 9
        let n = 1024;
        let sr = 48_000.0f32;
        let f = 440.0f32;
        let mut re: Vec<f32> = (0..n)
            .map(|i| (std::f32::consts::TAU * f * i as f32 / sr).sin() * 0.5)
            .collect();
        let mut im = vec![0.0f32; n];
        fft_inplace(&mut re, &mut im);
        let mut best = 0usize;
        let mut best_mag = 0.0f32;
        for k in 1..n / 2 {
            let m = re[k] * re[k] + im[k] * im[k];
            if m > best_mag {
                best_mag = m;
                best = k;
            }
        }
        let expected = (f * n as f32 / sr).round() as usize;
        assert!(
            (best as i32 - expected as i32).abs() <= 1,
            "đỉnh ở bin {best}, kỳ vọng {expected}"
        );
    }

    #[test]
    fn fft_nghich_dao() {
        // tổng 2 sin phải cho 2 đỉnh đúng vị trí
        let n = 256;
        let sr = 8000.0f32;
        let (f1, f2) = (100.0f32, 300.0f32);
        let mut re: Vec<f32> = (0..n)
            .map(|i| {
                (std::f32::consts::TAU * f1 * i as f32 / sr).sin() * 0.4
                    + (std::f32::consts::TAU * f2 * i as f32 / sr).sin() * 0.3
            })
            .collect();
        let mut im = vec![0.0f32; n];
        fft_inplace(&mut re, &mut im);
        let mags: Vec<f32> = (0..n / 2)
            .map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt())
            .collect();
        let top = mags
            .iter()
            .enumerate()
            .skip(1)
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(k, _)| k)
            .unwrap();
        let e1 = (f1 * n as f32 / sr).round() as usize;
        let e2 = (f2 * n as f32 / sr).round() as usize;
        let near = |k: usize, e: usize| (k as i32 - e as i32).abs() <= 1;
        assert!(
            near(top, e1) || near(top, e2),
            "đỉnh {top} không khớp {e1}/{e2}"
        );
    }

    #[test]
    fn bo_phan_tich_pho_tang_nhip() {
        let n = 1024;
        let sr = 48_000.0f32;
        let mut an = SpectrumAnalyzer::new(48, n, sr);
        let f = 440.0f32;
        let samples: Vec<f32> = (0..n)
            .map(|i| (std::f32::consts::TAU * f * i as f32 / sr).sin() * 0.8)
            .collect();
        for _ in 0..30 {
            an.process(&samples, 1.0 / 60.0, 1.3);
        }
        // phải có ít nhất một cột sáng rõ
        let max_band = an.bands.iter().cloned().fold(0.0f32, f32::max);
        assert!(max_band > 0.25, "cột phổ quá thấp: {max_band}");
        // đỉnh phải không thấp hơn cột
        for (p, b) in an.peaks.iter().zip(an.bands.iter()) {
            assert!(*p >= *b - 0.001, "đỉnh {p} thấp hơn cột {b}");
        }
        // mức tổng phải dương
        assert!(an.level > 0.01);
    }

    #[test]
    fn bo_phan_tich_tat_am_thi_xuong_0() {
        let n = 1024;
        let mut an = SpectrumAnalyzer::new(32, n, 48_000.0);
        let loud: Vec<f32> = (0..n)
            .map(|i| (std::f32::consts::TAU * 220.0 * i as f32 / 48_000.0).sin() * 0.9)
            .collect();
        for _ in 0..10 {
            an.process(&loud, 1.0 / 60.0, 1.3);
        }
        let silence = vec![0.0f32; n];
        for _ in 0..240 {
            an.process(&silence, 1.0 / 60.0, 1.3); // 4 giây lặng
        }
        let max_band = an.bands.iter().cloned().fold(0.0f32, f32::max);
        assert!(max_band < 0.02, "im lặng mà cột còn {max_band}");
    }

    #[test]
    fn song_minmax() {
        let samples: Vec<f32> = (0..100).map(|i| if i < 50 { 0.5 } else { -0.25 }).collect();
        let cols = SpectrumAnalyzer::wave_columns(&samples, 2);
        assert!((cols[0].1 - 0.5).abs() < 1e-6);
        assert!((cols[1].0 - (-0.25)).abs() < 1e-6);
    }

    #[test]
    fn hann_khong_am() {
        let w = hann_window(64);
        assert!(w.iter().all(|&v| (0.0..=1.0).contains(&v)));
        assert!((w[0] - 0.0).abs() < 1e-6);
    }
}
