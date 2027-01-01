# SPDX-License-Identifier: AGPL-3.0-only
"""Derive every in-game/Windows logo size from the originals in docs/branding.

Requires Pillow. Run from anywhere: python repo_scripts/desktop-shell/make-icons.py
"""
from pathlib import Path
from PIL import Image

root = Path(__file__).resolve().parents[2]
source = root / 'docs' / 'branding'
ui = root / 'cb_browser_ui' / 'assets' / 'branding'
ui.mkdir(parents=True, exist_ok=True)

full = Image.open(source / 'genesis-icon.png').convert('RGB')
# Small icons crop closer to the G, otherwise it is unreadable in a taskbar.
close = full.crop((157, 133, 1097, 1073))


def icon(size):
    return (close if size <= 64 else full).resize((size, size), Image.LANCZOS)


sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
frames = [icon(s) for s in sizes]
frames[-1].save(root / 'repo_scripts' / 'desktop-shell' / 'genesis.ico', format='ICO',
                sizes=[(s, s) for s in sizes], append_images=frames[:-1])
close.resize((128, 128), Image.LANCZOS).save(ui / 'genesis-icon.png', optimize=True)
# The in-game corner logo is about 30 CSS pixels; browsers downscale 128 px too coarsely.
close.resize((60, 60), Image.LANCZOS).save(ui / 'genesis-icon-small.png', optimize=True)
banner = Image.open(source / 'genesis-banner-centered.png').convert('RGB')
banner.resize((1086, 362), Image.LANCZOS).save(ui / 'genesis-banner.png', optimize=True)
