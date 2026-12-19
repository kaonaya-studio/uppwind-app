// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Uppwind
//! (29 nov., 0.4.18) Les fenetres du compagnon sous Windows, sans WebView2 : une fenetre tao et des controles Windows
//! standard (draw.rs), dessines d'apres la page de view.rs. La 0.4.17 lancait msedgewebview2.exe (une dizaine de
//! processus, une ecriture dans leur memoire, la lecture d'IdentityCRL) : ce que les bacs a sable d'analyse prennent
//! pour un logiciel malveillant. Ici, aucun moteur web, aucun processus de plus, aucun dossier de donnees.
//!
//! Le reste ne change pas : pages.rs decide (les memes `View`), ipc.rs filtre. Chaque clic devient la meme commande
//! JSON que la page web envoyait (`{"cmd":…}`), qui repasse par ipc::parse ; chaque message du compagnon (`Out::Send`)
//! va a view.rs comme il allait a window.__uwl.recv. La fenetre s'ouvre en envoyant « init » et dit « ready » apres sa
//! premiere vraie page, comme la page web.
//!
//! Differences avec la 0.4.17 : la fenetre d'etat garde le cadre de Windows (Reduire, Agrandir, Fermer) au lieu de
//! sa barre dessinee, et le bouton Settings est dans sa tete ; l'allure est celle de Windows (claire).

mod aa;
pub mod draw;
pub mod view;

use super::ipc::{self, Request};
use super::pages::{run_job, Done, Out, View};
use super::{copy_text, message_box, open_url, shot_later, shot_path};
use serde_json::Value;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::platform::run_return::EventLoopExtRunReturn;
use tao::platform::windows::{EventLoopBuilderExtWindows, IconExtWindows, WindowExtWindows};
use tao::window::{Icon, Window, WindowBuilder};
use view::{Act, Renderer};
use windows::Win32::Foundation::HWND;

/// Ce qui reveille la boucle des fenetres.
pub enum UserEvent {
    /// une commande d'une fenetre (le meme JSON que la page web envoyait)
    Ipc(String),
    /// une ligne de progression d'un travail en cours
    Progress(String),
    /// un travail fini
    Done(Done),
    /// l'icone : montrer la fenetre d'etat (un 2e lancement, un clic)
    Show,
    /// l'icone : quitter (le menu, une mise a jour qui remplace ce compagnon)
    Quit,
    Menu(tray_icon::menu::MenuId),
    Tray(tray_icon::TrayIconEvent),
    /// un clic dans une fenetre (draw.rs), ou la touche Echap
    Act(Act),
}

thread_local! {
    /// les fenetres de ce fil (leur HWND) et leur boucle : pour les touches (key_hook)
    static TOPS: RefCell<Vec<(isize, EventLoopProxy<UserEvent>)>> = const { RefCell::new(Vec::new()) };
}

/// Tab (et Maj+Tab) passe d'un controle a l'autre, Entree presse le bouton qui a le clavier, Echap va a la page
/// (la fenetre d'etat : ferme Settings, puis la fenetre). Avant que tao ne distribue le message.
fn key_hook(msg: *const core::ffi::c_void) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, GetKeyState, SetFocus, VIRTUAL_KEY, VK_ESCAPE, VK_RETURN, VK_SHIFT, VK_TAB};
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetClassNameW, GetNextDlgTabItem, SendMessageW, BM_CLICK, GA_ROOT, MSG, WM_KEYDOWN};
    let m = unsafe { &*(msg as *const MSG) };
    if m.message != WM_KEYDOWN {
        return false;
    }
    let top = unsafe { GetAncestor(m.hwnd, GA_ROOT) };
    TOPS.with(|t| {
        let t = t.borrow();
        let Some((_, proxy)) = t.iter().find(|(h, _)| *h == top.0 as isize) else { return false };
        match VIRTUAL_KEY(m.wParam.0 as u16) {
            VK_ESCAPE => {
                let _ = proxy.send_event(UserEvent::Act(Act::Escape));
                true
            }
            VK_TAB => unsafe {
                let back = GetKeyState(VK_SHIFT.0 as i32) < 0;
                let f = GetFocus();
                let from = (!f.is_invalid() && f != top).then_some(f);
                if let Ok(next) = GetNextDlgTabItem(top, from, back) {
                    let _ = SetFocus(Some(next));
                }
                true
            },
            VK_RETURN => unsafe {
                let f = GetFocus();
                let mut class = [0u16; 16];
                let n = GetClassNameW(f, &mut class);
                if String::from_utf16_lossy(&class[..n.max(0) as usize]).eq_ignore_ascii_case("button") {
                    SendMessageW(f, BM_CLICK, None, None);
                    true
                } else {
                    false
                }
            },
            _ => false,
        }
    })
}

/// La boucle des fenetres, sur un fil a elle (pas le fil principal), comme avant ; le reste du compagnon garde son
/// MTA (capture::keep_com_alive, les connexions, --setup).
pub fn event_loop() -> EventLoop<UserEvent> {
    let mut b = EventLoopBuilder::<UserEvent>::with_user_event();
    b.with_any_thread(true);
    b.with_msg_hook(key_hook);
    b.build()
}

/// Une fenetre et sa page. L'ordre des champs est l'ordre de destruction : les controles, puis la fenetre.
pub struct UiWindow {
    ui: RefCell<Ui>,
    pub window: Window,
    pub page: ipc::Page,
}

struct Ui {
    r: Renderer,
    native: draw::Native,
    proxy: EventLoopProxy<UserEvent>,
    ready_sent: bool,
}

impl Ui {
    fn redraw(&mut self, force: bool) {
        let d = self.r.doc();
        self.native.draw(&d, force);
    }
}

impl UiWindow {
    pub fn open(target: &EventLoopWindowTarget<UserEvent>, view: &dyn View, proxy: &EventLoopProxy<UserEvent>) -> Result<UiWindow, String> {
        let (w, h) = view.size();
        let mut wb = WindowBuilder::new()
            .with_title(view.title())
            .with_inner_size(LogicalSize::new(w, h))
            .with_min_inner_size(LogicalSize::new(520.0, 420.0))
            // (0.4.21) pas de barre de titre ni de cadre de Windows : la tete de la page porte Reduire, Agrandir, Fermer
            .with_decorations(false)
            .with_visible(false);
        // l'icone des ressources de l'exe
        if let Ok(icon) = Icon::from_resource(1, None) {
            wb = wb.with_window_icon(Some(icon));
        }
        let window = wb.build(target).map_err(|e| format!("cannot open a window ({e})"))?;
        if let Some(m) = window.current_monitor() {
            let (ms, mp, ws) = (m.size(), m.position(), window.outer_size());
            window.set_outer_position(PhysicalPosition::new(mp.x + (ms.width as i32 - ws.width as i32) / 2, mp.y + (ms.height as i32 - ws.height as i32) / 2));
        }
        let top = HWND(window.hwnd() as *mut core::ffi::c_void);
        let p = proxy.clone();
        let post: Rc<dyn Fn(Act)> = Rc::new(move |a: Act| {
            let _ = p.send_event(UserEvent::Act(a));
        });
        let native = draw::Native::new(top, post)?;
        let page = view.page();
        let mut ui = Ui { r: Renderer::new(page), native, proxy: proxy.clone(), ready_sent: false };
        ui.redraw(true);
        TOPS.with(|t| t.borrow_mut().push((top.0 as isize, proxy.clone())));
        // la page web demandait son etat en arrivant
        let _ = proxy.send_event(UserEvent::Ipc(r#"{"cmd":"init"}"#.into()));
        window.set_visible(true);
        window.set_focus();
        Ok(UiWindow { ui: RefCell::new(ui), window, page })
    }

    /// Un message du compagnon (ce qu'allait a window.__uwl.recv).
    pub fn send(&self, v: &Value) {
        let mut ui = self.ui.borrow_mut();
        let drawn = ui.r.recv(v);
        ui.redraw(false);
        // « ready » : une vraie page, et des controles a l'ecran (CreateWindowExW peut echouer sans bruit)
        if drawn && !ui.ready_sent && ui.native.controls() > 0 {
            ui.ready_sent = true;
            let _ = ui.proxy.send_event(UserEvent::Ipc(r#"{"cmd":"ready"}"#.into()));
        }
    }

    /// Un clic : l'etat local, le redessin, puis les commandes (par la boucle, comme window.ipc.postMessage).
    pub fn act(&self, a: Act) {
        let mut ui = self.ui.borrow_mut();
        let cmds = ui.r.act(&a);
        ui.redraw(false);
        for c in cmds {
            let _ = ui.proxy.send_event(UserEvent::Ipc(c));
        }
    }

    /// Les controles Windows a l'ecran (corps et pied).
    pub fn controls(&self) -> usize {
        self.ui.borrow().native.controls()
    }

    /// La fenetre a change de taille ou d'echelle.
    pub fn relayout(&self) {
        self.ui.borrow_mut().redraw(true);
    }

    /// Reduire, Agrandir, Fermer, demandes par la page (la tete de la fenetre les dessine).
    fn window_action(&self, a: super::ipc::WinAction) {
        use super::ipc::WinAction;
        match a {
            WinAction::Minimize => self.window.set_minimized(true),
            WinAction::Maximize => self.window.set_maximized(!self.window.is_maximized()),
            WinAction::Drag | WinAction::Resize(_) => {}
        }
    }

    pub fn focus(&self) {
        self.window.set_minimized(false);
        self.window.set_visible(true);
        self.window.set_focus();
    }
}

impl Drop for UiWindow {
    fn drop(&mut self) {
        let top = self.window.hwnd() as isize;
        TOPS.with(|t| t.borrow_mut().retain(|(h, _)| *h != top));
    }
}

/// Ce que fait une liste d'effets d'une page → true : fermer la fenetre.
pub fn apply(outs: Vec<Out>, win: &UiWindow, proxy: &EventLoopProxy<UserEvent>, exit_code: &mut i32) -> bool {
    let mut close = false;
    for o in outs {
        match o {
            Out::Send(v) => win.send(&v),
            Out::Open(l) => open_url(l.url()),
            Out::Copy(s) => {
                if let Err(e) = copy_text(&s) {
                    win.send(&serde_json::json!({ "type": "error", "message": format!("Could not copy: {e}.") }));
                }
            }
            Out::Close => close = true,
            Out::Window(a) => win.window_action(a),
            Out::Exit(c) => {
                *exit_code = c;
                close = true;
            }
            Out::Run(job) => {
                let p = proxy.clone();
                std::thread::spawn(move || {
                    let p2 = p.clone();
                    let done = run_job(job, &move |line: &str| {
                        let _ = p2.send_event(UserEvent::Progress(line.to_string()));
                    });
                    let _ = p.send_event(UserEvent::Done(done));
                });
            }
        }
    }
    close
}

/// Une fenetre seule (l'installation, la desinstallation), jusqu'a sa fermeture → le code de sortie. `smoke` :
/// l'essai, qui se ferme 3 s apres que la page s'est dessinee (et echoue si elle ne le fait pas en 25 s).
pub fn run_window(view: Box<dyn View + Send>, smoke: bool) -> i32 {
    std::thread::spawn(move || run_window_here(view, smoke)).join().unwrap_or(1)
}

fn run_window_here(mut view: Box<dyn View + Send>, smoke: bool) -> i32 {
    let mut event_loop = event_loop();
    let proxy = event_loop.create_proxy();
    let win = match UiWindow::open(&event_loop, view.as_ref(), &proxy) {
        Ok(w) => w,
        Err(e) => {
            // la console est deja cachee (un double-clic) : le dire dans une boite
            eprintln!("{e}");
            if !smoke {
                message_box("Uppwind Link", &format!("This window could not open ({e})."));
            }
            return 1;
        }
    };
    let t0 = Instant::now();
    let mut code = 0;
    let mut deadline = smoke.then(|| t0 + Duration::from_secs(25));
    let mut rendered = false;
    event_loop.run_return(|event, _target, cf| {
        *cf = match deadline {
            Some(d) => ControlFlow::WaitUntil(d),
            None => ControlFlow::Wait,
        };
        let outs = match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                if !rendered {
                    eprintln!("smoke test: the page did not draw itself within 25 s");
                    code = 1;
                }
                *cf = ControlFlow::Exit;
                return;
            }
            Event::UserEvent(UserEvent::Ipc(raw)) => match ipc::parse(win.page, &raw) {
                Ok(Request::Ready) => {
                    if smoke && !rendered {
                        println!("smoke test: the {} window drew itself in {} ms ({} native Windows controls)", win.page.name(), t0.elapsed().as_millis(), win.controls());
                        deadline = Some(Instant::now() + Duration::from_secs(3));
                        *cf = ControlFlow::WaitUntil(deadline.unwrap());
                        if let Some(p) = shot_path() {
                            shot_later(win.window.hwnd() as u64, p);
                        }
                    }
                    rendered = true;
                    vec![]
                }
                Ok(req) => view.on_request(req),
                Err(e) => {
                    crate::log(&format!("ui: refused a message from the window ({e})"));
                    vec![Out::Send(serde_json::json!({ "type": "error", "message": "That did not work." }))]
                }
            },
            Event::UserEvent(UserEvent::Act(a)) => {
                win.act(a);
                vec![]
            }
            Event::UserEvent(UserEvent::Progress(l)) => view.on_progress(l),
            Event::UserEvent(UserEvent::Done(d)) => view.on_done(d),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => view.on_request(Request::Close),
            Event::WindowEvent { event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }, .. } => {
                win.relayout();
                vec![]
            }
            _ => vec![],
        };
        if apply(outs, &win, &proxy, &mut code) {
            *cf = ControlFlow::Exit;
        }
    });
    drop(win);
    code
}

pub fn run_page(view: Box<dyn View + Send>) -> i32 {
    run_window(view, false)
}

/// --smoke-test [wizard|status|uninstall] : la vraie fenetre s'ouvre, se dessine, se ferme apres 3 s. Rien ne
/// s'installe ni ne se desinstalle (la page refuse ces gestes).
pub fn smoke_test(kind: &str) -> i32 {
    match kind {
        "wizard" => match crate::wizard::detect(None) {
            Ok(m) => run_window(Box::new(super::pages::WizardPage::new(crate::wizard::steps::Wizard::new(m)).smoke()), true),
            Err(e) => {
                eprintln!("{e}");
                1
            }
        },
        "uninstall" => run_window(Box::new(super::pages::UninstallPage::new().smoke()), true),
        "status" => crate::tray::smoke(),
        other => {
            eprintln!("--smoke-test is wizard, status or uninstall (not {other})");
            2
        }
    }
}

/// Une date en heure locale : « 29 Nov 2026, 18:33 » (« Paired · last connected … »).
pub fn local_time(secs: u64) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    // 100 ns depuis 1601
    let t = (secs + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        if FileTimeToSystemTime(&ft, &mut utc).is_err() || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err() {
            return String::new();
        }
    }
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let m = MONTHS.get((local.wMonth as usize).wrapping_sub(1)).copied().unwrap_or("");
    format!("{} {m} {}, {:02}:{:02}", local.wDay, local.wYear, local.wHour, local.wMinute)
}

#[cfg(test)]
mod tests {
    #[test]
    fn local_time_reads_like_a_date() {
        let t = super::local_time(1_796_000_000);
        assert!(t.contains("202") && t.contains(':'), "{t}");
    }
}
