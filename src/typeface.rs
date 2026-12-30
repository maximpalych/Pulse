//! Grayscale antialiasing without display-specific subpixel colours.
use super::*;
use std::cell::RefCell;
use windows_sys::Win32::Graphics::GdiPlus::*;
thread_local! {static FONTS:RefCell<HashMap<(i32,bool),*mut GpFont>>=RefCell::new(HashMap::new());}
// Controls borrow these handles for the life of the UI thread.
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct FontKey {
    size: i32,
    bold: bool,
    quality: u32,
}
pub(super) unsafe fn gdi_font(size: i32, bold: bool, quality: u32) -> HFONT {
    thread_local! {static CACHE: RefCell<HashMap<FontKey,HFONT>>=RefCell::new(HashMap::new());}
    CACHE.with_borrow_mut(|cache| {
        let key = FontKey {
            size,
            bold,
            quality,
        };
        if let Some(handle) = cache.get(&key) {
            return *handle;
        }
        let handle = CreateFontW(
            -size,
            0,
            0,
            0,
            if bold { 600 } else { 400 },
            0,
            0,
            0,
            1,
            0,
            0,
            quality,
            0,
            w("Segoe UI").as_ptr(),
        );
        if !handle.is_null() {
            cache.insert(key, handle);
        }
        handle
    })
}
unsafe fn font(size: i32, bold: bool) -> *mut GpFont {
    FONTS.with_borrow_mut(|fonts| {
        *fonts.entry((size, bold)).or_insert_with(|| {
            let mut lf: LOGFONTW = zeroed();
            lf.lfHeight = -size;
            lf.lfWeight = if bold { 600 } else { 400 };
            let face = w(if bold {
                "Segoe UI Semibold"
            } else {
                "Segoe UI"
            });
            lf.lfFaceName[..face.len()].copy_from_slice(&face);
            let mut f = null_mut();
            let dc = GetDC(null_mut());
            if dc.is_null() {
                return null_mut();
            }
            let status = GdipCreateFontFromLogfontW(dc, &lf, &mut f);
            ReleaseDC(null_mut(), dc);
            if status == 0 {
                f
            } else {
                null_mut()
            }
        })
    })
}
// Rasterize at 3x, then average the coverage of each 3x3 block.
// The smaller premultiplied image fits in the same top-down surface.
const SCALE: i32 = 3;
const STRIDE: usize = 640 * SCALE as usize;
const ROWS: usize = 64 * SCALE as usize;
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    pixels: *mut u32,
}
impl Surface {
    unsafe fn new() -> Option<Self> {
        let mut info: BITMAPINFO = zeroed();
        let h = &mut info.bmiHeader;
        h.biSize = size_of::<BITMAPINFOHEADER>() as _;
        h.biWidth = STRIDE as i32;
        h.biHeight = -(ROWS as i32);
        h.biPlanes = 1;
        h.biBitCount = 32;
        let mut ptr = null_mut();
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
        if bitmap.is_null() || ptr.is_null() {
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bitmap);
        if old.is_null() {
            DeleteObject(bitmap);
            DeleteDC(dc);
            return None;
        }
        Some(Self {
            dc,
            bitmap,
            old,
            pixels: ptr.cast(),
        })
    }
    unsafe fn blend(&self, dest: HDC, x: i32, y: i32, width: i32, height: i32, color: u32) -> bool {
        // The UI thread owns this DIB. Flush queued drawing before borrowing
        // pixels exclusively. draw() limits the source to STRIDE x ROWS.
        if GdiFlush() == 0 {
            return false;
        }
        let pixels = std::slice::from_raw_parts_mut(self.pixels, STRIDE * ROWS);
        for row in 0..height as usize {
            for col in 0..width as usize {
                let mut sum = 0;
                for dy in 0..3 {
                    let i = (row * 3 + dy) * STRIDE + col * 3;
                    sum += (pixels[i] & 255) + (pixels[i + 1] & 255) + (pixels[i + 2] & 255);
                }
                let a = (sum + 4) / 9;
                // Lift midtones slightly on dark panels without widening stems.
                let a = a + a * (255 - a) / 440;
                let channel = |shift: u32| (((color >> shift) & 255) * a + 127) / 255;
                pixels[row * STRIDE + col] =
                    a << 24 | channel(16) << 16 | channel(8) << 8 | channel(0);
            }
        }
        AlphaBlend(
            dest,
            x,
            y,
            width,
            height,
            self.dc,
            0,
            0,
            width,
            height,
            BLENDFUNCTION {
                BlendOp: 0,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: 1,
            },
        ) != 0
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
thread_local! { static SURFACE: Option<Surface> = unsafe { Surface::new() }; }
#[expect(
    clippy::too_many_arguments,
    reason = "GDI drawing primitives take explicit bounds and style"
)]
pub unsafe fn draw(
    dc: HDC,
    x: i32,
    y: i32,
    right: i32,
    size: i32,
    color: u32,
    bold: bool,
    align: u32,
    value: &str,
) -> bool {
    static GDIPLUS_HANDLE: OnceLock<usize> = OnceLock::new();
    if *GDIPLUS_HANDLE.get_or_init(|| {
        let mut token = 0;
        let mut opts: GdiplusStartupInput = zeroed();
        opts.GdiplusVersion = 1;
        opts.SuppressExternalCodecs = 1;
        GdiplusStartup(&mut token, &opts, null_mut());
        token
    }) == 0
    {
        return false;
    }
    let width = right - x;
    let height = if align & DT_WORDBREAK != 0 {
        40
    } else {
        size + 8
    };
    if !(1..=640).contains(&width) || !(1..=64).contains(&height) {
        return false;
    }
    SURFACE.with(|surface| {
        let Some(surface) = surface else {
            return false;
        };
        let f = font(size * SCALE + i32::from(size <= 14 && !bold), bold);
        if f.is_null() {
            return false;
        }
        let mut g = null_mut();
        let mut brush = null_mut();
        let mut fmt = null_mut();
        if PatBlt(surface.dc, 0, 0, width * SCALE, height * SCALE, BLACKNESS) == 0 {
            return false;
        }
        if GdipCreateFromHDC(surface.dc, &mut g) != 0 {
            return false;
        }
        GdipSetTextRenderingHint(g, TextRenderingHintAntiAlias);
        let mut drawn = false;
        if GdipCreateSolidFill(0xffffffff, &mut brush) == 0 {
            if GdipStringFormatGetGenericTypographic(&mut fmt) == 0 {
                GdipSetStringFormatFlags(
                    fmt,
                    if align & DT_WORDBREAK != 0 {
                        0
                    } else {
                        StringFormatFlagsNoWrap
                    },
                );
                GdipSetStringFormatAlign(
                    fmt,
                    if align & DT_CENTER != 0 {
                        StringAlignmentCenter
                    } else if align & DT_RIGHT != 0 {
                        StringAlignmentFar
                    } else {
                        StringAlignmentNear
                    },
                );
                GdipSetStringFormatTrimming(fmt, StringTrimmingEllipsisCharacter);
                let area = RectF {
                    X: 0.,
                    Y: 0.,
                    Width: (width * SCALE) as f32,
                    Height: (height * SCALE) as f32,
                };
                drawn = GdipDrawString(g, w(value).as_ptr(), -1, f, &area, fmt, brush.cast()) == 0;
                GdipDeleteStringFormat(fmt);
            }
            GdipDeleteBrush(brush.cast());
        }
        GdipDeleteGraphics(g);
        drawn && surface.blend(dc, x, y, width, height, color)
    })
}
