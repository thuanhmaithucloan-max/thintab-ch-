//! Vòng đệm SPSC (một nơi ghi - một nơi đọc) không khóa, không cấp phát trong luồng.
//!
//! Luồng WASAPI ghi mẫu âm vào đây, luồng vẽ đọc ra cửa sổ mẫu MỚI NHẤT.
//! Khi đầy, mẫu cũ nhất tự bị vứt đi (visualizer chỉ cần dữ liệu mới nhất).

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Dung lượng phải là luỹ thừa của 2. An toàn SPSC: đúng 1 luồng ghi + 1 luồng đọc.
pub struct SpscRing {
    buf: UnsafeCell<Box<[f32]>>,
    mask: usize,
    /// Tổng số mẫu đã ghi (đơn điệu tăng, không vòng)
    head: AtomicUsize,
    /// Tổng số mẫu đã đọc/đã bị vứt
    tail: AtomicUsize,
}

// SPSC: luồng ghi và luồng đọc không bao giờ chạm cùng một ô cùng lúc
unsafe impl Sync for SpscRing {}

impl SpscRing {
    #[must_use]
    pub fn new(power_of_two: usize) -> Self {
        assert!(
            power_of_two.is_power_of_two(),
            "dung lượng vòng đệm phải là 2^n"
        );
        Self {
            buf: UnsafeCell::new(vec![0.0; power_of_two].into_boxed_slice()),
            mask: power_of_two - 1,
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    /// Sức chứa thật
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.mask + 1
    }

    /// Nhà sản xuất ghi một lát mẫu; nếu đầy thì tự vứt mẫu cũ nhất.
    pub fn push(&self, samples: &[f32]) {
        let cap = self.capacity();
        let mut head = self.head.load(Ordering::Relaxed);
        if samples.len() >= cap {
            // Lát dài hơn cả đệm: chỉ giữ phần CUỐI, ghi đè từ đúng vị trí
            let skip = samples.len() - cap;
            let src = &samples[skip..];
            let first_abs = head + skip;
            self.write_wrap(first_abs & self.mask, src);
            let new_head = head + samples.len();
            self.head.store(new_head, Ordering::Release);
            self.tail.store(new_head - cap, Ordering::Release);
            return;
        }
        // Nếu sắp đầy thì vứt bớt đầu
        let tail = self.tail.load(Ordering::Acquire);
        if head + samples.len() > tail + cap {
            let drop = head + samples.len() - tail - cap;
            self.tail.fetch_add(drop, Ordering::Release);
        }
        self.write_wrap(head & self.mask, samples);
        head += samples.len();
        self.head.store(head, Ordering::Release);
    }

    /// Nhà tiêu dùng đọc tối đa `out.len()` mẫu MỚI NHẤT.
    /// Trả về số mẫu thực sự đọc được (0 nếu chưa có gì mới).
    /// An toàn tạm thời: nếu thấy trạng thái nhất thời (tail > head) thì bỏ qua lượt đọc.
    pub fn read_latest(&self, out: &mut [f32]) -> usize {
        let head = self.head.load(Ordering::Acquire);
        let tail = self.tail.load(Ordering::Acquire);
        let avail = head.saturating_sub(tail).min(self.capacity());
        if avail == 0 {
            return 0;
        }
        let n = avail.min(out.len());
        let start_abs = head - n; // phần mới nhất
        if start_abs > tail {
            self.tail.store(start_abs, Ordering::Release);
        }
        self.read_wrap(start_abs & self.mask, out);
        n
    }

    /// Số mẫu chưa đọc (kẹp lại trong giới hạn hợp lệ)
    #[must_use]
    pub fn available(&self) -> usize {
        let head = self.head.load(Ordering::Acquire);
        let tail = self.tail.load(Ordering::Acquire);
        head.saturating_sub(tail).min(self.capacity())
    }

    fn write_wrap(&self, start: usize, src: &[f32]) {
        let cap = self.capacity();
        let buf = unsafe { &mut *self.buf.get() };
        let first = (cap - start).min(src.len());
        buf[start..start + first].copy_from_slice(&src[..first]);
        buf[..src.len() - first].copy_from_slice(&src[first..]);
    }

    fn read_wrap(&self, start: usize, dst: &mut [f32]) {
        let cap = self.capacity();
        let n = dst.len();
        let buf = unsafe { &*self.buf.get() };
        let first = (cap - start).min(n);
        let (a, b) = dst.split_at_mut(first);
        a.copy_from_slice(&buf[start..start + first]);
        b.copy_from_slice(&buf[..n - first]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn doc_ghi_co_ban() {
        let ring = SpscRing::new(16);
        ring.push(&[1.0, 2.0, 3.0]);
        let mut out = [0.0f32; 16];
        let n = ring.read_latest(&mut out);
        assert_eq!(n, 3);
        assert_eq!(&out[..3], &[1.0, 2.0, 3.0]);
    }

    #[test]
    fn day_thi_vut_cu() {
        let ring = SpscRing::new(4);
        ring.push(&[1.0, 2.0, 3.0]);
        ring.push(&[4.0, 5.0]); // đầy -> vứt 1
        let mut out = [0.0f32; 4];
        let n = ring.read_latest(&mut out);
        assert_eq!(n, 4);
        assert_eq!(&out, &[2.0, 3.0, 4.0, 5.0]);
    }

    #[test]
    fn luoi_doc_lay_moi_nhat() {
        let ring = SpscRing::new(8);
        ring.push(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
        let mut out = [0.0f32; 3];
        let n = ring.read_latest(&mut out);
        assert_eq!(n, 3);
        assert_eq!(&out, &[5.0, 6.0, 7.0]);
    }

    #[test]
    fn lat_qua_dai() {
        let ring = SpscRing::new(4);
        ring.push(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]);
        let mut out = [0.0f32; 4];
        assert_eq!(ring.read_latest(&mut out), 4);
        assert_eq!(&out, &[6.0, 7.0, 8.0, 9.0]);
    }

    #[test]
    fn hai_luong_chay_song_song() {
        let ring = Arc::new(SpscRing::new(1024));
        let total = 200_000u32;
        let (tx, rx) = std::sync::mpsc::channel();
        let prod = {
            let ring = Arc::clone(&ring);
            std::thread::spawn(move || {
                let mut i = 0u32;
                while i < total {
                    let end = (i + 64).min(total);
                    let blk: Vec<f32> = (i..end).map(|v| v as f32).collect();
                    ring.push(&blk);
                    i = end;
                }
            })
        };
        let cons = {
            let ring = Arc::clone(&ring);
            std::thread::spawn(move || {
                let mut last = -1.0f32;
                let mut buf = [0.0f32; 512];
                let mut reads = 0u32;
                while last < (total - 1) as f32 {
                    let n = ring.read_latest(&mut buf);
                    if n > 0 {
                        last = buf[n - 1];
                    }
                    reads += 1;
                    assert!(reads < 10_000_000, "vòng lặp đọc không dừng");
                }
                tx.send(last).unwrap();
            })
        };
        prod.join().unwrap();
        let last = rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        cons.join().unwrap();
        assert_eq!(last, (total - 1) as f32);
    }
}
