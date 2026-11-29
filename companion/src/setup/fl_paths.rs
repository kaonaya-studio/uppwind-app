// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Uppwind
//! (29 nov. 2026) La version du Microsoft Store : ses plugins vont dans le dossier VST3 de l'utilisateur
//! (%LOCALAPPDATA%\Programs\Common\VST3, plugin_install::user_vst3), que FL Studio ne parcourt pas de lui-meme. On
//! l'ajoute a ses chemins de recherche, comme le ferait Options › Manage plugins › « + » :
//!
//!   HKCU\Software\Image-Line\Shared\Plugin search paths\List\<n>   custom 1 · path « <dossier>\ » · plugclass 7 ·
//!                                                                  selected 1        (n : Count)
//!   …\List                                                         Count n+1
//! (29 nov., essai dans FL Studio 2026) FL ne lit que les entrees 0 a Count-1 : une entree sans Count augmente est
//! ignoree. Le retrait decale les suivantes d'un cran et baisse Count (des entrees contigues, comme FL les ecrit).
//! plugclass 7 : un dossier VST3 (celui de Common Files l'a ; 0, « VST », ne cherche que les DLL VST2 : l'essai du 29 nov.
//! avec 0 ne trouvait pas les plugins, avec 7 FL les a enregistres depuis ce dossier).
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

/// L'entree (le nom de sa sous-cle) qui nomme deja `folder`, s'il y en a une (meme au-dela de Count).
pub fn find(reg: &dyn Registry, folder: &Path) -> Option<String> {
    let want = canon(&folder.display().to_string());
    reg.subkeys(LIST).into_iter().find(|k| reg.str(&format!(r"{LIST}\{k}"), "path").is_some_and(|p| canon(&p) == want))
}

/// Le nombre d'entrees que FL lit : List\Count, sinon les sous-cles numerotees.
fn count(reg: &dyn Registry) -> u32 {
    reg.num(LIST, "Count").and_then(|n| u32::try_from(n).ok()).unwrap_or_else(|| reg.subkeys(LIST).iter().filter(|k| k.parse::<u32>().is_ok()).count() as u32)
}

const NAMES: [&str; 4] = ["custom", "path", "plugclass", "selected"];
/// Le type d'un chemin de FL : 7, un dossier VST3.
const PLUGCLASS_VST3: i64 = 7;

fn fl_open(processes: &[String]) -> Option<String> {
    fl_process(processes).map(|p| format!("FL Studio is open ({p}): close it, then install the plugins again, so that it finds them"))
}

/// Ajoute `folder` aux chemins de FL Studio. → Some(ligne) si ecrit, None s'il y etait deja.
pub fn ensure(reg: &dyn Registry, folder: &Path, processes: &[String]) -> Result<Option<String>, String> {
    let n = count(reg);
    let deja = find(reg, folder).and_then(|k| k.parse::<u32>().ok());
    if let Some(k) = deja.filter(|k| *k < n) {
        let key = format!(r"{LIST}\{k}");
        if reg.num(&key, "custom") == Some(1) && reg.num(&key, "plugclass") != Some(PLUGCLASS_VST3) {
            if let Some(e) = fl_open(processes) {
                return Err(e);
            }
            reg.set_value(&key, "plugclass", &RegValue::Num(PLUGCLASS_VST3))?;
            return Ok(Some(format!("FL Studio: {} is now searched as a VST3 folder, then « Find installed plugins » there.", folder.display())));
        }
        return Ok(None);
    }
    if let Some(e) = fl_open(processes) {
        return Err(e);
    }
    let shown = folder.display().to_string();
    // deja ecrite juste apres la derniere (sans Count) : seulement Count
    if deja == Some(n) {
        reg.set_value(LIST, "Count", &RegValue::Num(i64::from(n) + 1))?;
        return Ok(Some(format!("FL Studio: {shown} added to its plugin folders (Options › Manage plugins), then « Find installed plugins » there.")));
    }
    let next = n;
    let key = format!(r"{LIST}\{next}");
    let values = [
        ("custom", RegValue::Num(1)),
        ("path", RegValue::Str(format!("{}\\", shown.trim_end_matches('\\')))),
        ("plugclass", RegValue::Num(PLUGCLASS_VST3)),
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
    if reg.set_value(LIST, "Count", &RegValue::Num(i64::from(next) + 1)).is_err() || reg.num(LIST, "Count") != Some(i64::from(next) + 1) {
        for (n, _) in &values {
            let _ = reg.delete_value(&key, n);
        }
        let _ = reg.delete_key(&key);
        return Err(format!("could not add {shown} to FL Studio's plugin folders ({LIST}\\Count)"));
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
    let n = count(reg);
    let idx = k.parse::<u32>().unwrap_or(u32::MAX);
    if idx < n {
        // les suivantes descendent d'un cran (FL lit 0..Count-1, sans trou), puis la derniere s'en va
        for j in idx + 1..n {
            let (from, to) = (format!(r"{LIST}\{j}"), format!(r"{LIST}\{}", j - 1));
            for name in NAMES {
                match reg.value(&from, name) {
                    Some(v) => reg.set_value(&to, name, &v)?,
                    None => reg.delete_value(&to, name)?,
                }
            }
        }
        let last = format!(r"{LIST}\{}", n - 1);
        for name in NAMES {
            reg.delete_value(&last, name)?;
        }
        reg.delete_key(&last)?;
        reg.set_value(LIST, "Count", &RegValue::Num(i64::from(n) - 1))?;
    } else {
        for name in NAMES {
            reg.delete_value(&key, name)?;
        }
        reg.delete_key(&key)?;
    }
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
        r.set(LIST, "Count", RegValue::Num(3));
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
        assert_eq!(r.num(LIST, "Count"), Some(4), "FL reads 0..Count-1: Count goes up");
        assert_eq!(r.num(&format!(r"{LIST}\3"), "plugclass"), Some(7), "a VST3 folder");
        assert_eq!(ensure(&r, &PathBuf::from(r"c:\users\x\appdata\local\programs\common\vst3\"), &[]).unwrap(), None, "already there: nothing");
        assert!(remove(&r, &dir, &[]).unwrap().is_some());
        assert!(find(&r, &dir).is_none());
        assert_eq!(r.subkeys(LIST).len(), 3, "FL's own entries stay");
        assert_eq!(r.num(LIST, "Count"), Some(3));
    }

    #[test]
    fn an_entry_after_count_gets_counted_and_a_removal_in_the_middle_closes_the_gap() {
        let r = fl_like();
        let dir = PathBuf::from(r"C:\Users\x\AppData\Local\Programs\Common\VST3");
        // l'essai d'avant ce correctif : l'entree ecrite, Count pas augmente
        r.set_value(&format!(r"{LIST}\3"), "custom", &RegValue::Num(1)).unwrap();
        r.set_value(&format!(r"{LIST}\3"), "path", &RegValue::Str(r"C:\Users\x\AppData\Local\Programs\Common\VST3\".into())).unwrap();
        assert!(ensure(&r, &dir, &[]).unwrap().is_some());
        assert_eq!(r.num(LIST, "Count"), Some(4));
        assert_eq!(r.subkeys(LIST).len(), 4, "no second entry");
        // ecrite en « VST » (plugclass 0, avant ce correctif) : devient un dossier VST3, sans seconde entree
        r.set_value(&format!(r"{LIST}\3"), "plugclass", &RegValue::Num(0)).unwrap();
        assert!(ensure(&r, &dir, &[]).unwrap().is_some());
        assert_eq!(r.num(&format!(r"{LIST}\3"), "plugclass"), Some(7));
        assert_eq!(ensure(&r, &dir, &[]).unwrap(), None);
        // FL en ajoute une apres la notre ; on retire la notre : la sienne descend, Count baisse
        let k = format!(r"{LIST}\4");
        r.set_value(&k, "custom", &RegValue::Num(1)).unwrap();
        r.set_value(&k, "path", &RegValue::Str(r"D:\Plugins\".into())).unwrap();
        r.set_value(&k, "plugclass", &RegValue::Num(0)).unwrap();
        r.set_value(&k, "selected", &RegValue::Num(1)).unwrap();
        r.set_value(LIST, "Count", &RegValue::Num(5)).unwrap();
        assert!(remove(&r, &dir, &[]).unwrap().is_some());
        assert_eq!(r.num(LIST, "Count"), Some(4));
        assert_eq!(r.str(&format!(r"{LIST}\3"), "path").as_deref(), Some(r"D:\Plugins\"));
        assert!(!r.key_exists(&format!(r"{LIST}\4")));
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
