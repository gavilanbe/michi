<div align="center">

<img src="michi.gif" alt="michi — un gato pixel-art que vive en la franja inferior de tu terminal" width="740">

# 🐈 michi

**Un gato pixel-art que vive en la parte de abajo de tu terminal mientras la usas.**

![Rust](https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white)
![Terminal](https://img.shields.io/badge/Terminal-1a1a1a?style=flat-square&logo=gnometerminal&logoColor=white)
![truecolor](https://img.shields.io/badge/24--bit_color-2b2b2b?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-3da639?style=flat-square)

</div>

---

## Qué es esto

`michi` no es una app fullscreen: reserva una franja de 10 filas en la parte inferior de la terminal (con una *scroll region* ANSI / DECSTBM) y tu shell sigue funcionando con total normalidad encima. En esa franja un gatito pixel-art pasea, se sienta, parpadea, mueve la cola, bosteza, se asea, duerme (`zZz`), persigue mariposas y pelotas... lo que le da la gana, como todo gato. Escrito en Rust 🦀.

Además es **interactivo y útil**: le das mimos y comida, te cuenta el estado del sistema (CPU/RAM/batería) y hasta puede "cazar" un proceso real —lo acecha, lo persigue y lo mata de verdad (`SIGTERM` → `SIGKILL`), con salvaguardas para no tocar el shell ni procesos críticos del sistema.

## 🎮 Cómo se juega

Invocas a michi en la terminal y se queda viviendo abajo. Le hablas con subcomandos:

| Comando                  | Acción                                                       |
|--------------------------|--------------------------------------------------------------|
| `michi`                  | Invoca al gato en esta terminal                              |
| `michi pet` / `feed` / `play` | Mimos 🐾, comida 🍗 y juego 🧶                          |
| `michi say <texto>` / `miau` | Habla (TTS de macOS con tono de gatito)                  |
| `michi sys` / `top`      | CPU / RAM / batería y el proceso más glotón                  |
| `michi hunt [pid\|nombre]` | Convierte un proceso real en presa: lo acecha y lo mata     |
| `michi pause` / `status` / `preview` | Control del daemon                               |
| `michi stop`             | Despide al gato                                              |

`MICHI_MUTE=1` silencia todos los sonidos.

## 🚀 Cómo ejecutar

Requisitos: Rust/Cargo y una terminal con truecolor (iTerm2, kitty, Ghostty, WezTerm, Alacritty, Warp…), mínimo 18 filas de alto.

```bash
# Compilar — binario en ./target/release/michi
cargo build --release

./target/release/michi          # invoca al gato en esta terminal
./target/release/michi pet      # mimitos
./target/release/michi hunt vim # caza un proceso por nombre
./target/release/michi stop     # despídelo

# o instalarlo en el PATH:
cargo install --path .
```

Herramientas de desarrollo (Python, opcionales):

```bash
python3 tools/showcase.py            # genera michi.gif (la animación del README)
python3 tools/preview.py             # renderiza el sheet de sprites a PNG
python3 tools/replay.py <typescript> # mini-emulador ANSI para sesiones 'script'
```

## 🛠️ Bajo el capó

- **Rust** (edición 2021), crates [`libc`](https://crates.io/crates/libc) y [`rand`](https://crates.io/crates/rand). Build release con `strip` + `lto`.
- Sprites de 28×16 px renderizados con half-blocks (`▀`) + color 24-bit, redibujo a ~8-10 fps en *overdraw* envuelto en *synchronized output* (`CSI ?2026`) para cero parpadeo.
- ANSI escapes: scroll region (DECSTBM) para reservar la franja inferior sin estorbar al shell.
- **Auto-pausa inteligente** vía `termios` (`tcgetattr`/`tcgetpgrp`): se esconde solo cuando hay TUIs reales como vim/less/fzf en foreground.
- Un demonio por terminal (pidfile en `/tmp` por tty); `say` de macOS para la voz.

## 📦 Créditos

Hecho con cariño por [@gavilanbe](https://github.com/gavilanbe). Proyecto personal escrito por gusto, parte de mi colección de juguetes de terminal en Rust. 🐾

## 📄 Licencia

[MIT](LICENSE)
