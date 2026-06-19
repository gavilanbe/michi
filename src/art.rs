use std::collections::HashMap;

pub type Rgb = (u8, u8, u8);

pub fn palette(ch: char) -> Option<Rgb> {
    Some(match ch {
        'k' => (45, 34, 40),     // contorno
        'o' => (244, 158, 68),   // naranja base
        'O' => (206, 114, 36),   // raya tabby
        'D' => (158, 80, 28),    // pata lejana / sombra
        'c' => (255, 240, 218),  // crema
        'C' => (228, 202, 170),  // crema sombra
        'p' => (250, 160, 170),  // rosa
        'n' => (230, 106, 128),  // nariz
        'g' => (110, 218, 126),  // ojo
        'e' => (28, 34, 30),     // pupila
        'w' => (255, 255, 255),  // brillo
        'b' => (96, 156, 235),   // mariposa
        'B' => (52, 96, 180),    // mariposa oscura
        'm' => (250, 220, 90),   // detalle
        'x' => (104, 92, 120),   // cuerpo bicho-proceso
        'X' => (150, 136, 168),  // brillo bicho
        'r' => (236, 84, 84),    // peligro / antena / ojo rojo
        's' => (224, 226, 232),  // hueso (calavera)
        _ => return None,
    })
}

pub struct Sprite {
    pub w: usize,
    pub h: usize,
    px: Vec<Option<Rgb>>,
}

impl Sprite {
    pub fn at(&self, x: usize, y: usize) -> Option<Rgb> {
        self.px[y * self.w + x]
    }
}

pub fn load() -> HashMap<String, Sprite> {
    let src = include_str!("../assets/sprites.txt");
    let mut out = HashMap::new();
    let mut name: Option<String> = None;
    let mut rows: Vec<&str> = Vec::new();

    let commit = |name: &Option<String>, rows: &mut Vec<&str>, out: &mut HashMap<String, Sprite>| {
        if let Some(n) = name {
            let w = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
            let h = rows.len();
            let mut px = vec![None; w * h];
            for (y, row) in rows.iter().enumerate() {
                for (x, ch) in row.chars().enumerate() {
                    px[y * w + x] = palette(ch);
                }
            }
            out.insert(n.clone(), Sprite { w, h, px });
        }
        rows.clear();
    };

    for line in src.lines() {
        if let Some(n) = line.strip_prefix('@') {
            commit(&name, &mut rows, &mut out);
            name = Some(n.trim().to_string());
        } else if !line.starts_with('#') && !line.trim().is_empty() && name.is_some() {
            rows.push(line);
        }
    }
    commit(&name, &mut rows, &mut out);
    out
}
