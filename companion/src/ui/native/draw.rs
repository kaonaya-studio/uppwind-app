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
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{SetScrollInfo, DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("UppwindLinkPanel");
/// le premier identifiant des controles (les suivants : l'indice de leur geste)
const FIRST_ID: usize = 100;
const TOAST_TIMER: usize = 1;

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

const PAGE_BG: COLORREF = rgb(12, 8, 22);
const CARD_BG: COLORREF = rgb(22, 16, 38);
const CARD_LINE: COLORREF = rgb(52, 44, 72);
const INK: COLORREF = rgb(236, 230, 247);
const GREY: COLORREF = rgb(185, 176, 204);
/// le neon violet du site : texte des liens et des coches
const ACCENT: COLORREF = rgb(197, 155, 255);
/// le fond des boutons principaux
const NEON: COLORREF = rgb(155, 77, 255);
const DANGER: COLORREF = rgb(255, 94, 122);
const DANGER_FILL: COLORREF = rgb(190, 30, 45);
const CODE_BG: COLORREF = rgb(8, 5, 16);

fn tone_ink(t: Tone) -> COLORREF {
    match t {
        Tone::Plain => GREY,
        Tone::Ok => rgb(79, 227, 154),
        Tone::Warn => rgb(255, 192, 77),
        Tone::Bad => DANGER,
        Tone::Neon => ACCENT,
    }
}

fn tone_bg(t: Tone) -> COLORREF {
    match t {
        Tone::Plain => rgb(34, 28, 50),
        Tone::Ok => rgb(20, 44, 38),
        Tone::Warn => rgb(46, 36, 22),
        Tone::Bad => rgb(48, 22, 34),
        Tone::Neon => rgb(36, 22, 62),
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

impl Fonts {
    pub fn new(dpi: u32) -> Fonts {
        let scale = dpi.max(96) as f32 / 96.0;
        let f = |px: f32, weight: i32, face: PCWSTR| unsafe {
            CreateFontW(-(px * scale).round() as i32, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, face)
        };
        // la typo du site (Helvetica Neue LT Std) quand la machine l'a, sinon Segoe UI
        let ui = unsafe {
            let dc = GetDC(None);
            let probe = CreateFontW(-16, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("HelveticaNeueLT Std"));
            let old = SelectObject(dc, probe.into());
            let mut name = [0u16; 64];
            let n = GetTextFaceW(dc, Some(&mut name)) as usize;
            SelectObject(dc, old);
            let _ = DeleteObject(probe.into());
            ReleaseDC(None, dc);
            if String::from_utf16_lossy(&name[..n.min(63)]).starts_with("HelveticaNeue") { w!("HelveticaNeueLT Std") } else { w!("Segoe UI") }
        };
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
            normal: f(14.0, 400, ui),
            bold: f(14.0, 600, ui),
            small: f(12.5, 400, ui),
            small_bold: f(12.5, 600, ui),
            title: f(22.0, 600, ui),
            lede: f(15.0, 400, ui),
            mono: f(13.0, 400, w!("Consolas")),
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
}

/// Un rectangle de fond (une carte, une note), en coordonnees du contenu.
struct Fill {
    r: RECT,
    bg: COLORREF,
    line: Option<COLORREF>,
    /// la barre de gauche d'une note
    bar: Option<COLORREF>,
}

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
        let mut style = WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN;
        if scrollable {
            style |= WS_VSCROLL;
        }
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
        }));
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::into_raw(st.clone()) as isize);
            // barre de defilement sombre
            let _ = windows::Win32::UI::Controls::SetWindowTheme(hwnd, w!("DarkMode_Explorer"), PCWSTR::null());
        }
        Ok(Panel { hwnd, st })
    }

    pub fn lines(&self, top: bool, bottom: bool) {
        let mut s = self.st.borrow_mut();
        s.line_top = top;
        s.line_bottom = bottom;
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
        let w = self.client_w();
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

    fn sync_scroll(&self) {
        let st = self.st.borrow();
        if !st.scrollable {
            return;
        }
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut client);
        }
        let si = SCROLLINFO {
            cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS | SIF_DISABLENOSCROLL,
            nMin: 0,
            nMax: (st.content_h - 1).max(0),
            nPage: (client.bottom - client.top).max(0) as u32,
            nPos: st.scroll,
            nTrackPos: 0,
        };
        unsafe {
            SetScrollInfo(self.hwnd, SB_VERT, &si, true);
        }
    }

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
        self.add(w!("STATIC"), t, 0x0080 | 0x2000, RECT { left: x, top: y, right: x + w, bottom: y + h }, Paint { ink, bg, kind: None, font, track: 0 }, None);
        h
    }

    /// Le logo : UPPWIND en gras, LINK en Light (le mot du site), en capitales → sa hauteur.
    fn brand(&mut self, big: bool, x: i32, y: i32, w: i32, bg: COLORREF) -> i32 {
        let f = self.fonts;
        let (bold, light) = if big { (f.hero, f.hero_light) } else { (f.brand, f.brand_light) };
        let (track, gap, w1, w2) = self.brand_metrics(big);
        let mut put = |me: &mut Self, t: &str, font: HFONT, tr: i32, bx: i32, bw: i32| {
            let (_, h) = me.size(font, t, 100_000);
            let _ = ();
            me.add(w!("STATIC"), t, 0x0080 | 0x2000, RECT { left: bx, top: y, right: bx + bw, bottom: y + h }, Paint { ink: INK, bg, kind: None, font, track: tr }, None);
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
            _ => ((tw + self.px(28)).max(self.px(76)), self.px(30)),
        }
    }

    fn button(&mut self, label: &str, kind: Kind, disabled: bool, act: &Act, x: i32, y: i32, bg: COLORREF) -> (i32, i32) {
        let (w, h) = self.button_size(label, kind);
        let style = WS_TABSTOP.0 | BS_OWNERDRAW as u32;
        let h_ = self.add(w!("BUTTON"), label, style, RECT { left: x, top: y, right: x + w, bottom: y + h }, Paint { ink: INK, bg, kind: Some(kind), font: self.fonts.normal, track: 0 }, Some(act.clone()));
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
            Node::St(_, t) => fit(f.normal, &format!("\u{25cf}  {t}"), self.px(2)),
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
            Node::Key(t) => self.label(&t.to_uppercase(), f.small_bold, GREY, bg, x, y, w),
            Node::St(tone, t) => self.label(&format!("\u{25cf}  {t}"), f.normal, tone_ink(*tone), bg, x, y, w),
            Node::Code(t) => {
                let pad = self.px(8);
                let (_, th) = self.size(f.mono, t, w - 2 * pad);
                let h = th + self.px(8);
                self.fill(RECT { left: x, top: y, right: x + w, bottom: y + h }, CODE_BG, None, None);
                self.label(t, f.mono, INK, CODE_BG, x + pad, y + self.px(4), w - 2 * pad);
                h
            }
            Node::Note(tone, kids) => {
                let bar = self.px(3);
                let pad = self.px(10);
                let c = tone_bg(*tone);
                let gap = self.px(6);
                let create = self.create;
                self.create = false;
                let ih = self.stack(kids, 0, 0, w - 2 * pad - bar, c, gap);
                self.create = create;
                let h = ih + 2 * pad;
                self.fill(RECT { left: x, top: y, right: x + w, bottom: y + h }, c, None, Some(tone_ink(*tone)));
                self.stack(kids, x + bar + pad, y + pad, w - 2 * pad - bar, c, gap);
                h
            }
            Node::Card { tone, off: _, kids } => {
                let pad = self.px(12);
                let c = if *tone == Tone::Neon { tone_bg(Tone::Neon) } else { CARD_BG };
                let line = if *tone == Tone::Neon { rgb(110, 70, 190) } else { CARD_LINE };
                let gap = self.px(6);
                let create = self.create;
                self.create = false;
                let ih = self.stack(kids, 0, 0, w - 2 * pad, c, gap);
                self.create = create;
                let h = ih + 2 * pad;
                self.fill(RECT { left: x, top: y, right: x + w, bottom: y + h }, c, Some(line), None);
                self.stack(kids, x + pad, y + pad, w - 2 * pad, c, gap);
                h
            }
            Node::Check { label, sub, on, disabled, act } => {
                let box_w = self.px(22);
                let (_, th) = self.size(f.bold, label, w - box_w);
                let h = th.max(self.px(20)) + self.px(2);
                // BS_CHECKBOX (la case suit ce que dit le compagnon, pas le clic) | BS_MULTILINE
                let style = WS_TABSTOP.0 | BS_CHECKBOX as u32 | BS_MULTILINE as u32;
                let b = self.add(w!("BUTTON"), label, style, RECT { left: x, top: y, right: x + w, bottom: y + h }, Paint { ink: INK, bg, kind: None, font: f.bold, track: 0 }, Some(act.clone()));
                if let Some(b) = b {
                    unsafe {
                        SendMessageW(b, BM_SETCHECK, Some(WPARAM(if *on { 1 } else { 0 })), None);
                        if *disabled {
                            let _ = EnableWindow(b, false);
                        }
                    }
                }
                let mut total = h;
                if let Some(s) = sub {
                    total += self.px(2);
                    total += self.label(s, f.small, GREY, bg, x + box_w, y + total, w - box_w);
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
                let key_w = self.px(128);
                let gap = self.px(14);
                let mut cy = y;
                for (i, (k, v)) in cells.iter().enumerate() {
                    if i > 0 {
                        cy += gap / 2;
                        self.fill(RECT { left: x, top: cy, right: x + w, bottom: cy + 1 }, CARD_LINE, None, None);
                        cy += gap / 2;
                    }
                    let kh = self.label(k, f.bold, INK, bg, x, cy, key_w - self.px(8));
                    let vh = self.stack(v, x + key_w, cy, w - key_w, bg, self.px(6));
                    cy += kh.max(vh);
                }
                cy - y
            }
        }
    }

    fn fill(&mut self, r: RECT, bg: COLORREF, line: Option<COLORREF>, bar: Option<COLORREF>) {
        if self.create {
            self.st.fills.push(Fill { r, bg, line, bar });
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
            if st.paints.get(&(target.0 as isize)).is_some_and(|p| p.kind == Some(Kind::Link)) {
                if let Ok(c) = LoadCursorW(None, IDC_HAND) {
                    SetCursor(Some(c));
                    return LRESULT(1);
                }
            }
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut client = RECT::default();
            let _ = GetClientRect(hwnd, &mut client);
            let bg = st.bg;
            let b = st.brush(bg);
            FillRect(dc, &client, b);
            let scroll = st.scroll;
            let fills: Vec<(RECT, COLORREF, Option<COLORREF>, Option<COLORREF>)> = st.fills.iter().map(|f| (f.r, f.bg, f.line, f.bar)).collect();
            for (r, c, line, bar) in fills {
                let r = RECT { left: r.left, top: r.top - scroll, right: r.right, bottom: r.bottom - scroll };
                let b = st.brush(c);
                FillRect(dc, &r, b);
                if let Some(l) = line {
                    let b = st.brush(l);
                    FrameRect(dc, &r, b);
                }
                if let Some(c) = bar {
                    let w = ((r.right - r.left) / 200).max(3);
                    let b = st.brush(c);
                    FillRect(dc, &RECT { left: r.left, top: r.top, right: r.left + w, bottom: r.bottom }, b);
                }
            }
            let line = st.brush(CARD_LINE);
            if st.line_bottom {
                FillRect(dc, &RECT { left: 0, top: client.bottom - 1, right: client.right, bottom: client.bottom }, line);
            }
            if st.line_top {
                FillRect(dc, &RECT { left: 0, top: 0, right: client.right, bottom: 1 }, line);
            }
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_VSCROLL | WM_MOUSEWHEEL if st.scrollable => {
            let mut client = RECT::default();
            let _ = GetClientRect(hwnd, &mut client);
            let page = client.bottom - client.top;
            let max = (st.content_h - page).max(0);
            let step = st.wheel_step;
            let pos = if msg == WM_MOUSEWHEEL {
                let delta = hi(wp.0) as u16 as i16 as i32;
                st.scroll - delta * step / 120
            } else {
                match SCROLLBAR_COMMAND(lo(wp.0) as i32) {
                    SB_LINEUP => st.scroll - step / 2,
                    SB_LINEDOWN => st.scroll + step / 2,
                    SB_PAGEUP => st.scroll - page,
                    SB_PAGEDOWN => st.scroll + page,
                    SB_TOP => 0,
                    SB_BOTTOM => max,
                    SB_THUMBTRACK | SB_THUMBPOSITION => hi(wp.0) as i32,
                    _ => st.scroll,
                }
            }
            .clamp(0, max);
            if pos != st.scroll {
                st.scroll = pos;
                let si = SCROLLINFO { cbSize: std::mem::size_of::<SCROLLINFO>() as u32, fMask: SIF_POS, nPos: pos, ..Default::default() };
                SetScrollInfo(hwnd, SB_VERT, &si, true);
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

/// Un bouton principal, un bouton qui retire, un lien : dessines ici (WM_DRAWITEM).
unsafe fn draw_button(di: &DRAWITEMSTRUCT, p: Option<Paint>, st: &mut PanelState) {
    let Some(p) = p else { return };
    let dc = di.hDC;
    let r = di.rcItem;
    let disabled = (di.itemState.0 & ODS_DISABLED.0) != 0;
    let pressed = (di.itemState.0 & ODS_SELECTED.0) != 0;
    let focus = (di.itemState.0 & ODS_FOCUS.0) != 0;
    let parent_bg = p.bg;
    let bg_brush = st.brush(parent_bg);
    FillRect(dc, &r, bg_brush);
    // (haut du degrade, bas du degrade, bord, halo)
    let (look, ink): (Option<(COLORREF, COLORREF, COLORREF, Option<COLORREF>)>, COLORREF) = match p.kind {
        Some(Kind::Normal) => (
            Some(if disabled {
                (rgb(26, 21, 40), rgb(20, 16, 32), rgb(42, 36, 60), None)
            } else if pressed {
                (rgb(40, 32, 62), rgb(54, 44, 82), rgb(110, 92, 150), None)
            } else {
                (rgb(52, 43, 76), rgb(32, 26, 50), rgb(84, 72, 114), None)
            }),
            if disabled { GREY } else { INK },
        ),
        Some(Kind::Primary) => (
            Some(if disabled {
                (rgb(52, 36, 84), rgb(40, 28, 66), rgb(70, 50, 112), None)
            } else if pressed {
                (rgb(88, 44, 160), rgb(130, 66, 226), rgb(197, 155, 255), None)
            } else {
                (rgb(136, 68, 236), rgb(82, 40, 156), rgb(176, 120, 255), Some(rgb(34, 20, 60)))
            }),
            if disabled { GREY } else { rgb(255, 255, 255) },
        ),
        Some(Kind::Danger) => (
            Some(if disabled {
                (rgb(60, 28, 40), rgb(46, 22, 32), rgb(80, 40, 54), None)
            } else if pressed {
                (rgb(100, 28, 46), rgb(150, 44, 70), rgb(255, 94, 122), None)
            } else {
                (rgb(168, 52, 80), rgb(104, 28, 48), rgb(238, 98, 128), Some(rgb(42, 18, 28)))
            }),
            if disabled { GREY } else { rgb(255, 255, 255) },
        ),
        _ => (None, if disabled { GREY } else { ACCENT }),
    };
    if let Some((top, bottom, edge, glow)) = look {
        let mut body = r;
        if let Some(g) = glow {
            // un halo : un liseré tres sombre autour du bouton, comme le box-shadow du site
            let gp = CreatePen(PS_SOLID, 1, g);
            let old_p = SelectObject(dc, gp.into());
            let old_b = SelectObject(dc, GetStockObject(NULL_BRUSH));
            let rr = (r.bottom - r.top) / 3;
            let _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, rr, rr);
            SelectObject(dc, old_b);
            SelectObject(dc, old_p);
            let _ = DeleteObject(gp.into());
            body = RECT { left: r.left + 2, top: r.top + 2, right: r.right - 2, bottom: r.bottom - 2 };
        }
        let rr = ((body.bottom - body.top) as f32 * 0.42) as i32;
        let clip = CreateRoundRectRgn(body.left, body.top, body.right + 1, body.bottom + 1, rr, rr);
        SelectClipRgn(dc, Some(clip));
        let span = (body.bottom - body.top).max(1);
        let lerp = |a: u8, b: u8, i: i32| (a as i32 + (b as i32 - a as i32) * i / span) as u8;
        let (t0, b0) = (top.0, bottom.0);
        for i in 0..span {
            let c = rgb(
                lerp((t0 & 0xff) as u8, (b0 & 0xff) as u8, i),
                lerp(((t0 >> 8) & 0xff) as u8, ((b0 >> 8) & 0xff) as u8, i),
                lerp(((t0 >> 16) & 0xff) as u8, ((b0 >> 16) & 0xff) as u8, i),
            );
            let line = RECT { left: body.left, top: body.top + i, right: body.right, bottom: body.top + i + 1 };
            let br = CreateSolidBrush(c);
            FillRect(dc, &line, br);
            let _ = DeleteObject(br.into());
        }
        SelectClipRgn(dc, None);
        let _ = DeleteObject(clip.into());
        // le bord (1 px), le haut un peu plus clair : un reflet
        let pen = CreatePen(PS_SOLID, 1, edge);
        let old_p = SelectObject(dc, pen.into());
        let old_b = SelectObject(dc, GetStockObject(NULL_BRUSH));
        let _ = RoundRect(dc, body.left, body.top, body.right, body.bottom, rr, rr);
        SelectObject(dc, old_b);
        SelectObject(dc, old_p);
        let _ = DeleteObject(pen.into());
    }
    let mut t = wide(&window_text(di.hwndItem));
    let old_f = SelectObject(dc, p.font.into());
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, ink);
    let mut tr = r;
    DrawTextW(dc, &mut t, &mut tr, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(dc, old_f);
    if focus {
        let mut fr = r;
        let i = 2;
        fr.left += i;
        fr.top += i;
        fr.right -= i;
        fr.bottom -= i;
        let _ = DrawFocusRect(dc, &fr);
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
        head.lines(false, true);
        foot.lines(true, false);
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
        let head_pad = (px(20.0), px(12.0));
        let foot_pad = (px(20.0), px(12.0));
        let head_h = self.head.measure(&head, w, head_pad, &self.fonts).max(px(52.0));
        let foot_h = if foot.is_empty() { 0 } else { self.foot.measure(&foot, w, foot_pad, &self.fonts) };
        self.head.place(0, 0, w, head_h);
        self.foot.place(0, h - foot_h, w, foot_h);
        self.body.place(0, head_h, w, (h - head_h - foot_h).max(0));
        self.head.build(&head, head_pad, &self.fonts, None);
        self.body.build(&doc.body, (px(24.0), px(18.0)), &self.fonts, None);
        self.foot.build(&foot, foot_pad, &self.fonts, doc.toast.as_ref().map(|t| t.2));
        if let Some((i, f)) = focus {
            [&self.head, &self.body, &self.foot][i].refocus(&f);
        }
        self.shown = Some((doc.clone(), (w, h), dpi));
    }
}

/// La largeur de la barre de defilement (pour les essais de mise en page).
#[allow(dead_code)]
pub fn scrollbar_w(dpi: u32) -> i32 {
    unsafe { GetSystemMetricsForDpi(SM_CXVSCROLL, dpi) }
}
