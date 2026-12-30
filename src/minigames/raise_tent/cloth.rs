//! Tela y cuerda de verdad, para la carpa, la bandera y los tiros: puntos con su peso unidos por
//! hilos que no dan de sí. La malla se crea una vez y en cada fotograma solo se mueven sus
//! vértices.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;

use crate::geo::Geo;
use crate::textures::Tex;

/// Paso fijo de la simulación y cuántas veces se tensan los hilos en cada uno.
const STEP: f32 = 1.0 / 90.0;
const TIGHTEN: usize = 6;
/// Grosor de la tela: la cara de dentro y la de fuera no se pisan.
const THICK: f32 = 0.012;

/// Mueve los vértices de una malla viva.
fn rewrite(mesh: &mut Mesh, pos: impl Iterator<Item = Vec3>, nor: impl Iterator<Item = Vec3>) {
    if let Some(VertexAttributeValues::Float32x3(v)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) {
        v.iter_mut().zip(pos).for_each(|(a, p)| *a = p.to_array());
    }
    if let Some(VertexAttributeValues::Float32x3(v)) = mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL) {
        v.iter_mut().zip(nor).for_each(|(a, n)| *a = n.to_array());
    }
}

/// Malla que se queda también en memoria, para poder moverla.
fn alive(g: Geo) -> Mesh {
    let mut m = g.build();
    m.asset_usage = RenderAssetUsages::default();
    m
}

/// Tela en rejilla de `rows` filas por `cols` columnas. Con `wrap`, la última columna se cose
/// con la primera.
pub struct Cloth {
    pub cols: usize,
    pub rows: usize,
    wrap: bool,
    pub pos: Vec<Vec3>,
    old: Vec<Vec3>,
    /// La tela que se ve: la misma, con los picos limados.
    seen: Vec<Vec3>,
    nor: Vec<Vec3>,
    /// Puntos sujetos: no los mueve ni el peso ni el viento.
    pub pin: Vec<bool>,
    links: Vec<(u32, u32, f32)>,
    /// Puntos a dos pasos: no se acercan demasiado, y así los pliegues salen redondos.
    bends: Vec<(u32, u32, f32)>,
    /// De qué punto es cada vértice de la malla y a qué cara da.
    skin: Vec<(u32, f32)>,
    spare: f32,
}

impl Cloth {
    /// `at(fila, columna)` es la tela bien estirada: de ahí sale el largo de cada hilo.
    pub fn new(rows: usize, cols: usize, wrap: bool, at: impl Fn(usize, usize) -> Vec3) -> Self {
        let pos: Vec<Vec3> = (0..rows * cols).map(|k| at(k / cols, k % cols)).collect();
        let mut links = vec![];
        let mut tie = |a: usize, b: usize| links.push((a as u32, b as u32, pos[a].distance(pos[b])));
        for r in 0..rows {
            for c in 0..cols {
                let k = r * cols + c;
                let next = if c + 1 < cols { Some(k + 1) } else { wrap.then_some(r * cols) };
                if let Some(e) = next {
                    tie(k, e);
                }
                if r + 1 < rows {
                    tie(k, k + cols);
                    if let Some(e) = next {
                        tie(k, e + cols);
                        tie(e, k + cols);
                    }
                }
            }
        }
        let mut bends = vec![];
        for r in 0..rows {
            for c in 0..cols {
                let k = r * cols + c;
                let far = [(r + 2 < rows).then_some(k + 2 * cols), (wrap || c + 2 < cols).then_some(r * cols + (c + 2) % cols)];
                bends.extend(far.into_iter().flatten().map(|e| (k as u32, e as u32, pos[k].distance(pos[e]) * 0.82)));
            }
        }
        let n = pos.len();
        Self { cols, rows, wrap, old: pos.clone(), seen: pos.clone(), pos, nor: vec![Vec3::Y; n], pin: vec![false; n], links, bends, skin: vec![], spare: 0.0 }
    }

    pub fn at(&self, r: usize, c: usize) -> usize {
        r * self.cols + c % self.cols
    }

    /// Lleva un punto sujeto a su sitio.
    pub fn hold(&mut self, k: usize, p: Vec3) {
        self.pin[k] = true;
        self.pos[k] = p;
        self.old[k] = p;
    }

    /// Hacia dónde mira la tela en cada punto.
    fn face(&mut self) {
        for r in 0..self.rows {
            for c in 0..self.cols {
                let k = r * self.cols + c;
                let (l, e) = if self.wrap { ((c + self.cols - 1) % self.cols, (c + 1) % self.cols) } else { (c.saturating_sub(1), (c + 1).min(self.cols - 1)) };
                // En los bordes de arriba y abajo solo se lima a lo largo, para que no encojan.
                let side = (self.pos[r * self.cols + l] + self.pos[r * self.cols + e]) / 2.0;
                let mean = if r > 0 && r + 1 < self.rows { (side + (self.pos[k - self.cols] + self.pos[k + self.cols]) / 2.0) / 2.0 } else { side };
                self.seen[k] = if self.pin[k] { self.pos[k] } else { self.pos[k].lerp(mean, 0.55) };
            }
        }
        for r in 0..self.rows {
            for c in 0..self.cols {
                let (l, e) = if self.wrap { ((c + self.cols - 1) % self.cols, (c + 1) % self.cols) } else { (c.saturating_sub(1), (c + 1).min(self.cols - 1)) };
                let du = self.seen[r * self.cols + e] - self.seen[r * self.cols + l];
                let dv = self.seen[(r + 1).min(self.rows - 1) * self.cols + c] - self.seen[r.saturating_sub(1) * self.cols + c];
                self.nor[r * self.cols + c] = du.cross(dv).normalize_or(Vec3::Y);
            }
        }
    }

    /// Avanza `dt`. `push(punto, normal, k)` es la aceleración del aire y `floor` el suelo.
    pub fn step(&mut self, dt: f32, push: impl Fn(Vec3, Vec3, usize) -> Vec3, floor: impl Fn(Vec3, usize) -> f32) {
        self.spare = (self.spare + dt).min(STEP * 5.0);
        while self.spare >= STEP {
            self.spare -= STEP;
            self.face();
            for k in 0..self.pos.len() {
                if self.pin[k] {
                    continue;
                }
                let p = self.pos[k];
                let v = ((p - self.old[k]) * 0.985).clamp_length_max(0.22);
                self.old[k] = p;
                self.pos[k] = p + v + (Vec3::NEG_Y * 7.0 + push(p, self.nor[k], k)) * STEP * STEP;
            }
            for _ in 0..TIGHTEN {
                for &(a, b, rest) in &self.links {
                    let (a, b) = (a as usize, b as usize);
                    let d = self.pos[b] - self.pos[a];
                    let len = d.length();
                    // La tela tira, pero apenas empuja: por eso hace pliegues.
                    let give = if len > rest { 1.0 } else { 0.18 };
                    let (wa, wb) = (!self.pin[a] as u8 as f32, !self.pin[b] as u8 as f32);
                    if len < 1e-5 || wa + wb == 0.0 {
                        continue;
                    }
                    let fix = d * ((len - rest) / len * give / (wa + wb));
                    self.pos[a] += fix * wa;
                    self.pos[b] -= fix * wb;
                }
            }
            for &(a, b, least) in &self.bends {
                let (a, b) = (a as usize, b as usize);
                let d = self.pos[b] - self.pos[a];
                let len = d.length();
                let (wa, wb) = (!self.pin[a] as u8 as f32, !self.pin[b] as u8 as f32);
                if len >= least || len < 1e-5 || wa + wb == 0.0 {
                    continue;
                }
                let fix = d * ((len - least) / len * 0.3 / (wa + wb));
                self.pos[a] += fix * wa;
                self.pos[b] -= fix * wb;
            }
            for k in 0..self.pos.len() {
                let y = floor(self.pos[k], k);
                if self.pos[k].y < y && !self.pin[k] {
                    self.pos[k].y = y;
                    // En el suelo roza.
                    let slide = self.pos[k] - self.old[k];
                    self.old[k] += slide * Vec3::new(0.5, 1.0, 0.5);
                }
            }
        }
        self.face();
    }

    /// Construye la malla: `patches` son trozos de filas y columnas (con los dos extremos), cada
    /// uno de un color, para que las franjas queden nítidas.
    pub fn mesh(&mut self, patches: &[([usize; 2], [usize; 2], Color)]) -> Mesh {
        self.face();
        let mut g = Geo::new();
        let mut skin = vec![];
        g.tex(Tex::Cloth);
        for &([r0, r1], [c0, c1], color) in patches {
            for side in [1.0f32, -1.0] {
                // Por dentro, las columnas van al revés y la cara mira al otro lado.
                let col = |i: usize| if side > 0.0 { c1 - i } else { c0 + i };
                let k = |i: usize, j: usize| self.at(r0 + j, col(i));
                let tone = if side > 0.0 { color } else { crate::geo::darken(color, 0.1) };
                g.grid(c1 - c0, r1 - r0, |i, j| Some((self.seen[k(i, j)] + self.nor[k(i, j)] * side * THICK, self.nor[k(i, j)] * side, tone)));
                for j in 0..=r1 - r0 {
                    for i in 0..=c1 - c0 {
                        let at = k(i, j) as u32;
                        skin.push((at, side));
                    }
                }
            }
        }
        self.skin = skin;
        alive(g)
    }

    pub fn write(&self, mesh: &mut Mesh) {
        rewrite(
            mesh,
            self.skin.iter().map(|(k, s)| self.seen[*k as usize] + self.nor[*k as usize] * *s * THICK),
            self.skin.iter().map(|(k, s)| self.nor[*k as usize] * *s),
        );
    }
}

/// Tramos y caras de una cuerda.
const BEADS: usize = 44;
const SIDES: usize = 6;

/// Cuerda retorcida que pasa por los puntos que se le digan.
pub struct Cord {
    r: f32,
}

impl Cord {
    pub fn new(r: f32) -> Self {
        Self { r }
    }

    fn ring(&self, line: &[Vec3], j: usize) -> (Vec3, Vec3, Vec3) {
        let ahead = (line[(j + 1).min(line.len() - 1)] - line[j.saturating_sub(1)]).normalize_or(Vec3::Y);
        let side = ahead.cross(if ahead.z.abs() > 0.9 { Vec3::X } else { Vec3::Z }).normalize_or(Vec3::X);
        (line[j], side, ahead.cross(side))
    }

    fn skin<'a>(&'a self, line: &'a [Vec3]) -> impl Iterator<Item = (Vec3, Vec3)> + 'a {
        (0..=BEADS).flat_map(move |j| {
            let (p, a, b) = self.ring(line, j);
            (0..=SIDES).map(move |i| {
                let (s, c) = (i as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
                let n = a * c + b * s;
                (p + n * self.r, n)
            })
        })
    }

    pub fn mesh(&self, line: &[Vec3], c: Color) -> Mesh {
        let line = spread(line);
        let skin: Vec<(Vec3, Vec3)> = self.skin(&line).collect();
        let mut g = Geo::new();
        g.tex(Tex::Cloth).grid(SIDES, BEADS, |i, j| {
            let (p, n) = skin[j * (SIDES + 1) + i];
            // Hebras alternas, que se enroscan.
            Some((p, n, if (i + j) % 3 == 0 { crate::geo::darken(c, 0.3) } else { c }))
        });
        alive(g)
    }

    pub fn write(&self, mesh: &mut Mesh, line: &[Vec3]) {
        let line = spread(line);
        let skin: Vec<(Vec3, Vec3)> = self.skin(&line).collect();
        rewrite(mesh, skin.iter().map(|s| s.0), skin.iter().map(|s| s.1));
    }
}

/// Reparte `BEADS + 1` puntos iguales a lo largo de una línea quebrada.
fn spread(line: &[Vec3]) -> Vec<Vec3> {
    let mut far = vec![0.0f32];
    for w in line.windows(2) {
        far.push(far[far.len() - 1] + w[0].distance(w[1]).max(1e-4));
    }
    let all = far[far.len() - 1];
    let mut k = 0;
    (0..=BEADS)
        .map(|j| {
            let d = all * j as f32 / BEADS as f32;
            while k + 2 < far.len() && far[k + 1] < d {
                k += 1;
            }
            line[k].lerp(line[k + 1], ((d - far[k]) / (far[k + 1] - far[k])).clamp(0.0, 1.0))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet() -> Cloth {
        let mut c = Cloth::new(8, 10, false, |r, c| Vec3::new(c as f32 * 0.1, 2.0 - r as f32 * 0.1, 0.0));
        c.pin[0] = true;
        c.pin[9] = true;
        c
    }

    #[test]
    fn cloth_hangs_flaps_and_never_tears() {
        let mut c = sheet();
        let mesh = c.mesh(&[([0, 7], [0, 4], Color::WHITE), ([0, 7], [4, 9], Color::BLACK)]);
        assert_eq!(mesh.count_vertices(), c.skin.len());
        let mut flown = 0.0f32;
        for k in 0..600 {
            let gale = if k > 300 { 30.0 } else { 0.0 };
            c.step(1.0 / 60.0, |_, n, i| n * gale * (0.6 + 0.4 * (k as f32 * 0.4 + i as f32).sin()), |_, _| 0.0);
            assert!(c.pos.iter().chain(&c.nor).all(|p| p.is_finite()));
            let worst = c.links.iter().map(|(a, b, r)| c.pos[*a as usize].distance(c.pos[*b as usize]) / r).fold(0.0, f32::max);
            assert!(worst < 1.6, "{k}: {worst}");
            if k > 300 {
                flown = c.pos.iter().fold(flown, |m, p| m.max(p.z.abs()));
            }
            if k == 290 {
                assert!(c.pos[c.at(7, 5)].y < 1.4, "cuelga");
            }
        }
        assert!(flown > 0.3, "con el viento, vuela: {flown}");
        // Un tirón de dos segundos tampoco la rompe.
        c.step(2.0, |_, _, _| Vec3::ZERO, |_, _| 0.0);
        assert!(c.pos.iter().all(|p| p.is_finite()));
    }

    #[test]
    fn both_faces_of_the_cloth_look_outwards() {
        let mut c = sheet();
        let g = c.mesh(&[([0, 7], [0, 9], Color::WHITE)]);
        let read = |a| g.attribute(a).and_then(|v| v.as_float3()).unwrap().iter().map(|p| Vec3::from(*p)).collect::<Vec<_>>();
        let (pos, nor) = (read(Mesh::ATTRIBUTE_POSITION), read(Mesh::ATTRIBUTE_NORMAL));
        let idx: Vec<usize> = g.indices().unwrap().iter().collect();
        for t in idx.chunks(3) {
            let n = (pos[t[1]] - pos[t[0]]).cross(pos[t[2]] - pos[t[0]]);
            assert!(n.dot(nor[t[0]]) > 0.0);
        }
    }

    #[test]
    fn a_rope_goes_through_its_points() {
        let line = [Vec3::Y * 5.0, Vec3::X * 2.0, Vec3::new(4.0, 0.0, 1.0)];
        let s = spread(&line);
        assert!(s.len() == BEADS + 1 && s[0] == line[0] && s[BEADS].distance(line[2]) < 1e-4);
        let gap = s[0].distance(s[1]);
        assert!(s.windows(2).all(|w| w[0].distance(w[1]) < gap * 1.02));
        assert_eq!(Cord::new(0.04).mesh(&line, Color::WHITE).count_vertices(), (BEADS + 1) * (SIDES + 1));
    }
}
