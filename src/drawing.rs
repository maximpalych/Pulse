//! Shared popup geometry, colours and GDI primitives. No dependency on view modules.
use crate::{config, px, w};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};
pub const WIDTH: i32 = 444;
pub const GLOBE_LEFT: i32 = 325;
pub fn globe_hit(x: i32, y: i32) -> bool {
    x >= GLOBE_LEFT && (33..96).contains(&y)
}
pub const HEIGHT: i32 = 981;
pub(super) const TEXT: u32 = 0xdde4ee;
pub(super) const SOFT: u32 = 0xa0adbf;
pub(super) const MINT: u32 = 0x5ee6c4;
pub(super) fn rgb(c: u32) -> u32 {
    c.swap_bytes() >> 8
}
pub(super) const BLUE: u32 = 0x8bcbff;
pub const FULL_ROWS: usize = 30;
pub const FULL_H: i32 = 23;
pub const SHORT_ROWS: usize = 7;
pub const ROWS: i32 = 279;
pub const ROW_H: i32 = 26;
pub const ROWS_END: i32 = ROWS + ROW_H * SHORT_ROWS as i32;
pub const MODE_SPLIT: i32 = 87;
pub fn mode_hit(x: i32, y: i32) -> bool {
    let cfg = config::get();
    cfg.control()
        && cfg.mihomo.selector != cfg.mihomo.auto_group
        && (13..184).contains(&x)
        && (225..254).contains(&y)
}
pub(super) unsafe fn rect(dc: HDC, x: i32, y: i32, width: i32, height: i32, c: u32, round: i32) {
    raw_rect(dc, x, y, width, height, crate::theme::fill(c), round);
}
unsafe fn raw_rect(dc: HDC, x: i32, y: i32, width: i32, height: i32, c: u32, round: i32) {
    let br = CreateSolidBrush(rgb(c));
    let old = SelectObject(dc, br);
    let pen = SelectObject(dc, GetStockObject(NULL_PEN));
    RoundRect(dc, x, y, x + width + 1, y + height + 1, round, round);
    SelectObject(dc, old);
    SelectObject(dc, pen);
    DeleteObject(br);
}
pub(super) fn code(name: &str) -> String {
    name.chars()
        .filter(|c| ('🇦'..='🇿').contains(c))
        .take(2)
        .map(|c| ((c as u32 - '🇦' as u32) as u8 + b'A') as char)
        .collect()
}
pub(super) unsafe fn flag(dc: HDC, n: &str, y: i32) {
    let x = 17;
    let bar = |a, b, w, h, c| raw_rect(dc, x + a, y + b, w, h, c, 0);
    let r = 0xe84254;
    let w = 0xf6f7fa;
    let b = 0x2755ba;
    let horiz = |a, b, c| {
        bar(0, 0, 24, 5, a);
        bar(0, 5, 24, 5, b);
        bar(0, 10, 24, 5, c)
    };
    let vert = |a, b, c| {
        bar(0, 0, 8, 15, a);
        bar(8, 0, 8, 15, b);
        bar(16, 0, 8, 15, c)
    };
    let country = code(n);
    match country.as_str() {
        "FR" => vert(b, w, r),
        "IT" => vert(0x20ae79, w, r),
        "DE" => horiz(0x050608, r, 0xffcb43),
        "NL" => horiz(r, w, b),
        "AT" => horiz(r, w, r),
        "EE" => horiz(0x3695e7, 0x030405, w),
        "PL" => {
            bar(0, 0, 24, 8, w);
            bar(0, 8, 24, 7, r)
        }
        "CA" => {
            vert(r, w, r);
            for (j, mask) in [8, 28, 8, 107, 62, 28, 8, 8].into_iter().enumerate() {
                for i in 0..7 {
                    if mask & (1 << i) != 0 {
                        bar(9 + i, 3 + j as i32, 1, 1, r)
                    }
                }
            }
        }
        "BR" => {
            bar(0, 0, 24, 15, 0x009c3b);
            for i in 0i32..11 {
                let a = (i - 5).abs() * 2;
                bar(2 + a, 2 + i, 21 - a * 2, 1, 0xffdf00)
            }
            raw_rect(dc, x + 9, y + 4, 7, 7, 0x002776, 7);
            bar(10, 7, 5, 1, w)
        }
        "AU" => {
            bar(0, 0, 24, 15, 0x14347a);
            for i in 0..11 {
                bar(i, i * 6 / 10, 1, 1, w);
                bar(i, 6 - i * 6 / 10, 1, 1, w)
            }
            bar(4, 0, 3, 7, w);
            bar(0, 2, 11, 3, w);
            bar(5, 0, 1, 7, r);
            bar(0, 3, 11, 1, r);
            for (i, j) in [(5, 11), (17, 2), (14, 6), (21, 5), (18, 11), (19, 8)] {
                bar(i, j, 2, 2, w)
            }
        }
        "US" => {
            bar(0, 0, 24, 15, w);
            for i in 0..8 {
                bar(0, i * 2, 24, 1, r)
            }
            bar(0, 0, 11, 8, 0x254284);
            for i in 0..3 {
                for j in 0..3 {
                    bar(1 + 3 * i, 1 + 2 * j, 1, 1, w)
                }
            }
        }
        "FI" | "SE" | "DK" => {
            let (a, d) = match country.as_str() {
                "FI" => (w, b),
                "SE" => (b, 0xffcd39),
                _ => (r, w),
            };
            bar(0, 0, 24, 15, a);
            bar(7, 0, 3, 15, d);
            bar(0, 6, 24, 3, d)
        }
        "LT" => horiz(0xfdb913, 0x006a44, 0xc1272d),
        "VN" => {
            bar(0, 0, 24, 15, 0xda251d);
            for (j, mask) in [
                0x010, 0x010, 0x038, 0x1ff, 0x0fe, 0x07c, 0x07c, 0x06c, 0x082,
            ]
            .iter()
            .enumerate()
            {
                for i in 0..9 {
                    if mask & (1 << i) != 0 {
                        bar(i + 8, 3 + j as i32, 1, 1, 0xffff00)
                    }
                }
            }
        }
        "AM" => horiz(0xd90012, 0x0033a0, 0xf2a800),
        "AE" => {
            horiz(0x009b54, w, 0x090a0d);
            bar(0, 0, 6, 15, r)
        }
        "UA" => {
            bar(0, 0, 24, 8, 0x005bbb);
            bar(0, 8, 24, 7, 0xffd500)
        }
        "CZ" => {
            bar(0, 0, 24, 8, w);
            bar(0, 8, 24, 7, r);
            for j in 0i32..15 {
                bar(0, j, 11 - (j - 7).abs() * 3 / 2, 1, 0x184477)
            }
        }
        "CH" => {
            bar(0, 0, 24, 15, 0xe52329);
            bar(10, 2, 4, 11, w);
            bar(6, 6, 12, 3, w)
        }
        "PT" => {
            bar(0, 0, 10, 15, 0x077742);
            bar(10, 0, 14, 15, 0xe52532);
            raw_rect(dc, x + 6, y + 4, 8, 8, 0xfad44c, 8);
            bar(8, 5, 4, 5, w);
            bar(9, 6, 2, 3, b)
        }
        "IS" => {
            bar(0, 0, 24, 15, 0x104795);
            bar(6, 0, 5, 15, w);
            bar(0, 5, 24, 5, w);
            bar(7, 0, 3, 15, r);
            bar(0, 6, 24, 3, r)
        }
        "EG" => {
            horiz(r, w, 0x080808);
            bar(11, 6, 3, 3, 0xc9a044)
        }
        "GB" | "VG" => {
            let vg = country == "VG";
            let navy = 0x14347a;
            bar(0, 0, 24, 15, navy);
            if vg {
                for i in 0..11 {
                    bar(i, i * 6 / 10, 1, 1, w);
                    bar(i, 6 - i * 6 / 10, 1, 1, w)
                }
                bar(4, 0, 3, 7, w);
                bar(0, 2, 11, 3, w);
                bar(5, 0, 1, 7, r);
                bar(0, 3, 11, 1, r);
                bar(14, 4, 7, 7, 0x078446);
                bar(17, 5, 1, 5, w);
                bar(14, 11, 7, 1, 0xfac23a)
            } else {
                for i in 0..24 {
                    let d = i * 14 / 23;
                    for j in [d, 14 - d] {
                        bar(
                            i,
                            (j - 1).max(0),
                            1,
                            if j == 0 || j == 14 { 2 } else { 3 },
                            w,
                        );
                        bar(i, j, 1, 1, r)
                    }
                }
                bar(9, 0, 6, 15, w);
                bar(0, 5, 24, 5, w);
                bar(10, 0, 4, 15, r);
                bar(0, 6, 24, 3, r)
            }
        }
        "CN" => {
            bar(0, 0, 24, 15, 0xde2910);
            let gold = 0xffde00;
            bar(2, 4, 5, 1, gold);
            bar(4, 2, 1, 5, gold);
            for (a, b) in [(8, 1), (10, 3), (10, 6), (8, 8)] {
                bar(a, b, 1, 1, gold)
            }
        }
        "TR" => {
            let red = 0xe4172e;
            bar(0, 0, 24, 15, red);
            raw_rect(dc, x + 4, y + 3, 9, 9, w, 9);
            raw_rect(dc, x + 6, y + 4, 8, 7, red, 7);
            bar(14, 7, 4, 1, w);
            bar(15, 6, 1, 3, w)
        }
        "BY" => {
            bar(0, 0, 24, 10, 0xd22941);
            bar(0, 10, 24, 5, 0x138443);
            bar(0, 0, 3, 15, w);
            for j in 0..15 {
                bar(if j % 2 == 0 { 1 } else { 0 }, j, 1, 1, r)
            }
        }
        "TJ" => {
            horiz(r, w, 0x198840);
            bar(9, 8, 6, 1, 0xf4ab11);
            for i in [9, 11, 14] {
                bar(i, 6, 1, 2, 0xf4ab11)
            }
        }
        "AL" => {
            bar(0, 0, 24, 15, 0xe72123);
            for (j, bits) in [
                0x198u32, 0x084, 0x3bd, 0x1fe, 0x3ff, 0x1fe, 0x0fc, 0x132, 0x078, 0x030,
            ]
            .iter()
            .enumerate()
            {
                for i in 0..10 {
                    if bits & (1 << i) != 0 {
                        bar(i + 7, 2 + j as i32, 1, 1, 0x16161a)
                    }
                }
            }
        }
        "CY" => {
            bar(0, 0, 24, 15, w);
            bar(7, 6, 10, 3, 0xd28125);
            bar(14, 5, 5, 1, 0xd28125);
            bar(8, 10, 8, 1, 0x427938)
        }
        "AQ" => {
            bar(0, 0, 24, 15, 0x298ede);
            bar(8, 3, 7, 8, w);
            bar(6, 5, 11, 4, w);
            bar(4, 3, 2, 3, w);
            bar(14, 8, 4, 2, w)
        }
        "JP" => {
            bar(0, 0, 24, 15, w);
            raw_rect(dc, x + 8, y + 3, 9, 9, r, 9)
        }
        _ => {
            rect(dc, x, y - 2, 24, 19, 0x293443, 6);
            let s = country;
            text(
                dc,
                x,
                y - 2,
                x + 24,
                12,
                SOFT,
                true,
                DT_CENTER,
                if s.is_empty() { "•" } else { &s },
            );
        }
    }
}
#[expect(
    clippy::too_many_arguments,
    reason = "GDI drawing primitives take explicit bounds and style"
)]
pub(super) unsafe fn text(
    dc: HDC,
    x: i32,
    y: i32,
    right: i32,
    size: i32,
    color: u32,
    bold: bool,
    align: u32,
    t: &str,
) {
    let translated = crate::i18n::tr(t);
    let t = translated.as_ref();
    let color = crate::theme::ink(color);
    // The popup repaints while hovering and animating. Reuse its six UI fonts.
    let size = match size {
        ..=13 => 13,
        14..=16 => {
            if bold {
                15
            } else {
                14
            }
        }
        _ => 20,
    };
    // Rasterize directly at output size. Other dialogs may use this helper
    // on an ordinary MM_TEXT DC, so only transform our mapped popup.
    if GetMapMode(dc) == MM_ANISOTROPIC {
        let saved = SaveDC(dc);
        if saved != 0 {
            SetMapMode(dc, MM_TEXT);
            let drawn =
                crate::typeface::draw(dc, px(x), px(y), px(right), px(size), color, bold, align, t);
            RestoreDC(dc, saved);
            if drawn {
                return;
            }
        }
    } else if crate::typeface::draw(dc, x, y, right, size, color, bold, align, t) {
        return;
    }
    let font = crate::typeface::gdi_font(size, bold, ANTIALIASED_QUALITY as _);
    let old = SelectObject(dc, font);
    SetTextColor(dc, rgb(color));
    let mut r = RECT {
        left: x,
        top: y,
        right,
        bottom: y + if align & DT_WORDBREAK != 0 {
            40
        } else {
            size + 14
        },
    };
    DrawTextW(
        dc,
        w(t).as_mut_ptr(),
        -1,
        &mut r,
        DT_NOPREFIX
            | (if align & DT_WORDBREAK != 0 {
                0
            } else {
                DT_SINGLELINE
            })
            | DT_END_ELLIPSIS
            | align,
    );
    SelectObject(dc, old);
}

#[test]
fn flag_code_uses_first_two_regional_indicators() {
    assert_eq!(code("🇫🇷 France 🇩🇪"), "FR");
    assert_eq!(code("Nord 🇸🇪 2"), "SE");
    assert_eq!(code("Tokyo"), "");
}
