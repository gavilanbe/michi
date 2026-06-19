#!/usr/bin/env python3
"""Genera un GIF animado de michi haciendo su rutina, enmarcado como si
viviera en la franja inferior de una terminal. Salida: michi.gif (+ filmstrip
de verificación). Reusa assets/sprites.txt como única fuente de verdad."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

PALETTE = {
    'k': (45, 34, 40), 'o': (244, 158, 68), 'O': (206, 114, 36),
    'D': (158, 80, 28), 'c': (255, 240, 218), 'C': (228, 202, 170),
    'p': (250, 160, 170), 'n': (230, 106, 128), 'g': (110, 218, 126),
    'e': (28, 34, 30), 'w': (255, 255, 255), 'b': (96, 156, 235),
    'B': (52, 96, 180), 'm': (250, 220, 90), 'x': (104, 92, 120),
    'X': (150, 136, 168), 'r': (236, 84, 84), 's': (224, 226, 232),
}

ROOT = Path(__file__).parent.parent
SCALE = 7
# colores de la "terminal"
BG = (18, 18, 24)
FLOOR = (30, 30, 40)
PROMPT_DIM = (90, 96, 110)
PROMPT_PATH = (110, 170, 240)
PROMPT_CMD = (200, 204, 214)
GREEN = (120, 216, 130)


def parse(path):
    frames, name, rows = {}, None, []
    for line in Path(path).read_text().splitlines():
        if line.startswith('@'):
            if name:
                frames[name] = rows
            name, rows = line[1:].strip(), []
        elif line.startswith('#') or (not line.strip() and not name):
            continue
        elif name is not None and line.strip():
            rows.append(line)
    if name:
        frames[name] = rows
    return frames


SPR = parse(ROOT / 'assets' / 'sprites.txt')


def font(size):
    for p in ('/System/Library/Fonts/Menlo.ttc',
              '/System/Library/Fonts/Monaco.ttf',
              '/System/Library/Fonts/SFNSMono.ttf'):
        try:
            return ImageFont.truetype(p, size)
        except Exception:
            pass
    return ImageFont.load_default()


F = font(15)


def sprite_img(name, flip=False):
    """Devuelve (RGBA, w, h) del sprite escalado, con transparencia."""
    rows = SPR[name]
    w = max(len(r) for r in rows)
    h = len(rows)
    im = Image.new('RGBA', (w * SCALE, h * SCALE), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    for y, row in enumerate(rows):
        for x, ch in enumerate(row):
            col = PALETTE.get(ch)
            if col is None:
                continue
            px = (w - 1 - x) if flip else x
            d.rectangle([px * SCALE, y * SCALE,
                         (px + 1) * SCALE - 1, (y + 1) * SCALE - 1],
                        fill=col + (255,))
    return im


# --- lienzo de la escena -------------------------------------------------
W, H = 740, 196
FLOOR_Y = H - 26          # línea de suelo
CAT_FEET = FLOOR_Y + 6    # dónde se posan las patas del gato


def scene():
    img = Image.new('RGB', (W, H), BG)
    d = ImageDraw.Draw(img)
    # leve viñeta superior + barra de "prompt" como ancla de terminal
    d.rectangle([0, 0, W, 30], fill=(14, 14, 19))
    d.text((16, 8), 'nahuel@mac', font=F, fill=GREEN)
    d.text((16 + 11 * 10, 8), '~', font=F, fill=PROMPT_PATH)
    d.text((16 + 11 * 12, 8), '% michi', font=F, fill=PROMPT_CMD)
    # suelo
    d.line([0, FLOOR_Y, W, FLOOR_Y], fill=FLOOR, width=2)
    return img


def shadow(img, cx, w):
    """Sombra elíptica bajo el gato."""
    d = ImageDraw.Draw(img, 'RGBA')
    sw = int(w * 0.8)
    d.ellipse([cx - sw // 2, FLOOR_Y - 5, cx + sw // 2, FLOOR_Y + 7],
              fill=(0, 0, 0, 70))


frames = []   # (RGB image, duration_ms)


def add(cat=None, cx=W // 2, dur=120, flip=False, butterfly=None, zzz=None,
        prop=None):
    img = scene()
    if butterfly:
        bname, bx, by = butterfly
        bim = sprite_img(bname)
        img.paste(bim, (bx, by), bim)
    if prop:
        pname, px, py = prop
        pim = sprite_img(pname)
        img.paste(pim, (px, py), pim)
    if cat:
        cim = sprite_img(cat, flip=flip)
        cw, ch = cim.size
        shadow(img, cx, cw)
        img.paste(cim, (cx - cw // 2, CAT_FEET - ch), cim)
        if zzz:
            d = ImageDraw.Draw(img)
            d.text((cx + cw // 2 - 6, CAT_FEET - ch - 18), zzz,
                   font=F, fill=(150, 156, 172))
    frames.append((img, dur))


# --- rutina --------------------------------------------------------------
def routine():
    cw = 28 * SCALE
    x0, xmid = -cw // 2 + 40, W // 2 - 60
    # 1) entra andando desde la izquierda
    walk = ['walk1', 'walk2', 'walk3', 'walk2']
    steps = 16
    for i in range(steps):
        x = int(x0 + (xmid - x0) * i / (steps - 1))
        add(walk[i % 4], cx=x, dur=95)
    # 2) se sienta y mueve la cola
    add('sit1', cx=xmid, dur=350)
    add('sit2', cx=xmid, dur=220)
    add('sit1', cx=xmid, dur=350)
    add('blink', cx=xmid, dur=130)
    add('sit1', cx=xmid, dur=500)
    add('look', cx=xmid, dur=550)
    add('sit1', cx=xmid, dur=300)
    # 3) aparece una mariposa por la derecha; el gato la acecha
    bys = [70, 58, 64, 50, 58]
    for i, by in enumerate(bys):
        bx = W - 80 - i * 70
        add('crouch1' if i % 2 == 0 else 'crouch2', cx=xmid,
            dur=160, butterfly=('bf1' if i % 2 == 0 else 'bf2', bx, by))
    # 4) salta de alegría / juega
    add('happy', cx=xmid, dur=260)
    add('front1', cx=xmid, dur=180)
    add('front2', cx=xmid, dur=180)
    add('happy', cx=xmid, dur=260)
    # 5) se asea
    add('groom1', cx=xmid, dur=300)
    add('groom2', cx=xmid, dur=300)
    add('groom1', cx=xmid, dur=300)
    # 6) bosteza y se duerme
    add('yawn', cx=xmid, dur=550)
    add('sleep1', cx=xmid, dur=420, zzz='z')
    add('sleep2', cx=xmid, dur=520, zzz='zZ')
    add('sleep1', cx=xmid, dur=420, zzz='zZz')
    add('sleep2', cx=xmid, dur=600, zzz=' Zz')


routine()

# --- guardar GIF ---------------------------------------------------------
out = ROOT / 'michi.gif'
imgs = [f[0] for f in frames]
durs = [f[1] for f in frames]
# paleta común para evitar parpadeo entre frames
imgs[0].save(out, save_all=True, append_images=imgs[1:], duration=durs,
             loop=0, optimize=True, disposal=2)
print(f'GIF -> {out}  ({len(frames)} frames, {W}x{H})')

# filmstrip de verificación (frames clave en una tira)
keys = [2, 17, 19, 24, 30, 34, 37, 40]
keys = [k for k in keys if k < len(frames)]
strip = Image.new('RGB', (W * len(keys) // 3, 0)) if False else None
thumb_w = 260
ts = [imgs[k].resize((thumb_w, int(H * thumb_w / W))) for k in keys]
fs = Image.new('RGB', (thumb_w, sum(t.height + 4 for t in ts)), (8, 8, 10))
yy = 0
for t in ts:
    fs.paste(t, (0, yy)); yy += t.height + 4
fs.save('/tmp/michi_filmstrip.png')
print('filmstrip -> /tmp/michi_filmstrip.png')
