"""Uppwind Link : le paquet MSIX du Microsoft Store (29 nov. 2026).

  python tools/uppwind-link/dev/store/build_msix.py --exe <uppwind-companion.exe compile avec --features store>
         [--version 0.4.19] [--name Kaonaya.UppwindLink] [--out E:/tmp/store] [--layout-only]

Fait : un dossier de disposition (layout/) avec l'exe, les logos (tires de companion/assets/uppwind-link.ico, 128 px au
plus : une marque vectorielle les rendrait plus nets) et AppxManifest.xml rempli depuis AppxManifest.template.xml ; puis
makeappx pack → UppwindLink-<version>.msix, NON signe (Partner Center le signe a la certification).
L'exe doit embarquer les plugins (UWL_PLUGIN_BUNDLE a la compilation) : sinon le paquet n'aurait rien a installer.
--layout-only : seulement le dossier (pour Add-AppxPackage -Register en mode developpeur, sans signature).
"""
import argparse
import pathlib
import re
import shutil
import subprocess
import sys

from PIL import Image

ICI = pathlib.Path(__file__).resolve().parent
COMPANION = ICI.parent.parent / 'companion'
PUBLISHER = 'CN=66243D6D-413D-43A7-BA04-C135E4E99682'   # Kaonaya (kaona-studio HANDOFFS/30)
KIT = pathlib.Path(r'C:\Program Files (x86)\Windows Kits\10\bin')


def version_du_cargo():
    m = re.search(r'^version = "(\d+\.\d+\.\d+)"', (COMPANION / 'Cargo.toml').read_text(encoding='utf-8'), re.M)
    return m.group(1)


def logos(dossier):
    ico = Image.open(COMPANION / 'assets' / 'uppwind-link.ico')
    ico.size = max(ico.info.get('sizes', [(64, 64)]))
    ico.load()
    marque = ico.convert('RGBA')
    # les noms simples (sans resources.pri, makeappx ne resout pas les variantes scale-*) ; une soumission soignee ajoutera
    # les echelles et makepri
    tailles = {'Square44x44Logo.png': 44, 'Square150x150Logo.png': 150, 'StoreLogo.png': 50}
    (dossier / 'Assets').mkdir(exist_ok=True)
    for nom, t in tailles.items():
        fond = Image.new('RGBA', (t, t), (0, 0, 0, 0))
        m = int(t * (0.62 if 'Square150' in nom else 0.86))
        fond.alpha_composite(marque.resize((m, m), Image.LANCZOS), ((t - m) // 2, (t - m) // 2))
        fond.save(dossier / 'Assets' / nom)


def makeappx():
    for d in sorted(KIT.glob('10.*'), reverse=True):
        p = d / 'x64' / 'makeappx.exe'
        if p.is_file():
            return p
    sys.exit('makeappx.exe not found (Windows SDK)')


def main():
    a = argparse.ArgumentParser()
    a.add_argument('--exe', required=True)
    a.add_argument('--version', default=version_du_cargo())
    a.add_argument('--name', default='Kaonaya.UppwindLink')
    a.add_argument('--out', default=r'E:\tmp\store')
    a.add_argument('--layout-only', action='store_true')
    o = a.parse_args()
    if not re.fullmatch(r'\d+\.\d+\.\d+', o.version):
        sys.exit('--version: x.y.z')
    out = pathlib.Path(o.out)
    lay = out / 'layout'
    shutil.rmtree(lay, ignore_errors=True)
    lay.mkdir(parents=True)
    shutil.copy2(o.exe, lay / 'uppwind-companion.exe')
    shutil.copy2(o.exe, lay / 'uppwind-link-startup.exe')   # la StartupTask (sans fenetre, voir le manifeste)
    logos(lay)
    man = (ICI / 'AppxManifest.template.xml').read_text(encoding='utf-8')
    man = re.sub(r'[ \t]*<!--.*?-->\n?', '', man, flags=re.S)   # nos notes restent dans le depot, pas dans le paquet
    man = man.replace('{{NAME}}', o.name).replace('{{PUBLISHER}}', PUBLISHER).replace('{{VERSION}}', o.version + '.0')
    (lay / 'AppxManifest.xml').write_text(man, encoding='utf-8')
    print('layout:', lay)
    if o.layout_only:
        return
    msix = out / f'UppwindLink-{o.version}.msix'
    r = subprocess.run([str(makeappx()), 'pack', '/d', str(lay), '/p', str(msix), '/o'], capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit(r.stdout[-2000:] + r.stderr[-2000:])
    print('msix:', msix, msix.stat().st_size, 'bytes')


if __name__ == '__main__':
    main()
