//! Vẽ giao diện ThinTab: DeskBar (thanh nổi) + Dashboard (bảng thả xuống).
//!
//! Nguyên tắc thẩm mỹ kế thừa từ 2 app gốc:
//!  - ThinTab: viên thuốc kính bo tròn, nền #121826, viền tóc sáng trên đỉnh,
//!    thẻ con bên trong, màu nhấn periwinkle
//!  - Novata: phổ cột trắng thuần khiết, chế độ sóng viền đỏ + thân cam,
//!    nút play tròn trắng
//!
//! Mọi tọa độ theo px logic; `s` = hệ số DPI nhân vào toàn bộ kích thước.

// hàm vẽ icon/nhịp nhiều tọa độ là tự nhiên trong đồ họa 2D
#![allow(clippy::too_many_arguments)]

use crate::config::VisMode;
use crate::i18n::{t, StrId};
use crate::raster::{Canvas, Color, FontBook, Rect};
use crate::state::{AppState, PointerKind, Region};
use crate::theme::ease_in_out;

/// Kích thước bố cục chuẩn (px logic)
pub mod dim {
    pub const PAD: f32 = 16.0; // đệm trong thẻ
    pub const GAP: f32 = 12.0; // khoảng cách thẻ
    pub const CARD_R: f32 = 14.0; // bo góc thẻ
    pub const BAR_R: f32 = 22.0; // bo góc thanh (pill)
    pub const DASH_W: f32 = 460.0;
    pub const DASH_R: f32 = 20.0;
    pub const SEP_GAP: f32 = 9.0; // hai bên vạch phân cách
}

/// Vẽ thanh DeskBar. Trả về tổng bề rộng cần thiết.
/// Canvas phải đủ lớn (rộng ~1000*s, cao bar_h*s).
pub fn render_bar(cv: &mut Canvas, fonts: &FontBook, st: &mut AppState, x0: f32, y0: f32) -> f32 {
    let s = st.scale;
    let th = &st.theme;
    let lang = st.cfg.lang;
    let h = st.cfg.bar_height as f32 * s;

    // ---- đo nội dung trước (auto-width) ----
    let f = |v: f32| v * s;
    let clock_txt = crate::fmt_util::hhmm(st.clock.h, st.clock.m);
    let date_txt = crate::fmt_util::date_short(st.clock.wd, st.clock.d, st.clock.mo, lang.is_en());
    let clock_w = fonts.text_width(f(15.5), &clock_txt, true);
    let date_w = fonts.text_width(f(11.5), &date_txt, false);
    let vis_w = f(92.0);
    // media: nhãn ngắn
    let media_txt = st
        .media
        .title
        .clone()
        .unwrap_or_else(|| t(lang, StrId::SystemAudio).to_string());
    let media_avail = f(190.0);
    let media_w = fonts
        .text_width(f(12.0), &media_txt, false)
        .min(media_avail)
        .max(f(70.0));
    let cpu_txt = crate::fmt_util::pct(st.stats.cpu_usage);
    let ram_pct = if st.stats.ram_total_mb > 0.0 {
        st.stats.ram_used_mb / st.stats.ram_total_mb * 100.0
    } else {
        0.0
    };
    let ram_txt = crate::fmt_util::pct(ram_pct);
    let cpu_w = f(9.0) + fonts.text_width(f(12.0), &cpu_txt, false);
    let ram_w = f(9.0) + fonts.text_width(f(12.0), &ram_txt, false);
    let dn = crate::fmt_util::net_speed(st.stats.net_down).replace("/s", "");
    let up = crate::fmt_util::net_speed(st.stats.net_up).replace("/s", "");
    let net_w = f(10.0)
        + fonts.text_width(f(11.0), &dn, false)
        + f(8.0)
        + f(10.0)
        + fonts.text_width(f(11.0), &up, false);
    let bat_w = f(20.0) + fonts.text_width(f(12.0), "100%", false);
    let beat_w = f(10.0);
    let chev_w = f(26.0);

    let sep_w = f(1.0) + dim::SEP_GAP * s * 2.0;
    let pad = f(15.0);
    let gap = f(11.0);
    let inner = clock_w
        + gap
        + date_w
        + sep_w
        + vis_w
        + sep_w
        + media_w
        + sep_w
        + cpu_w
        + gap
        + ram_w
        + sep_w
        + net_w
        + sep_w
        + bat_w
        + gap
        + beat_w
        + gap
        + chev_w;
    let total = pad * 2.0 + inner;
    let bar = Rect::new(x0, y0, total, h);

    // ---- nền viên thuốc kính ----
    cv.soft_shadow_round_rect(bar, h * 0.5, 5.0 * s, 0.30);
    cv.fill_round_rect(bar, h * 0.5, th.panel);
    // lớp phủ gradient nhẹ như lớp kính
    cv.gradient_v_round_rect(
        bar,
        h * 0.5,
        Color::rgba(1.0, 1.0, 1.0, 0.075),
        Color::rgba(1.0, 1.0, 1.0, 0.02),
    );
    cv.stroke_round_rect(
        bar.inflate(-0.75 * s),
        h * 0.5 - 0.75 * s,
        1.0 * s,
        th.hair_top,
    );

    // ---- các đoạn ----
    let mut cx = bar.x + pad;
    let base = bar.y + h * 0.5;

    // 1. đồng hồ
    cv.draw_text(fonts, cx, base + f(5.5), f(15.5), &clock_txt, th.text, true);
    cx += clock_w + gap;

    // 2. ngày
    cv.draw_text(
        fonts,
        cx,
        base + f(4.0),
        f(11.5),
        &date_txt,
        th.text_dim,
        false,
    );
    cx += date_w;
    cx = sep(cv, cx + f(dim::SEP_GAP), base, h);

    // 3. visualizer mini
    let vis = Rect::new(cx, bar.y + h * 0.5 - f(11.0), vis_w, f(22.0));
    draw_spectrum(cv, st, vis, true);
    cx = vis.right();
    cx = sep(cv, cx + f(dim::SEP_GAP), base, h);

    // 4. tên bài / nhãn
    icon_media(cv, cx, base - f(4.0), f(7.0), th.text_dim);
    let _ = cv.draw_text_ellipsize(
        fonts,
        cx + f(12.0),
        base + f(4.0),
        f(12.0),
        &media_txt,
        if st.media.playing {
            th.text
        } else {
            th.text_dim
        },
        false,
        media_w - f(12.0),
    );
    cx += media_w;
    cx = sep(cv, cx + f(dim::SEP_GAP), base, h);

    // 5. CPU
    icon_cpu(cv, cx + f(4.0), base, f(9.0), th.text_dim);
    cv.draw_text(
        fonts,
        cx + f(14.0),
        base + f(4.0),
        f(12.0),
        &cpu_txt,
        th.text,
        false,
    );
    cx += cpu_w + gap;

    // 6. RAM
    icon_ram(cv, cx + f(4.0), base, f(9.0), th.text_dim);
    cv.draw_text(
        fonts,
        cx + f(14.0),
        base + f(4.0),
        f(12.0),
        &ram_txt,
        th.text,
        false,
    );
    cx += ram_w;
    cx = sep(cv, cx + f(dim::SEP_GAP), base, h);

    // 7. mạng
    icon_arrow_down(cv, cx + f(4.0), base, f(8.0), th.accent.lerp(th.text, 0.2));
    let t1 = cv.draw_text(
        fonts,
        cx + f(12.0),
        base + f(4.0),
        f(11.0),
        &dn,
        th.text_dim,
        false,
    );
    let up_x = cx + f(12.0) + t1 + f(8.0);
    icon_arrow_up(
        cv,
        up_x + f(4.0),
        base,
        f(8.0),
        th.accent.lerp(th.text, 0.2),
    );
    cv.draw_text(
        fonts,
        up_x + f(12.0),
        base + f(4.0),
        f(11.0),
        &up,
        th.text_dim,
        false,
    );
    cx += net_w;
    cx = sep(cv, cx + f(dim::SEP_GAP), base, h);

    // 8. pin (icon nằm ngang)
    if let Some((lvl, ac)) = st.stats.battery {
        icon_battery(cv, cx + f(1.0), base, f(17.0), f(10.0), lvl, ac, th);
        let label = format!("{lvl}%");
        cv.draw_text(
            fonts,
            cx + f(23.0),
            base + f(4.0),
            f(12.0),
            &label,
            th.text,
            false,
        );
    } else {
        icon_plug(cv, cx + f(4.0), base, f(9.0), th.text_dim);
        cv.draw_text(
            fonts,
            cx + f(14.0),
            base + f(4.0),
            f(12.0),
            "AC",
            th.text_dim,
            false,
        );
    }
    cx += bat_w + gap;

    // 9. chấm nhịp (có hào quang mờ để không bị "lơ lửng")
    let pulse = 0.35 + st.beat * 0.65;
    let dot_r = (2.2 + st.beat * 1.1) * s;
    let glow = (2.6 + st.beat * 3.2) * s;
    cv.fill_circle(
        cx + f(4.0),
        base,
        glow,
        th.accent.with_alpha(0.12 + st.beat * 0.22),
    );
    cv.fill_circle(cx + f(4.0), base, dot_r, th.accent.with_alpha(pulse));
    cx += beat_w + gap;

    // 10. nút mở dashboard (chevron xuống / lên)
    let chev = Rect::new(cx, bar.y, chev_w, h);
    let hover_ch = matches!(
        st.pointer,
        PointerKind::Hover(Region::OpenDash) | PointerKind::Press(Region::OpenDash)
    );
    if hover_ch {
        cv.fill_round_rect(
            chev.inflate(-f(3.0)),
            (chev_w - f(6.0)) * 0.5,
            Color::rgba(1.0, 1.0, 1.0, 0.10),
        );
    }
    let ch_y = base + if st.dash.t > 0.5 { f(1.0) } else { f(-1.0) };
    icon_chevron(
        cv,
        chev.center_x(),
        ch_y,
        f(5.0),
        if st.dash.t > 0.5 { -1.0 } else { 1.0 },
        if hover_ch { th.text } else { th.text_dim },
    );

    // ---- vùng bấm ----
    st.regions.clear();
    st.regions.push((Region::OpenDash, chev));
    st.regions.push((Region::BarDrag, bar.inflate(-f(4.0))));

    bar.w
}

/// Vạch phân cách dọc nhỏ: vẽ tại x, trả về tọa độ sau vạch + khoảng trống
fn sep(cv: &mut Canvas, x: f32, base_y: f32, h: f32) -> f32 {
    let hh = h * 0.42;
    cv.fill_round_rect(
        Rect::new(x, base_y - hh * 0.5, 1.0, hh * 1.0),
        0.5,
        Color::rgba(1.0, 1.0, 1.0, 0.10),
    );
    x + 1.0
}

// ---------------------------------------------------------------------------
// Dashboard
// ---------------------------------------------------------------------------

/// Vẽ dashboard thả xuống dưới thanh. `anim` = tiến trình 0..1 (đã ease).
/// Trả về chiều cao dashboard logic.
pub fn render_dashboard(
    cv: &mut Canvas,
    fonts: &FontBook,
    st: &mut AppState,
    x0: f32,
    y0: f32,
) -> f32 {
    let s = st.scale;
    let th = &st.theme;
    let lang = st.cfg.lang;
    let f = |v: f32| v * s;
    let anim = ease_in_out(st.dash.t);
    if anim <= 0.002 {
        return 0.0;
    }
    let w = f(dim::DASH_W);
    let slide = (1.0 - anim) * f(26.0);
    let y = y0 + slide;

    // ---- khung tổng ----
    let pad_out = f(dim::PAD);
    let gap = f(dim::GAP);
    let card_r = f(dim::CARD_R);

    // Bố cục dọc: header 64, media 168, volume 46, grid 2 hàng x 96, footer 26
    let head_h = f(66.0);
    let media_h = f(164.0);
    let vol_h = f(46.0);
    let tile_h = f(96.0);
    let foot_h = f(24.0);
    let h =
        pad_out * 2.0 + head_h + gap + media_h + gap + vol_h + gap + tile_h * 2.0 + gap + foot_h;
    let panel = Rect::new(x0, y, w, h);

    // nền (vẽ đầy đủ, fade toàn vùng ở cuối hàm cho đồng nhất)
    cv.soft_shadow_round_rect(panel, f(dim::DASH_R), f(8.0), 0.38);
    cv.fill_round_rect(panel, f(dim::DASH_R), th.panel);
    cv.gradient_v_round_rect(
        panel,
        f(dim::DASH_R),
        Color::rgba(1.0, 1.0, 1.0, 0.06),
        Color::rgba(1.0, 1.0, 1.0, 0.015),
    );
    cv.stroke_round_rect(
        panel.inflate(-f(0.75)),
        f(dim::DASH_R) - f(0.75),
        f(1.0),
        th.hair_top,
    );

    let mut regions: Vec<(Region, Rect)> = Vec::new();
    let alpha = 1.0; // nội dung vẽ đậm; fade áp ở cuối
    let _ = alpha;

    // ---- 1. Header: đồng hồ lớn + ngày + pin ----
    let head_y = y + pad_out;
    let big = crate::fmt_util::hhmm(st.clock.h, st.clock.m);
    let mut txt = th.text;
    txt.a *= alpha;
    let mut dim1 = th.text_dim;
    dim1.a *= alpha;
    cv.draw_text(
        fonts,
        x0 + pad_out,
        head_y + f(34.0),
        f(34.0),
        &big,
        txt,
        true,
    );
    let date_str = if lang.is_en() {
        crate::fmt_util::date_full_en(st.clock.wd, st.clock.d, st.clock.mo, st.clock.y)
    } else {
        crate::fmt_util::date_full_vi(st.clock.wd, st.clock.d, st.clock.mo, st.clock.y)
    };
    cv.draw_text(
        fonts,
        x0 + pad_out,
        head_y + f(52.0),
        f(12.5),
        &date_str,
        dim1,
        false,
    );
    // pin góc phải
    if let Some((lvl, ac)) = st.stats.battery {
        let bx = panel.right() - pad_out - f(64.0);
        icon_battery(cv, bx, head_y + f(14.0), f(10.0), f(16.0), lvl, ac, th);
        let label: String = if ac {
            t(lang, StrId::Charging).to_string()
        } else {
            format!("{lvl}%")
        };
        let mut c = th.text_dim;
        c.a *= alpha;
        cv.draw_text(
            fonts,
            bx + f(22.0),
            head_y + f(25.0),
            f(11.5),
            &label,
            c,
            false,
        );
    }

    // ---- 2. Thẻ media ----
    let media_y = head_y + head_h + gap;
    let card = Rect::new(x0 + pad_out, media_y, w - pad_out * 2.0, media_h);
    let mut card_col = th.card;
    card_col.a *= alpha;
    cv.fill_round_rect(card, card_r, card_col);
    stroke_card(cv, card, card_r, alpha);

    // nhãn + tiêu đề + ảnh bìa (placeholder bo góc với nốt nhạc)
    let mut low = th.text_low;
    low.a *= alpha;
    cv.draw_text(
        fonts,
        card.x + f(16.0),
        card.y + f(22.0),
        f(10.0),
        t(lang, StrId::NowPlaying),
        low,
        false,
    );
    let art_r = Rect::new(card.x + f(16.0), card.y + f(36.0), f(48.0), f(48.0));
    cv.gradient_v_round_rect(
        art_r,
        f(10.0),
        th.accent_hi.with_alpha(0.35),
        th.accent.with_alpha(0.14),
    );
    cv.stroke_round_rect(art_r, f(10.0), 1.0, th.hair_top);
    icon_media(
        cv,
        art_r.center_x(),
        art_r.center_y(),
        f(8.0),
        th.text.with_alpha(0.9),
    );
    let text_x = art_r.right() + f(12.0);
    let title = st
        .media
        .title
        .clone()
        .unwrap_or_else(|| t(lang, StrId::SystemAudio).to_string());
    let mut semi = th.text;
    semi.a *= alpha;
    cv.draw_text_ellipsize(
        fonts,
        text_x,
        card.y + f(56.0),
        f(16.0),
        &title,
        semi,
        true,
        card.w - f(180.0),
    );
    let sub = st
        .media
        .artist
        .clone()
        .unwrap_or_else(|| t(lang, StrId::SystemAudio).to_string());
    cv.draw_text_ellipsize(
        fonts,
        text_x,
        card.y + f(76.0),
        f(12.0),
        &sub,
        dim1,
        false,
        card.w - f(180.0),
    );

    // bộ điều khiển bên phải
    let cy = card.y + f(44.0);
    let btn_r = f(16.0);
    // nút play lớn
    let play_c = (card.right() - f(92.0), cy);
    let mut acc = th.accent;
    acc.a *= alpha;
    let play_hover = matches!(
        st.pointer,
        PointerKind::Hover(Region::PlayPause) | PointerKind::Press(Region::PlayPause)
    );
    let pr = if play_hover { btn_r * 1.08 } else { btn_r };
    cv.fill_circle(play_c.0, play_c.1, pr, acc);
    if st.media.playing {
        // hai vạch pause
        cv.fill_round_rect(
            Rect::new(play_c.0 - f(5.5), cy - f(6.5), f(4.0), f(13.0)),
            f(2.0),
            Color::rgb(1.0, 1.0, 1.0),
        );
        cv.fill_round_rect(
            Rect::new(play_c.0 + f(1.5), cy - f(6.5), f(4.0), f(13.0)),
            f(2.0),
            Color::rgb(1.0, 1.0, 1.0),
        );
    } else {
        cv.fill_triangle(
            (play_c.0 - f(4.5), cy - f(7.5)),
            (play_c.0 - f(4.5), cy + f(7.5)),
            (play_c.0 + f(7.0), cy),
            Color::rgb(1.0, 1.0, 1.0),
        );
    }
    regions.push((
        Region::PlayPause,
        Rect::new(
            play_c.0 - btn_r - f(2.0),
            cy - btn_r - f(2.0),
            (btn_r + f(2.0)) * 2.0,
            (btn_r + f(2.0)) * 2.0,
        ),
    ));
    // prev / next
    let prev_c = (play_c.0 - f(48.0), cy);
    let next_c = (play_c.0 + f(48.0), cy);
    let mut ic = th.text_dim;
    ic.a *= 0.85 * alpha;
    let hov_prev = matches!(
        st.pointer,
        PointerKind::Hover(Region::Prev) | PointerKind::Press(Region::Prev)
    );
    let hov_next = matches!(
        st.pointer,
        PointerKind::Hover(Region::Next) | PointerKind::Press(Region::Next)
    );
    icon_prev(
        cv,
        prev_c.0,
        prev_c.1,
        f(7.5),
        if hov_prev { th.text } else { ic },
    );
    icon_next(
        cv,
        next_c.0,
        next_c.1,
        f(7.5),
        if hov_next { th.text } else { ic },
    );
    regions.push((
        Region::Prev,
        Rect::new(prev_c.0 - f(15.0), prev_c.1 - f(15.0), f(30.0), f(30.0)),
    ));
    regions.push((
        Region::Next,
        Rect::new(next_c.0 - f(15.0), next_c.1 - f(15.0), f(30.0), f(30.0)),
    ));

    // phổ âm full-width đáy thẻ
    let spec = Rect::new(
        card.x + f(16.0),
        card.y + f(92.0),
        card.w - f(32.0),
        f(58.0),
    );
    draw_spectrum(cv, st, spec, false);

    // ---- 3. Thanh âm lượng ----
    let vol_y = media_y + media_h + gap;
    let vcard = Rect::new(x0 + pad_out, vol_y, w - pad_out * 2.0, vol_h);
    cv.fill_round_rect(vcard, card_r, card_col);
    stroke_card(cv, vcard, card_r, alpha);
    let vy = vcard.center_y();
    icon_speaker(cv, vcard.x + f(20.0), vy, f(9.0), ic);
    // rãnh + fill
    let track_x = vcard.x + f(40.0);
    let track_w = vcard.w - f(40.0) - f(64.0);
    let mut track = th.track;
    track.a *= alpha;
    cv.fill_round_rect(
        Rect::new(track_x, vy - f(3.0), track_w, f(6.0)),
        f(3.0),
        track,
    );
    let fill_w = track_w * st.volume.clamp(0.0, 1.0);
    cv.fill_round_rect(
        Rect::new(track_x, vy - f(3.0), fill_w.max(f(6.0)), f(6.0)),
        f(3.0),
        acc,
    );
    // đầu núm
    let knob_x = track_x + fill_w;
    cv.fill_circle(knob_x, vy, f(6.0), Color::rgb(1.0, 1.0, 1.0));
    let vol_label = format!("{}%", (st.volume * 100.0) as i32);
    let mut vtxt = th.text;
    vtxt.a *= alpha;
    cv.draw_text(
        fonts,
        vcard.right() - f(50.0),
        vy + f(4.0),
        f(12.0),
        &vol_label,
        vtxt,
        false,
    );
    regions.push((
        Region::VolumeSlider,
        Rect::new(track_x - f(8.0), vy - f(14.0), track_w + f(16.0), f(28.0)),
    ));

    // ---- 4. Lưới 2x2: CPU / RAM / Mạng / Pin ----
    let grid_y = vol_y + vol_h + gap;
    let tile_w = (w - pad_out * 2.0 - gap) * 0.5;
    let ram_pct = if st.stats.ram_total_mb > 0.0 {
        st.stats.ram_used_mb / st.stats.ram_total_mb
    } else {
        0.0
    };
    let tiles: [(Rect, TileKind); 4] = [
        (
            Rect::new(x0 + pad_out, grid_y, tile_w, tile_h),
            TileKind::Cpu,
        ),
        (
            Rect::new(x0 + pad_out + tile_w + gap, grid_y, tile_w, tile_h),
            TileKind::Ram,
        ),
        (
            Rect::new(x0 + pad_out, grid_y + tile_h + gap, tile_w, tile_h),
            TileKind::Net,
        ),
        (
            Rect::new(
                x0 + pad_out + tile_w + gap,
                grid_y + tile_h + gap,
                tile_w,
                tile_h,
            ),
            TileKind::Bat,
        ),
    ];
    for (r, kind) in tiles {
        cv.fill_round_rect(r, card_r, card_col);
        stroke_card(cv, r, card_r, alpha);
        let label = match kind {
            TileKind::Cpu => t(lang, StrId::Cpu),
            TileKind::Ram => t(lang, StrId::Ram),
            TileKind::Net => t(lang, StrId::NetTile),
            TileKind::Bat => t(lang, StrId::Battery),
        };
        cv.draw_text(
            fonts,
            r.x + f(16.0),
            r.y + f(24.0),
            f(10.5),
            label,
            low,
            false,
        );
        match kind {
            TileKind::Cpu => {
                let c = (r.right() - f(36.0), r.center_y() + f(4.0));
                draw_ring(
                    cv,
                    c,
                    f(21.0),
                    f(5.0),
                    st.stats.cpu_usage / 100.0,
                    acc,
                    track,
                    alpha,
                );
                let mut v = th.text;
                v.a *= alpha;
                cv.draw_text(
                    fonts,
                    r.x + f(16.0),
                    c.1 + f(5.0),
                    f(17.0),
                    &crate::fmt_util::pct(st.stats.cpu_usage),
                    v,
                    true,
                );
            }
            TileKind::Ram => {
                let c = (r.right() - f(36.0), r.center_y() + f(4.0));
                draw_ring(cv, c, f(21.0), f(5.0), ram_pct, acc, track, alpha);
                let mut v = th.text;
                v.a *= alpha;
                cv.draw_text(
                    fonts,
                    r.x + f(16.0),
                    c.1 + f(5.0),
                    f(13.0),
                    &crate::fmt_util::gb_pair(st.stats.ram_used_mb, st.stats.ram_total_mb),
                    v,
                    true,
                );
            }
            TileKind::Net => {
                let d = crate::fmt_util::net_speed(st.stats.net_down);
                let u = crate::fmt_util::net_speed(st.stats.net_up);
                let mut ic2 = th.accent.lerp(th.text, 0.2);
                ic2.a *= alpha;
                icon_arrow_down(cv, r.x + f(19.0), r.y + f(40.0), f(7.0), ic2);
                cv.draw_text(fonts, r.x + f(32.0), r.y + f(44.0), f(12.5), &d, txt, false);
                icon_arrow_up(cv, r.x + f(19.0), r.y + f(66.0), f(7.0), ic2);
                cv.draw_text(fonts, r.x + f(32.0), r.y + f(70.0), f(12.5), &u, txt, false);
            }
            TileKind::Bat => {
                if let Some((lvl, ac)) = st.stats.battery {
                    // thanh pin nằm ngang
                    let bar_r = Rect::new(r.x + f(16.0), r.y + f(42.0), r.w - f(32.0), f(12.0));
                    let mut tr = th.track;
                    tr.a *= alpha;
                    cv.fill_round_rect(bar_r, f(6.0), tr);
                    let fw = bar_r.w * (lvl as f32 / 100.0);
                    let col = if lvl <= 20 && !ac {
                        Color::hex(0xEF4444)
                    } else {
                        acc
                    };
                    let mut col = col;
                    col.a *= alpha;
                    cv.fill_round_rect(
                        Rect::new(bar_r.x, bar_r.y, fw.max(f(12.0)), bar_r.h),
                        f(6.0),
                        col,
                    );
                    let status = if ac {
                        t(lang, StrId::Charging)
                    } else if lvl >= 99 {
                        t(lang, StrId::BatteryFull)
                    } else {
                        t(lang, StrId::OnBattery)
                    };
                    cv.draw_text(
                        fonts,
                        r.x + f(16.0),
                        r.y + f(74.0),
                        f(11.0),
                        status,
                        dim1,
                        false,
                    );
                } else {
                    icon_plug(cv, r.x + f(20.0), r.y + f(52.0), f(9.0), ic);
                    cv.draw_text(
                        fonts,
                        r.x + f(36.0),
                        r.y + f(56.0),
                        f(12.0),
                        "AC",
                        dim1,
                        false,
                    );
                }
            }
        }
    }

    // ---- 5. Chân: gợi ý phím ----
    let foot_y = grid_y + tile_h * 2.0 + gap + f(8.0);
    let hint = t(lang, StrId::HotkeyHint);
    let hw = fonts.text_width(f(10.5), hint, false);
    cv.draw_text(
        fonts,
        x0 + (w - hw) * 0.5,
        foot_y + f(10.0),
        f(10.5),
        hint,
        th.text_low,
        false,
    );

    // gộp vùng bấm (giữ vùng thanh vẫn hoạt động phía dưới)
    for (r, rect) in regions {
        st.regions.push((r, rect));
    }

    // Fade đồng nhất toàn bộ dashboard khi đang animation mở/đóng
    if anim < 0.999 {
        let fr = panel.inflate(f(4.0));
        let x0i = fr.x.max(0.0) as u32;
        let y0i = fr.y.max(0.0) as u32;
        let x1i = (fr.right().ceil() as i64).min(cv.w as i64) as u32;
        let y1i = (fr.bottom().ceil() as i64).min(cv.h as i64) as u32;
        for yy in y0i..y1i {
            for xx in x0i..x1i {
                let idx = (yy * cv.w + xx) as usize;
                let p = cv.px[idx];
                if p == 0 {
                    continue;
                }
                let a = (((p >> 24) & 0xFF) as f32 * anim + 0.5) as u32;
                let r = (((p >> 16) & 0xFF) as f32 * anim + 0.5) as u32;
                let g = (((p >> 8) & 0xFF) as f32 * anim + 0.5) as u32;
                let b = ((p & 0xFF) as f32 * anim + 0.5) as u32;
                cv.px[idx] = (a << 24) | (r << 16) | (g << 8) | b;
            }
        }
    }
    h
}

enum TileKind {
    Cpu,
    Ram,
    Net,
    Bat,
}

fn stroke_card(cv: &mut Canvas, r: Rect, rad: f32, alpha: f32) {
    // viền tóc trên đỉnh thẻ (kỹ thuật ThinTab: sheen)
    let mut sheen = Color::rgba(1.0, 1.0, 1.0, 0.10);
    sheen.a *= alpha;
    cv.stroke_round_rect(r.inflate(-0.5), rad - 0.5, 1.0, sheen);
}

/// Vòng tròn tiến trình (đo CPU/RAM): từ góc 12h theo chiều kim đồng hồ
fn draw_ring(
    cv: &mut Canvas,
    c: (f32, f32),
    r: f32,
    thick: f32,
    frac: f32,
    col: Color,
    track: Color,
    alpha: f32,
) {
    let mut tr = track;
    tr.a *= alpha;
    cv.ring_arc(c.0, c.1, r, thick, 0.0, std::f32::consts::TAU, tr);
    let mut cc = col;
    cc.a *= alpha;
    if frac > 0.004 {
        cv.ring_arc(
            c.0,
            c.1,
            r,
            thick,
            -0.35,
            -0.35 + std::f32::consts::TAU * frac.clamp(0.0, 1.0),
            cc,
        );
    }
}

// ---------------------------------------------------------------------------
// Phổ âm (kế thừa Novata)
// ---------------------------------------------------------------------------

/// Vẽ phổ: `mini` = bản nhỏ trên thanh, false = bản lớn trên thẻ media
pub fn draw_spectrum(cv: &mut Canvas, st: &AppState, area: Rect, mini: bool) {
    match st.cfg.vis_mode {
        VisMode::Bars => draw_bars(cv, st, area, mini),
        VisMode::Wave => draw_wave(cv, st, area),
    }
}

fn draw_bars(cv: &mut Canvas, st: &AppState, area: Rect, mini: bool) {
    let th = &st.theme;
    let base = Color::hex(st.cfg.vis_color);
    let n_bands = st.bands.len().max(1);
    // đường rãnh mờ phía dưới để phổ không bị "lơ lửng"
    if mini {
        cv.fill_round_rect(
            Rect::new(area.x - 1.0, area.bottom() - 1.0, area.w + 2.0, 1.5),
            0.75,
            Color::rgba(1.0, 1.0, 1.0, 0.07),
        );
    }
    // số cột hiển thị khớp độ rộng sẵn có
    let (bar_w, gap) = if mini { (2.0, 1.4) } else { (3.0, 2.0) };
    let step = bar_w + gap;
    let count = ((area.w / step) as usize).max(4);
    let baseline = area.bottom();
    for i in 0..count {
        // lấy dải tương ứng (phân bố đều)
        let bi = i * n_bands / count;
        let v = st.bands.get(bi).copied().unwrap_or(0.0).clamp(0.0, 1.0);
        let pk = st.peaks.get(bi).copied().unwrap_or(0.0).clamp(0.0, 1.0);
        let x = area.x + i as f32 * step;
        // cột: tối thiểu 1.5px để luôn thấy nhịp sống
        let min_h = if mini { 2.0 } else { 3.0 };
        let h = (v * area.h).max(min_h);
        let r = Rect::new(x, baseline - h, bar_w, h);
        let col = th
            .bar_color(v, base)
            .with_alpha(if mini { 0.92 } else { 1.0 });
        if v > 0.02 {
            // gradient: đỉnh sáng dần về đáy mờ (hiệu ứng sống động)
            let bot = col.with_alpha(col.a * 0.45);
            cv.gradient_v_round_rect(r, bar_w * 0.5, col, bot);
        } else {
            // idle: chấm mờ
            let idle = Rect::new(x, baseline - min_h, bar_w, min_h);
            cv.fill_round_rect(idle, bar_w * 0.5, Color::rgba(1.0, 1.0, 1.0, 0.10));
        }
        // chóp đỉnh trôi
        if pk > 0.04 {
            let ph = 2.2;
            let py = baseline - pk * area.h - ph - 2.0;
            cv.fill_round_rect(
                Rect::new(x, py, bar_w, ph),
                ph * 0.5,
                Color::rgba(1.0, 1.0, 1.0, 0.85),
            );
        }
    }
}

fn draw_wave(cv: &mut Canvas, st: &AppState, area: Rect) {
    // Chế độ sóng Novata: viền trên đỏ, thân trong cam (bán trong suốt)
    let border = Color::hex(st.cfg.wave_border);
    let inner = Color::hex(st.cfg.wave_inner);
    let cols = ((area.w / 3.0) as usize).clamp(8, 96);
    let cy = area.center_y();
    // thân trong: cột dọc mảnh
    for i in 0..cols {
        let bi = i * st.bands.len().max(1) / cols;
        // dùng biên độ cột như môi trường sóng
        let v = st.bands.get(bi).copied().unwrap_or(0.0).clamp(0.0, 1.0);
        let amp = v * area.h * 0.5;
        if amp < 1.0 {
            continue;
        }
        let x = area.x + i as f32 * (area.w / cols as f32);
        cv.fill_round_rect(
            Rect::new(x, cy - amp, 2.4, amp * 2.0),
            1.2,
            inner.with_alpha(0.58),
        );
    }
    // viền trên: polyline theo đỉnh các cột
    let mut pts: Vec<(f32, f32)> = Vec::with_capacity(cols + 2);
    for i in 0..cols {
        let bi = i * st.bands.len().max(1) / cols;
        let v = st.bands.get(bi).copied().unwrap_or(0.0).clamp(0.0, 1.0);
        let amp = v * area.h * 0.5;
        let x = area.x + i as f32 * (area.w / cols as f32) + 1.2;
        pts.push((x, cy - amp));
    }
    if pts.len() >= 2 {
        cv.polyline(&pts, 2.6, border);
    }
}

// ---------------------------------------------------------------------------
// Bộ icon vẽ vector (không cần font icon - giữ exe nhẹ)
// ---------------------------------------------------------------------------

fn icon_chevron(cv: &mut Canvas, cx: f32, cy: f32, r: f32, dir: f32, col: Color) {
    cv.line(
        cx - r,
        cy - dir * r * 0.45,
        cx,
        cy + dir * r * 0.45,
        1.8,
        col,
    );
    cv.line(
        cx,
        cy + dir * r * 0.45,
        cx + r,
        cy - dir * r * 0.45,
        1.8,
        col,
    );
}

fn icon_play(cv: &mut Canvas, cx: f32, cy: f32, r: f32, col: Color) {
    cv.fill_triangle(
        (cx - r * 0.5, cy - r),
        (cx - r * 0.5, cy + r),
        (cx + r, cy),
        col,
    );
}

fn icon_prev(cv: &mut Canvas, cx: f32, cy: f32, r: f32, col: Color) {
    cv.fill_triangle(
        (cx + r * 0.7, cy - r),
        (cx + r * 0.7, cy + r),
        (cx - r * 0.4, cy),
        col,
    );
    cv.fill_round_rect(
        Rect::new(cx - r * 0.9, cy - r, r * 0.38, r * 2.0),
        r * 0.19,
        col,
    );
}

fn icon_next(cv: &mut Canvas, cx: f32, cy: f32, r: f32, col: Color) {
    cv.fill_triangle(
        (cx - r * 0.7, cy - r),
        (cx - r * 0.7, cy + r),
        (cx + r * 0.4, cy),
        col,
    );
    cv.fill_round_rect(
        Rect::new(cx + r * 0.52, cy - r, r * 0.38, r * 2.0),
        r * 0.19,
        col,
    );
}

fn icon_media(cv: &mut Canvas, x: f32, y: f32, r: f32, col: Color) {
    icon_play(cv, x + r * 0.2, y, r, col);
}

fn icon_cpu(cv: &mut Canvas, x: f32, cy: f32, r: f32, col: Color) {
    let rr = Rect::new(x - r * 0.5, cy - r * 0.5, r, r);
    cv.stroke_round_rect(rr, r * 0.22, 1.4, col);
    cv.fill_round_rect(rr.inflate(-r * 0.32), r * 0.1, col);
}

fn icon_ram(cv: &mut Canvas, x: f32, cy: f32, r: f32, col: Color) {
    // hai thanh nằm ngang xếp chồng (khe nhớ) - khác biệt rõ với icon CPU
    let bar = Rect::new(x - r * 0.6, cy - r * 0.62, r * 1.2, r * 0.52);
    cv.fill_round_rect(bar, r * 0.18, col);
    cv.fill_round_rect(
        Rect::new(x - r * 0.6, cy + r * 0.10, r * 1.2, r * 0.52),
        r * 0.18,
        col.with_alpha(0.55),
    );
}

fn icon_arrow_down(cv: &mut Canvas, x: f32, cy: f32, r: f32, col: Color) {
    cv.line(x, cy - r, x, cy + r * 0.7, 1.6, col);
    cv.line(x - r * 0.5, cy + r * 0.1, x, cy + r * 0.75, 1.6, col);
    cv.line(x, cy + r * 0.75, x + r * 0.5, cy + r * 0.1, 1.6, col);
}

fn icon_arrow_up(cv: &mut Canvas, x: f32, cy: f32, r: f32, col: Color) {
    cv.line(x, cy + r, x, cy - r * 0.7, 1.6, col);
    cv.line(x - r * 0.5, cy - r * 0.1, x, cy - r * 0.75, 1.6, col);
    cv.line(x, cy - r * 0.75, x + r * 0.5, cy - r * 0.1, 1.6, col);
}

fn icon_battery(
    cv: &mut Canvas,
    x: f32,
    cy: f32,
    w: f32,
    h: f32,
    lvl: u8,
    _ac: bool,
    th: &crate::theme::Theme,
) {
    let body = Rect::new(x, cy - h * 0.5, w, h);
    cv.stroke_round_rect(body, f32::min(2.0, h * 0.25), 1.4, th.text_dim);
    // mức pin
    let inner_w = (w - 4.0) * (lvl as f32 / 100.0);
    let col = if lvl <= 20 {
        Color::hex(0xEF4444)
    } else {
        th.accent
    };
    if inner_w > 1.5 {
        cv.fill_round_rect(
            Rect::new(x + 2.0, cy - h * 0.5 + 2.0, inner_w, h - 4.0),
            1.2,
            col,
        );
    }
    // nub
    cv.fill_round_rect(
        Rect::new(x + w + 1.0, cy - h * 0.25, 2.0, h * 0.5),
        1.0,
        th.text_dim,
    );
}

fn icon_speaker(cv: &mut Canvas, x: f32, cy: f32, r: f32, col: Color) {
    cv.fill_triangle(
        (x - r, cy - r * 0.35),
        (x - r, cy + r * 0.35),
        (x - r * 0.45, cy + r * 0.35),
        col,
    );
    cv.fill_triangle(
        (x - r, cy - r * 0.35),
        (x - r * 0.45, cy - r * 0.35),
        (x - r * 0.45, cy + r * 0.35),
        col,
    );
    cv.fill_rect(
        Rect::new(x - r * 0.45, cy - r * 0.35, r * 0.3, r * 0.7),
        col,
    );
    // sóng âm
    cv.line(
        x + r * 0.15,
        cy - r * 0.5,
        x + r * 0.15,
        cy + r * 0.5,
        1.6,
        col,
    );
    cv.line(
        x + r * 0.6,
        cy - r * 0.85,
        x + r * 0.6,
        cy + r * 0.85,
        1.6,
        col,
    );
}

fn icon_plug(cv: &mut Canvas, x: f32, cy: f32, r: f32, col: Color) {
    cv.line(
        x - r * 0.6,
        cy + r * 0.2,
        x + r * 0.4,
        cy - r * 0.8,
        1.6,
        col,
    );
    cv.line(x - r * 0.1, cy + r * 0.7, x + r * 0.6, cy, 1.6, col);
    cv.fill_circle(x + r * 0.6, cy - r * 0.2, r * 0.28, col);
}

// Extension nhỏ: fill_rect không bo
impl Canvas {
    fn fill_rect(&mut self, r: Rect, col: Color) {
        self.fill_round_rect(r, 0.0, col);
    }
}
