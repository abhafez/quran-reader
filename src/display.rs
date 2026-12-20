//! The reading window on the second screen: the current aya, its spoken word in gold.

use crate::text::{Riwaya, Surah};
use gtk4::{cairo, gdk, glib, pango, prelude::*};
use std::{cell::RefCell, rc::Rc};

const BACKGROUND: (f64, f64, f64) = (0.043, 0.059, 0.078);
type Rgb = (u16, u16, u16);
const SPEAKING: Rgb = (0xffff, 0xc400, 0x3d00);
const SPOKEN: Rgb = (0xf300, 0xf000, 0xe800);
const UPCOMING: Rgb = (0x8000, 0x8800, 0x9400);
const FAINT: Rgb = (0x4c00, 0x5500, 0x6200);

/// What to draw.
pub struct Page {
    pub title: String,
    pub riwaya: Riwaya,
    pub surah: Rc<Surah>,
    pub aya: usize,
    /// Word being recited, counted within the aya.
    pub word: Option<usize>,
    pub note: String,
}

pub struct Display {
    pub window: gtk4::Window,
    area: gtk4::DrawingArea,
    page: Rc<RefCell<Option<Page>>>,
}

impl Display {
    pub fn new() -> Self {
        let page: Rc<RefCell<Option<Page>>> = Rc::default();
        let area = gtk4::DrawingArea::new();
        let fitted = RefCell::new(None);
        area.set_draw_func(glib::clone!(
            #[strong]
            page,
            move |area, cr, w, h| {
                cr.set_source_rgb(BACKGROUND.0, BACKGROUND.1, BACKGROUND.2);
                let _ = cr.paint();
                if let Some(page) = &*page.borrow() {
                    draw(area, cr, page, w, h, &mut fitted.borrow_mut());
                }
            }
        ));
        let window =
            gtk4::Window::builder().title("Quran").child(&area).default_width(1280).default_height(800).build();
        window.set_hide_on_close(true);
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak]
            window,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                if key == gdk::Key::Escape {
                    window.set_visible(false);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }
        ));
        window.add_controller(keys);
        Self { window, area, page }
    }

    /// Fill `monitor`, or open as a normal window when there is only one screen.
    pub fn show_on(&self, monitor: Option<&gdk::Monitor>) {
        match monitor {
            Some(m) => self.window.fullscreen_on_monitor(m),
            None => self.window.unfullscreen(),
        }
        self.window.set_visible(true);
    }

    pub fn set_page(&self, page: Page) {
        self.page.replace(Some(page));
        self.area.queue_draw();
    }
}

fn arabic_digits(n: usize) -> String {
    n.to_string().bytes().map(|b| char::from_u32(0x0660 + (b - b'0') as u32).unwrap()).collect()
}

/// The aya as one line of text, with each word's byte range.
fn compose(surah: &Surah, aya: usize) -> (String, Vec<(u32, u32)>) {
    let aya = &surah.ayat[aya];
    let mut text = String::new();
    let ranges = aya
        .words
        .iter()
        .map(|w| {
            let start = text.len() as u32;
            text.push_str(w);
            let end = text.len() as u32;
            text.push(' ');
            (start, end)
        })
        .collect();
    if aya.number > 0 {
        // The mushaf fonts draw digits inside the end-of-aya ornament.
        text.push('\u{00A0}');
        text.push_str(&arabic_digits(aya.number));
    }
    (text, ranges)
}

fn layout(area: &gtk4::DrawingArea, font: &str, size: f64, width: f64, text: &str) -> pango::Layout {
    let layout = area.create_pango_layout(Some(text));
    let mut desc = pango::FontDescription::new();
    desc.set_family(font);
    desc.set_absolute_size(size * pango::SCALE as f64);
    layout.set_font_description(Some(&desc));
    layout.set_width((width * pango::SCALE as f64) as i32);
    layout.set_alignment(pango::Alignment::Center);
    layout.set_auto_dir(true);
    layout.set_wrap(pango::WrapMode::Word);
    layout
}

fn paint(cr: &cairo::Context, layout: &pango::Layout, color: Rgb, x: f64, y: f64) {
    let part = |c: u16| c as f64 / 65535.0;
    cr.set_source_rgb(part(color.0), part(color.1), part(color.2));
    cr.move_to(x, y);
    pangocairo::functions::show_layout(cr, layout);
}

/// Aya, width and height a font size was chosen for, and that size.
type Fitted = Option<(String, i32, i32, f64)>;

fn draw(area: &gtk4::DrawingArea, cr: &cairo::Context, page: &Page, w: i32, h: i32, fitted: &mut Fitted) {
    let (wf, hf) = (w as f64, h as f64);
    let margin = wf * 0.06;
    let inner = wf - 2.0 * margin;
    let font = page.riwaya.font();

    let title = layout(area, "Noto Naskh Arabic, sans-serif", hf * 0.026, inner, &page.title);
    paint(cr, &title, FAINT, margin, hf * 0.03);

    let (text, words) = compose(&page.surah, page.aya);
    let (top, room) = (hf * 0.10, hf * 0.70);
    let size = match &*fitted {
        Some((t, fw, fh, size)) if *t == text && (*fw, *fh) == (w, h) => *size,
        _ => {
            // Largest size at which the whole aya fits.
            let (mut small, mut large) = (8.0, hf * 0.13);
            for _ in 0..9 {
                let size = (small + large) / 2.0;
                let fits = layout(area, font, size, inner, &text).pixel_size();
                if fits.1 as f64 <= room && fits.0 as f64 <= inner { small = size } else { large = size }
            }
            *fitted = Some((text.clone(), w, h, small));
            small
        }
    };
    let aya = layout(area, font, size, inner, &text);
    let attrs = pango::AttrList::new();
    for (i, &(start, end)) in words.iter().enumerate() {
        let (r, g, b) = match page.word {
            Some(now) if i == now => SPEAKING,
            Some(now) if i < now => SPOKEN,
            _ => UPCOMING,
        };
        let mut color = pango::AttrColor::new_foreground(r, g, b);
        color.set_start_index(start);
        color.set_end_index(end);
        attrs.insert(color);
    }
    aya.set_attributes(Some(&attrs));
    let tall = aya.pixel_size().1 as f64;
    paint(cr, &aya, FAINT, margin, top + (room - tall) / 2.0);

    if page.aya + 1 < page.surah.ayat.len() {
        let next = layout(area, font, hf * 0.036, inner, &compose(&page.surah, page.aya + 1).0);
        next.set_height(-1);
        next.set_ellipsize(pango::EllipsizeMode::End);
        paint(cr, &next, FAINT, margin, hf * 0.84);
    }
    if !page.note.is_empty() {
        let note = layout(area, "sans-serif", hf * 0.018, inner, &page.note);
        paint(cr, &note, FAINT, margin, hf * 0.95);
    }
}
