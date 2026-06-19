// michi — un gato pixel-art que vive en tu terminal mientras la usas.
//
// Reserva las STRIP_H filas de abajo con una scroll region (DECSTBM): el
// shell sigue funcionando en la región de arriba y michi merodea abajo.
// Se auto-pausa cuando el proceso en foreground no es tu shell (vim, less…).

mod art;

use art::{Rgb, Sprite};
use rand::Rng;
use std::collections::HashMap;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::io::AsRawFd;
use std::process::{exit, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const STRIP_H: u16 = 10; // 1 fila de aire + 8 de sprite + 1 de suelo
const PX_H: usize = STRIP_H as usize * 2;
const SPRITE_W: i32 = 28;
const TICK_MS: u64 = 100;
const MIN_ROWS: u16 = 18;

static QUIT: AtomicBool = AtomicBool::new(false);
static USR1: AtomicBool = AtomicBool::new(false);

extern "C" fn sig_quit(_: libc::c_int) {
    QUIT.store(true, Ordering::SeqCst);
}
extern "C" fn sig_usr1(_: libc::c_int) {
    USR1.store(true, Ordering::SeqCst);
}

fn main() {
    match env::args().nth(1).as_deref() {
        None => summon(),
        Some("stop") => stop(),
        Some("status") => status(),
        Some("pause") => toggle_pause(),
        Some("preview") => preview(),
        Some("--run") => run_daemon(),
        Some("pet") | Some("mimos") => {
            send_cmd("pet", "le das mimitos a michi 🐾");
            speak("[[rate 85]][[pbas 42]] prrrrrrrr, prrrrrrrr, prrrrrr".into());
        }
        Some("feed") | Some("comida") => {
            send_cmd("feed", "le pones comida a michi 🍗");
            speak("[[rate 175]][[pbas 76]] ¡miau miau!".into());
        }
        Some("play") | Some("juega") | Some("pelota") => {
            send_cmd("play", "le lanzas una pelotita a michi 🧶");
            speak("[[rate 170]][[pbas 78]] ¡mrrp!".into());
        }
        Some("say") => {
            let msg: Vec<String> = env::args().skip(2).collect();
            let msg = msg.join(" ");
            if msg.is_empty() {
                eprintln!("uso: michi say <mensaje>");
                exit(2);
            }
            send_cmd(&format!("say {}", msg), "michi lo maúlla 🐱");
            speak(catify(&msg));
        }
        Some("miau") | Some("meow") => {
            send_cmd("say miau~", "michi maúlla 🐱");
            speak(pure_meow());
        }
        Some("hunt") | Some("caza") | Some("kill") => {
            let arg: Vec<String> = env::args().skip(2).collect();
            hunt(arg.join(" "));
        }
        Some("sys") | Some("sistema") => sys_report(),
        Some("top") | Some("hog") => top_hog(),
        Some(_) => {
            eprintln!(
                "uso: michi [stop|status|pause|preview|pet|feed|play|miau|say <msg>|sys|top|hunt [pid|nombre]]"
            );
            exit(2);
        }
    }
}

// ----------------------------------------------------------- sistema / caza

/// Lista los procesos del usuario ordenados por CPU (pid, %cpu, nombre corto).
fn list_procs() -> Vec<(i32, f32, String)> {
    let out = match Command::new("ps")
        .args(["-xo", "pid=,%cpu=,comm=", "-r"])
        .output()
    {
        Ok(o) => o,
        Err(_) => return Vec::new(),
    };
    let me = std::process::id() as i32;
    let parent = unsafe { libc::getppid() }; // el shell que nos lanzó
    let daemon = tty_path().and_then(|t| daemon_pid(&t)).unwrap_or(-1);
    let mut v = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        // columnas separadas por espacios múltiples; el path puede tener espacios
        let l = line.trim_start();
        let (pid_s, rest) = match l.split_once(char::is_whitespace) {
            Some(x) => x,
            None => continue,
        };
        let rest = rest.trim_start();
        let (cpu_s, path) = match rest.split_once(char::is_whitespace) {
            Some(x) => x,
            None => continue,
        };
        let pid: i32 = match pid_s.parse() {
            Ok(p) => p,
            Err(_) => continue,
        };
        let cpu: f32 = cpu_s.parse().unwrap_or(0.0);
        if pid <= 1 || pid == me || pid == parent || pid == daemon {
            continue;
        }
        v.push((pid, cpu, short_name(path.trim_start())));
    }
    v
}

/// Nombre legible: último componente de la ruta, sin .app ni sufijos largos.
fn short_name(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or(path);
    let base = base.strip_suffix(".app").unwrap_or(base);
    base.chars().take(24).collect()
}

const CRITICAL: &[&str] = &[
    "WindowServer",
    "loginwindow",
    "Finder",
    "Dock",
    "SystemUIServer",
    "launchd",
    "kernel_task",
];

fn hunt(arg: String) {
    let tty = require_tty();
    if daemon_pid(&tty).is_none() {
        println!("michi no está en esta terminal — invócalo con «michi»");
        return;
    }
    let arg = arg.trim().to_string();

    let target: Option<(i32, String)> = if arg.is_empty() {
        pick_process()
    } else if let Ok(pid) = arg.parse::<i32>() {
        let name = list_procs()
            .into_iter()
            .find(|(p, _, _)| *p == pid)
            .map(|(_, _, n)| n)
            .unwrap_or_else(|| format!("pid {pid}"));
        Some((pid, name))
    } else {
        // por nombre: el de mayor CPU que contenga el texto
        let needle = arg.to_lowercase();
        list_procs()
            .into_iter()
            .filter(|(_, _, n)| n.to_lowercase().contains(&needle))
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(p, _, n)| (p, n))
    };

    let (pid, name) = match target {
        Some(t) => t,
        None => {
            println!("no encontré ningún proceso así 🙀");
            return;
        }
    };

    if CRITICAL.iter().any(|c| name.eq_ignore_ascii_case(c)) {
        println!("uy, «{name}» es del sistema — michi no se mete con esos 🙅");
        return;
    }
    if unsafe { libc::kill(pid, 0) } != 0 {
        println!("ese proceso ya no existe");
        return;
    }

    send_cmd(&format!("hunt {pid} {name}"), &format!("michi sale a cazar a «{name}» (pid {pid}) 🐈‍⬛"));
    speak("[[rate 175]][[pbas 70]] mrrrau".into());
}

/// Menú interactivo de los procesos más glotones.
fn pick_process() -> Option<(i32, String)> {
    let procs = list_procs();
    if procs.is_empty() {
        return None;
    }
    let top: Vec<_> = procs.into_iter().take(12).collect();
    println!("\n  🐾 ¿a qué presa suelto a michi? (los más glotones)\n");
    for (i, (pid, cpu, name)) in top.iter().enumerate() {
        println!("   {:>2}) {:>5.1}% cpu  ·  {:<24} (pid {})", i + 1, cpu, name, pid);
    }
    print!("\n  número (enter = cancelar): ");
    std::io::stdout().flush().ok();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).ok()?;
    let idx: usize = line.trim().parse().ok()?;
    top.get(idx.checked_sub(1)?).map(|(p, _, n)| (*p, n.clone()))
}

/// Lee CPU/memoria de `top` y batería de `pmset`.
fn read_stats() -> (Option<f32>, Option<f32>, Option<(i32, String)>) {
    let mut cpu = None;
    let mut mem = None;
    if let Ok(o) = Command::new("top").args(["-l", "1", "-n", "0"]).output() {
        let s = String::from_utf8_lossy(&o.stdout);
        for line in s.lines() {
            if let Some(rest) = line.strip_prefix("CPU usage:") {
                // "... 60.11% idle"
                if let Some(idle) = rest.split(',').find(|p| p.contains("idle")) {
                    if let Some(v) = idle.trim().split('%').next() {
                        if let Ok(f) = v.trim().parse::<f32>() {
                            cpu = Some((100.0 - f).clamp(0.0, 100.0));
                        }
                    }
                }
            } else if line.starts_with("PhysMem:") {
                // "PhysMem: 15G used (...), 89M unused."
                let used = parse_mem(line, "used");
                let unused = parse_mem(line, "unused");
                if let (Some(u), Some(f)) = (used, unused) {
                    if u + f > 0.0 {
                        mem = Some(u / (u + f) * 100.0);
                    }
                }
            }
        }
    }
    let bat = battery();
    (cpu, mem, bat)
}

/// Extrae los megabytes que preceden a `kw` en la línea de PhysMem.
fn parse_mem(line: &str, kw: &str) -> Option<f32> {
    let idx = line.find(kw)?;
    let before: Vec<&str> = line[..idx].split_whitespace().collect();
    let tok = before.last()?;
    let num: String = tok.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let val: f32 = num.parse().ok()?;
    let mult = if tok.ends_with('G') {
        1024.0
    } else if tok.ends_with('M') {
        1.0
    } else if tok.ends_with('K') {
        1.0 / 1024.0
    } else {
        1.0
    };
    Some(val * mult)
}

fn battery() -> Option<(i32, String)> {
    let o = Command::new("pmset").args(["-g", "batt"]).output().ok()?;
    let s = String::from_utf8_lossy(&o.stdout);
    let line = s.lines().find(|l| l.contains('%'))?;
    let pct: i32 = line
        .split('%')
        .next()?
        .rsplit(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()?;
    let state = if line.contains("charging") && !line.contains("discharging") {
        "cargando"
    } else if line.contains("charged") {
        "llena"
    } else {
        "con batería"
    };
    Some((pct, state.to_string()))
}

fn sys_report() {
    let tty = tty_path();
    let (cpu, mem, bat) = read_stats();
    let mut parts = Vec::new();
    let mut spoken = Vec::new();
    if let Some(c) = cpu {
        parts.push(format!("CPU {:.0}%", c));
        spoken.push(format!("procesador al {:.0} por ciento", c));
    }
    if let Some(m) = mem {
        parts.push(format!("RAM {:.0}%", m));
        spoken.push(format!("memoria al {:.0} por ciento", m));
    }
    if let Some((p, st)) = &bat {
        parts.push(format!("BAT {}%", p));
        spoken.push(format!("batería al {} por ciento, {}", p, st));
    }
    if parts.is_empty() {
        println!("no pude leer el estado del sistema 🙀");
        return;
    }
    let bubble = parts.join("  ");
    println!("🐈 {bubble}");
    if let Some(tty) = tty.filter(|t| daemon_pid(t).is_some()) {
        let _ = write_cmd(&tty, &format!("sysbubble {bubble}"));
    }
    speak(format!("[[rate 165]][[pbas 74]] miau. [[pbas 64]][[rate 180]] {}.", spoken.join(", ")));
}

fn top_hog() {
    let tty = tty_path();
    let procs = list_procs();
    let top = procs.into_iter().next();
    match top {
        Some((pid, cpu, name)) => {
            println!("🐈 el más glotón: {name} ({cpu:.0}% cpu, pid {pid})");
            println!("   cázalo con:  michi hunt {pid}");
            if let Some(tty) = tty.filter(|t| daemon_pid(t).is_some()) {
                let _ = write_cmd(&tty, &format!("sysbubble {} {:.0}% cpu", name, cpu));
            }
            speak(format!(
                "[[rate 170]][[pbas 72]] grrr. [[rate 180]] {} se come el {:.0} por ciento.",
                name, cpu
            ));
        }
        None => println!("no veo procesos glotones ahora mismo"),
    }
}

// -------------------------------------------------------------------- voz

/// Busca una voz es_ES del sistema (prefiere las clásicas a las novelty).
fn spanish_voice() -> Option<String> {
    let out = Command::new("say").args(["-v", "?"]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    let mut first: Option<String> = None;
    for line in s.lines() {
        if let Some(i) = line.find(" es_") {
            let name = line[..i].trim().to_string();
            for fav in ["Mónica", "Monica", "Marisol", "Paulina", "Angélica"] {
                if name.starts_with(fav) {
                    return Some(name);
                }
            }
            if first.is_none() && !name.contains('(') {
                first = Some(name);
            }
        }
    }
    first
}

/// Habla en segundo plano con voz de gatito. MICHI_MUTE=1 lo silencia.
fn speak(phrase: String) {
    if env::var_os("MICHI_MUTE").is_some() {
        return;
    }
    let mut c = Command::new("say");
    if let Some(v) = spanish_voice() {
        c.arg("-v").arg(v);
    }
    let _ = c
        .arg(phrase)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Envuelve el texto del usuario en maullidos con tono agudo de gatito.
fn catify(msg: &str) -> String {
    let mut rng = rand::thread_rng();
    let clean: String = msg
        .chars()
        .filter(|c| *c != '[' && *c != ']')
        .take(200)
        .collect();
    let intro = ["[[pbas 76]] ¡miau! ", "[[pbas 72]] miaau~ ", "[[pbas 78]] mrrp. "]
        [rng.gen_range(0..3)];
    let outro = if rng.gen_bool(0.5) {
        " [[pbas 44]][[rate 90]] prrrrrr."
    } else {
        " [[pbas 76]][[rate 170]] miau."
    };
    format!("[[rate 165]]{intro}[[pbas 66]][[rate 175]] {clean}.{outro}")
}

/// Una frasecita de maullidos variados, como una melodía gatuna.
fn pure_meow() -> String {
    let mut rng = rand::thread_rng();
    let tokens = ["miau", "miaau", "miaaau", "mrrau", "miu", "mrrp"];
    let n = rng.gen_range(2..5);
    let mut s = String::from("[[rate 160]]");
    for _ in 0..n {
        s.push_str(&format!(
            " [[pbas {}]] {},",
            rng.gen_range(62..86),
            tokens[rng.gen_range(0..tokens.len())]
        ));
    }
    if rng.gen_bool(0.6) {
        s.push_str(" [[pbas 44]][[rate 90]] prrrrrr");
    }
    s
}

fn cmdfile(tty: &str) -> String {
    format!("/tmp/michi{}.cmd", tty.replace('/', "-"))
}

fn write_cmd(tty: &str, cmd: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(cmdfile(tty))?;
    writeln!(f, "{cmd}")
}

fn send_cmd(cmd: &str, msg: &str) {
    let tty = require_tty();
    if daemon_pid(&tty).is_none() {
        println!("michi no está en esta terminal — invócalo con «michi»");
        return;
    }
    if write_cmd(&tty, cmd).is_ok() {
        println!("{msg}");
    }
}

// ---------------------------------------------------------------- tty utils

fn tty_path() -> Option<String> {
    unsafe {
        let p = libc::ttyname(0);
        if p.is_null() {
            return None;
        }
        Some(std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned())
    }
}

fn require_tty() -> String {
    tty_path().unwrap_or_else(|| {
        eprintln!("michi necesita una terminal interactiva");
        exit(1);
    })
}

fn pidfile(tty: &str) -> String {
    format!("/tmp/michi{}.pid", tty.replace('/', "-"))
}

fn alive(pid: i32) -> bool {
    unsafe { libc::kill(pid, 0) == 0 }
}

fn daemon_pid(tty: &str) -> Option<i32> {
    let pid: i32 = fs::read_to_string(pidfile(tty)).ok()?.trim().parse().ok()?;
    alive(pid).then_some(pid)
}

fn term_size(fd: i32) -> (u16, u16) {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    if unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &mut ws) } == 0 && ws.ws_col > 0 {
        (ws.ws_col, ws.ws_row)
    } else {
        (80, 24)
    }
}

/// true si la tty está en modo canónico (comandos normales escupiendo
/// output). Los TUI (vim, less, fzf, ssh interactivo…) la ponen en raw.
fn tty_is_cooked(fd: i32) -> bool {
    let mut t: libc::termios = unsafe { std::mem::zeroed() };
    if unsafe { libc::tcgetattr(fd, &mut t) } != 0 {
        return false;
    }
    t.c_lflag & libc::ICANON != 0
}

// ---------------------------------------------------------------- CLI

fn summon() {
    let tty = require_tty();
    if daemon_pid(&tty).is_some() {
        println!("michi ya está merodeando por aquí 🐾");
        return;
    }
    let (_, h) = term_size(0);
    if h < MIN_ROWS {
        eprintln!("la terminal es muy bajita para michi (mínimo {MIN_ROWS} filas)");
        exit(1);
    }
    let shell = unsafe { libc::getppid() };
    println!("🐈 michi ha venido a vivir a tu terminal · «michi stop» para despedirlo");

    // Reserva la franja inferior: baja STRIP_H líneas (empujando el scroll si
    // hace falta), vuelve a subir, fija la scroll region y deja el cursor
    // donde estaba. Somos el proceso foreground: nadie escribe a la vez.
    let region_bottom = h - STRIP_H;
    print!(
        "\r{}\x1b[{}A\x1b7\x1b[1;{}r\x1b8",
        "\n".repeat(STRIP_H as usize),
        STRIP_H,
        region_bottom
    );
    std::io::stdout().flush().ok();

    let exe = env::current_exe().expect("no encuentro mi propio binario");
    let child = Command::new(exe)
        .arg("--run")
        .env("MICHI_TTY", &tty)
        .env("MICHI_SHELL_PID", shell.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("no pude invocar al gato");
    fs::write(pidfile(&tty), child.id().to_string()).ok();
}

fn stop() {
    let tty = require_tty();
    match daemon_pid(&tty) {
        Some(pid) => {
            unsafe { libc::kill(pid, libc::SIGTERM) };
            for _ in 0..20 {
                if !alive(pid) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            println!("michi se ha ido a dormir a otra parte 🐾 (vuelve con «michi»)");
        }
        None => println!("michi no estaba aquí"),
    }
}

fn status() {
    let tty = require_tty();
    match daemon_pid(&tty) {
        Some(pid) => println!("michi está aquí (pid {pid}) 🐈"),
        None => println!("michi no está en esta terminal — invócalo con «michi»"),
    }
}

fn toggle_pause() {
    let tty = require_tty();
    match daemon_pid(&tty) {
        Some(pid) => {
            unsafe { libc::kill(pid, libc::SIGUSR1) };
            println!("michi alterna entre esconderse y volver 🙈");
        }
        None => println!("michi no está en esta terminal"),
    }
}

fn preview() {
    let sprites = art::load();
    let mut names: Vec<&String> = sprites.keys().collect();
    names.sort();
    for name in names {
        let s = &sprites[name];
        println!("\n  {name}");
        for row in 0..s.h / 2 {
            let mut line = String::from("  ");
            for x in 0..s.w {
                line.push_str(&cell_str(s.at(x, row * 2), s.at(x, row * 2 + 1)));
            }
            line.push_str("\x1b[0m");
            println!("{line}");
        }
    }
    println!();
}

fn cell_str(up: Option<Rgb>, lo: Option<Rgb>) -> String {
    match (up, lo) {
        (None, None) => "\x1b[0m ".into(),
        (Some((r, g, b)), None) => format!("\x1b[0m\x1b[38;2;{r};{g};{b}m▀"),
        (None, Some((r, g, b))) => format!("\x1b[0m\x1b[38;2;{r};{g};{b}m▄"),
        (Some((r, g, b)), Some((r2, g2, b2))) => {
            format!("\x1b[38;2;{r};{g};{b}m\x1b[48;2;{r2};{g2};{b2}m▀")
        }
    }
}

// ---------------------------------------------------------------- pantalla

#[derive(Clone, PartialEq, Default)]
struct Cell {
    ch: char,
    fg: Option<Rgb>,
    bg: Option<Rgb>,
}

impl Cell {
    fn blank() -> Cell {
        Cell { ch: ' ', fg: None, bg: None }
    }
}

struct Screen {
    w: usize,
    grid: Vec<Cell>,
    prev: Vec<Cell>,
}

impl Screen {
    fn new(w: u16) -> Screen {
        let w = w as usize;
        Screen {
            w,
            grid: vec![Cell::blank(); w * STRIP_H as usize],
            prev: vec![Cell::blank(); w * STRIP_H as usize],
        }
    }

    fn compose(&mut self, world: &World, sprites: &HashMap<String, Sprite>) {
        let w = self.w;
        let mut px: Vec<Option<Rgb>> = vec![None; w * PX_H];
        let mut chs: Vec<Option<(char, Rgb)>> = vec![None; w * STRIP_H as usize];

        // suelo: matas de hierba deterministas
        for col in 0..w {
            let h = (col as u32).wrapping_mul(2654435761);
            if h % 101 < 8 {
                let ch = [',', '\'', '.'][(h % 3) as usize];
                let color = if h % 2 == 0 { (88, 165, 92) } else { (64, 138, 75) };
                chs[(STRIP_H as usize - 1) * w + col] = Some((ch, color));
            }
        }

        // sombra bajo el gato
        let shadow_row = (STRIP_H as usize - 1) * w;
        for dx in 4..SPRITE_W - 3 {
            let cx = world.pet.x as i32 + dx;
            if cx >= 0 && (cx as usize) < w {
                chs[shadow_row + cx as usize] = Some(('▂', (56, 47, 53)));
            }
        }

        // cuenco (detrás del gato)
        if let Some(bowl) = &world.bowl {
            let name = if bowl.full { "bowl1" } else { "bowl2" };
            if let Some(spr) = sprites.get(name) {
                blit(&mut px, w, spr, bowl.x as i32, (PX_H - 6) as i32, false);
            }
        }

        // presa-proceso (bicho) correteando por el suelo, detrás del gato
        if let Some(pr) = &world.prey {
            let name = if ((pr.x.abs() as i32) / 3) % 2 == 0 { "bug1" } else { "bug2" };
            if let Some(spr) = sprites.get(name) {
                blit(&mut px, w, spr, pr.x as i32, (PX_H - 9) as i32, pr.dir < 0.0);
            }
        }

        // gato: sprite de 16px en filas de píxel 2..18 (celdas 1..8)
        let (frame, yoff) = world.pet.frame();
        if let Some(spr) = sprites.get(frame) {
            blit(&mut px, w, spr, world.pet.x as i32, 2 + yoff * 2, world.pet.dir < 0.0);
        }

        // mariposa
        if let Some(bf) = &world.bf {
            let name = if (bf.t / 3) % 2 == 0 { "bf1" } else { "bf2" };
            if let Some(spr) = sprites.get(name) {
                blit(&mut px, w, spr, bf.x as i32, bf.y as i32, bf.dir < 0.0);
            }
        }

        // pelota (delante del gato)
        if let Some(b) = &world.ball {
            let name = if ((b.x.abs() as i32) / 2) % 2 == 0 { "ball1" } else { "ball2" };
            if let Some(spr) = sprites.get(name) {
                blit(&mut px, w, spr, b.x as i32, b.y as i32, false);
            }
        }

        // partículas
        for p in &world.parts {
            match &p.payload {
                Payload::Text(text, color) => {
                    let row = p.y as i32;
                    if row < 0 || row >= STRIP_H as i32 {
                        continue;
                    }
                    for (i, ch) in text.chars().enumerate() {
                        let cx = p.x as i32 + i as i32;
                        if cx >= 0 && (cx as usize) < w {
                            chs[row as usize * w + cx as usize] = Some((ch, *color));
                        }
                    }
                }
                Payload::Spr(name) => {
                    if let Some(spr) = sprites.get(*name) {
                        blit(&mut px, w, spr, p.x as i32, (p.y * 2.0) as i32, false);
                    }
                }
            }
        }

        // combinar capas en celdas
        for row in 0..STRIP_H as usize {
            for col in 0..w {
                let i = row * w + col;
                self.grid[i] = if let Some((ch, fg)) = chs[i] {
                    Cell { ch, fg: Some(fg), bg: None }
                } else {
                    let up = px[row * 2 * w + col];
                    let lo = px[(row * 2 + 1) * w + col];
                    match (up, lo) {
                        (None, None) => Cell::blank(),
                        (Some(u), Some(l)) => Cell { ch: '▀', fg: Some(u), bg: Some(l) },
                        (Some(u), None) => Cell { ch: '▀', fg: Some(u), bg: None },
                        (None, Some(l)) => Cell { ch: '▄', fg: Some(l), bg: None },
                    }
                };
            }
        }
    }

    /// Overdraw: repinta TODAS las celdas con contenido en cada tick (así un
    /// borrado externo de la franja — prompts que hacen erase-below, ctrl-l —
    /// se cura en el siguiente frame) y borra las que quedaron vacías.
    /// Con `full`, además limpia cada fila con EL (barrido estructural).
    fn flush(&mut self, out: &mut impl Write, full: bool, top_row: u16) {
        let mut buf = String::with_capacity(4096);
        let mut cur_fg: Option<Option<Rgb>> = None;
        let mut cur_bg: Option<Option<Rgb>> = None;
        let mut wrote = false;

        for row in 0..STRIP_H as usize {
            if full {
                buf.push_str(&format!("\x1b[{};1H\x1b[0m\x1b[K", top_row as usize + row));
                cur_fg = Some(None);
                cur_bg = Some(None);
                wrote = true;
            }
            let mut col = 0;
            while col < self.w {
                let dirty = |i: usize, s: &Screen| {
                    if full {
                        s.grid[i] != Cell::blank()
                    } else {
                        s.grid[i] != Cell::blank() || s.prev[i] != Cell::blank()
                    }
                };
                if !dirty(row * self.w + col, self) {
                    col += 1;
                    continue;
                }
                buf.push_str(&format!("\x1b[{};{}H", top_row as usize + row, col + 1));
                wrote = true;
                while col < self.w && dirty(row * self.w + col, self) {
                    let c = &self.grid[row * self.w + col];
                    if cur_fg != Some(c.fg) {
                        match c.fg {
                            Some((r, g, b)) => buf.push_str(&format!("\x1b[38;2;{r};{g};{b}m")),
                            None => buf.push_str("\x1b[39m"),
                        }
                        cur_fg = Some(c.fg);
                    }
                    if cur_bg != Some(c.bg) {
                        match c.bg {
                            Some((r, g, b)) => buf.push_str(&format!("\x1b[48;2;{r};{g};{b}m")),
                            None => buf.push_str("\x1b[49m"),
                        }
                        cur_bg = Some(c.bg);
                    }
                    buf.push(c.ch);
                    col += 1;
                }
            }
        }

        if wrote {
            let framed = format!("\x1b[?2026h\x1b7\x1b[?25l{buf}\x1b[0m\x1b8\x1b[?25h\x1b[?2026l");
            let _ = out.write_all(framed.as_bytes());
            let _ = out.flush();
        }
        self.prev.clone_from(&self.grid);
    }
}

fn blit(px: &mut [Option<Rgb>], w: usize, spr: &Sprite, x: i32, y: i32, mirror: bool) {
    for sy in 0..spr.h {
        let py = y + sy as i32;
        if py < 0 || py >= PX_H as i32 {
            continue;
        }
        for sx in 0..spr.w {
            let col = if mirror { spr.w - 1 - sx } else { sx };
            if let Some(c) = spr.at(col, sy) {
                let pxx = x + sx as i32;
                if pxx >= 0 && (pxx as usize) < w {
                    px[py as usize * w + pxx as usize] = Some(c);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- mundo

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Walk,
    Sit,
    Groom,
    Sleep,
    Stretch,
    Watch,
    Stalk,
    Chase,
    Pounce,
    FaceYou,  // sentado de frente, mirándote
    Happy,    // reacción a mimos
    GoEat,    // caminando hacia el cuenco
    Eat,
    PlayBall, // persiguiendo la pelota
}

struct Pet {
    x: f32,
    dir: f32,
    mode: Mode,
    t: u32,
    dur: u32,
    yawn_at: Option<u32>,
    bat_t: u32, // ticks restantes del manotazo a la pelota
}

impl Pet {
    fn set(&mut self, mode: Mode, dur: u32) {
        self.mode = mode;
        self.t = 0;
        self.dur = dur;
        self.yawn_at = None;
    }

    fn front(&self) -> f32 {
        self.x + if self.dir > 0.0 { 25.0 } else { 3.0 }
    }

    fn frame(&self) -> (&'static str, i32) {
        let t = self.t;
        match self.mode {
            Mode::Walk => (["walk1", "walk2", "walk3", "walk2"][(t as usize / 2) % 4], 0),
            Mode::Chase => (["walk1", "walk2", "walk3", "walk2"][t as usize % 4], 0),
            Mode::Sit => {
                if let Some(y) = self.yawn_at {
                    if t >= y && t < y + 12 {
                        return ("yawn", 0);
                    }
                }
                if t % 53 < 2 {
                    ("blink", 0)
                } else if t % 29 < 4 {
                    ("sit2", 0)
                } else {
                    ("sit1", 0)
                }
            }
            Mode::Groom => (if (t / 3) % 2 == 0 { "groom1" } else { "groom2" }, 0),
            Mode::Sleep => (if (t / 9) % 2 == 0 { "sleep1" } else { "sleep2" }, 0),
            Mode::Stretch => ("stretch", 0),
            Mode::Watch => ("look", 0),
            Mode::Stalk => (if (t / 4) % 2 == 0 { "crouch1" } else { "crouch2" }, 0),
            Mode::Pounce => {
                let arc = [-1, -2, -2, -2, -1, 0, 0];
                ("crouch2", arc[(t as usize).min(arc.len() - 1)])
            }
            Mode::FaceYou => (if t % 37 < 3 { "front2" } else { "front1" }, 0),
            Mode::Happy => ("happy", 0),
            Mode::GoEat => (["walk1", "walk2", "walk3", "walk2"][(t as usize / 2) % 4], 0),
            Mode::Eat => (if (t / 5) % 2 == 0 { "eat1" } else { "stretch" }, 0),
            Mode::PlayBall => {
                if self.bat_t > 0 {
                    ("crouch2", 0)
                } else {
                    (["walk1", "walk2", "walk3", "walk2"][t as usize % 4], 0)
                }
            }
        }
    }
}

struct Butterfly {
    x: f32,
    y: f32,
    base_y: f32,
    dir: f32,
    t: u32,
    fleeing: bool,
}

enum Payload {
    Text(String, Rgb),
    Spr(&'static str),
}

struct Particle {
    x: f32,
    y: f32, // en filas de celda
    vy: f32,
    life: i32,
    payload: Payload,
}

struct Bowl {
    x: f32,
    full: bool,
    ttl: i32, // cuenta atrás cuando está vacío
}

struct Ball {
    x: f32,
    y: f32, // fila de píxel (0..PX_H), borde superior
    vx: f32,
    vy: f32,
    bats: i32,
    fade: i32, // -1 = viva; >=0 cuenta atrás para desaparecer
}

/// Un proceso real convertido en presa: el bicho que michi caza y mata.
struct Prey {
    x: f32,
    dir: f32,
    pid: i32,
    name: String,
    flee: bool,
    dart: u32,
}

struct World {
    pet: Pet,
    bf: Option<Butterfly>,
    bowl: Option<Bowl>,
    ball: Option<Ball>,
    prey: Option<Prey>,
    pending_kill: Option<(i32, i32)>, // (pid, ticks) para escalar a SIGKILL
    parts: Vec<Particle>,
}

impl World {
    fn new(w: u16) -> World {
        World {
            pet: Pet {
                x: w as f32 / 2.0,
                dir: 1.0,
                mode: Mode::Sit,
                t: 0,
                dur: 40,
                yawn_at: None,
                bat_t: 0,
            },
            bf: None,
            bowl: None,
            ball: None,
            prey: None,
            pending_kill: None,
            parts: Vec::new(),
        }
    }

    fn command(&mut self, cmd: &str, w: u16) {
        let mut rng = rand::thread_rng();
        let pet = &mut self.pet;
        match cmd.split_whitespace().next().unwrap_or("") {
            "pet" => {
                if pet.mode == Mode::Sleep {
                    self.parts.push(Particle {
                        x: pet.x + 16.0,
                        y: 1.8,
                        vy: -0.04,
                        life: 18,
                        payload: Payload::Text("mrrp?".into(), (180, 180, 195)),
                    });
                }
                pet.set(Mode::Happy, 34);
                for i in 0..2 {
                    self.parts.push(Particle {
                        x: pet.x + 8.0 + i as f32 * 9.0,
                        y: 1.6 + i as f32 * 0.7,
                        vy: -0.09,
                        life: 30,
                        payload: Payload::Spr("heart"),
                    });
                }
                self.parts.push(Particle {
                    x: pet.x + 22.0,
                    y: 2.4,
                    vy: -0.03,
                    life: 30,
                    payload: Payload::Text("prrr~".into(), (235, 160, 190)),
                });
            }
            "feed" => {
                let max = (w as f32 - 12.0).max(4.0);
                let bx = if rng.gen_bool(0.5) { pet.x + 34.0 } else { pet.x - 16.0 };
                self.bowl = Some(Bowl { x: bx.clamp(3.0, max), full: true, ttl: 0 });
                pet.set(Mode::GoEat, 600);
            }
            "play" => {
                let from_left = pet.x > w as f32 / 2.0;
                self.ball = Some(Ball {
                    x: if from_left { 2.0 } else { w as f32 - 8.0 },
                    y: 3.0,
                    vx: if from_left { 1.7 } else { -1.7 },
                    vy: 0.0,
                    bats: 3 + rng.gen_range(0..3),
                    fade: -1,
                });
                pet.set(Mode::PlayBall, 900);
            }
            "say" => {
                let msg: String = cmd.splitn(2, ' ').nth(1).unwrap_or("miau").chars().take(40).collect();
                self.parts.push(Particle {
                    x: (pet.x + 6.0).min(w as f32 - msg.chars().count() as f32 - 1.0).max(0.0),
                    y: 0.9,
                    vy: -0.012,
                    life: 45,
                    payload: Payload::Text(msg, (200, 200, 215)),
                });
            }
            "hunt" => {
                // hunt <pid> <nombre...>
                let mut it = cmd.split_whitespace();
                it.next();
                let pid: i32 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
                let name: String = it.collect::<Vec<_>>().join(" ");
                if pid <= 1 {
                    return;
                }
                let name = if name.is_empty() { format!("pid {pid}") } else { name };
                // el bicho entra por el lado opuesto al gato
                let from_left = pet.x > w as f32 / 2.0;
                self.prey = Some(Prey {
                    x: if from_left { 2.0 } else { w as f32 - 13.0 },
                    dir: if from_left { 1.0 } else { -1.0 },
                    pid,
                    name: name.chars().take(24).collect(),
                    flee: false,
                    dart: 0,
                });
                pet.set(Mode::Watch, 8);
                // grito de caza
                self.parts.push(Particle {
                    x: (pet.x + 6.0).min(w as f32 - 8.0).max(0.0),
                    y: 0.9,
                    vy: -0.02,
                    life: 24,
                    payload: Payload::Text("¡a por él!".into(), (236, 120, 120)),
                });
            }
            "sysbubble" => {
                // sysbubble <texto de una línea>
                let msg: String = cmd.splitn(2, ' ').nth(1).unwrap_or("").chars().take(46).collect();
                if !msg.is_empty() {
                    pet.set(Mode::FaceYou, 60);
                    self.parts.push(Particle {
                        x: (pet.x.round() + 2.0).min(w as f32 - msg.chars().count() as f32 - 1.0).max(0.0),
                        y: 0.8,
                        vy: -0.006,
                        life: 60,
                        payload: Payload::Text(msg, (150, 220, 235)),
                    });
                }
            }
            _ => {}
        }
    }

    fn update(&mut self, w: u16) {
        let mut rng = rand::thread_rng();
        let max_x = (w as i32 - SPRITE_W - 1).max(2) as f32;

        // partículas
        for p in &mut self.parts {
            p.y += p.vy;
            p.life -= 1;
        }
        self.parts.retain(|p| p.life > 0 && p.y >= 0.0);

        // escalado de la ejecución: si el SIGTERM no bastó, SIGKILL
        if let Some((pid, t)) = &mut self.pending_kill {
            *t -= 1;
            if *t <= 0 {
                if unsafe { libc::kill(*pid, 0) } == 0 {
                    unsafe { libc::kill(*pid, libc::SIGKILL) };
                }
                self.pending_kill = None;
            }
        }

        // presa-proceso: corretea por el suelo hasta ser cazada
        if let Some(pr) = &mut self.prey {
            if pr.dart > 0 {
                pr.dart -= 1;
            }
            let speed = if pr.flee { 1.15 } else { 0.7 } + if pr.dart > 0 { 0.8 } else { 0.0 };
            pr.x += pr.dir * speed;
            if pr.x < 2.0 {
                pr.x = 2.0;
                pr.dir = 1.0;
                pr.dart = 5;
            }
            let maxx = w as f32 - 13.0;
            if pr.x > maxx {
                pr.x = maxx;
                pr.dir = -1.0;
                pr.dart = 5;
            }
            if !pr.flee && rng.gen_bool(0.03) {
                pr.dir = -pr.dir;
                pr.dart = 6;
            }
        }

        // mariposa
        let mut bf_gone = false;
        if let Some(bf) = &mut self.bf {
            bf.t += 1;
            if bf.fleeing {
                bf.x += bf.dir * 1.4;
                bf.y -= 0.35;
            } else {
                bf.x += bf.dir * 0.4;
                bf.y = bf.base_y + (bf.t as f32 * 0.35).sin() * 1.6;
            }
            if bf.x < -9.0 || bf.x > w as f32 + 1.0 || bf.y < -4.0 {
                bf_gone = true;
            }
        } else if matches!(self.pet.mode, Mode::Walk | Mode::Sit | Mode::Groom)
            && rng.gen_bool(0.003)
        {
            let from_left = rng.gen_bool(0.5);
            self.bf = Some(Butterfly {
                x: if from_left { -7.0 } else { w as f32 },
                y: 5.0,
                base_y: rng.gen_range(3.0..8.0),
                dir: if from_left { 1.0 } else { -1.0 },
                t: 0,
                fleeing: false,
            });
            self.pet.set(Mode::Watch, 14);
        }
        if bf_gone {
            self.bf = None;
            // si michi está cazando un proceso, no abandones por la mariposa
            if self.prey.is_none()
                && matches!(self.pet.mode, Mode::Watch | Mode::Stalk | Mode::Chase)
            {
                self.pet.set(Mode::Sit, 60);
            }
        }

        // pelota de lana: física con gravedad y rebotes
        let mut ball_gone = false;
        if let Some(b) = &mut self.ball {
            if b.fade >= 0 {
                b.fade -= 1;
                if b.fade < 0 {
                    ball_gone = true;
                }
            }
            b.vy += 0.22;
            b.x += b.vx;
            b.y += b.vy;
            let floor = (PX_H - 8) as f32; // reposa sobre la línea de suelo
            if b.y >= floor {
                b.y = floor;
                b.vy = -b.vy * 0.55;
                b.vx *= 0.93;
            }
            if b.x < 1.0 {
                b.x = 1.0;
                b.vx = b.vx.abs();
            }
            let maxx = w as f32 - 7.0;
            if b.x > maxx {
                b.x = maxx;
                b.vx = -b.vx.abs();
            }
        }
        if ball_gone {
            self.ball = None;
            if self.pet.mode == Mode::PlayBall {
                self.pet.set(Mode::Sit, 70);
            }
        }

        // cuenco vacío: se lo llevan al rato
        if let Some(bowl) = &mut self.bowl {
            if !bowl.full {
                bowl.ttl -= 1;
                if bowl.ttl < 0 {
                    self.bowl = None;
                }
            }
        }

        // gato
        let pet = &mut self.pet;
        pet.t += 1;
        match pet.mode {
            Mode::Walk => {
                pet.x += pet.dir * 0.45;
                if pet.x <= 1.0 {
                    pet.x = 1.0;
                    pet.dir = 1.0;
                } else if pet.x >= max_x {
                    pet.x = max_x;
                    pet.dir = -1.0;
                }
            }
            Mode::Watch => {
                // la presa-proceso tiene prioridad sobre la mariposa
                let tx = self
                    .prey
                    .as_ref()
                    .map(|p| p.x + 5.0)
                    .or_else(|| self.bf.as_ref().map(|b| b.x + 4.0));
                if let Some(tx) = tx {
                    pet.dir = if tx > pet.x + 14.0 { 1.0 } else { -1.0 };
                }
                if pet.t >= pet.dur {
                    pet.set(Mode::Stalk, 9999);
                }
            }
            Mode::Stalk | Mode::Chase => {
                let target = self
                    .prey
                    .as_ref()
                    .map(|p| p.x + 5.0)
                    .or_else(|| self.bf.as_ref().map(|b| b.x + 4.0));
                if let Some(target) = target {
                    let hunting_proc = self.prey.is_some();
                    pet.dir = if target > pet.x + 14.0 { 1.0 } else { -1.0 };
                    // cazando un proceso michi va decidido (lo atrapará sí o sí)
                    let speed = match (pet.mode, hunting_proc) {
                        (Mode::Stalk, true) => 0.9,
                        (Mode::Stalk, false) => 0.32,
                        (_, true) => 1.9,
                        (_, false) => 1.15,
                    };
                    pet.x = (pet.x + pet.dir * speed).clamp(1.0, max_x);
                    let dist = (target - pet.front()).abs();
                    // en caza de proceso el acecho es breve y pasa pronto a correr
                    let lunge = if hunting_proc { 24.0 } else { 12.0 };
                    if pet.mode == Mode::Stalk && dist < lunge {
                        pet.set(Mode::Chase, 9999);
                    } else if pet.mode == Mode::Chase {
                        if dist < 9.0 {
                            if let Some(p) = &mut self.prey {
                                p.flee = true;
                            }
                            if let Some(b) = &mut self.bf {
                                b.fleeing = true;
                            }
                        }
                        if dist < 4.5 {
                            pet.set(Mode::Pounce, 7);
                        }
                    }
                } else {
                    pet.set(Mode::Sit, 60);
                }
            }
            Mode::Pounce => {
                if pet.t >= pet.dur {
                    if let Some(pr) = self.prey.take() {
                        // ¡cazado! ejecutar el proceso de verdad
                        let hx = pet.front();
                        let term = unsafe { libc::kill(pr.pid, libc::SIGTERM) };
                        if term == 0 {
                            self.pending_kill = Some((pr.pid, 14));
                        }
                        self.parts.push(Particle {
                            x: (hx - 2.0).max(0.0),
                            y: 1.3,
                            vy: -0.05,
                            life: 42,
                            payload: Payload::Spr("skull"),
                        });
                        let label = if term == 0 {
                            format!("✦ {} cazado", pr.name)
                        } else {
                            format!("{} ya no estaba", pr.name)
                        };
                        self.parts.push(Particle {
                            x: (hx + 4.0).min(w as f32 - label.chars().count() as f32 - 1.0).max(0.0),
                            y: 2.6,
                            vy: -0.02,
                            life: 42,
                            payload: Payload::Text(label, (235, 150, 150)),
                        });
                        speak("[[rate 180]][[pbas 82]] ¡miau!".into());
                        pet.set(Mode::Happy, 30);
                    } else {
                        let caught = self.bf.is_some() && rng.gen_bool(0.45);
                        if caught {
                            self.bf = None;
                            let hx = pet.front();
                            for i in 0..3 {
                                self.parts.push(Particle {
                                    x: hx - 6.0 + i as f32 * 6.0,
                                    y: 2.0 + (i % 2) as f32 * 0.8,
                                    vy: -0.10,
                                    life: 26,
                                    payload: Payload::Spr("heart"),
                                });
                            }
                        }
                        pet.set(Mode::Sit, 70);
                    }
                }
            }
            Mode::Sleep => {
                if pet.t % 16 == 0 {
                    let hx = pet.x + if pet.dir > 0.0 { 19.0 } else { 6.0 };
                    self.parts.push(Particle {
                        x: hx,
                        y: 2.6,
                        vy: -0.07,
                        life: 34,
                        payload: Payload::Text(
                            if (pet.t / 16) % 2 == 0 { "z" } else { "Z" }.into(),
                            (150, 170, 235),
                        ),
                    });
                }
            }
            Mode::GoEat => {
                if let Some(bowl) = &self.bowl {
                    // se planta con el morro sobre el cuenco
                    let target = bowl.x + 4.0;
                    pet.dir = if target > pet.x + 14.0 { 1.0 } else { -1.0 };
                    pet.x = (pet.x + pet.dir * 0.6).clamp(1.0, max_x);
                    if (target - pet.front()).abs() < 3.0 {
                        pet.set(Mode::Eat, 75);
                    }
                } else {
                    pet.set(Mode::Sit, 50);
                }
            }
            Mode::Eat => {
                if pet.t % 22 == 4 {
                    self.parts.push(Particle {
                        x: pet.front() - 2.0,
                        y: 2.8,
                        vy: -0.04,
                        life: 20,
                        payload: Payload::Text("ñam".into(), (200, 190, 170)),
                    });
                }
                if pet.t >= pet.dur {
                    if let Some(bowl) = &mut self.bowl {
                        bowl.full = false;
                        bowl.ttl = 45;
                    }
                    // los gatos se asean después de comer
                    pet.set(Mode::Groom, 65);
                }
            }
            Mode::PlayBall => {
                if pet.bat_t > 0 {
                    pet.bat_t -= 1;
                }
                if let Some(b) = &mut self.ball {
                    let target = b.x + 3.0;
                    if pet.bat_t == 0 {
                        pet.dir = if target > pet.x + 14.0 { 1.0 } else { -1.0 };
                        pet.x = (pet.x + pet.dir * 1.05).clamp(1.0, max_x);
                        let near_ground = b.y > (PX_H - 11) as f32;
                        if (target - pet.front()).abs() < 4.5 && near_ground && b.fade < 0 {
                            // ¡manotazo!
                            b.vx = pet.dir * rng.gen_range(1.5..2.4);
                            b.vy = -rng.gen_range(0.7..1.4);
                            b.bats -= 1;
                            pet.bat_t = 4;
                            if b.bats <= 0 {
                                b.fade = 40; // la pelota rueda y se pierde
                            }
                        }
                    }
                } else {
                    pet.set(Mode::Sit, 60);
                }
            }
            _ => {}
        }

        let expired = self.pet.t >= self.pet.dur;
        if expired && matches!(self.pet.mode, Mode::GoEat | Mode::PlayBall) {
            // la espera se alargó demasiado (cuenco/pelota imposibles): rendirse
            self.bowl = None;
            self.ball = None;
            self.pet.set(Mode::Sit, 60);
        } else if expired
            && !matches!(self.pet.mode, Mode::Watch | Mode::Stalk | Mode::Chase)
        {
            self.next_mode(&mut rng);
        }
    }

    fn next_mode(&mut self, rng: &mut impl Rng) {
        let pet = &mut self.pet;
        match pet.mode {
            Mode::Sleep => pet.set(Mode::Stretch, 18),
            Mode::Stretch => pet.set(Mode::Sit, rng.gen_range(30..80)),
            Mode::Pounce => pet.set(Mode::Sit, 60),
            _ => {
                let r: f32 = rng.gen();
                if r < 0.34 {
                    pet.dir = if rng.gen_bool(0.5) { 1.0 } else { -1.0 };
                    pet.set(Mode::Walk, rng.gen_range(50..200));
                } else if r < 0.58 {
                    pet.set(Mode::Sit, rng.gen_range(70..240));
                    if rng.gen_bool(0.3) {
                        pet.yawn_at = Some(rng.gen_range(10..50));
                    }
                } else if r < 0.70 {
                    pet.set(Mode::Groom, rng.gen_range(40..90));
                } else if r < 0.80 {
                    // se sienta de frente y te observa fijamente
                    pet.set(Mode::FaceYou, rng.gen_range(45..110));
                } else if r < 0.92 {
                    pet.set(Mode::Sleep, rng.gen_range(250..700));
                } else {
                    pet.set(Mode::Sit, rng.gen_range(50..120));
                    let hx = pet.x + if pet.dir > 0.0 { 22.0 } else { 0.0 };
                    self.parts.push(Particle {
                        x: hx,
                        y: 1.8,
                        vy: -0.04,
                        life: 22,
                        payload: Payload::Text("miau".into(), (180, 180, 195)),
                    });
                }
            }
        }
    }
}

// ---------------------------------------------------------------- demonio

fn run_daemon() {
    let tty = env::var("MICHI_TTY").expect("MICHI_TTY");
    let shell_pid: i32 = env::var("MICHI_SHELL_PID")
        .expect("MICHI_SHELL_PID")
        .parse()
        .expect("pid");

    let mut out = match OpenOptions::new().write(true).open(&tty) {
        Ok(f) => f,
        Err(_) => exit(1),
    };
    let fd = out.as_raw_fd();

    unsafe {
        libc::signal(libc::SIGTERM, sig_quit as *const () as usize);
        libc::signal(libc::SIGINT, sig_quit as *const () as usize);
        libc::signal(libc::SIGHUP, sig_quit as *const () as usize);
        libc::signal(libc::SIGUSR1, sig_usr1 as *const () as usize);
        libc::signal(libc::SIGTTOU, libc::SIG_IGN);
        libc::signal(libc::SIGTTIN, libc::SIG_IGN);
    }

    // si el demonio peta, al menos restaura la scroll region
    {
        let tty2 = tty.clone();
        std::panic::set_hook(Box::new(move |_| {
            if let Ok(mut f) = OpenOptions::new().write(true).open(&tty2) {
                let _ = f.write_all(b"\x1b7\x1b[r\x1b8");
            }
        }));
    }

    let shell_pgid = unsafe { libc::getpgid(shell_pid) };
    let sprites = art::load();
    let (mut w, mut h) = term_size(fd);
    let mut world = World::new(w);
    let mut screen = Screen::new(w);
    let mut paused = true; // hasta que el shell vuelva a foreground
    let mut hidden = false; // pausa manual (SIGUSR1)
    let mut since_full: u32 = 0;

    loop {
        if QUIT.load(Ordering::SeqCst) {
            break;
        }
        std::thread::sleep(Duration::from_millis(TICK_MS));
        if USR1.swap(false, Ordering::SeqCst) {
            hidden = !hidden;
            if hidden {
                clear_rows(&mut out, h - STRIP_H + 1, h);
            }
            paused = true;
        }
        // si el shell murió (terminal cerrada), nos vamos
        if !alive(shell_pid) {
            break;
        }

        // comandos del usuario (michi pet/feed/play/say)
        let cf = cmdfile(&tty);
        if let Ok(s) = fs::read_to_string(&cf) {
            let _ = fs::remove_file(&cf);
            for line in s.lines() {
                let line = line.trim();
                if !line.is_empty() {
                    world.command(line, w);
                }
            }
        }

        let (nw, nh) = term_size(fd);
        let resized = nw != w || nh != h;
        if resized {
            // borra la franja vieja: si la ventana creció, ahí queda un
            // "gato fantasma" pintado en lo que ahora es zona del shell
            let old_top = h.saturating_sub(STRIP_H) + 1;
            w = nw;
            h = nh;
            screen = Screen::new(w);
            let new_top = h.saturating_sub(STRIP_H) + 1;
            if !hidden && h >= MIN_ROWS {
                clear_rows(&mut out, old_top.min(new_top).max(1), h);
            }
        }

        world.update(w);

        if hidden || h < MIN_ROWS {
            continue;
        }
        // Dibujamos si estamos en el prompt (zle deja la tty en raw, pero el
        // foreground es el shell) o si corre un comando normal en modo cooked
        // (su output scrollea en la región y no toca la franja). Solo nos
        // escondemos con TUIs de verdad: foreground ajeno + tty en raw.
        let fg = unsafe { libc::tcgetpgrp(fd) };
        if fg != shell_pgid && !tty_is_cooked(fd) {
            paused = true;
            continue;
        }

        let mut full = false;
        if paused || resized {
            // re-asienta la región (vim y compañía la resetean al salir)
            let _ = out.write_all(format!("\x1b7\x1b[1;{}r\x1b8", h - STRIP_H).as_bytes());
            full = true;
            paused = false;
            since_full = 0;
        }
        since_full += 1;
        if since_full > 40 {
            full = true; // barrido periódico por si algo (ctrl-l…) borró la franja
            since_full = 0;
        }

        screen.compose(&world, &sprites);
        screen.flush(&mut out, full, h - STRIP_H + 1);
    }

    cleanup(&mut out, h);
    fs::remove_file(pidfile(&tty)).ok();
    fs::remove_file(cmdfile(&tty)).ok();
}

fn clear_rows(out: &mut impl Write, from: u16, to: u16) {
    let mut s = String::from("\x1b7");
    for r in from..=to {
        s.push_str(&format!("\x1b[{r};1H\x1b[0m\x1b[K"));
    }
    s.push_str("\x1b8");
    let _ = out.write_all(s.as_bytes());
    let _ = out.flush();
}

fn cleanup(out: &mut impl Write, h: u16) {
    let mut s = String::from("\x1b7\x1b[r");
    for r in h - STRIP_H + 1..=h {
        s.push_str(&format!("\x1b[{r};1H\x1b[0m\x1b[K"));
    }
    s.push_str("\x1b8");
    let _ = out.write_all(s.as_bytes());
    let _ = out.flush();
}
