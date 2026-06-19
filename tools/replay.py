#!/usr/bin/env python3
"""Mini-emulador ANSI: reproduce un typescript de `script` y pinta la pantalla final a PNG."""
import re
import sys
from PIL import Image, ImageDraw

W, H = 80, 24
CW, CH = 8, 16  # px por celda

class Term:
    def __init__(self):
        self.cells = [[(' ', None, None) for _ in range(W)] for _ in range(H)]
        self.x, self.y = 0, 0
        self.fg, self.bg = None, None
        self.saved = (0, 0)
        self.top, self.bot = 0, H - 1

    def put(self, ch):
        if self.x >= W:
            self.x = 0
            self.lf()
        self.cells[self.y][self.x] = (ch, self.fg, self.bg)
        self.x += 1

    def lf(self):
        if self.y == self.bot:
            del self.cells[self.top]
            self.cells.insert(self.bot, [(' ', None, None) for _ in range(W)])
        else:
            self.y = min(self.y + 1, H - 1)

    def sgr(self, params):
        p = [int(v) if v else 0 for v in params.split(';')] if params else [0]
        i = 0
        while i < len(p):
            if p[i] == 0:
                self.fg = self.bg = None
            elif p[i] == 39:
                self.fg = None
            elif p[i] == 49:
                self.bg = None
            elif p[i] == 38 and i + 4 < len(p) and p[i + 1] == 2:
                self.fg = (p[i + 2], p[i + 3], p[i + 4]); i += 4
            elif p[i] == 48 and i + 4 < len(p) and p[i + 1] == 2:
                self.bg = (p[i + 2], p[i + 3], p[i + 4]); i += 4
            i += 1

def replay(data):
    t = Term()
    i = 0
    while i < len(data):
        c = data[i]
        if c == '\x1b':
            if i + 1 < len(data) and data[i + 1] == '[':
                m = re.match(r'\x1b\[(\??)([0-9;]*)([A-Za-z])', data[i:])
                if m:
                    priv, params, fin = m.groups()
                    if not priv:
                        if fin in 'Hf':
                            parts = (params or '1;1').split(';')
                            t.y = min(H - 1, max(0, int(parts[0] or 1) - 1))
                            t.x = min(W - 1, max(0, int(parts[1] or 1) - 1)) if len(parts) > 1 else 0
                        elif fin == 'A':
                            t.y = max(0, t.y - int(params or 1))
                        elif fin == 'B':
                            t.y = min(H - 1, t.y + int(params or 1))
                        elif fin == 'C':
                            t.x = min(W - 1, t.x + int(params or 1))
                        elif fin == 'D':
                            t.x = max(0, t.x - int(params or 1))
                        elif fin == 'K':
                            for x in range(t.x, W):
                                t.cells[t.y][x] = (' ', None, None)
                        elif fin == 'J':
                            for y in range(t.y, H):
                                for x in range(0 if y > t.y else t.x, W):
                                    t.cells[y][x] = (' ', None, None)
                        elif fin == 'm':
                            t.sgr(params)
                        elif fin == 'r':
                            if params and ';' in params:
                                a, b = params.split(';')
                                t.top, t.bot = int(a) - 1, int(b) - 1
                            else:
                                t.top, t.bot = 0, H - 1
                            t.x, t.y = 0, 0
                    i += m.end()
                    continue
            elif i + 1 < len(data) and data[i + 1] in '78':
                if data[i + 1] == '7':
                    t.saved = (t.x, t.y)
                else:
                    t.x, t.y = t.saved
                i += 2
                continue
            i += 2
            continue
        elif c == '\r':
            t.x = 0
        elif c == '\n':
            t.lf()
        elif c == '\x08':
            t.x = max(0, t.x - 1)
        elif c == '\x07':
            pass
        elif c >= ' ':
            t.put(c)
        i += 1
    return t

def render(t, out):
    img = Image.new('RGB', (W * CW, H * CH), (16, 16, 22))
    d = ImageDraw.Draw(img)
    for y in range(H):
        for x in range(W):
            ch, fg, bg = t.cells[y][x]
            x0, y0 = x * CW, y * CH
            if bg:
                d.rectangle([x0, y0, x0 + CW - 1, y0 + CH - 1], fill=bg)
            f = fg or (200, 200, 200)
            if ch == '▀':
                d.rectangle([x0, y0, x0 + CW - 1, y0 + CH // 2 - 1], fill=f)
            elif ch == '▄':
                d.rectangle([x0, y0 + CH // 2, x0 + CW - 1, y0 + CH - 1], fill=f)
            elif ch == '▂':
                d.rectangle([x0, y0 + CH - 4, x0 + CW - 1, y0 + CH - 1], fill=f)
            elif ch != ' ':
                d.text((x0 + 1, y0 + 2), ch, fill=f)
    img.save(out)
    print(f"OK -> {out}")

if __name__ == '__main__':
    raw = open(sys.argv[1], 'rb').read().decode('utf-8', 'replace')
    render(replay(raw), sys.argv[2] if len(sys.argv) > 2 else '/tmp/michi_screen.png')
