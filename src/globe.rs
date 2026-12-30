use super::*;
use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
const OCEAN: u32 = 0x11151e;
const GOLD: u32 = 0xffc15d;
const RED: u32 = 0xff796b;
const GREEN: u32 = 0x56f59d;
const TOP: i32 = 106;
const SIDE: i32 = 444;
const ORIGIN: &str = "GB";
// Natural Earth 1:50m physical land. Equirectangular 8 px/degree, MSB first.
const LAND: &[u8; 518400] = include_bytes!("earth.bin");
#[derive(Clone, Copy)]
struct Place {
    lat: f32,
    lon: f32,
    city: &'static str,
}
fn parse_place(line: &'static str) -> Option<(&'static str, Place)> {
    let mut fields = line.split_whitespace();
    let key = fields.next()?;
    let city = fields.next()?;
    let lat: f32 = fields.next()?.parse().ok()?;
    let lon: f32 = fields.next()?.parse().ok()?;
    if fields.next().is_some() || !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon)
    {
        return None;
    }
    Some((
        key,
        Place {
            lat: lat.to_radians(),
            lon: lon.to_radians(),
            city,
        },
    ))
}

fn places() -> &'static HashMap<&'static str, Place> {
    static MAP: OnceLock<HashMap<&str, Place>> = OnceLock::new();
    MAP.get_or_init(|| {
        include_str!("places.txt")
            .lines()
            .filter_map(parse_place)
            .collect()
    })
}

#[test]
fn globe_assets_are_complete() {
    assert_eq!(places().len(), include_str!("places.txt").lines().count());
    assert!(places().contains_key(ORIGIN));
    assert!(parse_place("US city NaN 12").is_none());
    assert!(parse_place("US city 32").is_none());
    assert!(parse_place("US city 42 -200").is_none());
}
#[derive(Clone, Copy)]
struct View {
    lon: f32,
    lat: f32,
    r: f32,
}
impl Default for View {
    fn default() -> Self {
        Self {
            lon: 0.36,
            lat: 0.66,
            r: 192.,
        }
    }
}
struct Camera {
    view: View,
    cx: f32,
    cy: f32,
    s: f32,
    c: f32,
}
impl Camera {
    fn new(view: View, big: bool) -> Self {
        let (s, c) = view.lat.sin_cos();
        Self {
            view,
            cx: if big { 222. } else { 382. },
            cy: if big { 222. } else { 44. },
            s,
            c,
        }
    }
    fn project(&self, p: Place) -> (f32, f32, f32) {
        let (u, v) = p.lat.sin_cos();
        let (a, b) = (p.lon - self.view.lon).sin_cos();
        let x = v * a;
        let y = self.s * v * b - self.c * u;
        (
            self.cx + self.view.r * (0.91 * x + 0.415 * y),
            self.cy + self.view.r * (0.91 * y - 0.415 * x),
            self.c * v * b + self.s * u,
        )
    }
    fn surface(&self, img: &mut Image, big: bool) {
        let r = self.view.r;
        let (bg, glow, orbit) = if crate::theme::light() {
            (if big { 0xf6f8fc } else { 0xe9f3fa }, 0xc3eae2, 0x08776c)
        } else {
            (if big { OCEAN } else { 0x151c29 }, 0x114943, 0x7affda)
        };
        for (i, pixel) in img.data.iter_mut().enumerate() {
            let x = (i as i32 % img.width + img.start) as f32 - self.cx;
            let y = (i as i32 / img.width) as f32 - self.cy;
            let u = (0.91 * x - 0.415 * y) / r;
            let v = (0.415 * x + 0.91 * y) / r;
            let d2 = u * u + v * v;
            let mut color = mix(bg, glow, (-d2 * if big { 1.8 } else { 0.375 }).exp());
            if d2 < 1. {
                let z = (1. - d2).sqrt();
                let lat = (self.s * z - self.c * v).clamp(-1., 1.).asin();
                let lon = self.view.lon + u.atan2(self.c * z + self.s * v);
                let ix = ((lon / TAU + 0.5) * 2880.).floor() as i32;
                let iy = (((0.5 - lat / PI) * 1440.) as usize).min(1439);
                let idx = iy * 2880 + ix.rem_euclid(2880) as usize;
                let land = LAND[idx / 8] & (128 >> (idx % 8)) != 0;
                let light = (z - v - u * 0.4) / 2.21;
                color = if land {
                    mix(0x1d5254, 0x47ab91, light)
                } else {
                    mix(0x122836, 0x218378, light * 0.74)
                };
                let grid = (lat * 12.)
                    .sin()
                    .abs()
                    .min((lon * 12.).sin().abs() * lat.cos())
                    * r
                    / 12.;
                color = mix(color, 0x71ead4, (1. - grid) * if big { 0.27 } else { 0.34 });
                color = mix(color, 0x79fce1, 1. - (1. - d2) * r * 0.36);
            }
            if v > 0. || d2 > 1. {
                let ring = ((u * u + v * v * 9.61).sqrt() - 4. / 3.).abs() * r;
                color = mix(color, orbit, (1.6 - ring) * 0.63);
            }
            *pixel = if big { color } else { mix(bg, color, 0.72) };
        }
    }
}
#[derive(Clone)]
struct Image {
    start: i32,
    width: i32,
    height: i32,
    data: Vec<u32>,
}
impl Image {
    fn new(start: i32, height: i32) -> Self {
        Self {
            start,
            width: WIDTH - start,
            height,
            data: vec![0; ((WIDTH - start) * height) as usize],
        }
    }
    fn dot(&mut self, x: f32, y: f32, r: f32, col: u32, alpha: f32) {
        let x = x - self.start as f32;
        for j in ((y - r).floor() as i32).max(0)..=((y + r).ceil() as i32).min(self.height - 1) {
            for i in ((x - r).floor() as i32).max(0)..=((x + r).ceil() as i32).min(self.width - 1) {
                let t = (r + 0.5 - (x - i as f32).hypot(y - j as f32)).clamp(0., 1.);
                let p = &mut self.data[(j * self.width + i) as usize];
                *p = mix(*p, col, t * alpha);
            }
        }
    }
    unsafe fn blit(&self, dc: HDC, y: i32) {
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as _,
            biWidth: self.width,
            biHeight: -self.height,
            biPlanes: 1,
            biBitCount: 32,
            ..zeroed()
        };
        StretchDIBits(
            dc,
            self.start,
            y,
            self.width,
            self.height,
            0,
            0,
            self.width,
            self.height,
            self.data.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}
struct Node {
    place: Place,
    name: String,
    ms: u64,
    failed: bool,
    active: bool,
}
impl Node {
    fn color(&self) -> u32 {
        match self.ms {
            0 if self.failed => RED,
            0 => SOFT,
            1..=350 => GREEN,
            _ => GOLD,
        }
    }
    fn status(&self) -> String {
        if self.failed {
            "Сбой".into()
        } else {
            delay(self.ms)
        }
    }
}
fn nodes() -> Vec<Node> {
    let s = state();
    let mut list: Vec<_> = s
        .rows
        .iter()
        .filter_map(|(ms, n)| {
            let place = *places().get(code(n).as_str())?;
            Some(Node {
                place,
                name: clean(n).split(" (").next()?.trim().into(),
                ms: *ms,
                failed: s.https_failed.contains(n),
                active: s.enabled && *n == s.now && !router::direct(),
            })
        })
        .collect();
    list.sort_by(|a, b| b.active.cmp(&a.active).then(a.name.cmp(&b.name)));
    list
}
fn traffic() -> [f32; 2] {
    router::HISTORY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .back()
        .map(|p| p.speeds[0].map(|v| v.unwrap_or_default() as f32))
        .unwrap_or_default()
}
fn flow(rate: f32) -> (usize, f32) {
    if rate <= 0. {
        return (0, 0.);
    }
    let level = (rate.ln_1p() / 6.91).min(1.);
    (1 + (level * 7.).round() as usize, 0.24 + level * 1.6)
}
#[derive(Default)]
struct Ui {
    open: bool,
    view: View,
    drag: Option<(i32, i32)>,
    mouse: (i32, i32),
    cache: Option<Image>,
    phase: [f32; 2],
    last: Option<Instant>,
    offset: usize,
}
thread_local! {static UI:RefCell<Ui>=RefCell::new(Ui::default());}
pub fn open() -> bool {
    UI.with_borrow(|u| u.open)
}
fn animate(speed: [f32; 2]) -> [f32; 2] {
    UI.with_borrow_mut(|u| {
        let now = Instant::now();
        let dt = u
            .last
            .replace(now)
            .map_or(0., |t| now.duration_since(t).as_secs_f32().min(0.15));
        if globe_enabled() {
            for (p, v) in u.phase.iter_mut().zip(speed) {
                *p = (*p + dt * flow(v).1).fract();
            }
        }
        u.phase
    })
}
fn overlay(
    img: &mut Image,
    cam: &Camera,
    list: &[Node],
    big: bool,
    speed: [f32; 2],
    phase: [f32; 2],
) {
    let (x, y, z) = cam.project(places()[ORIGIN]);
    let r = if big { 3.6 } else { 1.35 };
    let target = list.iter().find(|n| n.active);
    // A projected quadratic arc with endpoints fixed to the rotating surface.
    if let Some(node) = target.filter(|_| config::get().demo() && z >= 0.) {
        let (a, b, c) = cam.project(node.place);
        let length = (x - a).hypot(y - b);
        if c >= 0. && length > 0.5 {
            let bend = (length * 0.64).clamp(r * 3.5, cam.view.r * 0.44);
            let point = |t: f32| {
                let h = 4. * t * (1. - t) * bend * if a < x { -1. } else { 1. };
                (
                    x + (a - x) * t + (b - y) / length * h,
                    y + (b - y) * t + (x - a) / length * h,
                )
            };
            let steps = ((length + bend * 2.) * 1.5) as usize;
            for i in 0..=steps {
                let (px, py) = point(i as f32 / steps as f32);
                img.dot(px, py, if big { 0.8 } else { 0.55 }, 0x9beaff, 0.61);
            }
            if node.ms > 0 && alerts::wan() != alerts::DOWN {
                for j in 0..2 {
                    let count = flow(speed[j]).0;
                    for k in 0..count {
                        let t = (phase[j] + k as f32 / count as f32).fract();
                        for l in (0..5).rev() {
                            let u = t - l as f32 * 0.018;
                            if u < 0. {
                                continue;
                            }
                            let (px, py) = point(if j == 0 { 1. - u } else { u });
                            img.dot(
                                px,
                                py,
                                r * 0.76,
                                if j == 0 { 0xffffff } else { 0x73c1ff },
                                1. - l as f32 * 0.19,
                            );
                        }
                    }
                }
            }
        }
    }
    for (i, node) in list.iter().enumerate().rev() {
        let (a, b, c) = cam.project(node.place);
        if c < 0. {
            continue;
        }
        // Shared capital: retain a coloured outer band for the second probe.
        if list[..i].iter().any(|n| n.place.city == node.place.city) {
            img.dot(a, b, r * 2.7, OCEAN, 1.);
            img.dot(a, b, r * 2.45, node.color(), 1.);
            continue;
        }
        if node.active {
            img.dot(a, b, r * 2., TEXT, 1.);
        }
        img.dot(a, b, r + 0.95, 0x0b2637, 1.);
        img.dot(a, b, r, node.color(), 1.);
    }
    if config::get().demo() && z >= 0. {
        img.dot(x, y, r + 1., OCEAN, 1.);
        img.dot(x, y, r, BLUE, 1.);
    }
}
pub fn banner(start: i32, phase: f32) -> Vec<u32> {
    let mut img = Image::new(start, BANNER_H);
    let cam = Camera::new(
        View {
            lon: 0.38 - phase,
            lat: 0.61,
            r: 75. / 1.52,
        },
        false,
    );
    cam.surface(&mut img, false);
    let speed = traffic();
    overlay(&mut img, &cam, &nodes(), false, speed, animate(speed));
    img.data
}

fn route_view() -> View {
    let mut v = View::default();
    if let Some(target) = nodes().iter().find(|n| n.active) {
        let p = target.place;
        if !config::get().demo() {
            v.lon = p.lon;
            v.lat = p.lat;
            return v;
        }
        let origin = places()[ORIGIN];
        if Camera::new(v, true).project(p).2 < 0.35 {
            let delta = (p.lon - origin.lon + PI).rem_euclid(TAU) - PI;
            v.lon = origin.lon + delta / 2.;
            v.lat = (origin.lat + p.lat) / 2.;
        }
    }
    v
}
fn focus(u: &mut Ui, node: Option<&Node>) {
    u.view = route_view();
    if let Some(n) = node {
        u.view.lon = n.place.lon;
        u.view.lat = n.place.lat;
    }
    u.cache = None;
}
pub fn hit(x: i32, y: i32) -> bool {
    !router::direct() && x >= GLOBE_LEFT && (33..96).contains(&y)
}
pub unsafe fn enter(h: HWND) {
    pointer::reset(h);
    SCROLL.store(0, Relaxed);
    UI.with_borrow_mut(|u| {
        *u = Ui {
            open: true,
            view: route_view(),
            ..Default::default()
        };
    });
    start_globe(h);
    InvalidateRect(h, null(), 0);
}
pub unsafe fn leave(h: HWND) {
    SCROLL.store(0, Relaxed);
    let captured = UI.with_borrow_mut(|u| {
        u.open = false;
        u.cache = None;
        u.drag.take().is_some()
    });
    if captured {
        ReleaseCapture();
    }
    start_globe(h);
    InvalidateRect(h, null(), 0);
}
const ROW: i32 = 29;
const LIST: i32 = 697;
fn capacity() -> usize {
    ((HEIGHT - LIST - 10) / ROW).max(0) as usize
}
pub unsafe fn input(h: HWND, msg: u32, wp: usize, lp: isize) -> Option<isize> {
    if !open() {
        return None;
    }
    let (x, y) = panel_point(lp);
    match msg {
        WM_KEYDOWN if wp == 27 => leave(h),
        WM_LBUTTONDOWN => {
            if y < 54 && x > 330 {
                leave(h);
                return Some(0);
            }
            if (TOP..TOP + SIDE).contains(&y) {
                SetCapture(h);
            }
            UI.with_borrow_mut(|u| {
                if (TOP..TOP + SIDE).contains(&y) {
                    u.drag = Some((x, y));
                } else if y >= LIST {
                    let idx = u.offset + ((y - LIST) / ROW) as usize;
                    if let Some(n) = nodes().get(idx) {
                        focus(u, Some(n));
                    }
                } else if (54..TOP).contains(&y) {
                    focus(u, None)
                }
            });
        }
        WM_MOUSEMOVE => UI.with_borrow_mut(|u| {
            u.mouse = (x, y);
            if let Some((a, b)) = u.drag {
                let dx = (x - a) as f32 / u.view.r;
                let dy = (y - b) as f32 / u.view.r;
                u.view.lon = (u.view.lon - (0.91 * dx - 0.415 * dy) / u.view.lat.cos().max(0.35))
                    .rem_euclid(TAU);
                u.view.lat = (u.view.lat + 0.415 * dx + 0.91 * dy).clamp(-PI / 2., PI / 2.);
                u.drag = Some((x, y));
                u.cache = None;
            }
        }),
        WM_CAPTURECHANGED | WM_LBUTTONUP => {
            let was = UI.with_borrow_mut(|u| u.drag.take().is_some());
            if was && msg == WM_LBUTTONUP {
                ReleaseCapture();
            }
        }
        WM_MOUSEWHEEL => {
            let mut p = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            ScreenToClient(h, &mut p);
            let (_, row) = panel_coords(p.x, p.y);
            let up = (wp >> 16) as i16 > 0;
            let limit = LIMIT.load(Relaxed);
            let scroll = SCROLL.load(Relaxed);
            // At high zoom even the list heading may be below the fold.
            // Keep the bottom edge scrollable, and zoom over the globe.
            let over_map = (TOP..TOP + SIDE).contains(&row)
                && row - (scroll as i32) < HEIGHT - limit as i32 - 40;
            UI.with_borrow_mut(|u| {
                if !over_map
                    && ((!up && scroll < limit)
                        || (up && scroll > 0 && (row < LIST || u.offset == 0)))
                {
                    scroll_by(if up { -96 } else { 96 });
                } else if row >= LIST {
                    let max = nodes().len().saturating_sub(capacity());
                    u.offset = if up {
                        u.offset.saturating_sub(3)
                    } else {
                        (u.offset + 3).min(max)
                    };
                } else {
                    u.view.r = (u.view.r * if up { 1.25 } else { 0.8 }).clamp(170., 720.);
                    u.cache = None;
                }
            })
        }
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(
                null_mut(),
                if UI.with_borrow(|u| u.drag.is_some()) {
                    IDC_SIZEALL
                } else {
                    IDC_HAND
                },
            ));
            return Some(1);
        }
        WM_MOUSELEAVE => UI.with_borrow_mut(|u| u.mouse = (-1, -1)),
        _ => return None,
    }
    InvalidateRect(h, null(), 0);
    Some(0)
}
pub unsafe fn draw(dc: HDC) {
    let list = nodes();
    let speed = traffic();
    let phase = animate(speed);
    let current = list.iter().find(|n| n.active);
    let left = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, 0, t);
    let right = |x, y, end, size, col, b, t: &str| text(dc, x, y, end, size, col, b, DT_RIGHT, t);
    let (cam, mut img, mouse, offset) = UI.with_borrow_mut(|u| {
        let cam = Camera::new(u.view, true);
        let img = u
            .cache
            .get_or_insert_with(|| {
                let mut img = Image::new(0, SIDE);
                cam.surface(&mut img, true);
                img
            })
            .clone();
        u.offset = u.offset.min(list.len().saturating_sub(capacity()));
        (cam, img, u.mouse, u.offset)
    });
    overlay(&mut img, &cam, &list, true, speed, phase);
    img.blit(dc, TOP);
    left(
        17,
        12,
        302,
        16,
        TEXT,
        true,
        if config::get().demo() {
            "Pulse   ·   Карта VPN   ·   ДЕМО"
        } else {
            "Pulse   ·   Карта узлов"
        },
    );
    right(325, 13, 426, 14, BLUE, false, "Назад   ×");
    rect(dc, 14, 49, 416, 53, 0x1b2431, 12);
    let demo = config::get().demo();
    let caption = current
        .map(|n| {
            if !demo {
                return n.name.clone();
            }
            format!(
                "{}   →   {}",
                places()[ORIGIN].city,
                n.place.city.replace('_', " ")
            )
        })
        .unwrap_or_else(|| "Нет метки активного сервера".into());
    left(25, 51, 324, 17, TEXT, true, &caption);
    right(
        326,
        55,
        416,
        15,
        current.map_or(SOFT, Node::color),
        true,
        &current.map(Node::status).unwrap_or_default(),
    );
    left(
        25,
        78,
        265,
        13,
        SOFT,
        false,
        &if demo {
            format!("WAN    ↓ {:.2}    ↑ {:.2}  Мбит/с", speed[0], speed[1])
        } else {
            format!("Метки на карте   ·   {}", list.len())
        },
    );
    right(270, 78, 416, 13, BLUE, false, "Сбросить вид");
    let nearest = list
        .iter()
        .filter_map(|n| {
            let (x, y, z) = cam.project(n.place);
            let d = (x - mouse.0 as f32).hypot(y + TOP as f32 - mouse.1 as f32);
            (z >= 0. && d < 13. && (TOP..TOP + SIDE).contains(&mouse.1)).then_some((d, n))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, n)| n);
    if let Some(n) = nearest {
        let (x, y, _) = cam.project(n.place);
        let x = (x as i32 - 102).clamp(8, 232);
        let y = y as i32 + TOP;
        let y = if y < 200 { y + 14 } else { y - 90 };
        let same: Vec<_> = list
            .iter()
            .filter(|a| a.place.city == n.place.city)
            .collect();
        rect(dc, x, y, 204, 32 + same.len() as i32 * 20, 0x101822, 10);
        left(
            x + 10,
            y + 5,
            x + 195,
            14,
            TEXT,
            true,
            &n.place.city.replace('_', " "),
        );
        for (i, s) in same.iter().enumerate() {
            let yy = y + 26 + i as i32 * 20;
            left(x + 10, yy, x + 123, 13, SOFT, false, &s.name);
            right(x + 123, yy, x + 194, 13, s.color(), true, &s.status());
        }
    } else {
        left(
            18,
            530,
            430,
            12,
            SOFT,
            false,
            "Метки условны   ·   Вращайте мышью   ·   Масштаб колесом",
        );
    }
    left(
        17,
        558,
        430,
        14,
        TEXT,
        true,
        if demo {
            "Последний замер HTTPS"
        } else {
            "Задержка по данным Mihomo"
        },
    );
    for (x, color, title) in [
        (18, GREEN, "≤ 350 мс"),
        (124, GOLD, "> 350 мс"),
        (229, RED, "Сбой"),
        (314, SOFT, "Нет замера"),
    ] {
        rect(dc, x, 590, 8, 8, color, 8);
        left(x + 14, 584, x + 110, 13, SOFT, false, title);
    }
    left(
        17,
        610,
        432,
        13,
        SOFT,
        false,
        "Точки по столицам. Антарктида — Южный полюс.",
    );
    left(
        17,
        631,
        432,
        13,
        SOFT,
        false,
        if demo {
            "Пакеты показывают общую нагрузку WAN."
        } else {
            "Показаны только узлы с распознанным флагом."
        },
    );
    rect(dc, 16, 658, 412, 1, 0x293342, 0);
    left(
        17,
        669,
        305,
        14,
        TEXT,
        true,
        "Серверы   ·   Выберите для фокуса",
    );
    let count = capacity().min(list.len());
    right(
        309,
        670,
        427,
        13,
        SOFT,
        false,
        &format!(
            "{}–{} из {}",
            (offset + 1).min(list.len()),
            offset + count,
            list.len()
        ),
    );
    for (i, n) in list.iter().skip(offset).take(count).enumerate() {
        let y = LIST + i as i32 * ROW;
        if (y..y + ROW).contains(&mouse.1) || n.active {
            rect(dc, 10, y, 424, ROW - 1, 0x203547, 8);
        }
        rect(dc, 19, y + 10, 8, 8, n.color(), 8);
        left(36, y + 4, 200, 14, TEXT, n.active, &n.name);
        left(
            204,
            y + 4,
            344,
            14,
            SOFT,
            false,
            &n.place.city.replace('_', " "),
        );
        right(345, y + 4, 425, 14, n.color(), true, &n.status());
    }
}
#[test]
fn globe_coordinates_and_flow() {
    let cam = Camera::new(View::default(), true);
    assert!(cam.project(places()[ORIGIN]).2 > 0.);
    assert!(cam.project(places()["DE"]).2 > 0.);
    assert!(cam.project(places()["AQ"]).2 < 0.);
    assert_eq!(flow(0.), (0, 0.));
    assert!(flow(100.).0 > flow(1.).0 && flow(100.).1 > flow(1.).1);
    assert_eq!(places()[code("🇺🇸 США 2").as_str()].city, "Вашингтон");
}

#[test]
fn latency_colors() {
    let mut n = Node {
        place: places()["US"],
        name: String::new(),
        ms: 350,
        failed: false,
        active: true,
    };
    assert_eq!(n.color(), GREEN);
    n.ms = 351;
    assert_eq!(n.color(), GOLD);
    n.ms = 0;
    assert_eq!(n.color(), SOFT);
    n.failed = true;
    assert_eq!(n.color(), RED);
}
