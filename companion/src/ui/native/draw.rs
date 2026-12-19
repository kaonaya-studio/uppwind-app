// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Uppwind
//! (29 nov., 0.4.18) Une page (view.rs) en controles Windows standard : des STATIC pour le texte, des BUTTON pour les
//! boutons et les cases, des boutons dessines par nous (BS_OWNERDRAW) pour les boutons principaux, ceux qui retirent et
//! les liens. Trois panneaux enfants de la fenetre tao : la tete, le corps (qui defile) et le pied. Aucun moteur web,
//! aucun processus de plus, aucun fichier.

use super::view::{Act, Doc, Kind, Node, Tone};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use super::aa;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("UppwindLinkPanel");
/// le premier identifiant des controles (les suivants : l'indice de leur geste)
const FIRST_ID: usize = 100;
const TOAST_TIMER: usize = 1;

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

/// Un melange de deux couleurs (le fond et une teinte translucide du site, a plat pour GDI).
const fn mix(top: COLORREF, under: COLORREF, a: u32) -> COLORREF {
    const fn c(top: COLORREF, under: COLORREF, a: u32, sh: u32) -> u32 {
        let (t, u) = ((top.0 >> sh) & 0xff, (under.0 >> sh) & 0xff);
        (u * (100 - a) + t * a) / 100
    }
    COLORREF(c(top, under, a, 0) | c(top, under, a, 8) << 8 | c(top, under, a, 16) << 16)
}

// (0.4.21) la palette des applications Kaona : fond #0b0c10, violet doux #c4a8ff
const PAGE_BG: COLORREF = rgb(11, 12, 16);
const CARD_BG: COLORREF = rgb(21, 22, 26);
const CARD_LINE: COLORREF = rgb(31, 32, 36);
const INK: COLORREF = rgb(243, 244, 248);
const GREY: COLORREF = rgb(178, 179, 184);
const DIM: COLORREF = rgb(127, 128, 132);
const ACCENT: COLORREF = rgb(196, 168, 255);
const OK: COLORREF = rgb(111, 227, 163);
const WARN: COLORREF = rgb(245, 184, 75);
const DANGER: COLORREF = rgb(255, 107, 129);
const CODE_BG: COLORREF = rgb(7, 8, 11);

fn tone_ink(t: Tone) -> COLORREF {
    match t {
        Tone::Plain => GREY,
        Tone::Ok => OK,
        Tone::Warn => WARN,
        Tone::Bad => DANGER,
        Tone::Neon => ACCENT,
    }
}

/// La teinte d'une note : la couleur de son ton, tres diluee dans le fond.
fn tone_bg(t: Tone) -> COLORREF {
    match t {
        Tone::Plain => CARD_BG,
        t => mix(tone_ink(t), PAGE_BG, 7),
    }
}

/// Le bord d'une note ou d'une carte.
fn tone_line(t: Tone) -> COLORREF {
    match t {
        Tone::Plain => CARD_LINE,
        t => mix(tone_ink(t), PAGE_BG, 34),
    }
}

/// Les polices d'une fenetre, a son echelle.
pub struct Fonts {
    pub scale: f32,
    normal: HFONT,
    bold: HFONT,
    small: HFONT,
    small_bold: HFONT,
    title: HFONT,
    lede: HFONT,
    mono: HFONT,
    brand: HFONT,
    brand_light: HFONT,
    hero: HFONT,
    hero_light: HFONT,
}

/// Charge Inter dans ce processus (une fois) : les deux graisses, prises dans l'exe. → true si Windows les a prises.
fn inter_loaded() -> bool {
    static LOADED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LOADED.get_or_init(|| {
        let faces: [&'static [u8]; 2] = [include_bytes!("../../../assets/fonts/UppwindInter-Regular.ttf"), include_bytes!("../../../assets/fonts/UppwindInter-Bold.ttf")];
        faces.iter().all(|f| {
            let mut n = 0u32;
            let h = unsafe { AddFontMemResourceEx(f.as_ptr() as *const core::ffi::c_void, f.len() as u32, None, &mut n) };
            !h.is_invalid() && n > 0
        })
    })
}

impl Fonts {
    pub fn new(dpi: u32) -> Fonts {
        let scale = dpi.max(96) as f32 / 96.0;
        let f = |px: f32, weight: i32, face: PCWSTR| unsafe {
            CreateFontW(-(px * scale).round() as i32, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, face)
        };
        // Inter (licence OFL), jointe a l'exe et chargee pour ce processus seulement ; sans elle, Segoe UI
        let ui = if inter_loaded() { w!("Uppwind Inter") } else { w!("Segoe UI") };
        // le logo : capitales etirees (115 % de large, 90 % de haut) comme .uw-word du site
        // la Helvetica Neue LT Std de la machine (« UW Helvetica LT » du site : Bd = gras, Lt = Light) ;
        // sans elle, Segoe UI. Etiree a 115 % de large, 90 % de haut comme .at-brand.
        let stretched = |px: f32, light: bool| unsafe {
            let faces: [PCWSTR; 2] = if light { [w!("HelveticaNeueLT Std Lt"), w!("Segoe UI Light")] } else { [w!("HelveticaNeueLT Std"), w!("Segoe UI")] };
            let weight = if light { 300 } else { 700 };
            let make = |face: PCWSTR, h: i32, width: i32| CreateFontW(h, width, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, face);
            let dc = GetDC(None);
            let mut face = faces[1];
            let mut probe = make(faces[0], -(px * scale).round() as i32, 0);
            let old = SelectObject(dc, probe.into());
            let mut name = [0u16; 64];
            let n = GetTextFaceW(dc, Some(&mut name)) as usize;
            if String::from_utf16_lossy(&name[..n.min(63)]).eq_ignore_ascii_case(&String::from_utf16_lossy(faces[0].as_wide())) {
                face = faces[0];
            } else {
                SelectObject(dc, old);
                let _ = DeleteObject(probe.into());
                probe = make(face, -(px * scale).round() as i32, 0);
                SelectObject(dc, probe.into());
            }
            let mut tm = TEXTMETRICW::default();
            let _ = GetTextMetricsW(dc, &mut tm);
            SelectObject(dc, old);
            ReleaseDC(None, dc);
            let _ = DeleteObject(probe.into());
            make(face, -(px * 0.9 * scale).round() as i32, (tm.tmAveCharWidth as f32 * if light { 1.26 } else { 1.15 }).round() as i32)
        };
        Fonts {
            scale,
            normal: f(13.0, 400, ui),
            bold: f(13.0, 700, ui),
            small: f(12.0, 400, ui),
            small_bold: f(12.0, 700, ui),
            title: f(22.0, 700, ui),
            lede: f(13.0, 400, ui),
            mono: f(12.0, 400, w!("Consolas")),
            brand: stretched(16.0, false),
            brand_light: stretched(16.0, true),
            hero: stretched(38.0, false),
            hero_light: stretched(38.0, true),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for f in [self.normal, self.bold, self.small, self.small_bold, self.title, self.lede, self.mono, self.brand, self.brand_light, self.hero, self.hero_light] {
            unsafe {
                let _ = DeleteObject(f.into());
            }
        }
    }
}

/// Comment un controle se colore (WM_CTLCOLORSTATIC), ou se dessine (WM_DRAWITEM).
#[derive(Clone, Copy)]
struct Paint {
    ink: COLORREF,
    bg: COLORREF,
    /// un bouton dessine par nous : son allure
    kind: Option<Kind>,
    font: HFONT,
    /// l'approche des lettres, en pixels (negative : le logo serre)
    track: i32,
    /// une case ou un interrupteur dessine par nous : (coche, interrupteur)
    check: Option<(bool, bool)>,
}

/// Un rectangle de fond (une carte, une note), en coordonnees du contenu.
struct Fill {
    r: RECT,
    bg: COLORREF,
    line: Option<COLORREF>,
    /// le rayon des coins, en pixels (0 : un trait ou un rectangle droit)
    radius: i32,
}

/// Les boutons de la fenetre, dessines dans la tete.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cap {
    Min,
    Max,
    Close,
}

const CAPS: [Cap; 3] = [Cap::Min, Cap::Max, Cap::Close];
const ICON_NAMES: [&str; 7] = ["remote", "studio", "daw", "midi", "sound", "discord", "help"];
const CAP_W: f32 = 46.0;
/// WM_MOUSELEAVE (le message de TrackMouseEvent)
const WM_MOUSELEAVE_: u32 = 0x02A3;
const SCROLL_TIMER: usize = 2;
const HOVER_TIMER: usize = 3;

/// L'etat d'un panneau, partage avec sa procedure de fenetre.
struct PanelState {
    post: Rc<dyn Fn(Act)>,
    acts: Vec<Act>,
    paints: HashMap<isize, Paint>,
    /// chaque controle et sa place dans le contenu
    controls: Vec<(HWND, RECT)>,
    fills: Vec<Fill>,
    bg: COLORREF,
    scroll: i32,
    content_h: i32,
    scrollable: bool,
    /// un trait en bas (la tete) ou en haut (le pied)
    line_top: bool,
    line_bottom: bool,
    brushes: HashMap<u32, HBRUSH>,
    toast: Option<(u32, Act)>,
    wheel_step: i32,
    /// les pastilles d'etat : (centre x, centre y, couleur), en coordonnees du contenu
    dots: Vec<(i32, i32, COLORREF)>,
    /// les petites icones des sections : (rectangle, nom)
    icons: Vec<(RECT, &'static str)>,
    /// le bouton sous la souris
    hover: Option<isize>,
    /// la tete : elle porte Reduire, Agrandir, Fermer
    caption: bool,
    cap_hover: Option<Cap>,
    cap_down: Option<Cap>,
    /// la barre de defilement : visible un instant apres un defilement, ou tant qu'on la tient
    bar_on: bool,
    /// la barre tenue : l'ecart entre le curseur et le haut du pouce
    bar_drag: Option<i32>,
}

impl PanelState {
    fn brush(&mut self, c: COLORREF) -> HBRUSH {
        *self.brushes.entry(c.0).or_insert_with(|| unsafe { CreateSolidBrush(c) })
    }
}

impl Drop for PanelState {
    fn drop(&mut self) {
        for b in self.brushes.values() {
            unsafe {
                let _ = DeleteObject((*b).into());
            }
        }
    }
}

pub struct Panel {
    pub hwnd: HWND,
    st: Rc<RefCell<PanelState>>,
}

fn hinstance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None).map(|h| HINSTANCE(h.0)).unwrap_or_default() }
}

fn register() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: hinstance(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

impl Panel {
    pub fn new(parent: HWND, scrollable: bool, post: Rc<dyn Fn(Act)>) -> Result<Panel, String> {
        register();
        let style = WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN;
        let hwnd = unsafe { CreateWindowExW(WS_EX_CONTROLPARENT, CLASS, PCWSTR::null(), style, 0, 0, 10, 10, Some(parent), None, Some(hinstance()), None) }
            .map_err(|e| format!("cannot open a panel ({e})"))?;
        let st = Rc::new(RefCell::new(PanelState {
            post,
            acts: vec![],
            paints: HashMap::new(),
            controls: vec![],
            fills: vec![],
            bg: PAGE_BG,
            scroll: 0,
            content_h: 0,
            scrollable,
            line_top: false,
            line_bottom: false,
            brushes: HashMap::new(),
            toast: None,
            wheel_step: 40,
            dots: vec![],
            icons: vec![],
            hover: None,
            caption: false,
            cap_hover: None,
            cap_down: None,
            bar_on: false,
            bar_drag: None,
        }));
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::into_raw(st.clone()) as isize);
        }
        Ok(Panel { hwnd, st })
    }

    pub fn lines(&self, top: bool, bottom: bool) {
        let mut s = self.st.borrow_mut();
        s.line_top = top;
        s.line_bottom = bottom;
    }

    /// La tete : elle dessine Reduire, Agrandir, Fermer.
    pub fn captioned(&self) {
        self.st.borrow_mut().caption = true;
    }

    pub fn place(&self, x: i32, y: i32, w: i32, h: i32) {
        unsafe {
            let _ = MoveWindow(self.hwnd, x, y, w, h, true);
        }
    }

    pub fn client_w(&self) -> i32 {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
        }
        r.right - r.left
    }

    /// La hauteur que prendraient ces blocs sur cette largeur (rien n'est cree).
    pub fn measure(&self, nodes: &[Node], w: i32, pad: (i32, i32), fonts: &Fonts) -> i32 {
        let w = w - self.reserve(fonts);
        let mut st = self.st.borrow_mut();
        let dc = unsafe { GetDC(Some(self.hwnd)) };
        let mut lay = Lay { parent: self.hwnd, st: &mut st, fonts, dc, create: false };
        let h = lay.stack(nodes, pad.0, pad.1, w - 2 * pad.0, PAGE_BG, lay.px(10));
        unsafe { ReleaseDC(Some(self.hwnd), dc) };
        h + 2 * pad.1
    }

    /// Detruit les controles et les recree pour ces blocs.
    pub fn build(&self, nodes: &[Node], pad: (i32, i32), fonts: &Fonts, toast: Option<u32>) {
        unsafe {
            SendMessageW(self.hwnd, WM_SETREDRAW, Some(WPARAM(0)), None);
        }
        let old: Vec<HWND> = self.st.borrow().controls.iter().map(|c| c.0).collect();
        for h in old {
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
        let w = self.client_w() - self.reserve(fonts);
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut client);
        }
        {
            let mut st = self.st.borrow_mut();
            st.controls.clear();
            st.acts.clear();
            st.paints.clear();
            st.fills.clear();
            st.dots.clear();
            st.icons.clear();
            st.hover = None;
            st.wheel_step = (40.0 * fonts.scale) as i32;
            let dc = unsafe { GetDC(Some(self.hwnd)) };
            let mut lay = Lay { parent: self.hwnd, st: &mut st, fonts, dc, create: true };
            let gap = lay.px(10);
            let h = lay.stack(nodes, pad.0, pad.1, w - 2 * pad.0, PAGE_BG, gap);
            unsafe { ReleaseDC(Some(self.hwnd), dc) };
            st.content_h = h + 2 * pad.1;
            let view_h = client.bottom - client.top;
            st.scroll = st.scroll.clamp(0, (st.content_h - view_h).max(0));
            if let Some(n) = toast {
                if st.toast.as_ref().map(|t| t.0) != Some(n) {
                    st.toast = Some((n, Act::ToastGone(n)));
                    unsafe {
                        SetTimer(Some(self.hwnd), TOAST_TIMER, 6000, None);
                    }
                }
            }
        }
        self.sync_scroll();
        self.place_all();
        unsafe {
            SendMessageW(self.hwnd, WM_SETREDRAW, Some(WPARAM(1)), None);
            let _ = RedrawWindow(Some(self.hwnd), None, None, RDW_ERASE | RDW_FRAME | RDW_INVALIDATE | RDW_ALLCHILDREN);
        }
    }

    /// La place que les boutons de la fenetre prennent a droite de la tete.
    fn reserve(&self, fonts: &Fonts) -> i32 {
        if self.st.borrow().caption {
            (3.0 * CAP_W * fonts.scale).round() as i32
        } else {
            0
        }
    }

    fn sync_scroll(&self) {}

    fn place_all(&self) {
        place_all(&self.st.borrow());
    }

    /// Le controle qui a le clavier, s'il est dans ce panneau : son rang et son texte.
    pub fn focused(&self) -> Option<(usize, String)> {
        let f = unsafe { GetFocus() };
        let st = self.st.borrow();
        st.controls.iter().filter(|c| is_tab(c.0)).position(|c| c.0 == f).map(|i| (i, window_text(f)))
    }

    /// Rend le clavier au meme controle apres un redessin (le meme texte, sinon le meme rang).
    pub fn refocus(&self, at: &(usize, String)) {
        let st = self.st.borrow();
        let tabs: Vec<HWND> = st.controls.iter().filter(|c| is_tab(c.0)).map(|c| c.0).collect();
        let pick = tabs.iter().find(|h| window_text(**h) == at.1).or_else(|| tabs.get(at.0.min(tabs.len().saturating_sub(1))));
        if let Some(h) = pick {
            unsafe {
                let _ = SetFocus(Some(*h));
            }
        }
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn is_tab(h: HWND) -> bool {
    unsafe { (GetWindowLongW(h, GWL_STYLE) as u32 & WS_TABSTOP.0) != 0 }
}

fn window_text(h: HWND) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetWindowTextW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

fn place_all(st: &PanelState) {
    unsafe {
        if let Ok(mut dwp) = BeginDeferWindowPos(st.controls.len() as i32) {
            for (h, r) in &st.controls {
                if let Ok(d) = DeferWindowPos(dwp, *h, None, r.left, r.top - st.scroll, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE) {
                    dwp = d;
                }
            }
            let _ = EndDeferWindowPos(dwp);
        }
    }
}

/// Le placement d'une page dans un panneau. `create` : false, on mesure seulement.
struct Lay<'a> {
    parent: HWND,
    st: &'a mut PanelState,
    fonts: &'a Fonts,
    dc: HDC,
    create: bool,
}

fn wide(t: &str) -> Vec<u16> {
    t.encode_utf16().collect()
}

impl Lay<'_> {
    fn px(&self, v: i32) -> i32 {
        (v as f32 * self.fonts.scale).round() as i32
    }

    /// La taille d'un texte, coupe a cette largeur.
    fn size(&self, font: HFONT, t: &str, w: i32) -> (i32, i32) {
        if t.is_empty() {
            let mut tm = TEXTMETRICW::default();
            unsafe {
                let old = SelectObject(self.dc, font.into());
                let _ = GetTextMetricsW(self.dc, &mut tm);
                SelectObject(self.dc, old);
            }
            return (0, tm.tmHeight);
        }
        let mut r = RECT { left: 0, top: 0, right: w.max(1), bottom: 0 };
        let mut s = wide(t);
        unsafe {
            let old = SelectObject(self.dc, font.into());
            DrawTextW(self.dc, &mut s, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX);
            SelectObject(self.dc, old);
        }
        (r.right - r.left, r.bottom - r.top)
    }

    /// Un texte sur une ligne : sa largeur.
    fn line_w(&self, font: HFONT, t: &str) -> i32 {
        self.size(font, t, 100_000).0
    }

    fn add(&mut self, class: PCWSTR, t: &str, style: u32, r: RECT, paint: Paint, act: Option<Act>) -> Option<HWND> {
        if !self.create {
            return None;
        }
        let id = act.map(|a| {
            self.st.acts.push(a);
            FIRST_ID + self.st.acts.len() - 1
        });
        let h = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                &HSTRING::from(t),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                Some(self.parent),
                id.map(|i| HMENU(i as *mut core::ffi::c_void)),
                Some(hinstance()),
                None,
            )
        }
        .ok()?;
        unsafe {
            SendMessageW(h, WM_SETFONT, Some(WPARAM(paint.font.0 as usize)), Some(LPARAM(0)));
        }
        self.st.paints.insert(h.0 as isize, paint);
        self.st.controls.push((h, r));
        Some(h)
    }

    /// Un texte (STATIC) → sa hauteur.
    fn label(&mut self, t: &str, font: HFONT, ink: COLORREF, bg: COLORREF, x: i32, y: i32, w: i32) -> i32 {
        let (_, h) = self.size(font, t, w);
        // SS_NOPREFIX (les « & » restent) | SS_EDITCONTROL (les mots trop longs, un chemin, sont coupes)
        self.add(w!("STATIC"), t, 0x0080 | 0x2000, RECT { left: x, top: y, right: x + w, bottom: y + h }, Paint { ink, bg, kind: None, font, track: 0, check: None }, None);
        h
    }

    /// Le logo : UPPWIND en gras, LINK en Light (le mot du site), en capitales → sa hauteur.
    fn brand(&mut self, big: bool, x: i32, y: i32, w: i32, bg: COLORREF) -> i32 {
        let f = self.fonts;
        let (bold, light) = if big { (f.hero, f.hero_light) } else { (f.brand, f.brand_light) };
        let (track, gap, w1, w2) = self.brand_metrics(big);
        let put = |me: &mut Self, t: &str, font: HFONT, tr: i32, bx: i32, bw: i32| {
            let (_, h) = me.size(font, t, 100_000);
            let _ = ();
            me.add(w!("STATIC"), t, 0x0080 | 0x2000, RECT { left: bx, top: y, right: bx + bw, bottom: y + h }, Paint { ink: INK, bg, kind: None, font, track: tr, check: None }, None);
            h
        };
        let h1 = put(self, "UPPWIND", bold, track, x, w1 + self.px(16));
        let h2 = put(self, "LINK", light, 0, x + w1 + gap, (w - w1 - gap).max(w2));
        h1.max(h2)
    }

    /// (approche d'UPPWIND, espace entre les deux mots, largeur d'UPPWIND, largeur de LINK) en pixels
    fn brand_metrics(&self, big: bool) -> (i32, i32, i32, i32) {
        let f = self.fonts;
        let (bold, light, em) = if big { (f.hero, f.hero_light, 38.0) } else { (f.brand, f.brand_light, 16.0) };
        // -0,04 em, et l'espace du site (0,28 em - 0,06 em de word-spacing) etiree a 115 %
        let track = (-0.04 * em * f.scale).round() as i32;
        let gap = (0.19 * em * 1.15 * f.scale).round() as i32;
        let w1 = self.line_w(bold, "UPPWIND") + track * 7;
        let w2 = self.line_w(light, "LINK") + self.px(6);
        (track, gap, w1, w2)
    }

    fn brand_width(&self) -> i32 {
        let (_, gap, w1, w2) = self.brand_metrics(false);
        w1 + gap + w2
    }

    fn button_size(&self, label: &str, kind: Kind) -> (i32, i32) {
        let font = self.fonts.normal;
        let tw = self.line_w(font, label);
        match kind {
            Kind::Link => (tw + self.px(6), self.size(font, label, 10_000).1 + self.px(6)),
            _ => ((tw + self.px(28)).max(self.px(64)), self.px(30)),
        }
    }

    fn button(&mut self, label: &str, kind: Kind, disabled: bool, act: &Act, x: i32, y: i32, bg: COLORREF) -> (i32, i32) {
        let (w, h) = self.button_size(label, kind);
        let style = WS_TABSTOP.0 | BS_OWNERDRAW as u32;
        let h_ = self.add(w!("BUTTON"), label, style, RECT { left: x, top: y, right: x + w, bottom: y + h }, Paint { ink: INK, bg, kind: Some(kind), font: self.fonts.normal, track: 0, check: None }, Some(act.clone()));
        if let (Some(b), true) = (h_, disabled) {
            unsafe {
                let _ = EnableWindow(b, false);
            }
        }
        (w, h)
    }

    /// Des blocs les uns sous les autres → leur hauteur.
    fn stack(&mut self, nodes: &[Node], x: i32, y: i32, w: i32, bg: COLORREF, gap: i32) -> i32 {
        let mut cy = y;
        let mut first = true;
        for n in nodes {
            if matches!(n, Node::Space) {
                continue;
            }
            if !first {
                cy += gap;
            }
            if let Node::Key(_) = n {
                cy += self.px(6);
            }
            cy += self.node(n, x, cy, w, bg);
            first = false;
        }
        cy - y
    }

    /// La largeur d'un bloc dans une rangee : Some (sa largeur propre), None (il prend la place qui reste).
    fn natural(&self, n: &Node, avail: i32, texts_too: bool) -> Option<i32> {
        let f = self.fonts;
        let fit = |font: HFONT, t: &str, extra: i32| {
            let w = self.line_w(font, t) + extra;
            (w <= avail).then_some(w)
        };
        match n {
            Node::Button { label, kind, .. } => Some(self.button_size(label, *kind).0),
            Node::St(_, t) => fit(f.normal, t, self.px(16)),
            Node::Code(t) => fit(f.mono, t, self.px(16)),
            Node::Space => Some(0),
            Node::Small(t) if texts_too => fit(f.small, t, self.px(2)),
            Node::Text(t) if texts_too => fit(f.normal, t, self.px(2)),
            Node::Strong(t) if texts_too => fit(f.bold, t, self.px(2)),
            Node::Brand(_) if texts_too => { let bw = self.brand_width(); (bw <= avail).then_some(bw) }
            _ => None,
        }
    }

    fn row(&mut self, kids: &[Node], x: i32, y: i32, w: i32, bg: COLORREF) -> i32 {
        let gap = self.px(10);
        let has_space = kids.iter().any(|k| matches!(k, Node::Space));
        let items: Vec<&Node> = kids.iter().collect();
        // les largeurs : avec un Space, les textes aussi a leur largeur s'ils tiennent
        let mut widths: Vec<Option<i32>> = items.iter().map(|k| self.natural(k, w, has_space)).collect();
        let gaps = |ws: &[Option<i32>]| gap * (items.iter().zip(ws).filter(|(k, _)| !matches!(k, Node::Space)).count() as i32 - 1).max(0);
        let fixed = |ws: &[Option<i32>]| ws.iter().map(|x| x.unwrap_or(0)).sum::<i32>();
        if has_space && fixed(&widths) + gaps(&widths) > w {
            widths = items.iter().map(|k| self.natural(k, w, false)).collect();
        }
        let n_flex = widths.iter().filter(|x| x.is_none()).count() as i32;
        // sans texte qui s'etire ni Space : on passe a la ligne quand ca ne tient plus (les pastilles de l'accueil)
        if n_flex == 0 && !has_space && fixed(&widths) + gaps(&widths) > w {
            let mut cx = x;
            let mut cy = y;
            let mut line_h = 0;
            for (k, wd) in items.iter().zip(&widths) {
                let wd = wd.unwrap_or(0);
                if cx > x && cx + wd > x + w {
                    cx = x;
                    cy += line_h + self.px(6);
                    line_h = 0;
                }
                let h = self.node(k, cx, cy, wd, bg);
                line_h = line_h.max(h);
                cx += wd + gap;
            }
            return cy + line_h - y;
        }
        let flex_w = if n_flex > 0 { ((w - fixed(&widths) - gaps(&widths)) / n_flex).max(self.px(60)) } else { 0 };
        let ws: Vec<i32> = widths.iter().map(|x| x.unwrap_or(flex_w)).collect();
        // les hauteurs d'abord (sans rien creer), pour centrer
        let create = self.create;
        self.create = false;
        let hs: Vec<i32> = items.iter().zip(&ws).map(|(k, wd)| if matches!(k, Node::Space) { 0 } else { self.node(k, 0, 0, *wd, bg) }).collect();
        self.create = create;
        let row_h = hs.iter().copied().max().unwrap_or(0);
        // ce qui suit le Space est pousse a droite
        let after: i32 = match items.iter().position(|k| matches!(k, Node::Space)) {
            Some(i) if n_flex == 0 => {
                let rest = &ws[i + 1..];
                rest.iter().sum::<i32>() + gap * (rest.len() as i32 - 1).max(0)
            }
            _ => 0,
        };
        let mut cx = x;
        let mut placed_any = false;
        for (i, k) in items.iter().enumerate() {
            if matches!(k, Node::Space) {
                if n_flex == 0 {
                    cx = (x + w - after).max(cx);
                    placed_any = false;
                }
                continue;
            }
            if placed_any {
                cx += gap;
            }
            let top = y + (row_h - hs[i]) / 2;
            self.node(k, cx, top, ws[i], bg);
            cx += ws[i];
            placed_any = true;
        }
        row_h
    }

    /// Un bloc → sa hauteur.
    fn node(&mut self, n: &Node, x: i32, y: i32, w: i32, bg: COLORREF) -> i32 {
        let f = self.fonts;
        match n {
            Node::Brand(_) => self.brand(false, x, y, w, bg),
            Node::Title(t) if t == "Uppwind Link" => self.brand(true, x, y, w, bg),
            Node::Title(t) => self.label(t, f.title, INK, bg, x, y, w),
            Node::Lede(t) => self.label(t, f.lede, GREY, bg, x, y, w),
            Node::Text(t) => self.label(t, f.normal, INK, bg, x, y, w),
            Node::Strong(t) => self.label(t, f.bold, INK, bg, x, y, w),
            Node::Small(t) => self.label(t, f.small, GREY, bg, x, y, w),
            Node::Path(t) => self.label(t, f.mono, GREY, bg, x, y, w),
            Node::Key(t) => self.label(t, f.small_bold, DIM, bg, x, y, w),
            Node::St(tone, t) => {
                let ind = self.px(14);
                let h = self.label(t, f.normal, tone_ink(*tone), bg, x + ind, y, w - ind);
                let line_h = self.size(f.normal, "Ag", 10_000).1;
                self.dot(x + self.px(3), y + line_h / 2 + self.px(1), if *tone == Tone::Plain { DIM } else { tone_ink(*tone) });
                h
            }
            Node::Code(t) => {
                let pad = self.px(8);
                let (_, th) = self.size(f.mono, t, w - 2 * pad);
                let h = th + self.px(8);
                self.fill(RECT { left: x, top: y, right: x + w, bottom: y + h }, CODE_BG, Some(CARD_LINE), self.px(8));
                self.label(t, f.mono, GREY, CODE_BG, x + pad, y + self.px(4), w - 2 * pad);
                h
            }
            Node::Note(tone, kids) => {
                let padx = self.px(14);
                let pady = self.px(11);
                let c = tone_bg(*tone);
                let gap = self.px(6);
                let create = self.create;
                self.create = false;
                let ih = self.stack(kids, 0, 0, w - 2 * padx, c, gap);
                self.create = create;
                let h = ih + 2 * pady;
                self.fill(RECT { left: x, top: y, right: x + w, bottom: y + h }, c, Some(tone_line(*tone)), self.px(10));
                self.stack(kids, x + padx, y + pady, w - 2 * padx, c, gap);
                h
            }
            Node::Card { tone, off: _, kids } => {
                let padx = self.px(16);
                let pady = self.px(14);
                let c = if *tone == Tone::Neon { mix(ACCENT, PAGE_BG, 6) } else { CARD_BG };
                let line = if *tone == Tone::Neon { mix(ACCENT, PAGE_BG, 38) } else { CARD_LINE };
                let gap = self.px(8);
                let create = self.create;
                self.create = false;
                let ih = self.stack(kids, 0, 0, w - 2 * padx, c, gap);
                self.create = create;
                let h = ih + 2 * pady;
                self.fill(RECT { left: x, top: y, right: x + w, bottom: y + h }, c, Some(line), self.px(10));
                self.stack(kids, x + padx, y + pady, w - 2 * padx, c, gap);
                h
            }
            Node::Check { label, sub, on, disabled, sw, act } => {
                let box_w = self.px(29);
                let sw_w = self.px(34);
                let text_w = if *sw { w - sw_w - self.px(16) } else { w - box_w };
                let (_, th) = self.size(f.bold, label, text_w);
                let h = th.max(self.px(20)) + self.px(2);
                // une case ou un interrupteur : un bouton que nous dessinons (la coche suit ce que dit le compagnon)
                let style = WS_TABSTOP.0 | BS_OWNERDRAW as u32;
                let b = self.add(w!("BUTTON"), label, style, RECT { left: x, top: y, right: x + w, bottom: y + h }, Paint { ink: INK, bg, kind: None, font: f.bold, track: 0, check: Some((*on, *sw)) }, Some(act.clone()));
                if let (Some(b), true) = (b, *disabled) {
                    unsafe {
                        let _ = EnableWindow(b, false);
                    }
                }
                let mut total = h;
                if let Some(s) = sub {
                    total += self.px(1);
                    total += self.label(s, f.small, DIM, bg, x + if *sw { 0 } else { box_w }, y + total, text_w);
                }
                total
            }
            Node::Button { label, kind, disabled, act } => {
                let (_, h) = self.button(label, *kind, *disabled, act, x, y, bg);
                h
            }
            Node::Row(kids) => self.row(kids, x, y, w, bg),
            Node::Col(kids) => self.stack(kids, x, y, w, bg, self.px(2)),
            Node::Space => 0,
            Node::List(_, items) | Node::Steps(items) => {
                let numbered = matches!(n, Node::Steps(_));
                let ink = match n {
                    Node::List(Tone::Bad, _) => DANGER,
                    Node::List(t, _) if *t != Tone::Plain => tone_ink(*t),
                    _ => INK,
                };
                let indent = self.px(if numbered { 20 } else { 16 });
                let mut cy = y;
                for (i, t) in items.iter().enumerate() {
                    if i > 0 {
                        cy += self.px(4);
                    }
                    let mark = if numbered { format!("{}.", i + 1) } else { "\u{2022}".to_string() };
                    self.label(&mark, f.normal, GREY, bg, x, cy, indent);
                    cy += self.label(t, f.normal, ink, bg, x + indent, cy, w - indent);
                }
                cy - y
            }
            Node::Progress(items) => {
                let indent = self.px(20);
                let mut cy = y;
                for (i, t) in items.iter().enumerate() {
                    if i > 0 {
                        cy += self.px(4);
                    }
                    let now = i + 1 == items.len();
                    self.label(if now { "\u{2026}" } else { "\u{2713}" }, f.normal, if now { ACCENT } else { tone_ink(Tone::Ok) }, bg, x, cy, indent);
                    cy += self.label(t, if now { f.bold } else { f.normal }, if now { INK } else { GREY }, bg, x + indent, cy, w - indent);
                }
                cy - y
            }
            Node::Grid(cells) => {
                let key_w = self.px(150);
                let ic = self.px(16);
                let gap = self.px(32);
                let mut cy = y;
                for (i, (k, v)) in cells.iter().enumerate() {
                    if i > 0 {
                        cy += gap / 2;
                        self.fill(RECT { left: x, top: cy, right: x + w, bottom: cy + 1 }, CARD_LINE, None, 0);
                        cy += gap / 2;
                    }
                    let name = match k.as_str() {
                        "Remote control" => "remote",
                        "Studio" => "studio",
                        "DAWs" => "daw",
                        "MIDI ports" => "midi",
                        "Sound" => "sound",
                        "Discord" => "discord",
                        "Help" => "help",
                        _ => "",
                    };
                    let kx = if name.is_empty() { 0 } else { ic + self.px(9) };
                    if !name.is_empty() {
                        self.icon(RECT { left: x, top: cy + self.px(1), right: x + ic, bottom: cy + self.px(1) + ic }, ICON_NAMES.iter().find(|n| **n == name).copied().unwrap_or(""));
                    }
                    let kh = self.label(k, f.small_bold, GREY, bg, x + kx, cy + self.px(2), key_w - kx - self.px(10));
                    let vh = self.stack(v, x + key_w, cy, w - key_w, bg, self.px(8));
                    cy += (kh + self.px(2)).max(vh);
                }
                cy - y
            }
        }
    }

    fn fill(&mut self, r: RECT, bg: COLORREF, line: Option<COLORREF>, radius: i32) {
        if self.create {
            self.st.fills.push(Fill { r, bg, line, radius });
        }
    }

    /// Une pastille d'etat centree sur (cx, cy).
    fn dot(&mut self, cx: i32, cy: i32, c: COLORREF) {
        if self.create {
            self.st.dots.push((cx, cy, c));
        }
    }

    fn icon(&mut self, r: RECT, name: &'static str) {
        if self.create {
            self.st.icons.push((r, name));
        }
    }
}

fn state(hwnd: HWND) -> Option<&'static RefCell<PanelState>> {
    let p = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const RefCell<PanelState>;
    (!p.is_null()).then(|| unsafe { &*p })
}

fn lo(v: usize) -> u32 {
    (v & 0xffff) as u32
}

fn hi(v: usize) -> u32 {
    ((v >> 16) & 0xffff) as u32
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_NCDESTROY {
        let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<PanelState>;
        if !p.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Rc::from_raw(p));
        }
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let Some(cell) = state(hwnd) else { return DefWindowProcW(hwnd, msg, wp, lp) };
    // (un redessin en cours garde l'etat : ces messages-la prennent le comportement de Windows)
    let Ok(mut st) = cell.try_borrow_mut() else { return DefWindowProcW(hwnd, msg, wp, lp) };
    match msg {
        WM_COMMAND => {
            let id = lo(wp.0) as usize;
            if hi(wp.0) == BN_CLICKED && id >= FIRST_ID {
                if let Some(a) = st.acts.get(id - FIRST_ID).cloned() {
                    let post = st.post.clone();
                    drop(st);
                    post(a);
                }
                return LRESULT(0);
            }
        }
        WM_TIMER if wp.0 == SCROLL_TIMER => {
            if st.bar_drag.is_none() {
                let _ = KillTimer(Some(hwnd), SCROLL_TIMER);
                st.bar_on = false;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            return LRESULT(0);
        }
        WM_TIMER if wp.0 == HOVER_TIMER => {
            // la souris a quitte le bouton (aucun message ne le dit) : on la cherche
            let mut pt = windows::Win32::Foundation::POINT::default();
            let _ = GetCursorPos(&mut pt);
            let now = WindowFromPoint(pt);
            if st.hover.is_none_or(|h| h != now.0 as isize) {
                let _ = KillTimer(Some(hwnd), HOVER_TIMER);
                if let Some(h) = st.hover.take() {
                    let _ = InvalidateRect(Some(HWND(h as *mut core::ffi::c_void)), None, false);
                }
            }
            return LRESULT(0);
        }
        WM_TIMER if wp.0 == TOAST_TIMER => {
            let _ = KillTimer(Some(hwnd), TOAST_TIMER);
            if let Some((_, a)) = st.toast.clone() {
                let post = st.post.clone();
                drop(st);
                post(a);
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let dc = HDC(wp.0 as *mut core::ffi::c_void);
            let p = st.paints.get(&lp.0).copied();
            let (ink, bg) = p.map(|p| (p.ink, p.bg)).unwrap_or((INK, st.bg));
            SetTextColor(dc, ink);
            SetBkColor(dc, bg);
            SetTextCharacterExtra(dc, p.map(|p| p.track).unwrap_or(0));
            return LRESULT(st.brush(bg).0 as isize);
        }
        WM_DRAWITEM => {
            let di = &*(lp.0 as *const DRAWITEMSTRUCT);
            let p = st.paints.get(&(di.hwndItem.0 as isize)).copied();
            draw_button(di, p, &mut st);
            return LRESULT(1);
        }
        WM_SETCURSOR => {
            let target = HWND(wp.0 as *mut core::ffi::c_void);
            // le bouton sous la souris (son survol)
            let under = (target != hwnd && st.paints.get(&(target.0 as isize)).is_some_and(|p| p.kind.is_some() || p.check.is_some())).then_some(target.0 as isize);
            if under != st.hover {
                let old = st.hover;
                st.hover = under;
                for h in [old, under].into_iter().flatten() {
                    let _ = InvalidateRect(Some(HWND(h as *mut core::ffi::c_void)), None, false);
                }
                if under.is_some() {
                    SetTimer(Some(hwnd), HOVER_TIMER, 60, None);
                }
            }
            if st.paints.get(&(target.0 as isize)).is_some_and(|p| p.kind == Some(Kind::Link)) {
                if let Ok(c) = LoadCursorW(None, IDC_HAND) {
                    SetCursor(Some(c));
                    return LRESULT(1);
                }
            }
        }
        WM_NCHITTEST => {
            // les bords et la tete sont ceux de la fenetre (draw::chrome) ; les boutons de la fenetre sont a nous
            let (x, y) = (lo(lp.0 as usize) as i16 as i32, hi(lp.0 as usize) as i16 as i32);
            let mut r = RECT::default();
            let _ = GetWindowRect(hwnd, &mut r);
            if st.caption && y >= r.top && y < r.bottom && x >= r.right - cap_total(hwnd) {
                return LRESULT(1);
            }
            let top = GetParent(hwnd).unwrap_or_default();
            let mut tr = RECT::default();
            let _ = GetWindowRect(top, &mut tr);
            let e = chrome::edge(top);
            let near = x < tr.left + e || x >= tr.right - e || y < tr.top + e || y >= tr.bottom - e;
            if near || st.caption {
                return LRESULT(HTTRANSPARENT as isize);
            }
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE_ | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
            let (x, y) = (lo(lp.0 as usize) as i16 as i32, hi(lp.0 as usize) as i16 as i32);
            let mut client = RECT::default();
            let _ = GetClientRect(hwnd, &mut client);
            if st.caption {
                let at = if msg == WM_MOUSELEAVE_ { None } else { cap_at(hwnd, &client, x, y) };
                if at != st.cap_hover {
                    st.cap_hover = at;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                match msg {
                    WM_MOUSEMOVE => {
                        let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        let _ = TrackMouseEvent(&mut t);
                    }
                    WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if at.is_some() => {
                        st.cap_down = at;
                        SetCapture(hwnd);
                        return LRESULT(0);
                    }
                    WM_LBUTTONUP if st.cap_down.is_some() => {
                        let down = st.cap_down.take();
                        let _ = ReleaseCapture();
                        let _ = InvalidateRect(Some(hwnd), None, false);
                        drop(st);
                        if down.is_some() && down == at {
                            chrome::press(GetParent(hwnd).unwrap_or_default(), down.unwrap_or(Cap::Close));
                        }
                        return LRESULT(0);
                    }
                    _ => {}
                }
            }
            if st.scrollable {
                let max = (st.content_h - (client.bottom - client.top)).max(0);
                if max > 0 {
                    let strip = client.right - bar_strip(hwnd);
                    let (ty, len, track) = thumb(hwnd, &client, st.content_h, st.scroll);
                    let gap = bar_gap(hwnd);
                    match msg {
                        WM_MOUSEMOVE => {
                            if let Some(grab) = st.bar_drag {
                                st.scroll = (((y - grab - gap) as i64 * max as i64 / track as i64) as i32).clamp(0, max);
                                place_all(&st);
                                let _ = InvalidateRect(Some(hwnd), None, false);
                            } else if x >= strip {
                                show_bar(hwnd, &mut st);
                            }
                        }
                        WM_LBUTTONDOWN if x >= strip => {
                            let mut grab = y - ty;
                            if y < ty || y >= ty + len {
                                // un clic dans la gouttiere : le pouce vient sous le curseur
                                grab = len / 2;
                                st.scroll = (((y - grab - gap) as i64 * max as i64 / track as i64) as i32).clamp(0, max);
                                place_all(&st);
                                let _ = InvalidateRect(Some(hwnd), None, false);
                            }
                            st.bar_drag = Some(grab);
                            st.bar_on = true;
                            SetCapture(hwnd);
                            return LRESULT(0);
                        }
                        WM_LBUTTONUP if st.bar_drag.is_some() => {
                            st.bar_drag = None;
                            let _ = ReleaseCapture();
                            show_bar(hwnd, &mut st);
                            return LRESULT(0);
                        }
                        _ => {}
                    }
                }
            }
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut client = RECT::default();
            let _ = GetClientRect(hwnd, &mut client);
            let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
            let bg = st.bg;
            let b = st.brush(bg);
            FillRect(dc, &client, b);
            let scroll = st.scroll;
            let g = aa::Gfx::new(dc);
            let fills: Vec<(RECT, COLORREF, Option<COLORREF>, i32)> = st.fills.iter().map(|f| (f.r, f.bg, f.line, f.radius)).collect();
            for (r, c, line, radius) in fills {
                let r = RECT { left: r.left, top: r.top - scroll, right: r.right, bottom: r.bottom - scroll };
                match (&g, radius) {
                    (Some(g), rad) if rad > 0 => g.round_rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, rad as f32, Some(aa::argb(c, 255)), line.map(|l| (aa::argb(l, 255), 1.0))),
                    _ => {
                        let b = st.brush(c);
                        FillRect(dc, &r, b);
                        if let Some(l) = line {
                            let b = st.brush(l);
                            FrameRect(dc, &r, b);
                        }
                    }
                }
            }
            if let Some(g) = &g {
                for (cx, cy, c) in st.dots.clone() {
                    let d = 6.0 * scale;
                    g.ellipse(cx as f32 - d / 2.0, (cy - scroll) as f32 - d / 2.0, d, d, Some(aa::argb(c, 255)), None);
                }
                for (r, name) in st.icons.clone() {
                    let sz = (r.right - r.left) as f32 / 16.0;
                    aa::icon(g, name, r.left as f32, (r.top - scroll) as f32, sz, aa::argb(DIM, 255), aa::argb(bg, 255));
                }
            }
            let line = st.brush(CARD_LINE);
            if st.line_bottom {
                FillRect(dc, &RECT { left: 0, top: client.bottom - 1, right: client.right, bottom: client.bottom }, line);
            }
            if st.line_top {
                FillRect(dc, &RECT { left: 0, top: 0, right: client.right, bottom: 1 }, line);
            }
            if let Some(g) = &g {
                if st.caption {
                    draw_caption(dc, g, &mut st, &client, scale, hwnd);
                }
                if st.scrollable && (st.bar_on || st.bar_drag.is_some()) && st.content_h > client.bottom - client.top {
                    let (ty, len, _) = thumb(hwnd, &client, st.content_h, st.scroll);
                    let wd = (if st.bar_drag.is_some() { 7.0 } else { 5.0 }) * scale;
                    let x = client.right as f32 - 4.0 * scale - wd;
                    g.round_rect(x, ty as f32, wd, len as f32, wd / 2.0, Some(aa::argb(INK, 80)), None);
                }
            }
            drop(g);
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_MOUSEWHEEL if st.scrollable => {
            let mut client = RECT::default();
            let _ = GetClientRect(hwnd, &mut client);
            let page = client.bottom - client.top;
            let max = (st.content_h - page).max(0);
            let step = st.wheel_step;
            let delta = hi(wp.0) as u16 as i16 as i32;
            let pos = (st.scroll - delta * step / 120).clamp(0, max);
            if max > 0 {
                show_bar(hwnd, &mut st);
            }
            if pos != st.scroll {
                st.scroll = pos;
                place_all(&st);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            return LRESULT(0);
        }
        _ => {}
    }
    drop(st);
    DefWindowProcW(hwnd, msg, wp, lp)
}

fn dpi_scale(h: HWND) -> f32 {
    unsafe { GetDpiForWindow(h) }.max(96) as f32 / 96.0
}

/// La largeur des trois boutons de la fenetre, en pixels.
fn cap_total(h: HWND) -> i32 {
    (3.0 * CAP_W * dpi_scale(h)).round() as i32
}

/// Le bouton de la fenetre sous ce point (coordonnees du panneau).
fn cap_at(h: HWND, client: &RECT, x: i32, y: i32) -> Option<Cap> {
    let w = (CAP_W * dpi_scale(h)).round() as i32;
    if y < 0 || y >= client.bottom || x < client.right - 3 * w || x >= client.right {
        return None;
    }
    CAPS.get(((x - (client.right - 3 * w)) / w) as usize).copied()
}

fn bar_gap(h: HWND) -> i32 {
    (6.0 * dpi_scale(h)).round() as i32
}

/// La bande de droite ou la barre de defilement reagit.
fn bar_strip(h: HWND) -> i32 {
    (22.0 * dpi_scale(h)).round() as i32
}

/// Le pouce de la barre : (haut, longueur, course possible), en pixels du panneau.
fn thumb(h: HWND, client: &RECT, content_h: i32, scroll: i32) -> (i32, i32, i32) {
    let gap = bar_gap(h);
    let page = client.bottom - client.top;
    let room = (page - 2 * gap).max(1);
    let len = ((room as i64 * page as i64 / content_h.max(1) as i64) as i32).max((36.0 * dpi_scale(h)) as i32).min(room);
    let track = (room - len).max(1);
    let max = (content_h - page).max(1);
    (gap + (track as i64 * scroll as i64 / max as i64) as i32, len, track)
}

/// La barre de defilement apparait, puis s'efface 0,9 s apres le dernier geste.
unsafe fn show_bar(hwnd: HWND, st: &mut PanelState) {
    if !st.bar_on {
        st.bar_on = true;
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
    SetTimer(Some(hwnd), SCROLL_TIMER, 900, None);
}

/// Reduire, Agrandir, Fermer : de simples traits, dessines a la main (comme Windows 11, en plus fin).
unsafe fn draw_caption(dc: HDC, g: &aa::Gfx, st: &mut PanelState, client: &RECT, scale: f32, hwnd: HWND) {
    let w = (CAP_W * scale).round() as i32;
    let zoomed = IsZoomed(GetParent(hwnd).unwrap_or_default()).as_bool();
    for (i, cap) in CAPS.iter().enumerate() {
        let r = RECT { left: client.right - (3 - i as i32) * w, top: 0, right: client.right - (2 - i as i32) * w, bottom: client.bottom };
        let hot = st.cap_hover == Some(*cap);
        let down = st.cap_down == Some(*cap);
        if hot || down {
            let c = if *cap == Cap::Close { rgb(196, 43, 28) } else { mix(rgb(255, 255, 255), PAGE_BG, if down { 5 } else { 8 }) };
            let b = st.brush(c);
            FillRect(dc, &r, b);
        }
        let ink = if hot && *cap == Cap::Close { 0xffff_ffff } else if hot { aa::argb(INK, 255) } else { aa::argb(GREY, 255) };
        let (cx, cy) = (((r.left + r.right) / 2) as f32, (client.bottom / 2) as f32);
        let k = 5.0 * scale;
        let t = (1.0 * scale).max(1.0);
        match cap {
            Cap::Min => g.polyline(&[(cx - k, cy + 0.5), (cx + k, cy + 0.5)], ink, t),
            Cap::Max if zoomed => {
                // deux carres, l'un derriere l'autre
                let q = k * 0.8;
                g.polyline(&[(cx - k + 1.5, cy - q + 1.0), (cx - k + 1.5, cy + k), (cx + q, cy + k), (cx + q, cy - q + 1.0), (cx - k + 1.5, cy - q + 1.0)], ink, t);
                g.polyline(&[(cx - q + 1.5, cy - k), (cx + k, cy - k), (cx + k, cy + q - 1.0), (cx + q, cy + q - 1.0)], ink, t);
            }
            Cap::Max => g.polyline(&[(cx - k, cy - k), (cx + k, cy - k), (cx + k, cy + k), (cx - k, cy + k), (cx - k, cy - k)], ink, t),
            Cap::Close => {
                g.polyline(&[(cx - k, cy - k), (cx + k, cy + k)], ink, t);
                g.polyline(&[(cx + k, cy - k), (cx - k, cy + k)], ink, t);
            }
        }
    }
}

/// Un bouton, une case, un interrupteur, un lien : dessines ici (WM_DRAWITEM), avec des bords lisses.
unsafe fn draw_button(di: &DRAWITEMSTRUCT, p: Option<Paint>, st: &mut PanelState) {
    let Some(p) = p else { return };
    let dc = di.hDC;
    let r = di.rcItem;
    let disabled = (di.itemState.0 & ODS_DISABLED.0) != 0;
    let pressed = (di.itemState.0 & ODS_SELECTED.0) != 0;
    let focus = (di.itemState.0 & ODS_FOCUS.0) != 0;
    let hot = st.hover == Some(di.hwndItem.0 as isize) && !disabled;
    let bg = p.bg;
    let bg_brush = st.brush(bg);
    FillRect(dc, &r, bg_brush);
    let scale = dpi_scale(di.hwndItem);
    let g = aa::Gfx::new(dc);
    let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let white = rgb(255, 255, 255);
    let mut t = wide(&window_text(di.hwndItem));
    let old_f = SelectObject(dc, p.font.into());
    SetBkMode(dc, TRANSPARENT);
    // une case ou un interrupteur
    if let Some((on, sw)) = p.check {
        let mut tm = TEXTMETRICW::default();
        let _ = GetTextMetricsW(dc, &mut tm);
        let line_h = tm.tmHeight as f32;
        let dim = |c: COLORREF| if disabled { mix(c, bg, 45) } else { c };
        if let Some(g) = &g {
            if sw {
                let (tw, th) = (34.0 * scale, 20.0 * scale);
                let (x, y) = (w - tw, ((line_h + 2.0 * scale) - th) / 2.0);
                let track = if on { dim(ACCENT) } else { dim(mix(white, bg, if hot { 20 } else { 14 })) };
                g.round_rect(x, y, tw, th, th / 2.0, Some(aa::argb(track, 255)), None);
                let k = 16.0 * scale;
                let kx = if on { x + tw - k - 2.0 * scale } else { x + 2.0 * scale };
                g.ellipse(kx, y + 2.0 * scale, k, k, Some(aa::argb(dim(if on { white } else { rgb(233, 234, 240) }), 255)), None);
            } else {
                let b = 17.0 * scale;
                let y = 1.0 * scale;
                if on {
                    g.round_rect(0.0, y, b, b, 5.0 * scale, Some(aa::argb(dim(ACCENT), 255)), None);
                    g.polyline(&[(4.0 * scale, y + 8.8 * scale), (7.2 * scale, y + 12.0 * scale), (13.0 * scale, y + 5.2 * scale)], aa::argb(PAGE_BG, 255), 2.0 * scale);
                } else {
                    g.round_rect(0.0, y, b, b, 5.0 * scale, None, Some((aa::argb(dim(mix(white, bg, if hot { 40 } else { 28 })), 255), 1.5 * scale)));
                }
            }
            if focus {
                g.round_rect(-2.0, -2.0, w + 4.0, h + 4.0, 6.0 * scale, None, Some((aa::argb(ACCENT, 160), 1.5 * scale)));
            }
        }
        SetTextColor(dc, if disabled { DIM } else { p.ink });
        let left = if sw { 0 } else { (29.0 * scale) as i32 };
        let right = if sw { r.right - (34.0 * scale) as i32 - (16.0 * scale) as i32 } else { r.right };
        let mut tr = RECT { left, top: r.top, right, bottom: r.bottom };
        DrawTextW(dc, &mut t, &mut tr, DT_LEFT | DT_WORDBREAK | DT_NOPREFIX);
        SelectObject(dc, old_f);
        return;
    }
    let under = bg;
    // (fond, bord, texte)
    let (fill, edge, ink): (Option<COLORREF>, Option<COLORREF>, COLORREF) = match p.kind {
        Some(Kind::Normal) => {
            if disabled {
                (Some(mix(white, under, 2)), Some(mix(white, under, 6)), DIM)
            } else {
                (Some(mix(white, under, if pressed { 12 } else if hot { 8 } else { 4 })), Some(mix(white, under, if hot { 16 } else { 9 })), INK)
            }
        }
        Some(Kind::Primary) => {
            if disabled {
                (Some(mix(ACCENT, under, 7)), Some(mix(ACCENT, under, 16)), DIM)
            } else {
                (Some(mix(ACCENT, under, if pressed { 34 } else if hot { 26 } else { 16 })), Some(mix(ACCENT, under, if hot { 62 } else { 42 })), rgb(230, 217, 255))
            }
        }
        Some(Kind::Danger) => {
            if disabled {
                (Some(mix(DANGER, under, 6)), Some(mix(DANGER, under, 14)), DIM)
            } else {
                (Some(mix(DANGER, under, if pressed { 30 } else if hot { 22 } else { 13 })), Some(mix(DANGER, under, if hot { 62 } else { 40 })), rgb(255, 194, 203))
            }
        }
        _ => (None, None, if disabled { DIM } else if hot { rgb(222, 205, 255) } else { ACCENT }),
    };
    if let (Some(g), Some(f)) = (&g, fill) {
        g.round_rect(0.0, 0.0, w, h, 8.0 * scale, Some(aa::argb(f, 255)), edge.map(|e| (aa::argb(e, 255), 1.0)));
    }
    if focus {
        if let Some(g) = &g {
            g.round_rect(-1.0, -1.0, w + 2.0, h + 2.0, 9.0 * scale, None, Some((aa::argb(ACCENT, 170), 1.5 * scale)));
        }
    }
    SetTextColor(dc, ink);
    let mut tr = r;
    DrawTextW(dc, &mut t, &mut tr, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(dc, old_f);
}

/// (0.4.21) La fenetre sans barre de titre : ses bords, ses coins, ce qui se deplace et ce qui se tire.
pub mod chrome {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};

    /// vrai quand Windows arrondit lui-meme (Windows 11) : sinon, une forme decoupee dans la fenetre
    static DWM_ROUNDS: AtomicBool = AtomicBool::new(false);
    const HEAD_PROP: PCWSTR = w!("uwl_head_h");

    /// L'epaisseur de la bande qui redimensionne, en pixels.
    pub fn edge(top: HWND) -> i32 {
        if unsafe { IsZoomed(top) }.as_bool() {
            0
        } else {
            (6.0 * dpi_scale(top)).round() as i32
        }
    }

    /// La hauteur de la tete (la poignee pour deplacer la fenetre), en pixels.
    pub fn set_head(top: HWND, h: i32) {
        unsafe {
            let _ = SetPropW(top, HEAD_PROP, Some(windows::Win32::Foundation::HANDLE(h as isize as *mut core::ffi::c_void)));
        }
    }

    /// Reduire, Agrandir (ou Restaurer), Fermer.
    pub fn press(top: HWND, cap: Cap) {
        unsafe {
            match cap {
                Cap::Min => {
                    let _ = ShowWindow(top, SW_MINIMIZE);
                }
                Cap::Max => {
                    let _ = ShowWindow(top, if IsZoomed(top).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
                }
                Cap::Close => {
                    let _ = PostMessageW(Some(top), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
    }

    /// Des coins arrondis (Windows 11 : par la fenetre ; Windows 10 : une forme) et le sous-classement des bords.
    pub fn install(top: HWND) {
        unsafe {
            // DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_ROUND = 2 : Windows 10 repond par une erreur
            let round: i32 = 2;
            let ok = DwmSetWindowAttribute(top, windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(33), &round as *const i32 as *const core::ffi::c_void, 4).is_ok();
            DWM_ROUNDS.store(ok, Ordering::Relaxed);
            let _ = SetWindowSubclass(top, Some(sub), 1, 0);
            // pas de titre ni de menu systeme : sans cela Windows dessine son vieux cadre par-dessus la page
            let style = GetWindowLongW(top, GWL_STYLE) as u32 & !(WS_CAPTION.0 | WS_SYSMENU.0) | WS_THICKFRAME.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0;
            SetWindowLongW(top, GWL_STYLE, style as i32);
            let _ = SetWindowPos(top, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            shape(top);
        }
    }

    unsafe fn shape(top: HWND) {
        if DWM_ROUNDS.load(Ordering::Relaxed) {
            return;
        }
        if IsZoomed(top).as_bool() {
            SetWindowRgn(top, None, true);
            return;
        }
        let mut r = RECT::default();
        let _ = GetWindowRect(top, &mut r);
        let d = (2.0 * 10.0 * dpi_scale(top)).round() as i32;
        let rgn = CreateRoundRectRgn(0, 0, r.right - r.left + 1, r.bottom - r.top + 1, d, d);
        SetWindowRgn(top, Some(rgn), true);
    }

    unsafe extern "system" fn sub(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
        match msg {
            WM_NCHITTEST => {
                let (sx, sy) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
                let mut r = RECT::default();
                let _ = GetWindowRect(hwnd, &mut r);
                let e = edge(hwnd);
                let (l, t, rt, b) = (sx < r.left + e, sy < r.top + e, sx >= r.right - e, sy >= r.bottom - e);
                let corner = (e * 2).max(1);
                let code = if e == 0 {
                    0
                } else if l && sy < r.top + corner || t && sx < r.left + corner {
                    HTTOPLEFT
                } else if rt && sy < r.top + corner || t && sx >= r.right - corner {
                    HTTOPRIGHT
                } else if l && sy >= r.bottom - corner || b && sx < r.left + corner {
                    HTBOTTOMLEFT
                } else if rt && sy >= r.bottom - corner || b && sx >= r.right - corner {
                    HTBOTTOMRIGHT
                } else if l {
                    HTLEFT
                } else if rt {
                    HTRIGHT
                } else if t {
                    HTTOP
                } else if b {
                    HTBOTTOM
                } else {
                    0
                };
                if code != 0 {
                    return LRESULT(code as isize);
                }
                let head = GetPropW(hwnd, HEAD_PROP).0 as isize as i32;
                if sy - r.top < head && sx < r.right - cap_total(hwnd) {
                    return LRESULT(HTCAPTION as isize);
                }
                return LRESULT(HTCLIENT as isize);
            }
            // la page couvre toute la fenetre : aucun cadre ; agrandie, elle s'arrete aux bords de l'ecran
            WM_NCCALCSIZE if wp.0 != 0 => {
                if IsZoomed(hwnd).as_bool() {
                    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                    if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() {
                        let p = &mut *(lp.0 as *mut NCCALCSIZE_PARAMS);
                        p.rgrc[0] = mi.rcWork;
                    }
                }
                return LRESULT(0);
            }
            WM_NCPAINT => return LRESULT(0),
            WM_NCACTIVATE => return DefSubclassProc(hwnd, msg, wp, LPARAM(-1)),
            WM_SIZE => {
                shape(hwnd);
            }
            WM_NCDESTROY => {
                let _ = RemovePropW(hwnd, HEAD_PROP);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

/// Les trois panneaux d'une fenetre.
pub struct Native {
    pub top: HWND,
    head: Panel,
    body: Panel,
    foot: Panel,
    fonts: Fonts,
    shown: Option<(Doc, (i32, i32), u32)>,
}

impl Native {
    pub fn new(top: HWND, post: Rc<dyn Fn(Act)>) -> Result<Native, String> {
        let head = Panel::new(top, false, post.clone())?;
        let body = Panel::new(top, true, post.clone())?;
        let foot = Panel::new(top, false, post)?;
        head.captioned();
        head.lines(false, false);
        foot.lines(true, false);
        chrome::install(top);
        let dpi = unsafe { GetDpiForWindow(top) };
        Ok(Native { top, head, body, foot, fonts: Fonts::new(dpi), shown: None })
    }

    /// Les controles Windows vraiment crees dans le corps et le pied (l'essai --smoke-test : une page sans aucun
    /// controle n'est pas « dessinee », comme les fenetres vides de la 0.4.16).
    pub fn controls(&self) -> usize {
        self.body.st.borrow().controls.len() + self.foot.st.borrow().controls.len()
    }

    /// Dessine cette page (rien si elle n'a pas change, a la meme taille). `force` : la taille ou l'echelle a change.
    pub fn draw(&mut self, doc: &Doc, force: bool) {
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(self.top, &mut client);
        }
        let (w, h) = (client.right - client.left, client.bottom - client.top);
        let dpi = unsafe { GetDpiForWindow(self.top) };
        if !force && self.shown.as_ref().is_some_and(|(d, size, sd)| d == doc && *size == (w, h) && *sd == dpi) {
            return;
        }
        if self.fonts.scale != dpi.max(96) as f32 / 96.0 {
            self.fonts = Fonts::new(dpi);
        }
        // le clavier : le meme controle apres le redessin
        let focus = [&self.head, &self.body, &self.foot].iter().enumerate().find_map(|(i, p)| p.focused().map(|f| (i, f)));
        let s = self.fonts.scale;
        let px = |v: f32| (v * s).round() as i32;
        let mut head_nodes = vec![Node::Brand("Uppwind Link".into())];
        if let Some(v) = &doc.version {
            head_nodes.push(Node::Small(v.clone()));
        }
        head_nodes.push(Node::Space);
        head_nodes.extend(doc.head.iter().cloned());
        let head = vec![Node::Row(head_nodes)];
        let mut foot: Vec<Node> = vec![];
        if let Some((tone, t, _)) = &doc.toast {
            foot.push(Node::Note(*tone, vec![Node::Text(t.clone())]));
        }
        foot.extend(doc.foot.iter().cloned());
        let head_h = px(46.0);
        let rh = self.head.measure(&head, w, (px(20.0), 0), &self.fonts);
        let head_pad = (px(20.0), ((head_h - rh) / 2).max(0));
        let foot_pad = (px(18.0), px(16.0));
        chrome::set_head(self.top, head_h);
        let foot_h = if foot.is_empty() { 0 } else { self.foot.measure(&foot, w, foot_pad, &self.fonts) };
        self.head.place(0, 0, w, head_h);
        self.foot.place(0, h - foot_h, w, foot_h);
        self.body.place(0, head_h, w, (h - head_h - foot_h).max(0));
        self.head.build(&head, head_pad, &self.fonts, None);
        self.body.build(&doc.body, (px(22.0), px(16.0)), &self.fonts, None);
        self.foot.build(&foot, foot_pad, &self.fonts, doc.toast.as_ref().map(|t| t.2));
        if let Some((i, f)) = focus {
            [&self.head, &self.body, &self.foot][i].refocus(&f);
        }
        self.shown = Some((doc.clone(), (w, h), dpi));
    }
}
