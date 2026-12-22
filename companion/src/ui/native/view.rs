// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Uppwind
//! (29 nov., 0.4.18) Ce que les fenetres natives montrent, sans fenetre : les messages du compagnon (pages.rs, le meme
//! JSON que recevait la page web) → une page de blocs (`Doc`), et chaque geste → les memes commandes JSON (`{"cmd":…}`),
//! qui repassent par ipc::parse. C'est le portage de web/app.js, fonction par fonction : les memes textes, les memes
//! boutons, les memes etats locaux (le code montre ou cache, le panneau Settings, l'aide du son, « New code… »).
//! Pur : les essais le lisent directement ; draw.rs en fait des controles Windows.

use super::super::ipc::Page;
use serde_json::{json, Value};

/// La couleur d'une ligne, d'une note, d'une carte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Ok,
    Warn,
    Bad,
    Neon,
}

/// L'allure d'un bouton.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Normal,
    Primary,
    /// un bouton qui retire (Uninstall, Make a new code)
    Danger,
    /// un lien (« Customize », « New code… », « What was done ») : du texte qu'on clique
    Link,
}

/// Ce que fait un clic.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// envoyer cette commande au compagnon
    Send(Value),
    /// montrer ou cacher le code d'appairage
    Reveal,
    /// copier le code (le bouton dit « Copied »)
    CopyCode,
    /// ouvrir ou fermer le panneau Settings
    Settings(bool),
    /// « Sound not coming back? »
    Help,
    /// « New code… » : la confirmation sur place (true), ou Cancel (false)
    ConfirmNew(bool),
    /// « Make a new code »
    MakeNewCode,
    /// « What was done » : ouvrir ou fermer la liste
    Details,
    /// « Check for updates »
    CheckUpdate,
    /// « Update » / « Update to x »
    Update,
    /// la touche Echap
    Escape,
    /// la note du bas (toast) a fait son temps : son numero
    ToastGone(u32),
}

/// Un bloc de la page.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// le nom dans la tete de la fenetre (draw.rs seulement)
    Brand(String),
    /// le titre (h1)
    Title(String),
    /// la ligne sous le titre
    Lede(String),
    Text(String),
    /// en gras (le titre d'une carte, le nom d'un DAW)
    Strong(String),
    Small(String),
    /// un chemin (police a chasse fixe)
    Path(String),
    /// le nom d'une section
    Key(String),
    /// un etat : une pastille de couleur et son texte
    St(Tone, String),
    Note(Tone, Vec<Node>),
    Card { tone: Tone, off: bool, kids: Vec<Node> },
    /// une case a cocher ; `sw` : un interrupteur (les reglages) au lieu d'une case
    Check { label: String, sub: Option<String>, on: bool, disabled: bool, sw: bool, act: Act },
    Button { label: String, kind: Kind, disabled: bool, act: Act },
    /// cote a cote : les boutons et les etats a leur largeur, le texte prend le reste ; `Space` pousse ce qui suit a droite
    Row(Vec<Node>),
    /// une colonne dans une rangee (elle prend la place qui reste)
    Col(Vec<Node>),
    Space,
    /// une liste a puces
    List(Tone, Vec<String>),
    /// une liste numerotee
    Steps(Vec<String>),
    /// les lignes d'un travail : faites, puis celle en cours (la derniere)
    Progress(Vec<String>),
    /// le code d'appairage (chasse fixe)
    Code(String),
    /// la fenetre d'etat : une rangee par sujet, son nom a gauche
    Grid(Vec<(String, Vec<Node>)>),
}

/// Une page entiere.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Doc {
    /// la version a cote du nom (la fenetre d'etat)
    pub version: Option<String>,
    /// a droite de la tete : les etapes, « Running · port … », le bouton Settings
    pub head: Vec<Node>,
    pub body: Vec<Node>,
    pub foot: Vec<Node>,
    /// la note au-dessus du pied (6 s) : sa couleur, son texte, son numero
    pub toast: Option<(Tone, String, u32)>,
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// Vrai au sens de JavaScript (null, false, 0, « » : faux).
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::String(t) => !t.is_empty(),
        _ => true,
    }
}

fn arr(v: &Value) -> &[Value] {
    v.as_array().map(|a| a.as_slice()).unwrap_or(&[])
}

fn strs(v: &Value) -> Vec<String> {
    arr(v).iter().map(|x| match x {
        Value::String(t) => t.clone(),
        other => other.to_string(),
    }).collect()
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64()
}

/// « x » entre guillemets typographiques (app.js q).
fn q(t: &str) -> String {
    format!("\u{201c}{t}\u{201d}")
}

fn cap(t: &str) -> String {
    let mut c = t.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn send(cmd: &str) -> Act {
    Act::Send(json!({ "cmd": cmd }))
}

fn send_with(cmd: &str, extra: Value) -> Act {
    let mut v = json!({ "cmd": cmd });
    if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
        for (k, x) in e {
            o.insert(k.clone(), x.clone());
        }
    }
    Act::Send(v)
}

fn btn(label: impl Into<String>, act: Act, kind: Kind, disabled: bool) -> Node {
    Node::Button { label: label.into(), kind, disabled, act }
}

fn small_btn(label: impl Into<String>, act: Act) -> Node {
    btn(label, act, Kind::Normal, false)
}

fn link(label: impl Into<String>, act: Act) -> Node {
    btn(label, act, Kind::Link, false)
}

fn check(label: impl Into<String>, on: bool, act: Act, sub: Option<String>, disabled: bool) -> Node {
    Node::Check { label: label.into(), sub, on, disabled, sw: false, act }
}

fn switch(label: impl Into<String>, on: bool, act: Act, sub: Option<String>, disabled: bool) -> Node {
    Node::Check { label: label.into(), sub, on, disabled, sw: true, act }
}

fn note(tone: Tone, kids: Vec<Node>) -> Node {
    Node::Note(tone, kids)
}

fn note_text(tone: Tone, t: impl Into<String>) -> Node {
    Node::Note(tone, vec![Node::Text(t.into())])
}

fn card(kids: Vec<Node>) -> Node {
    Node::Card { tone: Tone::Plain, off: false, kids }
}

fn text(t: impl Into<String>) -> Node {
    Node::Text(t.into())
}

fn small(t: impl Into<String>) -> Node {
    Node::Small(t.into())
}

fn st(tone: Tone, t: impl Into<String>) -> Node {
    Node::St(tone, t.into())
}

fn now_s() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// app.js ago : « just now », « 12 min ago », « 3 h ago ».
pub fn ago(secs: f64) -> String {
    if secs < 60.0 {
        "just now".into()
    } else if secs < 5400.0 {
        format!("{} min ago", (secs / 60.0).round() as i64)
    } else {
        format!("{} h ago", (secs / 3600.0).round() as i64)
    }
}

/// Le code d'appairage cache : « UWC2-47410- » et des points.
pub fn masked(code: &str) -> String {
    let prefix = (|| {
        let rest = code.strip_prefix("UWC2-").map(|r| ("UWC2-", r)).or_else(|| code.strip_prefix("UWC-").map(|r| ("UWC-", r)))?;
        let digits: String = rest.1.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() || !rest.1[digits.len()..].starts_with('-') {
            return None;
        }
        Some(format!("{}{}-", rest.0, digits))
    })()
    .unwrap_or_default();
    prefix + &"\u{2022}".repeat(16)
}

/// L'etat d'une fenetre : le dernier message du compagnon et ce que la personne a ouvert ou clique.
#[derive(Debug, Default)]
pub struct Renderer {
    page: Option<Page>,
    /// le dernier etat complet (state, status) : Show / Hide redessinent la meme vue
    last: Option<Value>,
    // l'installation
    progress: Vec<String>,
    code: Option<String>,
    reveal: bool,
    copied: bool,
    details: bool,
    // l'etat
    help_open: bool,
    confirm_new: bool,
    settings_open: bool,
    upd_line: String,
    upd_busy: bool,
    checking: bool,
    // la desinstallation
    un: Value,
    un_progress: Vec<String>,
    // la note du bas
    toast: Option<(Tone, String, u32)>,
    toast_n: u32,
}

impl Renderer {
    pub fn new(page: Page) -> Renderer {
        Renderer { page: Some(page), un: json!({}), ..Default::default() }
    }

    fn page(&self) -> Page {
        self.page.unwrap_or(Page::Wizard)
    }

    fn toast(&mut self, t: impl Into<String>, tone: Tone) {
        self.toast_n += 1;
        self.toast = Some((tone, t.into(), self.toast_n));
    }

    /// Un message du compagnon (window.__uwl.recv) → true : une vraie page est dessinee (la page web envoyait alors
    /// « ready »).
    pub fn recv(&mut self, msg: &Value) -> bool {
        if !msg.is_object() {
            return false;
        }
        let ty = s(&msg["type"]);
        if ty == "error" {
            // (11 nov.) une verification ou une mise a jour qui echoue : ses boutons reviennent
            if self.checking || self.upd_busy {
                self.checking = false;
                self.upd_busy = false;
            }
            let m = s(&msg["message"]);
            self.toast(if m.is_empty() { "Something went wrong." } else { m }, Tone::Bad);
            return false;
        }
        if ty == "copied" {
            self.toast("Copied.", Tone::Neon);
            return false;
        }
        match self.page() {
            Page::Wizard => self.recv_wizard(msg, ty),
            Page::Status => self.recv_status(msg, ty),
            Page::Uninstall => self.recv_uninstall(msg, ty),
        }
    }

    fn recv_wizard(&mut self, msg: &Value, ty: &str) -> bool {
        if ty == "progress" {
            self.progress.push(s(&msg["line"]).to_string());
            return false;
        }
        if ty != "state" {
            return false;
        }
        if let Some(p) = msg["progress"].as_array() {
            self.progress = strs(&Value::Array(p.clone()));
        }
        self.code = msg["code"].as_str().filter(|c| !c.is_empty()).map(String::from);
        self.copied = false;
        self.last = Some(msg.clone());
        true
    }

    fn recv_status(&mut self, msg: &Value, ty: &str) -> bool {
        match ty {
            // (sans la barre de titre dessinee : Windows a la sienne)
            "win" => false,
            "update" => {
                self.checking = false;
                self.upd_busy = truthy(&msg["busy"]);
                self.upd_line = s(&msg["text"]).to_string();
                if !self.upd_line.is_empty() {
                    let l = self.upd_line.clone();
                    self.toast(l, Tone::Neon);
                }
                false
            }
            "armed" => {
                let armed = truthy(&msg["armed"]);
                if let Some(last) = self.last.as_mut() {
                    let r = &mut last["status"]["remote"];
                    if r.is_object() {
                        r["armed"] = json!(armed);
                        if armed {
                            r["asked_ago_s"] = Value::Null;
                        }
                    } else {
                        *r = json!({ "armed": armed });
                    }
                }
                false
            }
            "plugins-removed" => {
                self.toast(strs(&msg["lines"]).join(" "), Tone::Neon);
                false
            }
            "newcode" => {
                self.reveal = false;
                self.toast("New pairing code: the old one no longer works. Copy this one and paste it in the studio (Settings \u{203a} Uppwind Link \u{203a} Plugin windows).", Tone::Neon);
                false
            }
            "status" => {
                self.copied = false;
                self.last = Some(msg.clone());
                true
            }
            _ => false,
        }
    }

    fn recv_uninstall(&mut self, msg: &Value, ty: &str) -> bool {
        if ty == "progress" {
            self.un_progress.push(s(&msg["line"]).to_string());
            return false;
        }
        if ty != "uninstall" {
            return false;
        }
        if let (Some(o), Some(m)) = (self.un.as_object_mut(), msg.as_object()) {
            for (k, v) in m {
                o.insert(k.clone(), v.clone());
            }
        }
        // (la page web envoyait « ready » sauf pendant la desinstallation en cours)
        !(truthy(&self.un["running"]) && !truthy(&self.un["removal"]))
    }

    /// Un clic → les commandes a envoyer au compagnon (du JSON, comme window.ipc.postMessage).
    pub fn act(&mut self, a: &Act) -> Vec<String> {
        let out = |v: Value| vec![v.to_string()];
        match a {
            Act::Send(v) => out(v.clone()),
            Act::Reveal => {
                self.reveal = !self.reveal;
                vec![]
            }
            Act::CopyCode => {
                self.copied = true;
                out(json!({ "cmd": "copy", "what": "code" }))
            }
            Act::Settings(on) => {
                self.settings_open = *on;
                vec![]
            }
            Act::Help => {
                self.help_open = !self.help_open;
                vec![]
            }
            Act::ConfirmNew(on) => {
                self.confirm_new = *on;
                vec![]
            }
            Act::MakeNewCode => {
                self.confirm_new = false;
                out(json!({ "cmd": "newcode" }))
            }
            Act::Details => {
                self.details = !self.details;
                vec![]
            }
            Act::CheckUpdate => {
                self.checking = true;
                out(json!({ "cmd": "checkupdate" }))
            }
            Act::Update => {
                self.upd_busy = true;
                self.upd_line = "Downloading the new version\u{2026}".into();
                out(json!({ "cmd": "update" }))
            }
            Act::Escape => {
                if self.page() != Page::Status {
                    return vec![];
                }
                if self.settings_open {
                    self.settings_open = false;
                    vec![]
                } else {
                    out(json!({ "cmd": "close" }))
                }
            }
            Act::ToastGone(n) => {
                if self.toast.as_ref().is_some_and(|t| t.2 == *n) {
                    self.toast = None;
                }
                vec![]
            }
        }
    }

    /// La page a dessiner maintenant.
    pub fn doc(&self) -> Doc {
        let mut d = match self.page() {
            Page::Wizard => self.wizard(),
            Page::Status => self.status(),
            Page::Uninstall => self.uninstall(),
        };
        d.toast = self.toast.clone();
        d
    }

    // ── l'installation ─────────────────────────────────────────────────────────────────────────────

    fn sandbox_banner(m: &Value) -> Option<Node> {
        if !truthy(&m["sandbox"]) {
            return None;
        }
        Some(note_text(
            Tone::Warn,
            format!(
                "Sandbox. Everything installs in {}. {}",
                s(&m["sandbox"]),
                if truthy(&m["simulate_daws"]) { "Ableton Live and FL Studio are not changed: those steps are only simulated." } else { "The DAWs are the fake ones of UWC_SETUP_ROOT." }
            ),
        ))
    }

    fn choose(w: &Value, f: impl FnOnce(&mut Value)) -> Act {
        let mut c = w["choices"].clone();
        f(&mut c);
        send_with("choose", json!({ "choices": c }))
    }

    fn has_daw(c: &Value, id: &str) -> bool {
        arr(&c["daws"]).iter().any(|x| x.as_str() == Some(id))
    }

    fn set_daw(c: &mut Value, id: &str, on: bool) {
        let mut list: Vec<Value> = arr(&c["daws"]).iter().filter(|x| x.as_str() != Some(id)).cloned().collect();
        if on {
            list.push(json!(id));
        }
        c["daws"] = Value::Array(list);
    }

    fn script_line(d: &Value) -> String {
        let bundled = s(&d["bundled_version"]);
        match s(&d["action"]) {
            "install" => format!("UppwindLink script {bundled} will be installed."),
            "update" => {
                if truthy(&d["installed_version"]) {
                    format!("Script {} \u{2192} {bundled} (the old one is kept).", s(&d["installed_version"]))
                } else {
                    format!("A different copy is replaced by {bundled} (the old one is kept).")
                }
            }
            "none" => format!("Script {bundled}: already up to date."),
            _ => {
                let r = s(&d["reason"]);
                if r.is_empty() {
                    "Nothing to do here.".into()
                } else {
                    format!("{}.", cap(r))
                }
            }
        }
    }

    fn admin_note(w: &Value) -> String {
        let p = &w["model"]["plugins"];
        let action = s(&p["action"]);
        let asks = truthy(&p["admin"]) && !truthy(&w["model"]["simulate_daws"]) && Self::has_daw(&w["choices"], "plugins") && (action == "install" || action == "update");
        format!("{} Uninstall any time from Windows Settings \u{203a} Apps.", if asks { "One administrator prompt, for the plugins only." } else { "No administrator rights." })
    }

    fn format_line(q: &Value) -> String {
        match s(&q["action"]) {
            "install" => "will be installed".into(),
            "update" => {
                if s(&q["status"]) == "outdated" {
                    "an older version will be updated".into()
                } else {
                    "different files will be replaced".into()
                }
            }
            "none" => "already up to date".into(),
            _ => {
                let r = s(&q["reason"]);
                if r.is_empty() {
                    "nothing to do".into()
                } else {
                    r.into()
                }
            }
        }
    }

    fn plugin_line(p: &Value) -> String {
        if truthy(&p["not_in_build"]) {
            return "Not in this build of Uppwind Link (a development build).".into();
        }
        let au = &p["au"];
        if truthy(au) && (s(&au["action"]) != s(&p["action"]) || s(&au["status"]) != s(&p["status"])) {
            return format!("VST3: {}. Audio Units, for Logic Pro: {}.", Self::format_line(p), Self::format_line(au));
        }
        match s(&p["action"]) {
            "install" => "Uppwind Link Return and Uppwind Link Notes will be installed.".into(),
            "update" => {
                if s(&p["status"]) == "outdated" {
                    "An older version is installed: it will be updated.".into()
                } else {
                    "Different files are installed: they will be replaced.".into()
                }
            }
            "none" => "Already up to date.".into(),
            _ => {
                let r = s(&p["reason"]);
                if r.is_empty() {
                    "Nothing to do here.".into()
                } else {
                    format!("{}.", cap(r))
                }
            }
        }
    }

    fn plugin_card(w: &Value) -> Option<Node> {
        let p = &w["model"]["plugins"];
        if !p.is_object() || !(truthy(&p["available"]) || truthy(&p["not_in_build"])) {
            return None;
        }
        let selectable = truthy(&p["selectable"]);
        let on = Self::has_daw(&w["choices"], "plugins") && selectable;
        let au = &p["au"];
        let mut body = vec![text(Self::plugin_line(p))];
        if truthy(&p["folder"]) {
            body.push(Node::Path(s(&p["folder"]).into()));
        }
        if truthy(au) && truthy(&au["folder"]) {
            body.push(Node::Path(s(&au["folder"]).into()));
        }
        let action = s(&p["action"]);
        if truthy(&p["admin"]) && on && (action == "install" || action == "update") {
            body.push(note_text(Tone::Plain, "Windows asks for administrator rights once, to put them where FL Studio looks for VST3 plugins. Nothing else runs as administrator."));
        }
        // (29 nov.) la version du Microsoft Store : le dossier VST3 de l'utilisateur (sans administrateur)
        if truthy(&w["model"]["store"]) && on {
            body.push(note_text(Tone::Plain, "They go in your own VST3 folder, without administrator rights. For FL Studio, you then copy them to Common Files\\VST3 yourself; in Ableton Live, choose your own VST3 folder in Settings \u{203a} Plug-Ins \u{203a} VST3 Plug-In Custom Folder."));
        }
        if truthy(&p["held"]) {
            body.push(note_text(Tone::Plain, "A DAW still has an older copy loaded: restart it after the install."));
        }
        let has_au = truthy(au);
        let mut kids = vec![check(
            if has_au { "Uppwind Link plugins (VST3 and Audio Units)" } else { "Uppwind Link plugins (VST3)" },
            on,
            Self::choose(w, |c| Self::set_daw(c, "plugins", !on)),
            Some(if has_au {
                "Needed for FL Studio, and for Logic Pro, which loads only Audio Units. They also bring your DAW\u{2019}s sound to the studio.".into()
            } else {
                "Needed for FL Studio. They also bring your DAW\u{2019}s sound to the studio with any audio driver, ASIO included.".into()
            }),
            !selectable,
        )];
        kids.extend(body);
        Some(Node::Card { tone: Tone::Plain, off: !selectable, kids })
    }

    fn wiz_welcome(w: &Value) -> Vec<Node> {
        let m = &w["model"];
        let upd = !m["update_from"].is_null();
        let again = upd && m["update_from"] == m["version"];
        let mut chips: Vec<Node> = arr(&m["daws"]).iter().map(|d| st(Tone::Ok, s(&d["name"]))).collect();
        let ports_ok = truthy(&m["ports"]["link"]) && truthy(&m["ports"]["back"]);
        chips.push(st(if ports_ok { Tone::Ok } else { Tone::Warn }, if ports_ok { "MIDI ports" } else { "MIDI ports missing" }));
        if arr(&m["daws"]).is_empty() {
            chips.insert(0, st(Tone::Warn, "No DAW found"));
        }
        if truthy(&m["plugins"]["available"]) {
            chips.push(st(Tone::Ok, "Uppwind Link plugins"));
        }
        let version = s(&m["version"]);
        let from = s(&m["update_from"]);
        let mut out: Vec<Node> = Self::sandbox_banner(m).into_iter().collect();
        out.push(Node::Title(if upd { if again { "Set up Uppwind Link again".into() } else { "Update Uppwind Link".into() } } else { "Uppwind Link".into() }));
        out.push(text("Play the instruments of Ableton Live and FL Studio from Uppwind Studio, and use their plugin windows there."));
        out.push(text(if again {
            format!("Version {version} is installed. This looks at your DAWs again and puts back what is missing; your pairing stays.")
        } else if upd {
            if !from.is_empty() {
                format!("Version {from} is installed. This is {version}: your settings and your pairing stay.")
            } else {
                format!("An earlier version is installed. This is {version}: your settings and your pairing stay.")
            }
        } else {
            "It settles in your user folder and waits next to the clock, ready when the studio needs it.".into()
        }));
        out.push(Node::Row(chips));
        out
    }

    fn wiz_daws(w: &Value) -> Vec<Node> {
        let m = &w["model"];
        let c = &w["choices"];
        let mut kids: Vec<Node> = Self::sandbox_banner(m).into_iter().collect();
        kids.push(Node::Title("Your DAWs".into()));
        kids.push(Node::Lede("Uppwind Link adds a small script to each DAW you tick. Anything it replaces is copied first.".into()));
        if arr(&m["daws"]).is_empty() {
            kids.push(note_text(Tone::Warn, "No Ableton Live or FL Studio on this computer. You can still install Uppwind Link: once a DAW is installed, open Uppwind Link \u{203a} Set up again."));
        }
        for d in arr(&m["daws"]) {
            let id = s(&d["id"]).to_string();
            let on = Self::has_daw(c, &id);
            let selectable = truthy(&d["selectable"]);
            let action = s(&d["action"]);
            let mut body = vec![text(Self::script_line(d)), Node::Path(s(&d["folder"]).into())];
            if s(&d["daw"]) == "ableton" && truthy(&d["running"]) && on && (action == "install" || action == "update") {
                body.push(note_text(Tone::Plain, "Live is open: restart it after the install, it reads scripts when it starts."));
            }
            let f = &d["fl_settings"];
            if s(&d["daw"]) == "fl" && truthy(f) {
                if num(&f["changes"]).unwrap_or(0.0) > 0.0 {
                    let fl_on = truthy(&c["fl_settings"]);
                    body.push(check("Apply FL Studio\u{2019}s MIDI settings for me", fl_on && on, Self::choose(w, |x| x["fl_settings"] = json!(!(fl_on && on))), Some("A backup is kept; uninstalling puts them back.".into()), !on));
                    if truthy(&f["blocked_by"]) && on && fl_on {
                        let checking = truthy(&w["checking"]);
                        body.push(note(
                            Tone::Warn,
                            vec![Node::Row(vec![
                                Node::Col(vec![Node::Strong("Close FL Studio to apply its settings.".into()), text("Uppwind Link never closes it for you.")]),
                                btn(if checking { "Checking\u{2026}" } else { "Check again" }, send("recheck"), Kind::Normal, checking),
                            ])],
                        ));
                    }
                } else {
                    let r = s(&f["reason"]);
                    body.push(small(if r.is_empty() { "MIDI settings: already right.".to_string() } else { format!("MIDI settings: {r}.") }));
                }
            }
            let versions = strs(&d["versions"]);
            let sub = if versions.is_empty() {
                None
            } else if s(&d["daw"]) == "ableton" {
                Some(format!("Live {}", versions.join(", ")))
            } else {
                Some(versions.join(", "))
            };
            let mut card_kids = vec![check(s(&d["name"]), on && selectable, Self::choose(w, |x| Self::set_daw(x, &id, !(on && selectable))), sub, !selectable)];
            card_kids.extend(body);
            kids.push(Node::Card { tone: Tone::Plain, off: !selectable, kids: card_kids });
        }
        kids.extend(Self::plugin_card(w));
        kids
    }

    fn loopmidi_card(p: &Value, checking: bool) -> Node {
        let (tone, label) = if truthy(&p["loopmidi_running"]) {
            (Tone::Ok, "Installed and running")
        } else if truthy(&p["loopmidi_installed"]) {
            (Tone::Warn, "Installed, not running: start it")
        } else {
            (Tone::Plain, "Not installed")
        };
        card(vec![
            Node::Row(vec![
                Node::Col(vec![Node::Strong("loopMIDI".into()), small("loopMIDI is free software by Tobias Erichsen for private, non-commercial use.")]),
                small_btn("Get loopMIDI", send_with("open", json!({ "link": "loopmidi" }))),
            ]),
            st(tone, label),
            Node::Steps(vec![
                "Install loopMIDI from its page, then start it.".into(),
                format!("Type {} under \u{201c}New port-name\u{201d}, click +.", q("Uppwind Link")),
                format!("Type {}, click + again. Leave loopMIDI running: its tray icon has Autostart.", q("Uppwind Link Back")),
            ]),
            Node::Row(vec![
                btn(if checking { "Checking\u{2026}" } else { "Check again" }, send("recheck"), Kind::Normal, checking),
                small("You can skip this: Uppwind Link reminds you until the ports are there."),
            ]),
        ])
    }

    fn port_rows(p: &Value) -> Vec<Node> {
        let row = |name: &str, found: &Value| {
            let f = s(found);
            Node::Row(vec![
                Node::Col(vec![text(q(name))]),
                if !f.is_empty() { st(Tone::Ok, if f == name { "Found".to_string() } else { format!("Found as {}", q(f)) }) } else { st(Tone::Warn, "Missing") },
            ])
        };
        let mut kids = vec![row("Uppwind Link", &p["link"]), row("Uppwind Link Back", &p["back"])];
        let near = strs(&p["near"]);
        if !near.is_empty() {
            kids.push(note_text(Tone::Warn, format!("Almost: {}. In loopMIDI, remove it and create it again with the exact name.", near.iter().map(|n| q(n)).collect::<Vec<_>>().join(", "))));
        }
        kids
    }

    fn wiz_ports(w: &Value) -> Vec<Node> {
        let p = &w["model"]["ports"];
        let ok = truthy(&p["link"]) && truthy(&p["back"]);
        let mut out: Vec<Node> = Self::sandbox_banner(&w["model"]).into_iter().collect();
        out.push(Node::Title("MIDI ports".into()));
        out.push(Node::Lede("The studio and your DAW talk through two virtual MIDI ports.".into()));
        out.push(card(Self::port_rows(p)));
        out.push(if ok { note_text(Tone::Neon, "Both ports are there. Nothing to do.") } else { Self::loopmidi_card(p, truthy(&w["checking"])) });
        out
    }

    fn wiz_options(w: &Value) -> Vec<Node> {
        let c = &w["choices"];
        let m = &w["model"];
        let mut out: Vec<Node> = Self::sandbox_banner(m).into_iter().collect();
        out.push(Node::Title("Options".into()));
        out.push(Node::Lede("You can change these later from Uppwind Link\u{2019}s icon, next to the clock.".into()));
        // (29 nov.) la version du Microsoft Store : Windows la lance au demarrage (sa StartupTask), pas le compagnon
        if truthy(&m["store"]) {
            out.push(note_text(Tone::Plain, "Start with Windows: turn it on in Windows Settings \u{203a} Apps \u{203a} Startup \u{203a} Uppwind Link."));
        } else {
            let a = truthy(&c["autostart"]);
            out.push(card(vec![check("Start with Windows", a, Self::choose(w, |x| x["autostart"] = json!(!a)), Some("Uppwind Link waits in the notification area: the studio finds it when you need it.".into()), false)]));
        }
        let o = truthy(&c["open_studio"]);
        out.push(card(vec![check("Open the studio when done", o, Self::choose(w, |x| x["open_studio"] = json!(!o)), Some("In your browser, to pair it.".into()), false)]));
        out.push(Node::Key("Where".into()));
        out.push(Node::Path(s(&m["install_dir"]).into()));
        out.push(small(Self::admin_note(w)));
        out
    }

    fn wiz_progress(&self) -> Vec<Node> {
        vec![Node::Title("Installing".into()), Node::Lede("A few seconds.".into()), Node::Progress(self.progress.clone())]
    }

    fn code_box(&self, code: &str) -> Node {
        let shown = self.reveal;
        Node::Row(vec![
            Node::Code(if shown { code.to_string() } else { masked(code) }),
            small_btn(if shown { "Hide" } else { "Show" }, Act::Reveal),
            btn(if self.copied { "Copied" } else { "Copy" }, Act::CopyCode, Kind::Primary, false),
        ])
    }

    fn details(&self, items: Vec<String>) -> Vec<Node> {
        let mut out = vec![Node::Row(vec![link(if self.details { "\u{25be} What was done" } else { "\u{25b8} What was done" }, Act::Details)])];
        if self.details {
            out.push(Node::List(Tone::Plain, items));
        }
        out
    }

    fn wiz_done(&self, w: &Value) -> Vec<Node> {
        let o = &w["outcome"];
        let ok = truthy(&o["ok"]);
        let mut kids: Vec<Node> = Self::sandbox_banner(&w["model"]).into_iter().collect();
        kids.push(Node::Title(if ok { "Uppwind Link is ready".into() } else { "Installed, with a problem".into() }));
        kids.push(Node::Lede(if ok {
            if truthy(&o["port"]) {
                format!("It runs next to the clock (port {}). What is left takes a minute:", o["port"])
            } else {
                "What is left takes a minute:".into()
            }
        } else {
            "Some steps did not work: see below.".into()
        }));
        let errors = strs(&o["errors"]);
        if !errors.is_empty() {
            kids.push(card(vec![Node::List(Tone::Bad, errors)]));
        }
        // l'appairage d'abord (le code a copier), puis les reglages des DAW
        let mut items: Vec<&Value> = arr(&o["todo"]).iter().collect();
        items.sort_by_key(|t| if s(&t["id"]) == "pair" { 0 } else { 1 });
        for t in items {
            let id = s(&t["id"]);
            let mut c = vec![Node::Strong(s(&t["title"]).into())];
            c.extend(strs(&t["lines"]).into_iter().map(Node::Text));
            if id == "pair" {
                if let Some(code) = &self.code {
                    c.push(self.code_box(code));
                    c.push(Node::Row(vec![small_btn("Open the studio", send_with("open", json!({ "link": "studio" })))]));
                }
            }
            if id == "ports" {
                c.push(Node::Row(vec![small_btn("Get loopMIDI", send_with("open", json!({ "link": "loopmidi" }))), small("loopMIDI is free software by Tobias Erichsen for private, non-commercial use.")]));
            }
            kids.push(Node::Card { tone: if id == "pair" { Tone::Neon } else { Tone::Plain }, off: false, kids: c });
        }
        let mut did: Vec<String> = [strs(&o["scripts"]), strs(&o["fl_lines"]), strs(&o["plugin_lines"])].concat();
        if truthy(&o["backups"]) {
            did.push(format!("Copies of what was replaced: {}", s(&o["backups"])));
        }
        if truthy(&o["autostart"]) {
            did.push("Starts with Windows.".into());
        }
        if truthy(&o["listed"]) {
            did.push("Listed in Windows Settings \u{203a} Apps (uninstall from there).".into());
        }
        kids.extend(self.details(if did.is_empty() { strs(&o["done"]) } else { did }));
        kids
    }

    fn dots(step: &str) -> Vec<Node> {
        const FLOW: [&str; 4] = ["daws", "ports", "options", "progress"];
        if step == "welcome" {
            return vec![];
        }
        let at = if step == "done" { 4 } else { FLOW.iter().position(|x| *x == step).map(|i| i as i64).unwrap_or(-1) };
        let label = if step == "done" { "Done".to_string() } else { format!("Step {} of 4", (at + 1).min(4)) };
        vec![small(label)]
    }

    fn wizard(&self) -> Doc {
        let Some(msg) = self.last.as_ref() else { return Doc::default() };
        let w = &msg["wizard"];
        let step = s(&w["step"]);
        let m = &w["model"];
        let express = truthy(&w["express"]);
        let back = || small_btn("Back", send("back"));
        let next = |label: &str, primary: bool| btn(label, send("next"), if primary { Kind::Primary } else { Kind::Normal }, false);
        let (body, foot) = match step {
            "welcome" => (
                Self::wiz_welcome(w),
                vec![
                    small(Self::admin_note(w)),
                    Node::Space,
                    link("Customize", send("customize")),
                    btn(
                        if m["update_from"] == m["version"] {
                            "Set up"
                        } else if !m["update_from"].is_null() {
                            "Update"
                        } else {
                            "Install"
                        },
                        send("install"),
                        Kind::Primary,
                        false,
                    ),
                ],
            ),
            "daws" => (Self::wiz_daws(w), vec![back(), Node::Space, next(if express { "Continue" } else { "Next" }, true)]),
            "ports" => {
                let ok = truthy(&m["ports"]["link"]) && truthy(&m["ports"]["back"]);
                (
                    Self::wiz_ports(w),
                    vec![back(), Node::Space, if ok { next(if express { "Continue" } else { "Next" }, true) } else { next(if express { "Skip and install" } else { "Skip" }, false) }],
                )
            }
            "options" => (Self::wiz_options(w), vec![back(), Node::Space, btn(if !m["update_from"].is_null() { "Update" } else { "Install" }, send("next"), Kind::Primary, false)]),
            "progress" => (self.wiz_progress(), vec![]),
            "done" => {
                let ok = truthy(&w["outcome"]["ok"]);
                (
                    self.wiz_done(w),
                    vec![Node::Space, btn(if truthy(&w["choices"]["open_studio"]) && ok { "Finish and open the studio" } else { "Finish" }, send("finish"), Kind::Primary, false)],
                )
            }
            _ => (vec![], vec![]),
        };
        Doc { version: None, head: Self::dots(step), body, foot: if foot.is_empty() { vec![] } else { vec![Node::Row(foot)] }, toast: None }
    }

    // ── l'etat ─────────────────────────────────────────────────────────────────────────────────────

    fn settings_view(&self, st_: &Value) -> Vec<Node> {
        let r = &st_["remote"];
        let d = &st_["discord"];
        let u = &st_["update"];
        let running = truthy(&st_["port"]);
        let idle = num(&r["idle_disarm_min"]).filter(|x| *x != 0.0).unwrap_or(10.0);
        let setting = |label: &str, on: bool, act: Act, sub: String, disabled: bool| card(vec![switch(label, on, act, Some(sub), disabled)]);
        let version = s(&st_["version"]);
        // la mise a jour
        let last = &u["last"];
        let last_note = if truthy(&last["version"]) && s(&last["version"]) == version && truthy(&last["from"]) && last["from"] != last["version"] {
            Some(if truthy(&last["ok"]) {
                note_text(Tone::Neon, format!("Updated from {} to {}.", s(&last["from"]), s(&last["version"])))
            } else {
                let e = strs(&last["errors"]).join(" ");
                note_text(Tone::Bad, format!("The update to {} had a problem: {}", s(&last["version"]), if e.is_empty() { "see the log.".to_string() } else { e }))
            })
        } else {
            None
        };
        let latest = s(&u["latest"]);
        let line = if self.checking || truthy(&u["checking"]) {
            st(Tone::Plain, "Checking GitHub\u{2026}")
        } else if self.upd_busy || truthy(&u["installing"]) {
            st(Tone::Ok, if self.upd_line.is_empty() { "Installing the new version\u{2026}".to_string() } else { self.upd_line.clone() })
        } else if truthy(&u["newer"]) {
            st(Tone::Ok, format!("Uppwind Link {latest} is available"))
        } else if !latest.is_empty() {
            let when = num(&u["checked_ago_s"]).map(|a| format!(", checked {}", ago(a))).unwrap_or_default();
            st(Tone::Ok, format!("Up to date \u{b7} the latest is {latest}{when}"))
        } else if truthy(&u["error"]) {
            st(Tone::Warn, format!("Could not check: {}", s(&u["error"])))
        } else {
            st(Tone::Plain, "Not checked yet")
        };
        let mut upd_buttons = vec![btn(if self.checking { "Checking\u{2026}" } else { "Check for updates" }, Act::CheckUpdate, Kind::Normal, self.checking || self.upd_busy)];
        if truthy(&u["newer"]) {
            upd_buttons.push(if truthy(&u["supported"]) {
                btn(if self.upd_busy { "Updating\u{2026}".to_string() } else { format!("Update to {latest}") }, Act::Update, Kind::Primary, self.upd_busy || !running)
            } else {
                btn("Download it", send_with("open", json!({ "link": "releases" })), Kind::Primary, false)
            });
        }
        let auto_available = u["auto_available"] != json!(false);
        let updates = if truthy(&u["store"]) {
            card(vec![
                Node::Strong(format!("Uppwind Link {version}")),
                st(Tone::Ok, "Updates come from the Microsoft Store."),
                small("Windows installs new versions by itself, from the Store. Uppwind Link itself never goes on the internet."),
            ])
        } else {
            let auto = truthy(&u["auto"]);
            let mut k = vec![Node::Strong(format!("Uppwind Link {version}")), line, Node::Row(upd_buttons)];
            k.extend(last_note);
            k.push(switch(
                "Update automatically",
                auto,
                send_with("autoupdate", json!({ "on": !auto })),
                Some(if !truthy(&u["supported"]) {
                    "Updates from the app are for Windows: download the new version from its release page.".into()
                } else if !auto_available {
                    "Not available in this build: it knows no update signing key, so it cannot check an update.".into()
                } else {
                    "Checks GitHub every 6 hours and installs a newer version by itself, while the studio is not connected. Off until you tick it.".into()
                }),
                !running || !truthy(&u["supported"]) || !auto_available,
            ));
            k.push(small("Updates are the only time Uppwind Link itself goes on the internet, and only to its GitHub releases (github.com/kaonaya-studio/uppwind-app, asked for by the repository\u{2019}s number rather than its name, so a renamed account cannot send it elsewhere). Show on Discord, when you turn it on, hands what you play to the Discord app on this computer, and Discord publishes it on your profile. Before an update is even downloaded, its list of SHA-256 must carry the signature of Uppwind, made with a key kept offline (never on GitHub), for that very version; then the download must match that list. A release without that signature is refused."));
            card(k)
        };
        let armed = truthy(&r["armed"]);
        let allowed = truthy(&d["allowed"]);
        let autostart = truthy(&st_["autostart"]);
        let mut out = vec![
            Node::Row(vec![Node::Col(vec![Node::Title("Settings".into())]), btn("Done", Act::Settings(false), Kind::Primary, false)]),
            Node::Lede("Only this window changes these settings: the studio cannot.".into()),
            Node::Key("General".into()),
            if truthy(&u["store"]) {
                card(vec![note_text(Tone::Plain, "Start with Windows: Windows Settings \u{203a} Apps \u{203a} Startup \u{203a} Uppwind Link.")])
            } else {
                setting("Start with Windows", autostart, send_with("autostart", json!({ "on": !autostart })), "Uppwind Link waits next to the clock: the studio finds it when you need it.".into(), false)
            },
            Node::Key("Updates".into()),
            updates,
            Node::Key("Studio".into()),
            setting(
                "Remote control",
                armed,
                send_with("arm", json!({ "on": !armed })),
                if running {
                    format!("The studio can capture plugin windows, send them gestures and take your DAW\u{2019}s sound. Turns itself off after {idle} min without the studio, and at every start.")
                } else {
                    "Appears once Uppwind Link runs.".into()
                },
                !running,
            ),
            setting(
                "Show on Discord",
                allowed,
                send_with("discord", json!({ "on": !allowed })),
                if running { "What you play in Music shows on your Discord profile (title, artist, cover). Music must be open, with Show on Discord turned on there too.".into() } else { "Appears once Uppwind Link runs.".into() },
                !running,
            ),
            Node::Key("Set up".into()),
            card(vec![Node::Row(vec![
                Node::Col(vec![Node::Strong("Set up again".into()), small("Looks at your DAWs again and puts back what is missing; your pairing stays.")]),
                small_btn("Set up again\u{2026}", send("setup")),
            ])]),
        ];
        // (29 nov.) la version du Microsoft Store : Windows ne retire pas les plugins mis dans le dossier de l'utilisateur
        if truthy(&u["store"]) {
            out.push(card(vec![Node::Row(vec![
                Node::Col(vec![Node::Strong("Remove plugins".into()), small("Before you uninstall Uppwind Link: removes its VST3 plugins from your plug-in folder. A copy you made for FL Studio stays.")]),
                small_btn("Remove plugins", send("removeplugins")),
            ])]));
        }
        out
    }

    fn status(&self) -> Doc {
        let Some(msg) = self.last.as_ref() else { return Doc::default() };
        let st_ = &msg["status"];
        let l = &st_["live"];
        let r = &st_["remote"];
        let port = num(&st_["port"]).unwrap_or(0.0);
        let running = port > 0.0;
        let idle = num(&r["idle_disarm_min"]).filter(|x| *x != 0.0).unwrap_or(10.0);
        let mut activity = vec![];
        if truthy(&l["watching"]) {
            activity.push(format!("Capturing {}", s(&l["watching"])));
        }
        if num(&l["last_input"]).is_some_and(|t| now_s() - t < 10.0) {
            activity.push("gestures just now".to_string());
        }
        if num(&l["audio_streams"]).unwrap_or(0.0) > 0.0 {
            activity.push("sending your DAW\u{2019}s sound".to_string());
        }
        let remote: Vec<Node> = if !running {
            vec![small("Appears once Uppwind Link runs.")]
        } else if truthy(&r["armed"]) {
            let mut v = vec![st(Tone::Ok, "On \u{b7} the studio can capture plugin windows, send them gestures and take your DAW\u{2019}s sound")];
            if !activity.is_empty() {
                v.push(small(activity.join(" \u{b7} ")));
            }
            v.push(Node::Row(vec![
                small_btn("Turn off", send_with("arm", json!({ "on": false }))),
                small(match num(&r["idle_left_min"]) {
                    Some(m) => format!("Turns itself off in {m} min if the studio does not come back."),
                    None => format!("Turns itself off after {idle} min without the studio, and at every start."),
                }),
            ]));
            v
        } else {
            let mut v = vec![st(Tone::Warn, "Off \u{b7} the studio cannot capture plugin windows, send them gestures or take your DAW\u{2019}s sound")];
            if let Some(a) = num(&r["asked_ago_s"]) {
                v.push(note_text(Tone::Warn, format!("The studio asked for it {}.", ago(a))));
            }
            v.push(Node::Row(vec![
                btn("Allow remote control", send_with("arm", json!({ "on": true })), Kind::Primary, false),
                small(format!("Until you turn it off, {idle} min without the studio, or the next start.")),
            ]));
            v
        };
        let code = s(&st_["code"]);
        let new_code = if code.is_empty() {
            None
        } else if self.confirm_new {
            Some(note(
                Tone::Warn,
                vec![
                    text("A new pairing code disconnects the studio, and the old code stops working everywhere. You then paste the new one in the studio."),
                    Node::Row(vec![btn("Make a new code", Act::MakeNewCode, Kind::Danger, false), small_btn("Cancel", Act::ConfirmNew(false))]),
                ],
            ))
        } else {
            Some(Node::Row(vec![link("New code\u{2026}", Act::ConfirmNew(true))]))
        };
        let sessions = num(&l["sessions"]).unwrap_or(0.0);
        let mut studio = vec![
            if sessions > 0.0 {
                let o = s(&l["last_origin"]);
                let o = o.strip_prefix("https://").or_else(|| o.strip_prefix("http://")).unwrap_or(o);
                st(Tone::Ok, if o.is_empty() { "Paired \u{b7} connected now".to_string() } else { format!("Paired \u{b7} connected now ({o})") })
            } else if truthy(&l["paired_ever"]) {
                st(Tone::Ok, format!("Paired \u{b7} last connected {}", num(&l["last_paired"]).map(|t| super::local_time(t as u64)).unwrap_or_default()))
            } else {
                st(Tone::Warn, "Not paired yet")
            },
            if code.is_empty() { small("The pairing code appears once Uppwind Link runs.") } else { self.code_box(code) },
            Node::Row(vec![small_btn("Open the studio", send_with("open", json!({ "link": "studio" }))), small("Paste the code once: Settings \u{203a} Uppwind Link \u{203a} Plugin windows \u{203a} Pair.")]),
        ];
        studio.extend(new_code);
        let daws: Vec<Node> = if arr(&st_["daws"]).is_empty() {
            vec![small("No Ableton Live or FL Studio found.")]
        } else {
            let mut v = vec![];
            for d in arr(&st_["daws"]) {
                let versions = strs(&d["versions"]);
                let name = if versions.is_empty() { s(&d["name"]).to_string() } else { format!("{} \u{b7} {}", s(&d["name"]), versions.join(", ")) };
                v.push(Node::Row(vec![Node::Col(vec![Node::Strong(name)]), if truthy(&d["running"]) { st(Tone::Ok, "Open") } else { st(Tone::Plain, "Closed") }]));
                for t in arr(&d["scripts"]) {
                    let inst = s(&t["installed"]);
                    let b = s(&t["bundled"]);
                    v.push(small(match s(&t["status"]) {
                        "up-to-date" => format!("Script {b} \u{b7} up to date"),
                        "missing" => "Script not installed (Set up again installs it)".into(),
                        "outdated" => format!("Script {} \u{b7} {b} available (Set up again)", if inst.is_empty() { "?" } else { inst }),
                        "newer" => format!("Script {} (newer than this Uppwind Link)", if inst.is_empty() { "?" } else { inst }),
                        "no-library" => "User Library not found".into(),
                        _ => format!("Script {inst} \u{b7} differs from {b}"),
                    }));
                }
            }
            v
        };
        let p = &st_["ports"];
        let mut ports = Self::port_rows(p);
        if !(truthy(&p["link"]) && truthy(&p["back"])) {
            ports.push(Node::Row(vec![
                small_btn("Get loopMIDI", send_with("open", json!({ "link": "loopmidi" }))),
                small("loopMIDI is free software by Tobias Erichsen for private, non-commercial use. Create the two ports in it."),
            ]));
        }
        let a = &st_["audio"];
        let mut sound = vec![if truthy(&a["available"]) { st(Tone::Ok, "Available: Uppwind Link sends your DAW\u{2019}s sound to the studio") } else { st(Tone::Bad, "Not available on this Windows") }];
        if truthy(&a["trouble"]) {
            sound.push(note_text(Tone::Bad, format!("The last audio return failed: {}", s(&a["trouble"]))));
        }
        let mut help = vec![Node::Row(vec![link("Sound not coming back?", Act::Help)])];
        if self.help_open {
            let mut k = vec![
                text("Your DAW must play through Windows, into an output you do not listen to:"),
                Node::List(
                    Tone::Plain,
                    vec![
                        "Ableton Live: Settings \u{203a} Audio \u{203a} Driver Type MME/DirectX (not ASIO).".into(),
                        "FL Studio: Options \u{203a} Audio settings \u{203a} Primary Sound Driver (not a hardware ASIO driver).".into(),
                    ],
                ),
            ];
            if truthy(&a["trouble"]) {
                k.push(text(format!("Still silent? Install VB-CABLE, a virtual audio cable, and pick {} in the studio: Settings \u{203a} Uppwind Link \u{203a} Audio return.", q("Virtual cable"))));
                k.push(Node::Row(vec![link("VB-CABLE\u{2019}s page", send_with("open", json!({ "link": "vbcable" })))]));
            }
            help.push(note(Tone::Plain, k));
        }
        // (11 nov., discord.rs) ce qu'on ecoute dans Music, sur le profil Discord : seulement si c'est permis ici
        let d = &st_["discord"];
        let discord = if !running {
            vec![small("Appears once Uppwind Link runs.")]
        } else if truthy(&d["allowed"]) {
            vec![
                if truthy(&d["shown"]) {
                    st(Tone::Ok, "On \u{b7} showing what you play in Music on your Discord profile")
                } else if s(&d["discord"]) == "absent" {
                    st(Tone::Warn, "On \u{b7} open the Discord desktop app to show what you play")
                } else {
                    st(Tone::Ok, "On \u{b7} what you play in Music will show on your Discord profile")
                },
                Node::Row(vec![small_btn("Turn off", send_with("discord", json!({ "on": false }))), small("Music must be open in your browser, and Show on Discord turned on there.")]),
            ]
        } else {
            vec![
                st(Tone::Plain, "Off \u{b7} nothing is shown on Discord"),
                Node::Row(vec![small_btn("Show on Discord", send_with("discord", json!({ "on": true }))), small("Your Discord friends see the title, artist and cover of what you play in Music.")]),
            ]
        };
        let sb = if truthy(&st_["sandbox"]) { Some(note_text(Tone::Warn, format!("Sandbox. This Uppwind Link runs from {}.", s(&st_["sandbox"])))) } else { None };
        let pill = if running { st(Tone::Ok, format!("Running \u{b7} port {port}")) } else { st(Tone::Plain, "Not running") };
        let head = vec![pill, btn(if self.settings_open { "Settings \u{2713}" } else { "Settings" }, Act::Settings(!self.settings_open), Kind::Normal, false)];
        let version = Some(s(&st_["version"]).to_string());
        if self.settings_open {
            let mut body: Vec<Node> = sb.into_iter().collect();
            body.extend(self.settings_view(st_));
            return Doc { version, head, body, foot: vec![Node::Row(vec![Node::Space, btn("Done", Act::Settings(false), Kind::Primary, false)])], toast: None };
        }
        // (11 nov.) une version plus recente, deja lue : un bandeau, et la mise a jour dans Settings
        let u = &st_["update"];
        let mut body: Vec<Node> = sb.into_iter().collect();
        if truthy(&u["newer"]) && !self.upd_busy {
            let supported = truthy(&u["supported"]);
            body.push(note(
                Tone::Neon,
                vec![Node::Row(vec![
                    Node::Col(vec![Node::Strong(format!("Uppwind Link {} is available.", s(&u["latest"]))), text(if supported { "Your settings and your pairing stay." } else { "Download it from its release page." })]),
                    if supported { btn("Update", Act::Update, Kind::Primary, !running) } else { btn("Download it", send_with("open", json!({ "link": "releases" })), Kind::Primary, false) },
                ])],
            ));
        }
        if self.upd_busy {
            body.push(note_text(Tone::Neon, if self.upd_line.is_empty() { "Installing the new version\u{2026}".to_string() } else { self.upd_line.clone() }));
        }
        body.push(Node::Grid(vec![
            ("Remote control".into(), remote),
            ("Studio".into(), studio),
            ("DAWs".into(), daws),
            ("MIDI ports".into(), ports),
            ("Sound".into(), sound),
            ("Discord".into(), discord),
            ("Help".into(), help),
        ]));
        Doc { version, head, body, foot: vec![Node::Row(vec![Node::Space, small_btn("Check again", send("recheck")), small_btn("Close", send("close"))])], toast: None }
    }

    // ── la desinstallation ─────────────────────────────────────────────────────────────────────────

    fn uninstall(&self) -> Doc {
        let u = &self.un;
        let plan = &u["plan"];
        let r = &u["removal"];
        let progress = |v: &[String]| Node::Progress(v.to_vec());
        let row = |kids: Vec<Node>| vec![Node::Row(kids)];
        if truthy(&u["running"]) && !truthy(r) {
            return Doc { body: vec![Node::Title("Uninstalling".into()), progress(&self.un_progress)], ..Default::default() };
        }
        if truthy(r) && truthy(&r["blocked"]) {
            return Doc {
                body: vec![Node::Title("Nothing was removed".into()), note_text(Tone::Bad, s(&r["blocked"])), Node::Lede("Close FL Studio, then try again.".into())],
                foot: row(vec![small_btn("Cancel", send("cancel")), Node::Space, btn("Try again", send("confirm"), Kind::Danger, false)]),
                ..Default::default()
            };
        }
        if truthy(r) {
            let ok = truthy(&r["ok"]);
            let mut body = vec![Node::Title(if ok { "Uppwind Link is uninstalled".into() } else { "Uninstalled, with a problem".into() })];
            if truthy(&r["simulated"]) {
                body.push(note_text(Tone::Warn, "Sandbox: Ableton Live and FL Studio were not changed (simulated)."));
            }
            let errors = strs(&r["errors"]);
            if !errors.is_empty() {
                body.push(card(vec![Node::List(Tone::Bad, errors)]));
            }
            let todo = strs(&r["todo"]);
            if !todo.is_empty() {
                body.push(Node::Key("Left for you".into()));
                body.push(card(vec![Node::List(Tone::Plain, todo)]));
            }
            let kept = strs(&r["kept"]);
            if !kept.is_empty() {
                body.push(Node::Key("Kept".into()));
                body.push(Node::List(Tone::Plain, kept));
            }
            body.extend(self.details(strs(&r["done"])));
            return Doc { body, foot: row(vec![Node::Space, btn("Close", send("close"), Kind::Primary, false)]), ..Default::default() };
        }
        let mut body = vec![Node::Title("Uninstall Uppwind Link".into()), Node::Lede("This puts your computer back the way it was before Uppwind Link.".into())];
        if truthy(&plan["simulated"]) {
            let sb = s(&plan["sandbox"]);
            body.push(note_text(Tone::Warn, format!("Sandbox: only {} is touched; Ableton Live and FL Studio are not changed.", if sb.is_empty() { "its folder" } else { sb })));
        }
        if truthy(&plan["fl_running"]) {
            body.push(note(Tone::Warn, vec![Node::Strong("Close FL Studio first:".into()), text("its settings are put back before anything is removed.")]));
        }
        body.push(Node::Key("Removed".into()));
        body.push(Node::List(Tone::Plain, strs(&plan["removes"])));
        let back = strs(&plan["puts_back"]);
        if !back.is_empty() {
            body.push(Node::Key("Put back".into()));
            body.push(Node::List(Tone::Plain, back));
        }
        let keeps = strs(&plan["keeps"]);
        if !keeps.is_empty() {
            body.push(Node::Key("Kept".into()));
            body.push(Node::List(Tone::Plain, keeps));
        }
        Doc { body, foot: row(vec![small_btn("Cancel", send("cancel")), Node::Space, btn("Uninstall", send("confirm"), Kind::Danger, false)]), ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{ipc, preview};
    use super::*;

    /// Tous les textes d'une page, a la suite.
    fn texts(d: &Doc) -> String {
        fn walk(n: &Node, out: &mut String) {
            match n {
                Node::Brand(t) | Node::Title(t) | Node::Lede(t) | Node::Text(t) | Node::Strong(t) | Node::Small(t) | Node::Path(t) | Node::Key(t) | Node::St(_, t) | Node::Code(t) => {
                    out.push_str(t);
                    out.push('\n');
                }
                Node::Note(_, k) | Node::Card { kids: k, .. } | Node::Row(k) | Node::Col(k) => k.iter().for_each(|x| walk(x, out)),
                Node::Check { label, sub, .. } => {
                    out.push_str(label);
                    out.push('\n');
                    if let Some(s) = sub {
                        out.push_str(s);
                        out.push('\n');
                    }
                }
                Node::Button { label, .. } => {
                    out.push_str(&format!("[{label}]\n"));
                }
                Node::List(_, l) | Node::Steps(l) | Node::Progress(l) => l.iter().for_each(|x| {
                    out.push_str(x);
                    out.push('\n');
                }),
                Node::Grid(g) => g.iter().for_each(|(k, v)| {
                    out.push_str(k);
                    out.push('\n');
                    v.iter().for_each(|x| walk(x, out));
                }),
                Node::Space => {}
            }
        }
        let mut out = String::new();
        for n in d.head.iter().chain(&d.body).chain(&d.foot) {
            walk(n, &mut out);
        }
        out
    }

    /// Chaque clic de la page.
    fn acts(d: &Doc) -> Vec<(String, Act, bool)> {
        fn walk(n: &Node, out: &mut Vec<(String, Act, bool)>) {
            match n {
                Node::Note(_, k) | Node::Card { kids: k, .. } | Node::Row(k) | Node::Col(k) => k.iter().for_each(|x| walk(x, out)),
                Node::Grid(g) => g.iter().for_each(|(_, v)| v.iter().for_each(|x| walk(x, out))),
                Node::Check { label, act, disabled, .. } | Node::Button { label, act, disabled, .. } => out.push((label.clone(), act.clone(), *disabled)),
                _ => {}
            }
        }
        let mut out = vec![];
        for n in d.head.iter().chain(&d.body).chain(&d.foot) {
            walk(n, &mut out);
        }
        out
    }

    fn rendered(page: ipc::Page, msgs: &[Value]) -> Renderer {
        let mut r = Renderer::new(page);
        let mut ready = false;
        for m in msgs {
            ready |= r.recv(m);
        }
        assert!(ready, "the page never drew itself");
        r
    }

    #[test]
    fn every_preview_page_draws_and_every_click_is_a_command_its_window_accepts() {
        for (name, page, msgs, _) in preview::pages() {
            let mut r = rendered(page, &msgs);
            let d = r.doc();
            assert!(!d.body.is_empty(), "{name}: empty page");
            for (label, act, _) in acts(&d) {
                for raw in r.act(&act) {
                    assert!(ipc::parse(page, &raw).is_ok(), "{name}: {label} sends {raw}, refused: {:?}", ipc::parse(page, &raw));
                }
                // les etats locaux reviennent comme avant
                r = rendered(page, &msgs);
            }
        }
    }

    #[test]
    fn the_wizard_says_what_the_web_page_said() {
        let pages = preview::pages();
        let get = |n: &str| pages.iter().find(|p| p.0 == n).unwrap();
        let (_, page, msgs, _) = get("wizard-1-welcome");
        let d = rendered(*page, msgs).doc();
        let t = texts(&d);
        assert!(t.contains("Play the instruments of Ableton Live and FL Studio from Uppwind Studio"), "{t}");
        assert!(t.contains("[Customize]") && t.contains("[Install]") && t.contains("Uninstall any time from Windows Settings \u{203a} Apps."), "{t}");
        let (_, page, msgs, _) = get("wizard-3-ports");
        let t = texts(&rendered(*page, msgs).doc());
        assert!(t.contains("Step 2 of 4") && t.contains("[Get loopMIDI]") && t.contains("Type \u{201c}Uppwind Link\u{201d} under \u{201c}New port-name\u{201d}, click +."), "{t}");
        let (_, page, msgs, _) = get("wizard-6-done");
        let mut r = rendered(*page, msgs);
        let t = texts(&r.doc());
        assert!(t.contains("Uppwind Link is ready") && t.contains("[Show]") && t.contains("[Copy]") && t.contains("[Open the studio]"), "{t}");
        // le code est cache, puis montre
        assert!(t.contains("UWC-47410-\u{2022}\u{2022}") && !t.contains("0123456789abcdef"), "{t}");
        r.act(&Act::Reveal);
        assert!(texts(&r.doc()).contains("0123456789abcdef"));
        // Copy : la commande, et le bouton dit Copied
        assert_eq!(r.act(&Act::CopyCode), vec![r#"{"cmd":"copy","what":"code"}"#.to_string()]);
        assert!(texts(&r.doc()).contains("[Copied]"));
    }

    #[test]
    fn a_ticked_box_sends_the_choices_with_that_box_changed() {
        let pages = preview::pages();
        let (_, page, msgs, _) = pages.iter().find(|p| p.0 == "wizard-4-options").unwrap();
        let mut r = rendered(*page, msgs);
        let d = r.doc();
        let (_, act, _) = acts(&d).into_iter().find(|a| a.0 == "Open the studio when done").unwrap();
        let before = msgs[0]["wizard"]["choices"]["open_studio"].as_bool().unwrap();
        let raw = r.act(&act);
        let v: Value = serde_json::from_str(&raw[0]).unwrap();
        assert_eq!(v["cmd"], "choose");
        assert_eq!(v["choices"]["open_studio"], json!(!before));
        assert_eq!(v["choices"]["daws"], msgs[0]["wizard"]["choices"]["daws"]);
        assert!(matches!(ipc::parse(*page, &raw[0]), Ok(ipc::Request::Choose(_))));
    }

    #[test]
    fn the_status_window_keeps_its_settings_panel_new_code_and_escape() {
        let pages = preview::pages();
        let (_, page, msgs, _) = pages.iter().find(|p| p.0 == "status").unwrap();
        let mut r = rendered(*page, msgs);
        let t = texts(&r.doc());
        for want in ["Remote control", "Studio", "DAWs", "MIDI ports", "Sound", "Discord", "Help", "[Check again]", "[Close]", "[Settings]", "[New code\u{2026}]", "[Sound not coming back?]"] {
            assert!(t.contains(want), "{want} missing in\n{t}");
        }
        // New code… : la confirmation, puis la commande
        r.act(&Act::ConfirmNew(true));
        assert!(texts(&r.doc()).contains("[Make a new code]"));
        assert_eq!(r.act(&Act::MakeNewCode), vec![r#"{"cmd":"newcode"}"#.to_string()]);
        // Settings, puis Echap le ferme ; Echap encore : la fenetre se ferme
        r.act(&Act::Settings(true));
        let t = texts(&r.doc());
        assert!(t.contains("Only this window changes these settings: the studio cannot."), "{t}");
        if crate::STORE {
            // (la version du Microsoft Store : le Store met a jour ; les plugins se retirent ici)
            assert!(t.contains("Updates come from the Microsoft Store.") && t.contains("[Remove plugins]"), "{t}");
        } else {
            assert!(t.contains("[Check for updates]") && t.contains("Update automatically"), "{t}");
        }
        assert!(r.act(&Act::Escape).is_empty());
        assert!(!texts(&r.doc()).contains("Only this window changes these settings"));
        assert_eq!(r.act(&Act::Escape), vec![r#"{"cmd":"close"}"#.to_string()]);
        // une erreur : la note du bas, puis elle s'en va
        r.recv(&json!({ "type": "error", "message": "Not now." }));
        let n = r.doc().toast.unwrap();
        assert_eq!((n.0, n.1.as_str()), (Tone::Bad, "Not now."));
        r.act(&Act::ToastGone(n.2));
        assert!(r.doc().toast.is_none());
    }

    #[test]
    fn the_uninstall_window_asks_then_says_what_it_did() {
        let pages = preview::pages();
        let (_, page, msgs, _) = pages.iter().find(|p| p.0 == "uninstall-1-confirm").unwrap();
        let t = texts(&rendered(*page, msgs).doc());
        assert!(t.contains("Uninstall Uppwind Link") && t.contains("[Cancel]") && t.contains("[Uninstall]") && t.contains("Removed"), "{t}");
        let (_, page, msgs, _) = pages.iter().find(|p| p.0 == "uninstall-2-done").unwrap();
        let t = texts(&rendered(*page, msgs).doc());
        assert!(t.contains("Uppwind Link is uninstalled") && t.contains("Left for you") && t.contains("[Close]"), "{t}");
        // en cours : pas de « ready » (comme la page web)
        let mut r = Renderer::new(ipc::Page::Uninstall);
        assert!(!r.recv(&json!({ "type": "uninstall", "plan": null, "removal": null, "running": true })));
        r.recv(&json!({ "type": "progress", "line": "Removing the program" }));
        assert!(texts(&r.doc()).contains("Removing the program"));
    }

    #[test]
    fn masked_codes_keep_only_their_port() {
        assert_eq!(masked("UWC2-47410-abc"), format!("UWC2-47410-{}", "\u{2022}".repeat(16)));
        assert_eq!(masked("UWC-1-x"), format!("UWC-1-{}", "\u{2022}".repeat(16)));
        assert_eq!(masked("nope"), "\u{2022}".repeat(16));
        assert_eq!(ago(5.0), "just now");
        assert_eq!(ago(90.0), "2 min ago");
        assert_eq!(ago(7200.0), "2 h ago");
    }
}
