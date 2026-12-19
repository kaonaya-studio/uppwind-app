// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Uppwind
//! (0.4.21) Des formes lisses pour les fenetres natives : coins arrondis, ronds, traits fins, icones. GDI trace des
//! coins en escalier ; GDI+ (gdiplus.dll, fourni par Windows) les adoucit. Rien d'autre n'est charge : pas de moteur web.

use windows::Win32::Foundation::COLORREF;
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::Graphics::GdiPlus::*;

/// Une couleur et son opacite (0 a 255) → l'entier ARGB de GDI+.
pub fn argb(c: COLORREF, alpha: u8) -> u32 {
    let (r, g, b) = (c.0 & 0xff, (c.0 >> 8) & 0xff, (c.0 >> 16) & 0xff);
    (alpha as u32) << 24 | r << 16 | g << 8 | b
}

fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let mut token = 0usize;
        let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
        let mut out = GdiplusStartupOutput::default();
        let _ = GdiplusStartup(&mut token, &input, &mut out);
    });
}

/// Un pinceau de dessin sur un contexte Windows : tout est lisse tant qu'il vit.
pub struct Gfx {
    g: *mut GpGraphics,
}

impl Gfx {
    pub fn new(dc: HDC) -> Option<Gfx> {
        start();
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        unsafe {
            if GdipCreateFromHDC(dc, &mut g) != Ok || g.is_null() {
                return None;
            }
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        }
        Some(Gfx { g })
    }

    /// Un rectangle aux coins arrondis (rayon `r`), plein et/ou contourne (trait de 1 px au bord interieur).
    pub fn round_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: Option<u32>, stroke: Option<(u32, f32)>) {
        unsafe {
            let mut path: *mut GpPath = std::ptr::null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path) != Ok {
                return;
            }
            // le trait est centre sur le contour : on rentre de la moitie de son epaisseur
            let inset = stroke.map(|s| s.1 / 2.0).unwrap_or(0.0);
            let (x, y, w, h) = (x + inset, y + inset, w - 2.0 * inset, h - 2.0 * inset);
            let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
            let d = r * 2.0;
            if d <= 0.5 {
                GdipAddPathLine(path, x, y, x + w, y);
                GdipAddPathLine(path, x + w, y, x + w, y + h);
                GdipAddPathLine(path, x + w, y + h, x, y + h);
            } else {
                GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
                GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
                GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
                GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            }
            GdipClosePathFigure(path);
            if let Some(c) = fill {
                let mut b: *mut GpSolidFill = std::ptr::null_mut();
                if GdipCreateSolidFill(c, &mut b) == Ok {
                    GdipFillPath(self.g, b as *mut GpBrush, path);
                    GdipDeleteBrush(b as *mut GpBrush);
                }
            }
            if let Some((c, wd)) = stroke {
                let mut p: *mut GpPen = std::ptr::null_mut();
                if GdipCreatePen1(c, wd, UnitPixel, &mut p) == Ok {
                    GdipDrawPath(self.g, p, path);
                    GdipDeletePen(p);
                }
            }
            GdipDeletePath(path);
        }
    }

    pub fn ellipse(&self, x: f32, y: f32, w: f32, h: f32, fill: Option<u32>, stroke: Option<(u32, f32)>) {
        unsafe {
            if let Some(c) = fill {
                let mut b: *mut GpSolidFill = std::ptr::null_mut();
                if GdipCreateSolidFill(c, &mut b) == Ok {
                    GdipFillEllipse(self.g, b as *mut GpBrush, x, y, w, h);
                    GdipDeleteBrush(b as *mut GpBrush);
                }
            }
            if let Some((c, wd)) = stroke {
                let mut p: *mut GpPen = std::ptr::null_mut();
                if GdipCreatePen1(c, wd, UnitPixel, &mut p) == Ok {
                    GdipDrawEllipse(self.g, p, x, y, w, h);
                    GdipDeletePen(p);
                }
            }
        }
    }

    fn pen(&self, c: u32, wd: f32) -> *mut GpPen {
        let mut p: *mut GpPen = std::ptr::null_mut();
        unsafe {
            if GdipCreatePen1(c, wd, UnitPixel, &mut p) == Ok {
                GdipSetPenLineCap197819(p, LineCapRound, LineCapRound, DashCapRound);
                GdipSetPenLineJoin(p, LineJoinRound);
            }
        }
        p
    }

    /// Une ligne brisee (la coche, la croix, les traits des icones), bouts arrondis.
    pub fn polyline(&self, pts: &[(f32, f32)], c: u32, wd: f32) {
        if pts.len() < 2 {
            return;
        }
        let v: Vec<PointF> = pts.iter().map(|p| PointF { X: p.0, Y: p.1 }).collect();
        unsafe {
            let p = self.pen(c, wd);
            if !p.is_null() {
                GdipDrawLines(self.g, p, v.as_ptr(), v.len() as i32);
                GdipDeletePen(p);
            }
        }
    }

    /// Un polygone ferme, contourne.
    pub fn polygon(&self, pts: &[(f32, f32)], c: u32, wd: f32) {
        let v: Vec<PointF> = pts.iter().map(|p| PointF { X: p.0, Y: p.1 }).collect();
        unsafe {
            let p = self.pen(c, wd);
            if !p.is_null() {
                GdipDrawPolygon(self.g, p, v.as_ptr(), v.len() as i32);
                GdipDeletePen(p);
            }
        }
    }

    /// Un arc d'ellipse (angles en degres, 0 = a droite, dans le sens des aiguilles).
    pub fn arc(&self, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32, c: u32, wd: f32) {
        unsafe {
            let p = self.pen(c, wd);
            if !p.is_null() {
                GdipDrawArc(self.g, p, x, y, w, h, start, sweep);
                GdipDeletePen(p);
            }
        }
    }
}

impl Drop for Gfx {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteGraphics(self.g);
        }
    }
}

/// Les icones des sections de la fenetre d'etat : de petits traits dans une grille de 16, tracés a l'echelle `s`
/// depuis (x, y). Pas d'emoji, pas de police d'icones : des formes.
pub fn icon(g: &Gfx, name: &str, x: f32, y: f32, s: f32, color: u32, bg: u32) {
    let p = |a: f32, b: f32| (x + a * s, y + b * s);
    let wd = (1.3 * s).max(1.0);
    match name {
        // un ecran sur son pied
        "remote" => {
            g.round_rect(x + 2.0 * s, y + 3.0 * s, 12.0 * s, 8.0 * s, 1.5 * s, None, Some((color, wd)));
            g.polyline(&[p(5.5, 13.5), p(10.5, 13.5)], color, wd);
            g.polyline(&[p(8.0, 11.0), p(8.0, 13.5)], color, wd);
        }
        // deux maillons
        "studio" => {
            let cap = |cx: f32, cy: f32| {
                // un maillon : une gelule inclinee a 45 degres
                let (len, rad) = (3.2f32, 2.4f32);
                let mut v: Vec<(f32, f32)> = vec![];
                let ang = -std::f32::consts::FRAC_PI_4;
                let (ca, sa) = (ang.cos(), ang.sin());
                let mut push = |lx: f32, ly: f32| {
                    let (rx, ry) = (lx * ca - ly * sa, lx * sa + ly * ca);
                    v.push(p(cx + rx, cy + ry));
                };
                for i in 0..=12 {
                    let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 12.0;
                    push(len + rad * a.cos(), rad * a.sin());
                }
                for i in 0..=12 {
                    let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 12.0;
                    push(-len + rad * a.cos(), rad * a.sin());
                }
                g.polygon(&v, color, wd);
            };
            cap(5.6, 10.4);
            cap(10.4, 5.6);
        }
        // trois reglettes
        "daw" => {
            for (i, (cx, cy)) in [(5.5f32, 4.0f32), (10.5, 8.0), (6.5, 12.0)].iter().enumerate() {
                let _ = i;
                g.polyline(&[p(2.5, *cy), p(13.5, *cy)], color, wd);
                g.ellipse(x + (cx - 1.5) * s, y + (cy - 1.5) * s, 3.0 * s, 3.0 * s, Some(bg), Some((color, wd)));
            }
        }
        // une prise MIDI a cinq broches
        "midi" => {
            g.ellipse(x + 2.5 * s, y + 2.5 * s, 11.0 * s, 11.0 * s, None, Some((color, wd)));
            for (a, b) in [(8.0f32, 5.0f32), (5.0, 6.8), (11.0, 6.8), (5.9, 10.2), (10.1, 10.2)] {
                g.ellipse(x + (a - 0.55) * s, y + (b - 0.55) * s, 1.1 * s, 1.1 * s, Some(color), None);
            }
        }
        // un haut-parleur et ses ondes
        "sound" => {
            g.polygon(&[p(2.5, 6.2), p(4.9, 6.2), p(8.4, 3.5), p(8.4, 12.5), p(4.9, 9.8), p(2.5, 9.8)], color, wd);
            g.arc(x + 7.0 * s, y + 4.9 * s, 5.0 * s, 6.2 * s, -55.0, 110.0, color, wd);
            g.arc(x + 7.6 * s, y + 2.6 * s, 7.4 * s, 10.8 * s, -50.0, 100.0, color, wd);
        }
        // une bulle de conversation
        "discord" => {
            g.polygon(
                &[p(3.0, 4.4), p(3.5, 3.4), p(4.6, 3.0), p(11.4, 3.0), p(12.5, 3.4), p(13.0, 4.4), p(13.0, 9.4), p(12.5, 10.4), p(11.4, 10.8), p(8.0, 10.8), p(5.0, 13.2), p(5.0, 10.8), p(4.6, 10.8), p(3.5, 10.4), p(3.0, 9.4)],
                color,
                wd,
            );
        }
        // un point d'interrogation dans un rond
        "help" => {
            g.ellipse(x + 2.5 * s, y + 2.5 * s, 11.0 * s, 11.0 * s, None, Some((color, wd)));
            g.arc(x + 6.0 * s, y + 5.0 * s, 4.0 * s, 3.4 * s, 180.0, 230.0, color, wd);
            g.polyline(&[p(8.0, 8.4), p(8.0, 9.2)], color, wd);
            g.ellipse(x + 7.5 * s, y + 10.5 * s, 1.0 * s, 1.0 * s, Some(color), None);
        }
        // les reglages : un rond et ses dents
        _ => {
            g.ellipse(x + 5.5 * s, y + 5.5 * s, 5.0 * s, 5.0 * s, None, Some((color, wd)));
        }
    }
}
