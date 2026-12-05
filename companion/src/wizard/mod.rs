// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Uppwind
//! (24 oct.) Le compagnon s'installe lui-meme, plutot qu'un setup.exe NSIS, et le moins possible a faire pour
//! l'utilisateur.
//!
//!   un double-clic sur l'exe telecharge  → la fenetre d'installation (steps.rs : la machine a etats ; flow.rs : ce que
//!                                          fait « Install », c'est-a-dire install.rs et setup/ dans l'ordre)
//!   le menu Demarrer, l'icone, --app     → l'appli : l'icone de la zone de notification et la fenetre d'etat (src/tray)
//!   --uninstall (Applications installees)→ une fenetre de confirmation, puis tout est remis (flow.rs ; --quiet : sans)
//!   --sandbox <dossier>                  → tout cela dans un dossier d'essai : le programme, ses raccourcis, son
//!                                          fichier d'appairage ; l'entree « Applications installees » sous
//!                                          HKCU\Software\UppwindLinkTest ; Live et FL lus mais jamais changes
//!   --wizard · --smoke-test [wizard|status|uninstall] · --ui-preview <dossier> · --version
//!
//! Dans main.rs : `wizard::early()` en tete, et ses options sautees par parse_args. Rien d'autre ne change pour la
//! console du compagnon (un terminal, ou une option).

pub mod arp;
pub mod firstrun;
pub mod flow;
pub mod steps;

use crate::install::{self, Dirs};
use crate::setup::env::Probe;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// (29 nov.) Le nom (sans .exe) sous lequel la StartupTask du paquet du Store lance le compagnon (dev/store/).
pub const STORE_STARTUP_EXE: &str = "uppwind-link-startup";
/// La page du studio : l'origine que cet exe accepte par defaut (security.rs, UPPWIND_STUDIO_ORIGIN a la compilation),
/// pas une adresse ecrite une seconde fois ici (une copie pour un autre studio ouvre le sien).
pub fn studio_url() -> &'static str {
    static URL: OnceLock<String> = OnceLock::new();
    URL.get_or_init(|| format!("{}/atelier", crate::security::default_studio_origin().trim_end_matches('/')))
}
pub const LOOPMIDI_URL: &str = "https://www.tobias-erichsen.de/software/loopmidi.html";
pub const WEBVIEW2_URL: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";
pub const VBCABLE_URL: &str = "https://vb-audio.com/Cable/";

static SANDBOX: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Le dossier du bac a sable (--sandbox), s'il y en a un.
pub fn sandbox() -> Option<&'static Path> {
    SANDBOX.get().and_then(|s| s.as_deref())
}

/// Un essai de l'installeur : --sandbox, ou UWC_INSTALL_ROOT a la main. Live, FL et la vraie entree « Uninstall »
/// ne sont alors jamais touches (sauf la fausse machine de UWC_SETUP_ROOT).
pub fn trial() -> bool {
    sandbox().is_some() || std::env::var_os(install::ROOT_ENV).is_some_and(|v| !v.is_empty())
}

/// Les options lues ici : main.rs (parse_args) les saute ; Some(true) : suivie d'une valeur.
pub fn is_flag(a: &str) -> Option<bool> {
    match a {
        "--sandbox" | "--ui-preview" | "--shot" | "--download" | "--verify-release" | "--release-tag" => Some(true),
        "--app" | "--replace" | "--quiet" | "--wizard" | "--version" | "--smoke-test" | "--self-update" | "--show" | "--check-update" | "--update-keys" => Some(false),
        _ => None,
    }
}

/// Ce que main.rs fait ensuite.
pub enum Early {
    /// fini : ce code de sortie
    Exit(i32),
    /// le compagnon avec son icone : le serveur dans un fil, l'icone et ses fenetres sur le fil principal
    App(crate::tray::AppMode),
    /// la console du compagnon, comme avant
    Console,
}

/// Les options d'un essai pour les raccourcis et les lancements : --sandbox "<dossier>".
pub fn extra_args() -> Vec<String> {
    sandbox().map(|d| vec!["--sandbox".into(), d.display().to_string()]).unwrap_or_default()
}

/// Le fichier d'etat du compagnon (port, jeton, pid) : celui de l'utilisateur, ou celui du bac a sable.
pub fn state_file() -> PathBuf {
    match sandbox() {
        Some(d) => d.join(crate::STATE_NAME),
        None => crate::home_dir().join(crate::STATE_NAME),
    }
}

fn absolute(p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().map(|d| d.join(p)).unwrap_or_else(|_| p.to_path_buf())
    }
}

/// En tete de main() : le bac a sable, puis la fenetre qu'il faut (ou la console).
pub fn early(raw: &[String]) -> Early {
    let mut sb: Option<PathBuf> = None;
    let mut rest: Vec<&str> = Vec::new();
    let mut it = raw.iter();
    while let Some(a) = it.next() {
        if a == "--sandbox" {
            match it.next() {
                Some(d) if !d.starts_with("--") => sb = Some(absolute(Path::new(&if cfg!(windows) { d.replace('/', "\\") } else { d.clone() }))),
                _ => {
                    eprintln!("--sandbox needs a folder");
                    return Early::Exit(2);
                }
            }
        } else {
            rest.push(a.as_str());
        }
    }
    if let Some(d) = &sb {
        if let Err(e) = std::fs::create_dir_all(d) {
            eprintln!("cannot create the sandbox {} ({e})", d.display());
            return Early::Exit(1);
        }
        // avant tout fil : install.rs lit UWC_INSTALL_ROOT (le programme, les raccourcis, le journal vont dans le bac)
        std::env::set_var(install::ROOT_ENV, d);
    }
    let _ = SANDBOX.set(sb.clone());
    let has = |f: &str| rest.contains(&f);
    let value_of = |f: &str| rest.iter().position(|a| *a == f).and_then(|i| rest.get(i + 1)).map(|s| s.to_string());
    if has("--version") {
        println!("{VERSION}");
        return Early::Exit(0);
    }
    if has("--ui-preview") {
        let Some(dir) = value_of("--ui-preview") else {
            eprintln!("--ui-preview needs a folder");
            return Early::Exit(2);
        };
        return Early::Exit(crate::ui::preview::write_all(Path::new(&dir)));
    }
    if has("--smoke-test") {
        let kind = value_of("--smoke-test").filter(|k| !k.starts_with("--")).unwrap_or_else(|| "wizard".into());
        return Early::Exit(crate::ui::smoke_test(&kind));
    }
    if has("--uninstall") {
        return Early::Exit(uninstall_main(has("--quiet")));
    }
    // (11 nov., update.rs) l'exe telecharge et verifie par la fenetre d'etat d'une version d'avant : il s'installe
    if has("--check-update") {
        return Early::Exit(crate::update::console(value_of("--download").as_deref().map(Path::new)));
    }
    // (24 nov., audit E2) les fichiers d'une release, verifies hors ligne avec les cles de cette version (RELEASING.md)
    if has("--verify-release") {
        let (Some(dir), Some(tag)) = (value_of("--verify-release"), value_of("--release-tag")) else {
            eprintln!("--verify-release needs a folder and --release-tag v<x>.<y>.<z>");
            return Early::Exit(2);
        };
        return Early::Exit(crate::update::verify_release_console(Path::new(&dir), &tag));
    }
    if has("--update-keys") {
        return Early::Exit(crate::update::update_keys_console());
    }
    if has(crate::update::SELF_UPDATE_FLAG) {
        // (29 nov.) la version du Store ne se remplace jamais elle-meme : le Store met a jour
        if crate::STORE {
            eprintln!("{}", crate::STORE_UPDATES);
            return Early::Exit(2);
        }
        return Early::Exit(self_update(has("--show")));
    }
    if has("--wizard") {
        if has("--quiet") {
            return Early::Exit(console_install(installed_version_now(), false));
        }
        return Early::Exit(run_wizard(installed_version_now()));
    }
    if has("--app") {
        return Early::App(crate::tray::AppMode { window: true, replace: has("--replace") });
    }
    if rest.is_empty() && crate::STORE {
        // (29 nov.) la version du Microsoft Store, lancee depuis le menu Demarrer : la fenetre d'installation la premiere
        // fois (les DAW, les plugins ; flow::install_store), l'appli ensuite. Jamais de copie ailleurs.
        let fait = crate::state_file::read(&state_file()).is_some_and(|v| v[flow::STORE_SETUP_KEY].is_string());
        // la StartupTask du paquet lance ce meme programme sous le nom STORE_STARTUP_EXE (elle ne passe pas d'argument) :
        // l'icone seule, sans fenetre
        let au_demarrage = std::env::current_exe().ok().and_then(|p| p.file_stem().map(|s| s.to_string_lossy().eq_ignore_ascii_case(STORE_STARTUP_EXE))).unwrap_or(false);
        if au_demarrage {
            return Early::App(crate::tray::AppMode { window: false, replace: false });
        }
        return if fait { Early::App(crate::tray::AppMode { window: true, replace: false }) } else { Early::Exit(run_wizard(None)) };
    }
    if rest.is_empty() {
        // sans option (ou seulement --sandbox, pour essayer le premier lancement depuis un terminal)
        let seen = observe(sb.is_some());
        return match firstrun::decide(&seen, VERSION) {
            firstrun::Launch::Console => Early::Console,
            firstrun::Launch::App => Early::App(crate::tray::AppMode { window: true, replace: false }),
            firstrun::Launch::Wizard { installed } => Early::Exit(run_wizard(installed)),
            firstrun::Launch::OpenInstalled => Early::Exit(open_installed()),
        };
    }
    Early::Console
}

/// La version de la copie installee : l'entree « Applications installees » si elle nomme ce dossier, sinon le bloc de
/// version de l'exe installe ; None : inconnue (une copie d'avant l'assistant).
pub fn installed_version(dirs: &Dirs) -> Option<String> {
    if let Ok(key) = arp::key() {
        if let Some((v, loc)) = arp::installed(&arp::ArpRegistry, &key) {
            if crate::setup::same_path(Path::new(&loc), &dirs.app_dir()) {
                return Some(v);
            }
        }
    }
    firstrun::file_version(&dirs.exe())
}

fn installed_version_now() -> Option<String> {
    let d = Dirs::from_env().ok()?;
    d.exe().is_file().then(|| installed_version(&d).unwrap_or_default())
}

fn observe(force_double_click: bool) -> firstrun::Seen {
    let dirs = Dirs::from_env().ok();
    let exe = std::env::current_exe().ok();
    let installed_exe = dirs.as_ref().map(|d| d.exe());
    let from_install = matches!((&exe, &installed_exe), (Some(a), Some(b)) if firstrun::same_file(a, b));
    let installed = installed_exe.as_ref().is_some_and(|p| p.is_file());
    firstrun::Seen {
        no_args: true,
        double_click: force_double_click || firstrun::double_clicked(),
        from_install,
        installed,
        installed_version: if installed { dirs.as_ref().and_then(installed_version) } else { None },
    }
}

/// Lance un programme detache (sans console, sans nos poignees) → son pid. Nos entree et sorties standard ne passent
/// pas au fils : un programme qui lit notre sortie par un tube (un script, un test) attendrait sinon la fin du
/// compagnon lance, qui tient le tube ouvert.
pub fn spawn_detached(exe: &Path, args: &[String]) -> Result<u32, String> {
    #[cfg(windows)]
    {
        spawn_detached_win(exe, args)
    }
    #[cfg(not(windows))]
    {
        let mut c = std::process::Command::new(exe);
        c.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        c.spawn().map(|ch| ch.id()).map_err(|e| format!("cannot start {} ({e})", exe.display()))
    }
}

/// (29 nov., 0.4.18) Windows : CreateProcessW sans aucune poignee heritee (bInheritHandles = FALSE) ni poignee standard
/// (pas de STARTF_USESTDHANDLES), DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP comme avant : le fils ne recoit plus les
/// trois poignees NUL heritees que passait std::process::Command, rien d'autre ne change (sans console, le meme dossier
/// courant, le meme environnement). Ce n'est PAS un correctif d'Hybrid Analysis : son signal api-0 (« Writes data to a
/// remote process », 0x11C0 octets puis 8 vers la copie lancee) est identique avant et apres ce changement (rapports
/// 6b0c8e22… et 6b0c973f…), et il apparait pour toute creation de processus dans ce bac a sable, y compris
/// msedgewebview2.exe → msedgewebview2.exe. Qui ecrit ces octets n'est pas etabli ; rien de notre appel ne les provoque.
#[cfg(windows)]
fn spawn_detached_win(exe: &Path, args: &[String]) -> Result<u32, String> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{CreateProcessW, CREATE_NEW_PROCESS_GROUP, CREATE_UNICODE_ENVIRONMENT, DETACHED_PROCESS, PROCESS_INFORMATION, STARTUPINFOW};
    let app: Vec<u16> = exe.as_os_str().encode_wide_z();
    let mut line: Vec<u16> = command_line(&exe.to_string_lossy(), args).encode_utf16().chain([0]).collect();
    let si = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut pi = PROCESS_INFORMATION::default();
    // SAFETY : des chaines terminees par 0 qui vivent pendant l'appel ; les poignees rendues sont fermees
    unsafe {
        CreateProcessW(
            PCWSTR(app.as_ptr()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_UNICODE_ENVIRONMENT,
            None,
            PCWSTR::null(),
            &si,
            &mut pi,
        )
        .map_err(|e| format!("cannot start {} ({e})", exe.display()))?;
        let _ = CloseHandle(pi.hThread);
        let _ = CloseHandle(pi.hProcess);
    }
    Ok(pi.dwProcessId)
}

#[cfg(windows)]
trait WideZ {
    fn encode_wide_z(&self) -> Vec<u16>;
}

#[cfg(windows)]
impl WideZ for std::ffi::OsStr {
    fn encode_wide_z(&self) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        self.encode_wide().chain([0]).collect()
    }
}

/// (pure) La ligne de commande Windows : chaque argument cite comme le lit CommandLineToArgvW (celui que Rust lit au
/// demarrage), les guillemets et les barres obliques inverses qui les precedent echappes.
pub fn command_line(exe: &str, args: &[String]) -> String {
    fn quote(a: &str, out: &mut String) {
        if !a.is_empty() && !a.contains([' ', '\t', '\n', '\u{b}', '"']) {
            out.push_str(a);
            return;
        }
        out.push('"');
        let mut slashes = 0;
        for c in a.chars() {
            match c {
                '\\' => slashes += 1,
                '"' => {
                    out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                    out.push('"');
                    slashes = 0;
                }
                _ => {
                    out.extend(std::iter::repeat_n('\\', slashes));
                    out.push(c);
                    slashes = 0;
                }
            }
        }
        out.extend(std::iter::repeat_n('\\', slashes * 2));
        out.push('"');
    }
    // le programme lui-meme : toujours entre guillemets, sans echappement (un chemin ne contient pas de guillemet)
    let mut out = format!("\"{exe}\"");
    for a in args {
        out.push(' ');
        quote(a, &mut out);
    }
    out
}

/// Nos entree et sorties standard ne passent plus aux processus que l'on lance (CreateProcess passe toutes les poignees
/// heritables, pas seulement celles qu'on lui donne).
#[cfg(windows)]
fn keep_std_handles() {
    use windows::Win32::Foundation::{SetHandleInformation, HANDLE_FLAGS, HANDLE_FLAG_INHERIT};
    use windows::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    unsafe {
        for s in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            if let Ok(h) = GetStdHandle(s) {
                if !h.is_invalid() && !h.0.is_null() {
                    let _ = SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
                }
            }
        }
    }
}

/// La meme version (ou plus recente) est installee : on lui passe la main (elle montre sa fenetre).
fn open_installed() -> i32 {
    let Ok(dirs) = Dirs::from_env() else { return 1 };
    let mut args = vec!["--app".to_string()];
    args.extend(extra_args());
    match spawn_detached(&dirs.exe(), &args) {
        Ok(_) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// Les morceaux de l'installation : les dossiers, la machine, la cle de l'entree, le fichier d'etat.
pub struct Parts {
    pub dirs: Dirs,
    pub probe: Probe,
    pub simulate_daws: bool,
    pub arp_key: String,
    pub state_file: PathBuf,
    pub extra_args: Vec<String>,
    /// (29 oct.) ou vont les plugins Uppwind Link (simules dans le bac a sable, comme Live et FL)
    pub plugins: crate::plugin_install::Target,
}

pub fn parts() -> Result<Parts, String> {
    let dirs = Dirs::from_env()?;
    let probe = Probe::from_env()?;
    let simulate_daws = trial() && !probe.fake;
    let plugins = crate::plugin_install::target_for(&probe.paths, probe.fake, simulate_daws)?;
    Ok(Parts { dirs, simulate_daws, probe, arp_key: arp::key()?, state_file: state_file(), extra_args: extra_args(), plugins })
}

impl Parts {
    pub fn env<'a>(&'a self, reg: &'a dyn crate::setup::env::Registry) -> flow::Env<'a> {
        flow::Env {
            dirs: self.dirs.clone(),
            probe: &self.probe,
            simulate_daws: self.simulate_daws,
            arp_reg: reg,
            arp_key: self.arp_key.clone(),
            state_file: self.state_file.clone(),
            extra_args: self.extra_args.clone(),
            stamp: crate::setup::scripts::now_stamp(),
            plugins: self.plugins.clone(),
            plugin_bundle: crate::plugin_install::Bundle::embedded(),
            component_bundle: crate::plugin_install::Bundle::component(),
        }
    }
}

/// Le modele de la fenetre d'installation : une simulation de `--setup` (avec les reglages de FL), rien n'est ecrit.
pub fn detect(update_from: Option<String>) -> Result<steps::Model, String> {
    let p = parts()?;
    let opts = crate::setup::Opts { fl_settings: Some(true), ..Default::default() };
    let r = crate::setup::gather(&p.probe, &opts, &crate::setup::scripts::now_stamp());
    Ok(steps::Model::from_report(&r, update_from, sandbox().map(|d| d.display().to_string()), p.simulate_daws, p.dirs.app_dir().display().to_string()))
}

/// Le code d'appairage du compagnon qui tourne (son fichier d'etat) : « UWC-<port>-<jeton> ».
/// (Montre dans la fenetre ou la console de l'installation, jamais ecrit dans companion.log.)
pub fn pairing_code(state: &Path) -> Option<String> {
    crate::pairing_code_of(&std::fs::read_to_string(state).ok()?)
}

/// Le temps laisse a un compagnon lance pour ecouter (son fichier d'etat).
const START_WAIT: Duration = Duration::from_secs(8);
/// (12 nov., relecture) la copie d'avant, relancee apres une mise a jour ratee : un peu plus (une machine chargee, un
/// antivirus qui la relit), pour ne pas annoncer a tort qu'elle ne demarre pas
const RESTART_WAIT: Duration = Duration::from_secs(15);

/// Le fichier d'etat, des que le compagnon `pid` l'a ecrit (il l'ecrit des qu'il ecoute) ; None : pas dans le temps
/// `within` (il ne demarre pas, ou il s'est arrete).
pub fn wait_listening(state_file: &Path, pid: u32, within: Duration) -> Option<serde_json::Value> {
    let t0 = Instant::now();
    loop {
        if let Ok(raw) = std::fs::read_to_string(state_file) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                if v["pid"].as_u64() == Some(pid as u64) {
                    return Some(v);
                }
            }
        }
        if t0.elapsed() >= within {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Les effets reels de flow.rs : la progression (vers la fenetre), le compagnon qui tourne ferme proprement, le
/// nouveau lance, le nettoyage apres coup.
pub struct RealHooks<F: Fn(&str)> {
    pub progress: F,
    pub state_file: PathBuf,
}

impl<F: Fn(&str)> flow::Hooks for RealHooks<F> {
    fn progress(&self, line: &str) {
        (self.progress)(line)
    }
    fn stop_running(&self) -> Option<String> {
        crate::tray::single::request_quit(Duration::from_secs(6)).then(|| "Closed the Uppwind Link that was running (it starts again at the end).".to_string())
    }
    /// (29 oct.) macOS : le gardien des ports MIDI, dont le fichier est a cote du fichier d'etat (midi_ports.rs)
    fn stop_midi_ports(&self) -> Result<Option<String>, String> {
        #[cfg(target_os = "macos")]
        let r = crate::midi_ports::stop_keeper(&crate::midi_ports::dir_of(&self.state_file), &crate::midi_ports::default_names());
        #[cfg(not(target_os = "macos"))]
        let r = Ok(None);
        r
    }
    fn start(&self, exe: &Path, args: &[String]) -> Result<Option<u16>, String> {
        let pid = spawn_detached(exe, args)?;
        match wait_listening(&self.state_file, pid, START_WAIT) {
            Some(v) => Ok(v["port"].as_u64().map(|p| p as u16)),
            None => Err("Uppwind Link was installed but did not start: open it from the Start menu.".into()),
        }
    }
    fn cleanup_later(&self, files: &[PathBuf], dirs: &[PathBuf], trees: &[PathBuf]) {
        cleanup_after_exit(files, dirs, trees);
    }
}

/// (26 oct.) cmd.exe de System32, par son chemin complet : Rust cherche un nom nu d'abord dans le dossier de l'exe, et
/// l'exe telecharge tourne depuis Telechargements (un « cmd.exe » pose a cote serait lance).
pub fn system_cmd() -> PathBuf {
    system32().join("cmd.exe")
}

/// (3 dec., audit P2-5) Le dossier System32, tel que Windows le donne (GetSystemDirectoryW), jamais d'apres une
/// variable d'environnement (SystemRoot, windir : un autre programme du compte peut les poser). Ailleurs, ou si
/// l'appel echoue : C:\Windows\System32.
pub fn system32() -> PathBuf {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
        let mut buf = [0u16; 512];
        // SAFETY : un tampon a nous ; la longueur rendue est celle ecrite (sans le 0), ou 0 / plus que le tampon en cas
        // d'echec
        let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
        if n > 0 && n < buf.len() {
            let p = PathBuf::from(String::from_utf16_lossy(&buf[..n]));
            if p.is_absolute() {
                return p;
            }
        }
    }
    PathBuf::from(r"C:\Windows\System32")
}

/// (pure, 3 dec., audit P2-5) La ligne que `cleanup_after_exit` passe a cmd.exe. cmd.exe remplace `%NOM%` meme entre
/// guillemets, et un guillemet fermerait la citation : un chemin qui contient `%` ou `"` donnerait un autre chemin a
/// `del` ou a `rd /s /q`. Dans ce cas → None : rien n'est lance. Aussi None quand il n'y a rien a effacer.
pub fn cleanup_line(sys32: &Path, files: &[PathBuf], empty_dirs: &[PathBuf], trees: &[PathBuf]) -> Option<String> {
    if files.is_empty() && empty_dirs.is_empty() && trees.is_empty() {
        return None;
    }
    let all = files.iter().chain(empty_dirs).chain(trees).map(|p| p.as_path()).chain([sys32]);
    if all.map(|p| p.to_string_lossy()).any(|s| s.contains('%') || s.contains('"')) {
        return None;
    }
    // (24 nov., audit M7) PING.EXE par son chemin complet : un nom nu est d'abord cherche par cmd.exe dans le dossier
    // courant (Telechargements, ou le compagnon telecharge est lance) ; un « ping.cmd » pose la y aurait tourne
    let mut cmd = format!("\"{}\" -n 4 127.0.0.1 >nul", sys32.join("PING.EXE").display());
    for f in files {
        cmd.push_str(&format!(" & del /f /q \"{}\"", f.display()));
    }
    for t in trees {
        cmd.push_str(&format!(" & rd /s /q \"{}\" 2>nul", t.display()));
    }
    for d in empty_dirs {
        cmd.push_str(&format!(" & rd \"{}\" 2>nul", d.display()));
    }
    Some(cmd)
}

/// Apres la sortie de ce processus (3 s) : efface ces fichiers, ces arbres (les donnees d'une fenetre), puis ces
/// dossiers s'ils sont vides (cmd.exe, sans fenetre). Pour l'exe qui se desinstalle lui-meme. (29 nov., 0.4.19) Ce
/// n'est plus que la desinstallation, et une mise a jour qui a echoue (l'exe telecharge) : sinon la mise a jour laisse
/// ce menage a la copie installee (sweep_update_leftovers).
/// Ici aucun processus ne survit, et MoveFileExW(MOVEFILE_DELAY_UNTIL_REBOOT) demande les droits d'administrateur
/// (l'installation est par utilisateur) : cmd.exe reste.
pub fn cleanup_after_exit(files: &[PathBuf], empty_dirs: &[PathBuf], trees: &[PathBuf]) {
    if files.is_empty() && empty_dirs.is_empty() && trees.is_empty() {
        return;
    }
    let sys32 = system32();
    let Some(cmd) = cleanup_line(&sys32, files, empty_dirs, trees) else {
        crate::log("cleanup: a path holds % or \", nothing is removed after exit (remove the leftovers by hand)");
        return;
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        keep_std_handles();
        let _ = std::process::Command::new(system_cmd())
            .current_dir(&sys32)
            .raw_arg(format!("/d /s /c \"{cmd}\""))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .spawn();
    }
    #[cfg(not(windows))]
    let _ = (sys32, cmd);
}

/// (29 nov., 0.4.18, pure) Les restes d'une mise a jour que la copie installee (`running`, lancee avec `--replace`)
/// peut effacer : dans `updates\`, les exe telecharges `uppwind-companion-<x.y.z>.exe` d'une version qui n'est pas plus
/// recente que `version` (jamais un plus recent : une verification automatique a pu le poser entre-temps), et dans le
/// dossier de l'application les copies mises de cote (`install::asides`). Jamais `running` lui-meme, rien d'autre.
pub fn update_leftovers(app_dir: &Path, running: &Path, version: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(crate::update::updates_dir(app_dir)) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Some(ver) = name.strip_prefix("uppwind-companion-").and_then(|n| n.strip_suffix(".exe")) else { continue };
            if crate::update::parse_version(ver).is_some() && !crate::update::is_newer(ver, version) && e.path().is_file() {
                v.push(e.path());
            }
        }
    }
    v.extend(install::asides(app_dir));
    v.retain(|p| !firstrun::same_file(p, running));
    v.sort();
    v
}

/// (29 nov., 0.4.18) La copie installee lancee avec `--replace` (fin d'une installation ou d'une mise a jour) efface
/// elle-meme les restes de `update_leftovers`, sur un fil a elle : l'exe telecharge qui l'a lancee, et la copie d'avant
/// qu'elle arrete, sont encore tenus quelques secondes, d'ou les essais repetes (`tries` fois, toutes les `every`).
/// Remplace le « cmd /c ping & del » que l'exe telecharge lancait avant de sortir.
pub fn sweep_update_leftovers(app_dir: &Path, running: &Path, version: &str, tries: u32, every: Duration) -> usize {
    let mut left = update_leftovers(app_dir, running, version);
    let mut n = 0;
    for i in 0..tries {
        left.retain(|p| {
            if !p.exists() || std::fs::remove_file(p).is_ok() {
                n += 1;
                false
            } else {
                true
            }
        });
        if left.is_empty() {
            break;
        }
        if i + 1 < tries {
            std::thread::sleep(every);
        }
    }
    n
}

/// La fenetre d'installation (Windows), sinon l'installation dans la console (macOS).
fn run_wizard(installed: Option<String>) -> i32 {
    if !crate::ui::has_windows() {
        return console_install(installed, true);
    }
    // la console d'un double-clic disparait tout de suite (la machine se lit en ~0,2 s, avant la fenetre)
    crate::ui::hide_console();
    let model = match detect(installed) {
        Ok(m) => m,
        Err(e) => {
            crate::ui::message_box("Uppwind Link", &format!("Uppwind Link cannot be installed: {e}"));
            return 1;
        }
    };
    crate::ui::run_page(Box::new(crate::ui::pages::WizardPage::new(steps::Wizard::new(model))))
}

/// (11 nov.) Les choix d'une mise a jour faite depuis la fenetre d'etat : seulement ce qui est deja pose (les scripts
/// des DAW a mettre a jour, les plugins deja installes), le demarrage avec Windows comme il est, rien de nouveau (ni
/// les reglages de FL, ni un DAW que la personne n'avait pas coche). `admin_ok` : l'invite d'administrateur des
/// plugins est permise (un clic sur « Update » ; jamais la mise a jour automatique).
pub fn update_choices(m: &steps::Model, autostart: bool, admin_ok: bool) -> steps::Choices {
    let mut daws: Vec<String> = m.daws.iter().filter(|d| d.selectable && d.action == "update").map(|d| d.id.clone()).collect();
    let au_update = m.plugins.au.as_ref().is_some_and(|a| a.action == "update");
    if m.plugins.selectable && (m.plugins.action == "update" || au_update) && (admin_ok || !m.plugins.admin) {
        daws.push(steps::PLUGINS.into());
    }
    steps::Choices { daws, fl_settings: false, autostart, open_studio: false }
}

/// (11 nov.) `--self-update [--show]` : cet exe vient d'etre telecharge et verifie (update.rs) ; il s'installe a la
/// place de la copie installee, comme l'installation, avec les choix de `update_choices`, arrete celui qui tourne et se
/// lance (`--background --replace`). `show` : sa fenetre d'etat s'ouvre ensuite. Le compte rendu va dans
/// `updates\last-update.json`, que la fenetre d'etat montre. Puis l'exe telecharge s'efface (apres la sortie).
fn self_update(show: bool) -> i32 {
    // (11 nov., relecture du Mac) seulement sous Windows : ailleurs le fichier n'a pas de version lisible (file_version),
    // donc rien ne refuserait une version plus ancienne, et il n'y a pas de mise a jour depuis l'app
    if !cfg!(windows) {
        eprintln!("--self-update is for Windows. On this computer, run --install from the new version instead.");
        return 1;
    }
    let p = match parts() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let updates = crate::update::updates_dir(&p.dirs.app_dir());
    let from = installed_version_now().filter(|v| !v.is_empty());
    let dst = p.dirs.exe();
    // (11 nov.) `failed` : cette version n'a pas pris la place (la mise a jour automatique ne la reessaie pas)
    let report = |ok: bool, failed: bool, errors: &[String], done: &[String]| {
        let _ = crate::update::write_last(&updates, VERSION, from.as_deref(), ok, failed, errors, done);
    };
    // (11 nov.) seulement plus recente que la copie installee (la version de son fichier ; pas de copie, ou pas de
    // version lisible : permis, c'est une reparation)
    let installed_file = if dst.is_file() { firstrun::file_version(&dst) } else { None };
    if let Err(e) = self_update_allowed(VERSION, installed_file.as_deref()) {
        report(false, true, std::slice::from_ref(&e), &[]);
        return 1;
    }
    let m = match detect(from.clone()) {
        Ok(m) => m,
        Err(e) => {
            report(false, true, std::slice::from_ref(&e), &[]);
            return 1;
        }
    };
    let c = update_choices(&m, p.dirs.startup_link().exists(), show);
    // (5 dec., audit N-1) Windows : le chemin REEL de l'image qui tourne, tenu jusqu'a la fin de cette fonction (`_held`) :
    // l'exe copie par flow::install est bien celui-ci (avant : current_exe, puis une copie par ce chemin ; un programme
    // du meme compte pouvait renommer l'exe lance et poser un autre fichier a sa place). La poignee se ferme a la sortie
    // du processus, avant l'effacement de cet exe (sweep_update_leftovers, ou cleanup_after_exit plus bas).
    #[cfg(windows)]
    let (exe, _held) = match held_own_image() {
        Ok(x) => x,
        Err(e) => {
            report(false, true, std::slice::from_ref(&e), &[]);
            return 1;
        }
    };
    #[cfg(not(windows))]
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            report(false, true, &[format!("cannot find this program's own file ({e})")], &[]);
            return 1;
        }
    };
    // (11 nov.) la copie d'avant, gardee le temps de la mise a jour : elle revient si la nouvelle ne demarre pas
    let backup = updates.join("uppwind-companion-previous.exe");
    let had_previous = dst.is_file() && !firstrun::same_file(&exe, &dst);
    let have_backup = had_previous && std::fs::create_dir_all(&updates).is_ok() && std::fs::copy(&dst, &backup).is_ok();
    let reg = arp::ArpRegistry;
    // (12 nov.) l'entree « Applications installees » d'avant : elle revient avec la copie d'avant
    let arp_before = arp::snapshot(&reg, &p.arp_key);
    let env = p.env(&reg);
    let hooks = RealHooks { progress: |l: &str| println!("... {l}"), state_file: p.state_file.clone() };
    let o = flow::install(&env, &exe, &c, &hooks);
    let mut done = o.done.clone();
    done.extend(o.scripts.iter().cloned());
    done.extend(o.plugin_lines.iter().cloned());
    let mut errors = o.errors.clone();
    // (11 nov.) l'installation ou le lancement a echoue : la copie d'avant est relancee comme son raccourci de
    // demarrage (`--background`), remise d'abord si l'installation l'avait deja remplacee
    // (ailleurs que sous Windows, flow::install ne lance rien : seul compte ce qui a echoue)
    let new_running = if cfg!(windows) { o.port.is_some() || crate::tray::single::running() } else { o.ok };
    if cfg!(windows) {
        let installed_is_previous = dst.is_file() && std::fs::read(&dst).ok() != std::fs::read(&exe).ok();
        match restore_plan(new_running, had_previous, installed_is_previous, have_backup) {
            Restore::Nothing => {}
            Restore::Lost => errors.push("The previous Uppwind Link could not be put back: install it again from the release page.".into()),
            plan => {
                let back = if plan == Restore::PutBackThenStart { install::replace_exe(&backup, &dst).map(|_| ()) } else { Ok(()) };
                // (12 nov.) la copie d'avant est de nouveau celle installee : son entree aussi (essai du 12 nov. : sinon
                // l'entree annonce la version qui n'a pas pris la place, et un double-clic sur celle-ci ouvrait l'ancienne
                // au lieu de l'installer)
                if back.is_ok() {
                    match arp::restore(&reg, &p.arp_key, &arp_before) {
                        Ok(l) => done.extend(l),
                        Err(e) => errors.push(e),
                    }
                }
                let mut args = vec!["--background".to_string()];
                args.extend(p.extra_args.iter().cloned());
                let previous = from.as_deref().map(|v| format!(" ({v})")).unwrap_or_default();
                // (12 nov.) relancee, et vraiment repartie (son fichier d'etat) : sinon on le dit, au lieu de « relancee »
                match back.and_then(|_| spawn_detached(&dst, &args)) {
                    Ok(pid) if wait_listening(&p.state_file, pid, RESTART_WAIT).is_some() => done.push(format!("Started the previous Uppwind Link{previous} again.")),
                    Ok(_) => errors.push(format!("The previous Uppwind Link{previous} is back in place but did not start: open it from the Start menu.")),
                    Err(e) => errors.push(format!("The previous Uppwind Link could not be started again ({e}).")),
                }
            }
        }
    }
    let _ = std::fs::remove_file(&backup);
    report(errors.is_empty(), !new_running, &errors, &done);
    #[cfg(windows)]
    if show && o.port.is_some() {
        // le nouveau compagnon a pris la place : sa fenetre
        for _ in 0..20 {
            if crate::tray::single::signal_show() {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    // (29 nov., 0.4.18) l'exe telecharge (dans updates\) et la copie d'avant mise de cote (12 nov. : 6,6 Mo restaient)
    // ne sont plus effaces d'ici par un cmd.exe lance avant de sortir : la copie installee, lancee avec --replace, les
    // efface elle-meme une fois ce processus sorti (sweep_update_leftovers, tray/mod.rs). Si elle n'a pas demarre (la
    // copie d'avant est remise, sans --replace), personne d'autre ne le ferait : l'exe telecharge, plus recent que
    // celle-ci, resterait jusqu'a une version encore plus recente. Dans ce cas seulement, l'effacement apres la sortie.
    if !new_running && !firstrun::same_file(&exe, &p.dirs.exe()) && exe.starts_with(&updates) {
        cleanup_after_exit(std::slice::from_ref(&exe), &[], &[]);
    }
    if o.ok {
        0
    } else {
        1
    }
}

/// (5 dec., audit N-1) `--self-update` sous Windows : sa propre image (`plugin_install::elevate::own_image`, qui suit
/// un renommage), tenue (`elevate::hold` : ni ecriture, ni renommage, ni effacement tant que la poignee vit), puis
/// relue : si elle a change entre les deux, rien n'est installe.
#[cfg(windows)]
fn held_own_image() -> Result<(PathBuf, std::fs::File), String> {
    hold_image(crate::plugin_install::elevate::own_image)
}

/// (5 dec.) Le coeur de `held_own_image`, `image` donnant le chemin de l'image (les essais en passent un autre).
#[cfg(windows)]
fn hold_image(image: impl Fn() -> Option<PathBuf>) -> Result<(PathBuf, std::fs::File), String> {
    let exe = image().ok_or_else(|| "cannot find this program's own file".to_string())?;
    let held = crate::plugin_install::elevate::hold(&exe).map_err(|e| format!("cannot hold this program's own file while it installs ({e}): nothing was installed"))?;
    if image().as_deref() != Some(exe.as_path()) {
        return Err("this program's own file moved while it was being checked: nothing was installed".into());
    }
    Ok((exe, held))
}

/// (11 nov., pure) `--self-update` : cette version (`this`) peut-elle remplacer la copie installee, dont `installed` est
/// la version lue dans son fichier ? Seulement si elle est plus recente ; pas de copie, ou pas de version lisible :
/// permis (une reparation).
pub fn self_update_allowed(this: &str, installed: Option<&str>) -> Result<(), String> {
    match installed {
        Some(v) if crate::update::parse_version(v).is_some() && !crate::update::is_newer(this, v) => Err(format!("Uppwind Link {v} is installed: {this} is not newer, nothing was changed.")),
        _ => Ok(()),
    }
}

/// (11 nov.) Apres un `--self-update` : que faire de la copie d'avant ?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restore {
    /// la nouvelle tourne, ou il n'y avait rien avant
    Nothing,
    /// la copie installee est encore celle d'avant : la relancer
    Start,
    /// l'installation l'a remplacee : la remettre (depuis sa copie de cote), puis la relancer
    PutBackThenStart,
    /// remplacee, et pas de copie de cote : on le dit
    Lost,
}

/// (pure) `new_running` : la nouvelle version tourne ; `had_previous` : une copie etait installee ; `installed_is_previous`
/// : le fichier installe est encore celui d'avant ; `have_backup` : sa copie de cote existe.
pub fn restore_plan(new_running: bool, had_previous: bool, installed_is_previous: bool, have_backup: bool) -> Restore {
    if new_running || !had_previous {
        Restore::Nothing
    } else if installed_is_previous {
        Restore::Start
    } else if have_backup {
        Restore::PutBackThenStart
    } else {
        Restore::Lost
    }
}

fn ask(q: &str, default: bool) -> bool {
    use std::io::Write;
    print!("{q} [{}] ", if default { "Y/n" } else { "y/N" });
    let _ = std::io::stdout().flush();
    let mut s = String::new();
    if std::io::stdin().read_line(&mut s).is_err() {
        return default;
    }
    match s.trim().to_ascii_lowercase().as_str() {
        "" => default,
        a => matches!(a, "y" | "yes" | "o" | "oui"),
    }
}

fn pause() {
    use std::io::Write;
    print!("Press Enter to close this window.");
    let _ = std::io::stdout().flush();
    let mut s = String::new();
    let _ = std::io::stdin().read_line(&mut s);
}

/// (10 nov.) Ce que dit la console avant la premiere question : sous Windows, il manque WebView2 a la fenetre ; sous
/// macOS, il n'y a pas encore de fenetre d'installation.
fn console_intro() -> Vec<String> {
    if cfg!(target_os = "macos") {
        vec!["There is no setup window on macOS yet: the setup goes on here, in Terminal.".into()]
    } else {
        vec![
            "The setup window needs Microsoft Edge WebView2 Runtime, which is missing on this computer.".into(),
            format!("It is free, from Microsoft: {WEBVIEW2_URL}"),
            "Without it, the setup goes on here, in this window.".into(),
        ]
    }
}

/// (10 nov.) La question du demarrage automatique. Windows : le raccourci du dossier Demarrage (l'icone). macOS : un
/// LaunchAgent, une copie sans Terminal, donc sans `arm` (la reponse par defaut y est non : `Choices::for_console`).
const AUTOSTART_QUESTION: &str = if cfg!(target_os = "macos") {
    "Start Uppwind Link when you log in? That copy runs without Terminal, so remote control stays off in it."
} else {
    "Start Uppwind Link with Windows?"
};

/// Sans WebView2 (et sous macOS) : l'installation dans la console (les memes etapes, deux ou trois questions).
/// `--wizard --quiet` : la meme, sans question, avec les choix de `Choices::for_console` (tout ce qui a un sens, et
/// Start with Windows ; sous macOS, ni les reglages de FL ni le LaunchAgent) — une installation silencieuse, et
/// l'essai de bout en bout dans un bac a sable.
fn console_install(installed: Option<String>, interactive: bool) -> i32 {
    println!("Uppwind Link {VERSION}{}", if installed.is_some() { " (update)" } else { "" });
    if interactive {
        println!();
        for l in console_intro() {
            println!("{l}");
        }
        println!();
        if !ask("Install Uppwind Link now?", true) {
            return 1;
        }
    }
    let p = match parts() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let m = match detect(installed) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let mut c = steps::Choices::for_console(&m);
    if interactive {
        if m.daws.iter().any(|d| d.daw == "fl" && d.fl_settings.as_ref().is_some_and(|f| f.changes > 0)) {
            c.fl_settings = ask("Apply FL Studio's MIDI settings for you? (FL Studio closed; a backup is kept; uninstalling puts them back)", true);
        }
        // (29 oct.) les plugins Uppwind Link (VST3) ; (10 nov.) sous macOS, leurs Audio Units (Logic Pro) avec eux : la
        // question dit ce qui serait pose
        if m.plugins.changes() {
            let ch = |a: &str| matches!(a, "install" | "update");
            let q = match m.plugins.au.as_ref() {
                Some(au) => {
                    let mut what = Vec::new();
                    if ch(&m.plugins.action) {
                        what.push(format!("VST3, for FL Studio, in {}", m.plugins.folder));
                    }
                    if ch(&au.action) {
                        what.push(format!("Audio Units, for Logic Pro, in {}", au.folder));
                    }
                    format!("Install the Uppwind Link plugins ({})?", what.join("; "))
                }
                None => format!(
                    "Install the Uppwind Link plugins (VST3, needed for FL Studio) in {}?{}",
                    m.plugins.folder,
                    if m.plugins.admin { " Windows asks for administrator rights once." } else { "" }
                ),
            };
            if !ask(&q, true) {
                c.daws.retain(|d| d != steps::PLUGINS);
            }
        }
        c.autostart = ask(AUTOSTART_QUESTION, c.autostart);
    }
    // (29 oct.) --wizard --quiet promet « sans question » : pas d'invite d'administrateur de Windows non plus — des
    // plugins qui la demanderaient attendent `--install-plugins`
    if !interactive && m.plugins.admin && c.wants_plugins() {
        c.daws.retain(|d| d != steps::PLUGINS);
        println!("The Uppwind Link plugins need administrator rights, which a quiet setup does not ask for: not installed. Run: uppwind-companion --install-plugins");
    }
    let reg = arp::ArpRegistry;
    let env = p.env(&reg);
    let hooks = RealHooks { progress: |l: &str| println!("... {l}"), state_file: p.state_file.clone() };
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("cannot find this program's own file ({e})");
            return 1;
        }
    };
    let o = flow::install(&env, &exe, &c, &hooks);
    println!();
    for l in o.done.iter().chain(o.scripts.iter()).chain(o.fl_lines.iter()).chain(o.plugin_lines.iter()) {
        println!("  {l}");
    }
    for e in &o.errors {
        println!("  could not: {e}");
    }
    println!();
    for (i, t) in o.todo.iter().enumerate() {
        println!("{}. {}", i + 1, t.title);
        for l in &t.lines {
            println!("   {l}");
        }
    }
    if let Some(code) = o.port.and_then(|_| pairing_code(&p.state_file)) {
        println!();
        println!("PAIRING CODE (paste it once in the studio: Settings > Uppwind Link > Plugin windows):");
        println!();
        println!("    {code}");
    }
    // (10 nov.) Windows : la console d'un double-clic se ferme a la fin, d'ou la pause ; sous macOS, on est dans Terminal
    if interactive && !cfg!(target_os = "macos") {
        println!();
        pause();
    }
    if o.ok {
        0
    } else {
        1
    }
}

/// --uninstall : une fenetre de confirmation (lance depuis « Applications installees »), une question dans un
/// terminal, rien avec --quiet ; puis flow::uninstall.
fn uninstall_main(quiet: bool) -> i32 {
    let p = match parts() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    if !quiet && firstrun::console_is_ours() && crate::ui::has_windows() {
        crate::ui::hide_console();
        return crate::ui::run_page(Box::new(crate::ui::pages::UninstallPage::new()));
    }
    if !quiet && !ask("Uninstall Uppwind Link? It puts back what it changed in FL Studio and Ableton Live.", false) {
        return 1;
    }
    let reg = arp::ArpRegistry;
    let env = p.env(&reg);
    let hooks = RealHooks { progress: |l: &str| println!("... {l}"), state_file: p.state_file.clone() };
    let r = flow::uninstall(&env, &hooks);
    if let Some(b) = &r.blocked {
        eprintln!("{b}");
        return 1;
    }
    for l in &r.done {
        println!("{l}");
    }
    for e in &r.errors {
        eprintln!("could not: {e}");
    }
    for k in &r.kept {
        println!("Kept: {k}");
    }
    for t in &r.todo {
        println!("Left for you: {t}");
    }
    if !quiet && firstrun::console_is_ours() {
        pause();
    }
    if r.ok {
        0
    } else {
        1
    }
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn the_cleanup_runs_the_cmd_of_system32_never_a_bare_name() {
        let c = super::system_cmd();
        assert!(c.is_absolute() && c.is_file(), "{}", c.display());
        // (GetSystemDirectoryW rend souvent « C:\WINDOWS\system32 » : la casse n'est pas comparee)
        assert!(c.to_string_lossy().to_lowercase().ends_with(r"\system32\cmd.exe"), "{}", c.display());
    }

    /// (audit P2-5) System32 vient de Windows, pas de SystemRoot / windir.
    #[test]
    fn system32_does_not_follow_the_environment() {
        let s = super::system32();
        assert!(s.is_absolute() && s.join("cmd.exe").is_file(), "{}", s.display());
        let lower = s.to_string_lossy().to_lowercase();
        assert!(lower.ends_with(r"\system32"), "{lower}");
    }

    /// (audit P2-5) Un chemin avec % ou " : rien n'est passe a cmd.exe.
    #[test]
    fn the_cleanup_line_refuses_percent_signs_and_quotes() {
        use std::path::{Path, PathBuf};
        let sys = Path::new(r"C:\Windows\System32");
        let f = [PathBuf::from(r"C:\Users\a\AppData\Local\Uppwind Link\updates\uppwind-companion-9.0.0.exe")];
        let t = [PathBuf::from(r"C:\Users\a\AppData\Local\Uppwind Link\data")];
        let d = [PathBuf::from(r"C:\Users\a\AppData\Local\Uppwind Link")];
        let line = super::cleanup_line(sys, &f, &d, &t).unwrap();
        assert!(line.starts_with(r#""C:\Windows\System32\PING.EXE" -n 4 127.0.0.1 >nul"#), "{line}");
        assert!(line.contains(r#" & del /f /q "C:\Users\a\AppData\Local\Uppwind Link\updates\uppwind-companion-9.0.0.exe""#), "{line}");
        assert!(line.contains(r#" & rd /s /q "C:\Users\a\AppData\Local\Uppwind Link\data" 2>nul"#), "{line}");
        assert!(line.ends_with(r#" & rd "C:\Users\a\AppData\Local\Uppwind Link" 2>nul"#), "{line}");
        assert_eq!(super::cleanup_line(sys, &[], &[], &[]), None, "nothing to remove");
        for bad in [r"C:\Users\%USERPROFILE%\x", r"C:\x%TEMP", r#"C:\x" & calc & ""#] {
            let b = [PathBuf::from(bad)];
            assert_eq!(super::cleanup_line(sys, &b, &[], &[]), None, "file {bad}");
            assert_eq!(super::cleanup_line(sys, &[], &b, &[]), None, "dir {bad}");
            assert_eq!(super::cleanup_line(sys, &[], &[], &b), None, "tree {bad}");
            assert_eq!(super::cleanup_line(Path::new(bad), &f, &[], &[]), None, "system32 {bad}");
        }
    }
}

#[cfg(test)]
mod self_update_tests {
    #[test]
    fn the_command_line_quotes_like_command_line_to_argv() {
        let l = super::command_line(r"C:\Users\A B\AppData\Local\Uppwind Link\uppwind-companion.exe", &["--background".into(), "--replace".into(), "--sandbox".into(), r"C:\a dir\".into(), "say \"hi\"".into(), String::new()]);
        assert_eq!(l, r#""C:\Users\A B\AppData\Local\Uppwind Link\uppwind-companion.exe" --background --replace --sandbox "C:\a dir\\" "say \"hi\"" """#);
    }

    use super::*;

    #[test]
    fn self_update_only_replaces_an_older_copy() {
        assert!(self_update_allowed("0.4.0", Some("0.3.0")).is_ok());
        assert!(self_update_allowed("0.10.0", Some("0.9.9")).is_ok(), "numbers, not text");
        let e = self_update_allowed("0.4.0", Some("0.4.0")).unwrap_err();
        assert!(e.contains("0.4.0 is installed") && e.contains("not newer"), "{e}");
        assert!(self_update_allowed("0.4.0", Some("0.5.0")).is_err(), "a downgrade");
        assert!(self_update_allowed("0.4.0", Some("0.10.0")).is_err(), "a downgrade (numbers, not text)");
        // pas de copie installee, ou pas de version lisible : une reparation reste permise
        assert!(self_update_allowed("0.4.0", None).is_ok());
        assert!(self_update_allowed("0.4.0", Some("")).is_ok());
        assert!(self_update_allowed("0.4.0", Some("junk")).is_ok());
    }

    #[test]
    fn a_failed_self_update_starts_the_previous_copy_again() {
        assert_eq!(restore_plan(true, true, false, true), Restore::Nothing, "the new one runs");
        assert_eq!(restore_plan(true, true, true, true), Restore::Nothing);
        assert_eq!(restore_plan(false, false, false, false), Restore::Nothing, "nothing was installed before");
        assert_eq!(restore_plan(false, true, true, true), Restore::Start, "the install failed: the old file is still there");
        assert_eq!(restore_plan(false, true, true, false), Restore::Start);
        assert_eq!(restore_plan(false, true, false, true), Restore::PutBackThenStart, "installed but did not start");
        assert_eq!(restore_plan(false, true, false, false), Restore::Lost);
    }

    /// (12 nov.) « relancee » seulement si le compagnon ecrit son fichier d'etat avec son pid (il ecoute).
    #[test]
    fn wait_listening_reads_the_state_file_of_that_pid_only() {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let f = std::env::temp_dir().join(format!("uwc-wait-{}-{t}.json", std::process::id()));
        let short = Duration::from_millis(250);
        assert!(wait_listening(&f, 42, short).is_none(), "no state file");
        std::fs::write(&f, r#"{"pid": 41, "port": 47411}"#).unwrap();
        let t0 = Instant::now();
        assert!(wait_listening(&f, 42, short).is_none(), "another companion's file");
        assert!(t0.elapsed() >= short, "it waited");
        std::fs::write(&f, r#"{"pid": 42, "port": 47411}"#).unwrap();
        assert_eq!(wait_listening(&f, 42, short).unwrap()["port"].as_u64(), Some(47411));
        std::fs::write(&f, "not json").unwrap();
        assert!(wait_listening(&f, 42, Duration::ZERO).is_none());
        let _ = std::fs::remove_file(&f);
    }

    /// (29 nov., 0.4.18) La copie lancee avec --replace n'efface que les exe telecharges pas plus recents qu'elle et les
    /// copies mises de cote : jamais elle-meme, jamais un exe plus recent, ni la copie de sauvegarde, ni autre chose.
    #[test]
    fn the_replace_copy_removes_only_the_leftovers_of_an_update() {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let app = std::env::temp_dir().join(format!("uwc-sweep-{}-{t}", std::process::id()));
        let up = crate::update::updates_dir(&app);
        std::fs::create_dir_all(&up).unwrap();
        let me = app.join("uppwind-companion.exe");
        let keep = ["uppwind-companion-0.4.19.exe", "uppwind-companion-previous.exe", "last-update.json", "uppwind-companion-junk.exe"];
        let gone = ["uppwind-companion-0.4.18.exe", "uppwind-companion-0.4.17.exe"];
        for n in keep.iter().chain(gone.iter()) {
            std::fs::write(up.join(n), b"x").unwrap();
        }
        std::fs::write(&me, b"x").unwrap();
        std::fs::write(app.join("uppwind-companion.old-1-1.exe"), b"x").unwrap();
        std::fs::write(app.join("companion.log"), b"x").unwrap();
        let l = update_leftovers(&app, &me, "0.4.18");
        assert_eq!(l.len(), 3, "{l:?}");
        assert_eq!(sweep_update_leftovers(&app, &me, "0.4.18", 2, Duration::ZERO), 3);
        for n in keep {
            assert!(up.join(n).exists(), "{n} kept");
        }
        for n in gone {
            assert!(!up.join(n).exists(), "{n} removed");
        }
        assert!(me.exists() && app.join("companion.log").exists() && !app.join("uppwind-companion.old-1-1.exe").exists());
        // l'exe qui tourne, s'il est dans updates\ (un --replace lance depuis la), n'est jamais dans la liste
        assert!(update_leftovers(&app, &up.join("uppwind-companion-0.4.19.exe"), "0.4.19").iter().all(|p| !p.ends_with("uppwind-companion-0.4.19.exe")));
        let _ = std::fs::remove_dir_all(&app);
    }
}

/// (5 dec., audit N-1) `--self-update` tient sa propre image pendant qu'il s'installe.
#[cfg(all(test, windows))]
mod n1_tests {
    use super::*;

    fn base(tag: &str) -> PathBuf {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let b = std::env::temp_dir().join(format!("uwc-n1-{tag}-{}-{t}", std::process::id()));
        std::fs::create_dir_all(&b).unwrap();
        b
    }

    /// Tenue : ni ecrite, ni renommee, ni effacee ; ce que self_update en fait marche toujours (la lire, la comparer,
    /// la copier a la place de la copie installee avec replace_exe, comme flow::install).
    #[test]
    fn a_held_image_cannot_be_swapped_but_can_still_be_installed() {
        let b = base("held");
        let up = b.join("updates");
        std::fs::create_dir_all(&up).unwrap();
        let exe = up.join("uppwind-companion-9.0.0.exe");
        std::fs::write(&exe, b"MZ original").unwrap();
        let p = exe.clone();
        let (got, held) = hold_image(|| Some(p.clone())).unwrap();
        assert_eq!(got, exe);
        assert!(std::fs::write(&exe, b"MZ other").is_err(), "written while held");
        assert!(std::fs::rename(&exe, up.join("aside.exe")).is_err(), "renamed while held");
        assert!(std::fs::remove_file(&exe).is_err(), "removed while held");
        assert_eq!(std::fs::read(&got).unwrap(), b"MZ original");
        assert!(firstrun::same_file(&got, &exe));
        let dst = b.join("uppwind-companion.exe");
        assert_eq!(install::replace_exe(&got, &dst), Ok(None), "copied while held (nothing there yet)");
        std::fs::write(&dst, b"MZ previous").unwrap();
        install::replace_exe(&got, &dst).expect("copied while held (in place of the previous copy)");
        assert_eq!(std::fs::read(&dst).unwrap(), b"MZ original");
        drop(held);
        std::fs::rename(&exe, up.join("aside.exe")).expect("renamed once released");
        let _ = std::fs::remove_dir_all(&b);
    }

    /// L'image a change entre la premiere lecture et la poignee : refuse, et rien ne reste tenu. Pas d'image : refuse.
    #[test]
    fn a_moved_image_is_refused() {
        let b = base("moved");
        let first = b.join("first.exe");
        let second = b.join("second.exe");
        std::fs::write(&first, b"MZ a").unwrap();
        std::fs::write(&second, b"MZ b").unwrap();
        let calls = std::cell::Cell::new(0);
        let e = hold_image(|| {
            calls.set(calls.get() + 1);
            Some(if calls.get() == 1 { first.clone() } else { second.clone() })
        })
        .unwrap_err();
        assert!(e.contains("moved") && e.contains("nothing was installed"), "{e}");
        assert_eq!(calls.get(), 2);
        std::fs::rename(&first, b.join("free.exe")).expect("not held after a refusal");
        assert!(hold_image(|| None).unwrap_err().contains("own file"));
        let missing = b.join("missing.exe");
        assert!(hold_image(|| Some(missing.clone())).is_err(), "a missing file is never held");
        let _ = std::fs::remove_dir_all(&b);
    }

    /// La vraie image de ce processus (l'exe des essais) : trouvee, et tant qu'elle est tenue, ni renommee ni ouverte
    /// en ecriture (sans troncature : Windows refuse deja d'ecrire une image qui tourne, seul le renommage dit
    /// quelque chose de la poignee).
    #[test]
    fn the_running_image_is_found_and_held() {
        let (me, held) = held_own_image().unwrap();
        assert!(me.is_file(), "{}", me.display());
        assert!(firstrun::same_file(&me, &std::env::current_exe().unwrap()));
        let aside = me.with_extension("n1-aside.exe");
        if std::fs::rename(&me, &aside).is_ok() {
            let _ = std::fs::rename(&aside, &me);
            panic!("the running image was renamed while held");
        }
        assert!(std::fs::OpenOptions::new().write(true).open(&me).is_err(), "opened for writing while held");
        drop(held);
    }
}
