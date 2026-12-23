//! Rasterizer phần mềm thuần Rust: hình bo góc anti-aliasing (SDF), gradient dọc,
//! đường thẳng AA, cung tròn (đồng hồ đo), văn bản fontdue.
//!
//! Bộ đệm pixel: u32 = 0xAARRGGBB đã nhân alpha (premultiplied) - ghi thẳng
//! vào DIB 32bpp cho UpdateLayeredWindow, không cần chuyển đổi.
//!
//! Hiệu năng: toàn bộ phép tính f32, từ chối sớm theo bbox, không cấp phát
//! trong các hàm vẽ (trừ cache glyph lần đầu).

// API vẽ canvas nhiều tham số tọa độ là tự nhiên trong đồ họa 2D
#![allow(clippy::too_many_arguments)]

use std::collections::HashMap;

/// Màu thẳng (chưa nhân alpha), kênh 0.0..1.0
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    #[must_use]
    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }
    #[must_use]
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }
    /// Từ 0xRRGGBB
    #[must_use]
    pub fn hex(v: u32) -> Self {
        Self::rgba(
            ((v >> 16) & 0xFF) as f32 / 255.0,
            ((v >> 8) & 0xFF) as f32 / 255.0,
            (v & 0xFF) as f32 / 255.0,
            1.0,
        )
    }
    #[must_use]
    pub fn with_alpha(mut self, a: f32) -> Self {
        self.a = a;
        self
    }
    #[must_use]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }
    /// Nghiêng về trắng (làm sáng)
    #[must_use]
    pub fn lift(self, t: f32) -> Self {
        self.lerp(Self::rgb(1.0, 1.0, 1.0), t)
    }
}

/// Hình chữ nhật f32
#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    #[must_use]
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    #[must_use]
    pub fn right(self) -> f32 {
        self.x + self.w
    }
    #[must_use]
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
    #[must_use]
    pub fn center_x(self) -> f32 {
        self.x + self.w * 0.5
    }
    #[must_use]
    pub fn center_y(self) -> f32 {
        self.y + self.h * 0.5
    }
    #[must_use]
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }
    /// Co giãn quanh tâm
    #[must_use]
    pub fn inflate(self, d: f32) -> Self {
        Self::new(self.x - d, self.y - d, self.w + d * 2.0, self.h + d * 2.0)
    }
}

/// Kết quả vẽ văn bản: bề rộng thực (px)
pub struct TextSize {
    pub width: f32,
    pub height: f32,
}

/// Canvas: bộ đệm pixel premultiplied ARGB (u32 LE = bytes B,G,R,A của DIB)
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u32>,
    clip: Option<Rect>,
}

impl Canvas {
    #[must_use]
    pub fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            px: vec![0; (w as usize) * (h as usize)],
            clip: None,
        }
    }

    /// Xoá toàn bộ về trong suốt
    pub fn clear(&mut self) {
        self.px.fill(0);
    }

    pub fn set_clip(&mut self, r: Option<Rect>) {
        self.clip = r;
    }

    #[inline]
    fn clip_ok(&self, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return false;
        }
        if let Some(c) = self.clip {
            if !c.contains(x as f32 + 0.5, y as f32 + 0.5) {
                return false;
            }
        }
        true
    }

    /// Trộn một pixel với màu thẳng * độ phủ cov (0..1)
    #[inline]
    fn blend(&mut self, x: i32, y: i32, col: Color, cov: f32) {
        if cov <= 0.003 {
            return;
        }
        if !self.clip_ok(x, y) {
            return;
        }
        let a = (col.a * cov).clamp(0.0, 1.0);
        // premultiplied src
        let sr = col.r * a;
        let sg = col.g * a;
        let sb = col.b * a;
        let idx = y as usize * self.w as usize + x as usize;
        let dst = self.px[idx];
        let da = ((dst >> 24) & 0xFF) as f32 / 255.0;
        let dr = ((dst >> 16) & 0xFF) as f32 / 255.0;
        let dg = ((dst >> 8) & 0xFF) as f32 / 255.0;
        let db = (dst & 0xFF) as f32 / 255.0;
        // over: out = src + dst * (1 - a)
        let inv = 1.0 - a;
        let or = sr + dr * inv;
        let og = sg + dg * inv;
        let ob = sb + db * inv;
        let oa = a + da * inv;
        self.px[idx] = pack_argb(oa, or, og, ob);
    }
}

#[inline]
fn pack_argb(a: f32, r: f32, g: f32, b: f32) -> u32 {
    let ai = (a * 255.0 + 0.5) as u32;
    let ri = (r * 255.0 + 0.5) as u32;
    let gi = (g * 255.0 + 0.5) as u32;
    let bi = (b * 255.0 + 0.5) as u32;
    (ai.min(255) << 24) | (ri.min(255) << 16) | (gi.min(255) << 8) | bi.min(255)
}

/// Khoảng cách có dấu tới hình chữ nhật bo góc (âm = bên trong)
#[inline]
fn sd_round_rect(px: f32, py: f32, r: Rect, rad: f32) -> f32 {
    let cx = r.center_x();
    let cy = r.center_y();
    let hx = r.w * 0.5;
    let hy = r.h * 0.5;
    let rad = rad.min(hx.min(hy)).max(0.0);
    let qx = (px - cx).abs() - (hx - rad);
    let qy = (py - cy).abs() - (hy - rad);
    let ax = qx.max(0.0);
    let ay = qy.max(0.0);
    let outer = (ax * ax + ay * ay).sqrt();
    if rad > 0.0 {
        // thành phần trong: chỉ ăn theo trục nhỏ hơn
        let inner = qx.max(qy).min(0.0);
        outer + inner - rad
    } else {
        qx.max(qy)
    }
}

impl Canvas {
    /// Vùng ảnh hưởng của một hình (bbox nguyên)
    fn bbox(&self, r: Rect) -> (i32, i32, i32, i32) {
        let x0 = r.x.floor().max(-1.0) as i32;
        let y0 = r.y.floor().max(-1.0) as i32;
        let x1 = (r.right().ceil() + 1.0).min(self.w as f32 + 1.0) as i32;
        let y1 = (r.bottom().ceil() + 1.0).min(self.h as f32 + 1.0) as i32;
        (x0, y0, x1, y1)
    }

    /// Tô hình chữ nhật bo góc với anti-aliasing cạnh
    pub fn fill_round_rect(&mut self, r: Rect, rad: f32, col: Color) {
        let (x0, y0, x1, y1) = self.bbox(r);
        for y in y0..y1 {
            for x in x0..x1 {
                let d = sd_round_rect(x as f32 + 0.5, y as f32 + 0.5, r, rad);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, col, cov);
                }
            }
        }
    }

    /// Tô hình bo góc với gradient dọc (màu trên -> dưới)
    pub fn gradient_v_round_rect(&mut self, r: Rect, rad: f32, top: Color, bot: Color) {
        let (x0, y0, x1, y1) = self.bbox(r);
        for y in y0..y1 {
            let t = ((y as f32 + 0.5 - r.y) / r.h.max(1.0)).clamp(0.0, 1.0);
            let col = top.lerp(bot, t);
            for x in x0..x1 {
                let d = sd_round_rect(x as f32 + 0.5, y as f32 + 0.5, r, rad);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, col, cov);
                }
            }
        }
    }

    /// Viền hình bo góc (độ dày px, AA hai bên)
    pub fn stroke_round_rect(&mut self, r: Rect, rad: f32, thick: f32, col: Color) {
        let (x0, y0, x1, y1) = self.bbox(r.inflate(thick));
        let half = thick * 0.5;
        for y in y0..y1 {
            for x in x0..x1 {
                let d = sd_round_rect(x as f32 + 0.5, y as f32 + 0.5, r, rad).abs();
                let cov = (0.5 + half - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, col, cov);
                }
            }
        }
    }

    /// Đổ "bóng mềm" rẻ: nhiều vòng viền mờ dần ra ngoài
    pub fn soft_shadow_round_rect(&mut self, r: Rect, rad: f32, spread: f32, alpha: f32) {
        let steps = 4;
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let a = alpha * (1.0 - t) * (1.0 - t);
            if a < 0.01 {
                continue;
            }
            self.stroke_round_rect(
                r.inflate(spread * t),
                rad + spread * t,
                spread * 0.8,
                Color::rgba(0.0, 0.0, 0.0, a),
            );
        }
    }

    /// Tô hình tròn
    pub fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, col: Color) {
        let r = Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0);
        let (x0, y0, x1, y1) = self.bbox(r);
        for y in y0..y1 {
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d = (dx * dx + dy * dy).sqrt();
                let cov = (radius + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, col, cov);
                }
            }
        }
    }

    /// Vòng cung (đồng hồ đo): tâm, bán kính giữa, độ dày, góc bắt đầu/kết thúc (radian, 0 = 12h, chiều kim đồng hồ)
    pub fn ring_arc(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        thick: f32,
        a0: f32,
        a1: f32,
        col: Color,
    ) {
        let outer = radius + thick * 0.5 + 1.0;
        let (x0, y0, x1, y1) =
            self.bbox(Rect::new(cx - outer, cy - outer, outer * 2.0, outer * 2.0));
        let half = thick * 0.5;
        let (lo, hi) = if a1 >= a0 { (a0, a1) } else { (a1, a0) };
        let aa = 0.03; // ~1.7 độ làm mềm ở hai đầu cung
        for y in y0..y1 {
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d = (dx * dx + dy * dy).sqrt();
                // độ phủ theo bán kính
                let cov_r = (0.5 + half - (d - radius).abs()).clamp(0.0, 1.0);
                if cov_r <= 0.0 {
                    continue;
                }
                // góc: 0 ở 12h, tăng theo chiều kim đồng hồ
                let ang = dx.atan2(-dy).rem_euclid(std::f32::consts::TAU);
                // độ phủ theo góc: trong cung = 1, gần hai đầu thì mờ dần (AA)
                let mut cov_a = 1.0;
                if hi - lo < std::f32::consts::TAU - 1e-4 {
                    // khoảng cách góc từ ang tới đoạn [lo, hi] (0 nếu nằm trong)
                    let span = (hi - lo).rem_euclid(std::f32::consts::TAU);
                    let from_lo = (ang - lo).rem_euclid(std::f32::consts::TAU);
                    let outside = if from_lo <= span {
                        0.0 // nằm trong cung
                    } else {
                        // khoảng cách tới đầu gần nhất (ra ngoài)
                        let back = std::f32::consts::TAU - from_lo;
                        back.min(from_lo - span)
                    };
                    cov_a = (1.0 - outside / aa).clamp(0.0, 1.0);
                }
                let cov = cov_r * cov_a;
                if cov > 0.0 {
                    self.blend(x, y, col, cov);
                }
            }
        }
    }

    /// Tô tam giác với anti-aliasing (hàm biên barycentric)
    pub fn fill_triangle(&mut self, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), col: Color) {
        let minx = p0.0.min(p1.0).min(p2.0).floor() as i32;
        let maxx = p0.0.max(p1.0).max(p2.0).ceil() as i32;
        let miny = p0.1.min(p1.1).min(p2.1).floor() as i32;
        let maxy = p0.1.max(p1.1).max(p2.1).ceil() as i32;
        let (minx, miny) = (minx.max(0), miny.max(0));
        let (maxx, maxy) = (maxx.min(self.w as i32), maxy.min(self.h as i32));
        // cạnh (a->b), trong = trái
        let edge = |a: (f32, f32), b: (f32, f32), p: (f32, f32)| -> f32 {
            (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
        };
        for y in miny..maxy {
            for x in minx..maxx {
                let p = (x as f32 + 0.5, y as f32 + 0.5);
                let area = edge(p0, p1, p2);
                if area.abs() < 1e-9 {
                    continue;
                }
                let w0 = edge(p1, p2, p) / area;
                let w1 = edge(p2, p0, p) / area;
                let w2 = edge(p0, p1, p) / area;
                if w0 < -0.02 || w1 < -0.02 || w2 < -0.02 {
                    continue;
                }
                let cov = w0.clamp(0.0, 1.0) * w1.clamp(0.0, 1.0) * w2.clamp(0.0, 1.0);
                // lam mờ AA theo khoảng cách tới cạnh gần nhất
                let dmin = ((w0.abs()).min(w1.abs()).min(w2.abs()) * area.abs().sqrt()).min(1.0);
                let cov = (cov * (0.5 + dmin)).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, col, cov);
                }
            }
        }
    }

    /// Đoạn thẳng AA (đầu tròn)
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thick: f32, col: Color) {
        let minx = x0.min(x1) - thick;
        let maxx = x0.max(x1) + thick;
        let miny = y0.min(y1) - thick;
        let maxy = y0.max(y1) + thick;
        let (bx0, by0, bx1, by1) = self.bbox(Rect::new(minx, miny, maxx - minx, maxy - miny));
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len2 = vx * vx + vy * vy;
        let half = thick * 0.5;
        for y in by0..by1 {
            for x in bx0..bx1 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let t = if len2 <= 1e-9 {
                    0.0
                } else {
                    (((px - x0) * vx + (py - y0) * vy) / len2).clamp(0.0, 1.0)
                };
                let dx = px - (x0 + vx * t);
                let dy = py - (y0 + vy * t);
                let d = (dx * dx + dy * dy).sqrt();
                let cov = (0.5 + half - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, col, cov);
                }
            }
        }
    }

    /// Đường gấp khúc AA (dùng cho dạng sóng)
    pub fn polyline(&mut self, pts: &[(f32, f32)], thick: f32, col: Color) {
        for w in pts.windows(2) {
            self.line(w[0].0, w[0].1, w[1].0, w[1].1, thick, col);
        }
    }

    // ------------------------------------------------------------------
    // Văn bản
    // ------------------------------------------------------------------

    /// Vẽ văn bản; trả về bề rộng đã vẽ. `semi` = font đậm.
    /// Trả về None nếu hết vùng (clip) - vẫn vẽ phần vừa đủ.
    pub fn draw_text(
        &mut self,
        fonts: &FontBook,
        x: f32,
        baseline_y: f32,
        px_size: f32,
        text: &str,
        col: Color,
        semi: bool,
    ) -> f32 {
        let mut pen_x = x;
        for ch in text.chars() {
            let (metrics, cov) = fonts.rasterize(ch, px_size, semi);
            let gx = pen_x + metrics.xmin as f32;
            let gy = baseline_y - metrics.ymin as f32 - metrics.height as f32;
            // phủ bitmap glyph
            let mut row = 0i32;
            while (row as usize) < metrics.height {
                let mut colx = 0i32;
                while (colx as usize) < metrics.width {
                    let c = cov[(row as usize) * metrics.width + colx as usize] as f32 / 255.0;
                    if c > 0.0 {
                        self.blend((gx + colx as f32) as i32, (gy + row as f32) as i32, col, c);
                    }
                    colx += 1;
                }
                row += 1;
            }
            pen_x += metrics.advance_width;
        }
        pen_x - x
    }

    /// Đo bề rộng văn bản mà không vẽ
    #[must_use]
    pub fn measure_text(fonts: &FontBook, px_size: f32, text: &str, semi: bool) -> f32 {
        let mut w = 0.0;
        for ch in text.chars() {
            let m = fonts.metrics(ch, px_size, semi);
            w += m.advance_width;
        }
        w
    }

    /// Vẽ văn bản, tự cắt "..." nếu vượt max_w. Trả về bề rộng thực.
    pub fn draw_text_ellipsize(
        &mut self,
        fonts: &FontBook,
        x: f32,
        baseline_y: f32,
        px_size: f32,
        text: &str,
        col: Color,
        semi: bool,
        max_w: f32,
    ) -> f32 {
        if Self::measure_text(fonts, px_size, text, semi) <= max_w {
            return self.draw_text(fonts, x, baseline_y, px_size, text, col, semi);
        }
        let ell = "…";
        let mut fitted: String = String::new();
        for ch in text.chars() {
            let probe = format!("{fitted}{ch}{ell}");
            if Self::measure_text(fonts, px_size, &probe, semi) > max_w {
                break;
            }
            fitted.push(ch);
        }
        let cut = format!("{fitted}{ell}");
        self.draw_text(fonts, x, baseline_y, px_size, &cut, col, semi)
    }

    /// Cắt bớt từ bên trái (giữ phần cuối) - dùng cho tên bài hát dài
    pub fn draw_text_ellipsize_left(
        &mut self,
        fonts: &FontBook,
        right_x: f32,
        baseline_y: f32,
        px_size: f32,
        text: &str,
        col: Color,
        semi: bool,
        max_w: f32,
    ) -> f32 {
        if Self::measure_text(fonts, px_size, text, semi) <= max_w {
            let w = Self::measure_text(fonts, px_size, text, semi);
            return self.draw_text(fonts, right_x - w, baseline_y, px_size, text, col, semi);
        }
        let ell = "…";
        let mut start = text.len();
        for (i, _) in text.char_indices().rev() {
            let probe = format!("{ell}{}", &text[i..]);
            if Self::measure_text(fonts, px_size, &probe, semi) <= max_w {
                start = i;
                break;
            }
        }
        let cut = format!("{ell}{}", &text[start..]);
        let w = Self::measure_text(fonts, px_size, &cut, semi);
        self.draw_text(fonts, right_x - w, baseline_y, px_size, &cut, col, semi);
        w
    }
}

// ---------------------------------------------------------------------------
// Font: fontdue + cache glyph
// ---------------------------------------------------------------------------

/// Hai font nhúng: thường (400) và bán đậm (600) - Nunito bản đầy đủ dấu tiếng Việt
pub struct FontBook {
    regular: fontdue::Font,
    semibold: fontdue::Font,
    /// cache glyph (chữ, cỡ, đậm) -> (metrics, bitmap)
    #[allow(clippy::type_complexity)]
    cache: std::cell::RefCell<HashMap<(char, u16, bool), (fontdue::Metrics, std::rc::Rc<Vec<u8>>)>>,
}

impl FontBook {
    /// Khởi tạo từ bytes TTF nhúng trong binary
    #[must_use]
    pub fn from_bytes(regular: &[u8], semibold: &[u8]) -> Option<Self> {
        let regular = fontdue::Font::from_bytes(regular, fontdue::FontSettings::default()).ok()?;
        let semibold =
            fontdue::Font::from_bytes(semibold, fontdue::FontSettings::default()).ok()?;
        Some(Self {
            regular,
            semibold,
            cache: std::cell::RefCell::new(HashMap::new()),
        })
    }

    fn font(&self, semi: bool) -> &fontdue::Font {
        if semi {
            &self.semibold
        } else {
            &self.regular
        }
    }

    /// Đo một ký tự (không rasterize)
    #[must_use]
    pub fn metrics(&self, ch: char, px: f32, semi: bool) -> fontdue::Metrics {
        self.font(semi).metrics(ch, px)
    }

    /// Rasterize một ký tự (có cache - không cấp phát sau lần đầu)
    #[must_use]
    pub fn rasterize(
        &self,
        ch: char,
        px: f32,
        semi: bool,
    ) -> (fontdue::Metrics, std::rc::Rc<Vec<u8>>) {
        let key = (ch, px as u16, semi);
        if let Some(v) = self.cache.borrow().get(&key) {
            return v.clone();
        }
        let (m, bitmap) = self.font(semi).rasterize(ch, px);
        let v = (m, std::rc::Rc::new(bitmap));
        self.cache.borrow_mut().insert(key, v.clone());
        v
    }

    /// Bề rộng chuỗi
    #[must_use]
    pub fn text_width(&self, px: f32, text: &str, semi: bool) -> f32 {
        let mut w = 0.0;
        for ch in text.chars() {
            w += self.font(semi).metrics(ch, px).advance_width;
        }
        w
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_round_rect_trong_suot_phan_ngoai() {
        let mut c = Canvas::new(64, 64);
        c.fill_round_rect(Rect::new(16.0, 16.0, 32.0, 32.0), 8.0, Color::hex(0xFF0000));
        // tâm phải đỏ đặc
        let mid = c.px[32 * 64 + 32];
        assert_eq!((mid >> 24) & 0xFF, 255);
        assert_eq!((mid >> 16) & 0xFF, 255);
        // ngoài xa phải trong suốt
        assert_eq!(c.px[0], 0);
        // góc ngoài (góc 90° của bbox) phải trong suốt vì bo góc
        assert_eq!(c.px[16 * 64 + 16] & 0xFF00_0000, 0, "góc phải trong suốt");
    }

    #[test]
    fn gradient_tren_duoi_khac_nhau() {
        let mut c = Canvas::new(16, 40);
        c.gradient_v_round_rect(
            Rect::new(0.0, 0.0, 16.0, 40.0),
            0.0,
            Color::rgb(0.0, 0.0, 0.0),
            Color::rgb(1.0, 1.0, 1.0),
        );
        let top = c.px[4 * 16 + 8];
        let bot = c.px[36 * 16 + 8];
        let tr = ((top >> 16) & 0xFF) as i32;
        let br = ((bot >> 16) & 0xFF) as i32;
        assert!(br - tr > 150, "gradient phải sáng dần: top {tr} bot {br}");
    }

    #[test]
    fn vong_cung_chi_to_trong_pham_vi() {
        let mut c = Canvas::new(80, 80);
        c.ring_arc(
            40.0,
            40.0,
            30.0,
            8.0,
            0.0,
            std::f32::consts::FRAC_PI_2,
            Color::rgb(0.0, 1.0, 0.0),
        );
        // điểm trên cùng cung (12h) phải có màu
        let top = c.px[8 * 80 + 40];
        assert!(
            (top & 0xFF00_0000) >> 24 > 200,
            "trên cung phải đặc: {top:#x}"
        );
        // điểm dưới cùng (6h) ngoài cung
        let bottom = c.px[72 * 80 + 40];
        assert_eq!(bottom, 0, "dưới không nằm trong cung 90°");
    }

    #[test]
    fn doan_thang_noi_dung_diem() {
        let mut c = Canvas::new(50, 50);
        c.line(5.0, 25.0, 45.0, 25.0, 3.0, Color::rgb(0.0, 0.0, 1.0));
        let mid = c.px[25 * 50 + 25];
        assert!((mid & 0xFF) > 200, "điểm giữa đường phải xanh: {mid:#x}");
    }

    #[test]
    fn chu_hien_thi_va_do_rong() {
        let reg = std::fs::read("assets/fonts/Nunito-400.ttf").unwrap();
        let semi = std::fs::read("assets/fonts/Nunito-600.ttf").unwrap();
        let fonts = FontBook::from_bytes(&reg, &semi).unwrap();
        let mut c = Canvas::new(200, 60);
        let w = c.draw_text(
            &fonts,
            4.0,
            40.0,
            24.0,
            "ThinTab",
            Color::rgb(1.0, 1.0, 1.0),
            true,
        );
        assert!(w > 60.0, "bề rộng chữ phải dương: {w}");
        // phải có pixel sáng trong canvas
        let lit = c.px.iter().filter(|&&p| p != 0).count();
        assert!(lit > 100, "phải có pixel chữ: {lit}");
    }
}
