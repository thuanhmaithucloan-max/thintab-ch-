//! Ghi ảnh PNG RGBA8 hoàn toàn tự viết: CRC32 + Adler32 + zlib fixed-Huffman + LZ77.
//!
//! Không dùng crate `png`/`flate2`: file exe không thêm một byte thư viện nào,
//! tốc độ đủ nhanh cho ảnh UI vài trăm nghìn pixel.
//!
//! Đầu vào: bộ đệm RGBA (mỗi pixel 4 byte). Bộ đệm nội bộ của app là ARGB u32
//! -> chuyển đổi trước khi gọi `encode`.

/// Bộ đệm pixel RGBA8 hàng liền (row-major)
pub struct Rgba {
    pub w: u32,
    pub h: u32,
    /// w * h * 4 byte
    pub px: Vec<u8>,
}

impl Rgba {
    #[must_use]
    pub fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            px: vec![0; (w as usize) * (h as usize) * 4],
        }
    }
}

/// Mã hoá thành bytes PNG hoàn chỉnh
#[must_use]
pub fn encode(img: &Rgba) -> Vec<u8> {
    let mut out = Vec::with_capacity(img.px.len() / 2 + 256);
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    // IHDR: w, h, bitdepth 8, color 6 (RGBA), 0, 0, 0
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&img.w.to_be_bytes());
    ihdr.extend_from_slice(&img.h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    push_chunk(&mut out, b"IHDR", &ihdr);
    // Dữ liệu nén: mỗi hàng có 1 byte filter (Sub=1) + RGBA
    let stride = img.w as usize * 4;
    let mut raw = Vec::with_capacity(img.px.len() + img.h as usize);
    for y in 0..img.h as usize {
        let row = &img.px[y * stride..(y + 1) * stride];
        raw.push(1); // filter Sub
        for i in 0..stride {
            let left = if i >= 4 { row[i - 4] } else { 0 };
            raw.push(row[i].wrapping_sub(left));
        }
    }
    let z = zlib_compress(&raw);
    push_chunk(&mut out, b"IDAT", &z);
    push_chunk(&mut out, b"IEND", &[]);
    out
}

fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = Vec::with_capacity(4 + data.len());
    body.extend_from_slice(kind);
    body.extend_from_slice(data);
    let crc = crc32(&body);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc.to_be_bytes());
}

// ---------------- CRC32 (IEEE) ----------------

fn crc32_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}

fn crc32(data: &[u8]) -> u32 {
    let t = crc32_table();
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c = t[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

// ---------------- Adler32 ----------------

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &x in chunk {
            a += x as u32;
            b += a;
        }
        a %= MOD;
        b %= MOD;
    }
    (b << 16) | a
}

// ---------------- Deflate: fixed-Huffman + LZ77 ----------------

/// Bảng chiều dài cơ bản của mã length (257..285)
const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

/// Bộ ghi bit: huffman code ghi MSB-trước, extra bit ghi LSB-trước (chuẩn DEFLATE)
struct BitWriter {
    out: Vec<u8>,
    cur: u32,
    nbits: u32,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            cur: 0,
            nbits: 0,
        }
    }
    #[inline]
    fn put_bit(&mut self, bit: u32) {
        self.cur |= bit << self.nbits;
        self.nbits += 1;
        if self.nbits == 8 {
            self.out.push(self.cur as u8);
            self.cur = 0;
            self.nbits = 0;
        }
    }
    /// ghi n bit của value theo LSB-trước
    #[inline]
    fn put_lsb(&mut self, value: u32, n: u32) {
        for i in 0..n {
            self.put_bit((value >> i) & 1);
        }
    }
    /// ghi mã huffman: bit cao nhất của code đi trước
    #[inline]
    fn put_code(&mut self, code: u32, n: u32) {
        for i in (0..n).rev() {
            self.put_bit((code >> i) & 1);
        }
    }
    fn finish(mut self) -> Vec<u8> {
        if self.nbits > 0 {
            self.out.push(self.cur as u8);
        }
        self.out
    }
}

/// Mã hoá literal/length theo fixed Huffman
#[inline]
fn huff_literal(v: u16) -> (u32, u32) {
    match v {
        0..=143 => (0x30 + v as u32, 8),
        144..=255 => (0x190 + (v as u32 - 144), 9),
        256..=279 => (v as u32 - 256, 7),
        _ => (0xC0 + (v as u32 - 280), 8),
    }
}

/// Chuỗi zlib: header + deflate(fixed) + adler32
#[must_use]
pub fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01]; // CMF=8(32K window), FLG=01 (fastest, check ok)
    out.extend_from_slice(&deflate_fixed(data));
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// DEFLATE khối fixed-Huffman với LZ77 (hash chain, ngắn gọn nhưng hiệu quả)
#[must_use]
pub fn deflate_fixed(data: &[u8]) -> Vec<u8> {
    let mut bw = BitWriter::new();
    bw.put_lsb(1, 1); // BFINAL = 1 (một khối duy nhất)
    bw.put_lsb(1, 2); // BTYPE = 01 (fixed huffman)

    let n = data.len();
    // hash chain: head[HASH] = vị trí gần nhất, prev[pos & mask] = vị trí trước đó
    const HASH_BITS: usize = 15;
    const HASH_SIZE: usize = 1 << HASH_BITS;
    let mut head = vec![usize::MAX; HASH_SIZE];
    let mut prev = vec![usize::MAX; n.max(1)];

    #[inline]
    fn hash3(d: &[u8], i: usize) -> usize {
        ((d[i] as usize) << 10 ^ (d[i + 1] as usize) << 5 ^ (d[i + 2] as usize)) & (HASH_SIZE - 1)
    }

    let mut i = 0usize;
    while i < n {
        // tìm match dài nhất tại i
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        if i + 3 <= n {
            let h = hash3(data, i);
            let mut cand = head[h];
            let mut tries = 0;
            while cand != usize::MAX && i - cand <= 32768 && tries < 48 {
                tries += 1;
                let max_len = (n - i).min(258);
                if best_len < max_len && data[cand + best_len] == data[i + best_len] {
                    // kiểm tra độ dài thực
                    let mut l = 0usize;
                    while l < max_len && data[cand + l] == data[i + l] {
                        l += 1;
                    }
                    if l > best_len {
                        best_len = l;
                        best_dist = i - cand;
                        if l >= 128 {
                            break; // đủ tốt rồi
                        }
                    }
                }
                cand = prev[cand];
            }
        }
        if best_len >= 3 {
            // phát match
            let (li, _) = LEN_BASE
                .iter()
                .enumerate()
                .rev()
                .find(|&(_, &b)| best_len >= b as usize)
                .unwrap_or((0, &0));
            let lc = 257 + li;
            let (c, bits) = huff_literal(lc as u16);
            bw.put_code(c, bits);
            let extra = LEN_EXTRA[li] as u32;
            if extra > 0 {
                bw.put_lsb((best_len - LEN_BASE[li] as usize) as u32, extra);
            }
            // mã khoảng cách
            let (di, _) = DIST_BASE
                .iter()
                .enumerate()
                .rev()
                .find(|&(_, &b)| best_dist >= b as usize)
                .unwrap_or((0, &0));
            bw.put_code(DIST_CODE[di].0, DIST_CODE[di].1);
            let dextra = DIST_EXTRA[di] as u32;
            if dextra > 0 {
                bw.put_lsb((best_dist - DIST_BASE[di] as usize) as u32, dextra);
            }
            // đăng ký hash cho các vị trí vừa bỏ qua
            let end = i + best_len;
            while i < end.min(n.saturating_sub(2)) {
                let h = hash3(data, i);
                prev[i] = head[h];
                head[h] = i;
                i += 1;
            }
            i = end;
        } else {
            // phát literal
            let (c, bits) = huff_literal(data[i] as u16);
            bw.put_code(c, bits);
            if i + 3 <= n {
                let h = hash3(data, i);
                prev[i] = head[h];
                head[h] = i;
            }
            i += 1;
        }
    }
    // mã kết thúc 256
    let (c, bits) = huff_literal(256);
    bw.put_code(c, bits);
    bw.finish()
}

/// Mã fixed-Huffman cho khoảng cách 0..29 (5 bit)
const DIST_CODE: [(u32, u32); 30] = [
    (0, 5),
    (1, 5),
    (2, 5),
    (3, 5),
    (4, 5),
    (5, 5),
    (6, 5),
    (7, 5),
    (8, 5),
    (9, 5),
    (10, 5),
    (11, 5),
    (12, 5),
    (13, 5),
    (14, 5),
    (15, 5),
    (16, 5),
    (17, 5),
    (18, 5),
    (19, 5),
    (20, 5),
    (21, 5),
    (22, 5),
    (23, 5),
    (24, 5),
    (25, 5),
    (26, 5),
    (27, 5),
    (28, 5),
    (29, 5),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_gia_tri_chuan() {
        // CRC32 của "123456789" = 0xCBF43926 (kiểm chứng chuẩn)
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn adler32_gia_tri_chuan() {
        // Adler32 của "Wikipedia" = 0x11E60398
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        assert_eq!(adler32(b""), 1);
    }

    #[test]
    fn png_cau_truc_dung() {
        let img = Rgba {
            w: 4,
            h: 4,
            px: vec![128; 4 * 4 * 4],
        };
        let png = encode(&img);
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        // IHDR
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(&png[16..20], &4u32.to_be_bytes());
        assert_eq!(&png[20..24], &4u32.to_be_bytes());
        // kết thúc bằng IEND
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
    }

    #[test]
    fn nen_hieu_qua_tren_mau_phang() {
        // ảnh UI phẳng phải nén được tối thiểu 3 lần
        let mut img = Rgba::new(400, 100);
        for p in img.px.as_chunks_mut::<4>().0 {
            p.copy_from_slice(&[24, 28, 40, 255]);
        }
        let png = encode(&img);
        let raw = 400 * 100 * 4;
        assert!(
            png.len() * 3 < raw,
            "PNG {} bytes không nén đủ tốt so với raw {}",
            png.len(),
            raw
        );
    }

    #[test]
    fn nen_du_lieu_nhieu() {
        // dữ liệu ngẫu nhiên vẫn phải nén được (chỉ to hơn một chút)
        let seed = 0x1234_5678u64;
        let data: Vec<u8> = (0..4096)
            .map(|i| ((seed.wrapping_mul(i as u64 + 7)) >> 24) as u8)
            .collect();
        let z = zlib_compress(&data);
        assert!(z.len() < data.len() + 64);
    }
}
