#!/usr/bin/env python3
"""Renderiza assets/sprites.txt a un sheet PNG para iterar el pixel art."""
import sys
from pathlib import Path
from PIL import Image, ImageDraw

PALETTE = {
    'k': (45, 34, 40),      # outline
    'o': (244, 158, 68),    # naranja base
    'O': (206, 114, 36),    # raya tabby
    'D': (158, 80, 28),     # sombra profunda / patas lejanas
    'c': (255, 240, 218),   # crema (pecho, calcetines)
    'C': (228, 202, 170),   # crema sombra
    'p': (250, 160, 170),   # rosa oreja
    'n': (230, 106, 128),   # nariz
    'g': (110, 218, 126),   # ojo verde
    'e': (28, 34, 30),      # pupila
    'w': (255, 255, 255),   # brillo ojo
    'b': (70, 130, 220),    # ala mariposa azul
    'B': (40, 80, 160),     # ala mariposa oscura
    'm': (250, 220, 90),    # detalle mariposa
    'x': (104, 92, 120),    # cuerpo bicho-proceso
    'X': (150, 136, 168),   # brillo bicho
    'r': (236, 84, 84),     # peligro / antena / ojo rojo
    's': (224, 226, 232),   # hueso (calavera)
}

SCALE = 14

def parse(path):
    frames, name, rows = [], None, []
    for line in Path(path).read_text().splitlines():
        if line.startswith('@'):
            if name:
                frames.append((name, rows))
            name, rows = line[1:].strip(), []
        elif line.startswith('#') or (not line.strip() and not name):
            continue
        elif name is not None and line.strip():
            rows.append(line)
    if name:
        frames.append((name, rows))
    return frames

def main():
    frames = parse(Path(__file__).parent.parent / 'assets' / 'sprites.txt')
    errs = []
    for name, rows in frames:
        w = len(rows[0])
        for i, r in enumerate(rows):
            if len(r) != w:
                errs.append(f"{name}: fila {i} mide {len(r)}, esperaba {w}")
            for ch in r:
                if ch != '.' and ch not in PALETTE:
                    errs.append(f"{name}: char desconocido {ch!r} en fila {i}")
    if errs:
        print("ERRORES:\n" + "\n".join(errs))
        sys.exit(1)

    per_row = 4
    cell_w = max(len(r[1][0]) for r in frames) * SCALE + 30
    cell_h = max(len(r[1]) for r in frames) * SCALE + 44
    n_rows = (len(frames) + per_row - 1) // per_row
    img = Image.new('RGB', (cell_w * min(per_row, len(frames)), cell_h * n_rows), (24, 24, 30))
    d = ImageDraw.Draw(img)

    for idx, (name, rows) in enumerate(frames):
        ox = (idx % per_row) * cell_w + 15
        oy = (idx // per_row) * cell_h + 28
        d.text((ox, oy - 22), name, fill=(180, 180, 190))
        # damero de fondo para ver transparencia
        for y in range(len(rows)):
            for x in range(len(rows[0])):
                bg = (52, 52, 62) if (x + y) % 2 else (44, 44, 52)
                d.rectangle([ox + x * SCALE, oy + y * SCALE,
                             ox + (x + 1) * SCALE - 1, oy + (y + 1) * SCALE - 1], fill=bg)
        for y, row in enumerate(rows):
            for x, ch in enumerate(row):
                if ch == '.':
                    continue
                d.rectangle([ox + x * SCALE, oy + y * SCALE,
                             ox + (x + 1) * SCALE - 1, oy + (y + 1) * SCALE - 1],
                            fill=PALETTE[ch])

    out = '/tmp/michi_sheet.png'
    img.save(out)
    print(f"OK -> {out}  ({len(frames)} frames)")

if __name__ == '__main__':
    main()
