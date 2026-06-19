# michi 🐈

> Un gato pixel-art que vive en la parte de abajo de tu terminal **mientras la usas**.

## ✨ Qué es

`michi` no es una app fullscreen: reserva una franja de 10 filas en la parte
inferior de la terminal (con una *scroll region* ANSI / DECSTBM) y tu shell
sigue funcionando con total normalidad encima. En esa franja un gatito pixel-art
pasea, se sienta, parpadea, mueve la cola, bosteza, se asea, duerme (`zZz`),
persigue mariposas y pelotas... lo que le da la gana, como todo gato.

Además es **interactivo y útil**:

- `michi pet` / `feed` / `play` / `say hola` / `miau` — mimos, comida, juego y
  voz (TTS de macOS con tono de gatito).
- `michi sys` / `top` — te cuenta CPU / RAM / batería y el proceso más glotón.
- `michi hunt [pid|nombre]` — convierte un proceso real en presa: lo acecha,
  persigue, salta y lo mata de verdad (`SIGTERM` → `SIGKILL`), con salvaguardas
  para no tocar el shell, el daemon ni procesos críticos del sistema.
- `michi stop` / `status` / `pause` / `preview` — control del daemon.

Técnicamente: sprites de 28×16 px renderizados con half-blocks (`▀`) + color
24-bit, redibujo a ~8-10 fps en *overdraw* envuelto en *synchronized output*
(`CSI ?2026`) para cero parpadeo, y **auto-pausa inteligente** por `termios`
(se esconde solo con TUIs reales como vim/less/fzf, detectándolas con
`tcgetattr`/`tcgetpgrp`). Un demonio por terminal (pidfile en `/tmp` por tty).

## 🚀 Cómo ejecutarlo

Requisitos: Rust/Cargo y una terminal con truecolor (iTerm2, kitty, Ghostty,
WezTerm, Alacritty, Warp…), mínimo 18 filas de alto.

```sh
cargo build --release
./target/release/michi          # invoca al gato en esta terminal
./target/release/michi pet      # mimitos
./target/release/michi hunt vim # caza un proceso por nombre
./target/release/michi stop     # despídelo

# o instalarlo en el PATH:
cargo install --path .
```

Herramientas de desarrollo (Python, opcionales):

```sh
python3 tools/preview.py            # renderiza el sheet de sprites a PNG
python3 tools/replay.py <typescript>  # mini-emulador ANSI para sesiones 'script'
```

`MICHI_MUTE=1` silencia todos los sonidos.

## 🛠️ Tecnología

- **Rust** (edición 2021), crates `libc` y `rand`. Render release con `strip` + `lto`.
- ANSI escapes: scroll region (DECSTBM), half-blocks truecolor, synchronized output.
- `termios` (`tcgetattr`/`tcgetpgrp`) para la auto-pausa.
- `say` de macOS para la voz; herramientas Python para previsualizar sprites.

## 📦 Proyecto personal

Proyecto personal escrito por gusto. El directorio de build `target/` **no se
incluye** (es regenerable con `cargo build`). La fuente real es `src/`,
`Cargo.toml`/`Cargo.lock`, los assets de pixel-art (`assets/sprites.txt`) y las
herramientas en `tools/`.
