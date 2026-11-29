// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Uppwind
//! (29 nov. 2026) La version du Microsoft Store : ses plugins vont dans le dossier VST3 de l'utilisateur
//! (%LOCALAPPDATA%\Programs\Common\VST3, plugin_install::user_vst3), que FL Studio ne parcourt pas de lui-meme. On
//! l'ajoute a ses chemins de recherche, comme le ferait Options › Manage plugins › « + » :
//!
//!   HKCU\Software\Image-Line\Shared\Plugin search paths\List\<n>   custom 1 · path « <dossier>\ » · plugclass 0 ·
//!                                                                  selected 1        (n : le suivant libre)
//!
//! Regles (celles de fl_settings) : FL ferme seulement (il reecrit ses reglages en quittant) ; rien si le dossier y est
//! deja (casse et « \ » final ignores) ; chaque valeur relue ; une ecriture qui echoue retire la cle creee. Le retrait
//! (Remove plugins) ne retire que l'entree de ce dossier, et seulement si elle est « custom » (ajoutee, pas une de FL).
//! write_allowed (env.rs) n'ouvre que ces sous-cles numerotees.

use super::env::{RegValue, Registry};
use super::fl::fl_process;
use std::path::Path;

pub const LIST: &str = r"HKCU\Software\Image-Line\Shared\Plugin search paths\List";

fn canon(p: &str) -> String {
    p.trim().trim_end_matches(['\\', '/']).replace('/', "\\").to_ascii_lowercase()
}

/// L'entree (le nom de sa sous-cle) qui nomme deja `folder`, s'il y en a une.
pub fn find(reg: &dyn Registry, folder: &Path) -> Option<String> {
    let want = canon(&folder.display().to_string());
    reg.subkeys(LIST).into_iter().find(|k| reg.str(&format!(r"{LIST}\{k}"), "path").is_some_and(|p| canon(&p) == want))
}

fn fl_open(processes: &[String]) -> Option<String> {
    fl_process(processes).map(|p| format!("FL Studio is open ({p}): close it, then install the plugins again, so that it finds them"))
}

/// Ajoute `folder` aux chemins de FL Studio. → Some(ligne) si ecrit, None s'il y etait deja.
pub fn ensure(reg: &dyn Registry, folder: &Path, processes: &[String]) -> Result<Option<String>, String> {
    if find(reg, folder).is_some() {
        return Ok(None);
    }
    if let Some(e) = fl_open(processes) {
        return Err(e);
    }
    let next = reg.subkeys(LIST).iter().filter_map(|k| k.parse::<u32>().ok()).max().map_or(0, |n| n + 1);
    let key = format!(r"{LIST}\{next}");
    let shown = folder.display().to_string();
    let values = [
        ("custom", RegValue::Num(1)),
        ("path", RegValue::Str(format!("{}\\", shown.trim_end_matches('\\')))),
        ("plugclass", RegValue::Num(0)),
        ("selected", RegValue::Num(1)),
    ];
    for (name, v) in &values {
        let ok = reg.set_value(&key, name, v).is_ok() && reg.value(&key, name).as_ref() == Some(v);
        if !ok {
            for (n, _) in &values {
                let _ = reg.delete_value(&key, n);
            }
            let _ = reg.delete_key(&key);
            return Err(format!("could not add {shown} to FL Studio's plugin folders ({key}\\{name})"));
        }
    }
    Ok(Some(format!("FL Studio: {shown} added to its plugin folders (Options › Manage plugins), then « Find installed plugins » there.")))
}

/// Retire l'entree de `folder` si elle est « custom ». → Some(ligne) si retiree.
pub fn remove(reg: &dyn Registry, folder: &Path, processes: &[String]) -> Result<Option<String>, String> {
    let Some(k) = find(reg, folder) else { return Ok(None) };
    let key = format!(r"{LIST}\{k}");
    if reg.num(&key, "custom") != Some(1) {
        return Ok(None);
    }
    if let Some(e) = fl_open(processes) {
        return Err(e.replace("install the plugins again", "remove the plugins again"));
    }
    for n in ["custom", "path", "plugclass", "selected"] {
        reg.delete_value(&key, n)?;
    }
    reg.delete_key(&key)?;
    Ok(Some(format!("FL Studio: {} removed from its plugin folders.", folder.display())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::env::FakeRegistry;
    use std::path::PathBuf;

    fn fl_like() -> FakeRegistry {
        let mut r = FakeRegistry::default();
        for (i, (p, custom)) in [(r"%FLPath%\Plugins\Fruity\Effects\", 0), (r"C:\Program Files\Common Files\VST3\", 0), (r"C:\VST\", 1)].iter().enumerate() {
            let k = format!(r"{LIST}\{i}");
            r.set(&k, "custom", RegValue::Num(*custom));
            r.set(&k, "path", RegValue::Str(p.to_string()));
            r.set(&k, "plugclass", RegValue::Num(0));
            r.set(&k, "selected", RegValue::Num(1));
        }
        r
    }

    #[test]
    fn adds_the_user_folder_once_then_removes_only_it() {
        let r = fl_like();
        let dir = PathBuf::from(r"C:\Users\x\AppData\Local\Programs\Common\VST3");
        let l = ensure(&r, &dir, &[]).unwrap().unwrap();
        assert!(l.contains("added"), "{l}");
        assert_eq!(r.str(&format!(r"{LIST}\3"), "path").as_deref(), Some(r"C:\Users\x\AppData\Local\Programs\Common\VST3\"));
        assert_eq!(r.num(&format!(r"{LIST}\3"), "custom"), Some(1));
        assert_eq!(ensure(&r, &PathBuf::from(r"c:\users\x\appdata\local\programs\common\vst3\"), &[]).unwrap(), None, "already there: nothing");
        assert!(remove(&r, &dir, &[]).unwrap().is_some());
        assert!(find(&r, &dir).is_none());
        assert_eq!(r.subkeys(LIST).len(), 3, "FL's own entries stay");
    }

    #[test]
    fn never_while_fl_runs_and_never_fl_own_entries() {
        let r = fl_like();
        let dir = PathBuf::from(r"C:\Users\x\AppData\Local\Programs\Common\VST3");
        assert!(ensure(&r, &dir, &["FL64.exe".into()]).is_err(), "FL open: refused");
        assert!(find(&r, &dir).is_none());
        // une entree de FL (custom 0) n'est jamais retiree
        assert_eq!(remove(&r, Path::new(r"C:\Program Files\Common Files\VST3"), &[]).unwrap(), None);
        assert_eq!(r.subkeys(LIST).len(), 3);
    }
}
