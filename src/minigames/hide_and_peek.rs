//! ¡Escondite explosivo!: un buscador, muchos escondidos y un escondite de cristal.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::vote::Vote;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::{Choice, Pad};
use crate::props;
use crate::textures::Tex;

const HIDE: f32 = 10.0;
const REVEAL: f32 = 2.6;
/// Lo que tiene el buscador para decidirse y lo que dura cada registro.
const THINK: f32 = 7.0;
const LOOK: f32 = 0.75;
const OPEN: f32 = 1.35;
/// El escondite 0 es el visible.
const VISIBLE: usize = 0;
const NAMES: [&str; 10] = ["Visible", "Caja", "Arbusto", "Barril", "Caseta", "Tienda", "Baúl", "Tiesto", "Paja", "Cofre"];
const INK: [&str; 10] = ["#7fc4e8", "#c98a3c", "#3fae55", "#f5464f", "#2f9bff", "#ff8a2e", "#9a5cf0", "#d0693c", "#e0b020", "#25a2a0"];

/// Las reglas del registro, sin escena.
#[derive(Clone, Debug)]
struct Hunt {
    /// Escondite de cada escondido.
    at: Vec<usize>,
    opened: Vec<bool>,
    found: Vec<bool>,
    tries: usize,
}

impl Hunt {
    /// `H + 2` opacos y uno visible.
    fn spots(hiders: usize) -> usize {
        hiders + 3
    }

    fn tries(hiders: usize) -> usize {
        hiders + 1
    }

    fn new(at: Vec<usize>) -> Self {
        let h = at.len();
        Self { opened: vec![false; Self::spots(h)], found: vec![false; h], tries: Self::tries(h), at }
    }

    /// Se enciende la luz del visible. Si está vacío, se descarta gratis; si no, hay que
    /// gastar un intento en abrirlo.
    fn reveal(&mut self) -> bool {
        let free = !self.at.contains(&VISIBLE);
        self.opened[VISIBLE] = free;
        free
    }

    /// Con alguien en el visible, el primer intento va ahí por obligación.
    fn legal(&self, k: usize) -> bool {
        k < self.opened.len() && !self.opened[k] && self.tries > 0 && (k == VISIBLE || self.opened[VISIBLE])
    }

    /// Gasta un intento. Devuelve a todos los que había dentro.
    fn open(&mut self, k: usize) -> Option<Vec<usize>> {
        if !self.legal(k) {
            return None;
        }
        self.tries -= 1;
        self.opened[k] = true;
        let got: Vec<usize> = (0..self.at.len()).filter(|i| self.at[*i] == k).collect();
        got.iter().for_each(|i| self.found[*i] = true);
        Some(got)
    }

    /// `Some(true)` si el buscador los pilla a todos; `Some(false)` si se queda sin intentos.
    fn result(&self) -> Option<bool> {
        if self.found.iter().all(|f| *f) {
            Some(true)
        } else {
            (self.tries == 0).then_some(false)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Hide,
    Reveal,
    Seek,
    /// Va hacia el escondite y luego lo abre.
    Open(usize),
    Over(bool),
}

#[derive(Resource)]
struct Garden {
    solo: usize,
    hiders: Vec<usize>,
    vote: Vote,
    hunt: Option<Hunt>,
    stage: Stage,
    clock: f32,
    wait: f32,
    opened: bool,
    /// Tapas o cuerpos de cada escondite: es lo que salta al abrirlo.
    lids: Vec<Entity>,
}

/// Sitio del escondite `k` de `n`: el visible en el centro delante y el resto en arco.
fn spot(k: usize, n: usize) -> Vec3 {
    if k == VISIBLE {
        return Vec3::new(0.0, 0.0, 0.5);
    }
    let m = n - 1;
    let back = m.div_ceil(2);
    let (i, len, z, gap) = if k <= back { (k - 1, back, -4.1, 2.75) } else { (k - 1 - back, m - back, -0.4, 3.1) };
    if z < -1.0 {
        return Vec3::new((i as f32 - (len as f32 - 1.0) / 2.0) * gap, 0.0, z);
    }
    // La fila de delante deja libre el centro.
    let left = len.div_ceil(2);
    let (side, j) = if i < left { (-1.0, i) } else { (1.0, i - left) };
    Vec3::new(side * (3.0 + j as f32 * 2.5), 0.0, z + 0.7 * j as f32)
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::HideAndPeek, setup, play);
}

/// Los nueve escondites opacos. El origen es el suelo y caben personas dentro.
fn hideout(k: usize) -> Geo {
    let mut g = Geo::new();
    match k {
        1 => {
            g.append(&crate_box(1.7, Some(hex(0xe0a050))), Transform::IDENTITY);
        }
        2 => {
            for j in 0..17usize {
                let a = j as f32 * 2.4;
                let r = 0.62 * dice(j).sqrt();
                g.tex(Tex::Leaf).ellipsoid(Vec3::new(a.cos() * r, 0.45 + 1.0 * dice(j + 9), a.sin() * r), Vec3::splat(0.5), mix(hex(0x3f9c4a), hex(0x74c95a), dice(j + 20)));
            }
            for j in 0..9usize {
                let a = j as f32 * 0.7;
                g.tex(Tex::Plain).ball(Vec3::new(a.cos() * 0.98, 0.5 + 0.9 * dice(j), a.sin() * 0.98), 0.09, hex(0xff6f8e));
            }
        }
        3 => {
            g.append(&props::barrel(hex(0xf5464f)), xyz(0.0, 0.0, 0.0).with_scale(Vec3::splat(1.45)));
        }
        4 => {
            // Caseta de perro.
            g.tex(Tex::Wood).rounded_box(Vec3::Y * 0.65, Vec3::new(0.82, 0.65, 0.75), 0.05, hex(0x5fb4ee));
            g.prism(&[Vec2::new(-0.82, 0.0), Vec2::new(0.82, 0.0), Vec2::new(0.0, 0.8)], 1.46, xyz(0.0, 1.28, 0.0), hex(0x5fb4ee));
            for s in [-1.0f32, 1.0] {
                g.tex(Tex::Tiles).block_q(Vec3::new(s * 0.48, 1.74, 0.0), Quat::from_rotation_z(-s * 0.77), Vec3::new(0.72, 0.06, 0.92), hex(0xe2574c));
            }
            g.tex(Tex::Plain).cylinder_z(Vec3::new(0.0, 0.66, 0.77), 0.4, 0.02, hex(0x3a2a34)).block(Vec3::new(0.0, 0.33, 0.77), Vec3::new(0.4, 0.33, 0.02), hex(0x3a2a34));
            g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 1.22, 0.78), Vec3::new(0.36, 0.1, 0.03), 0.03, CREAM);
        }
        5 => {
            // Tienda india de rayas.
            for j in 0..10 {
                let (a, b) = (j as f32 * 0.2 * PI5, (j + 1) as f32 * 0.2 * PI5);
                let c = if j % 2 == 0 { hex(0xff9a3c) } else { CREAM };
                g.tex(Tex::Cloth).surface(3, 6, false, |u, v| {
                    let q = a + (b - a) * (1.0 - u);
                    let r = 1.08 * (1.0 - v) + 0.08;
                    Vec3::new(q.sin() * r, 2.1 * v, q.cos() * r)
                }, |_, _| c);
            }
            g.tex(Tex::Wood);
            for j in 0..4 {
                let a = j as f32 * 1.57 + 0.4;
                g.capsule(Vec3::new(a.cos() * 0.1, 2.0, a.sin() * 0.1), Vec3::new(-a.cos() * 0.25, 2.5, -a.sin() * 0.25), 0.035, 0.03, OAK);
            }
            g.tex(Tex::Plain).prism(&[Vec2::new(-0.34, 0.0), Vec2::new(0.34, 0.0), Vec2::new(0.0, 1.2)], 0.03, Transform::from_xyz(0.0, 0.0, 1.0).with_rotation(Quat::from_rotation_x(-0.42)), hex(0x6a3a2a));
        }
        6 => {
            g.tex(Tex::Wood).rounded_box(Vec3::Y * 0.55, Vec3::new(1.0, 0.55, 0.62), 0.07, hex(0x8a5ac0));
            g.append(&{ let mut c = Geo::new(); c.tex(Tex::Wood).capsule(Vec3::new(-0.42, 0.0, 0.0), Vec3::new(0.42, 0.0, 0.0), 0.62, 0.62, hex(0x9a6ad0)); c }, xyz(0.0, 1.06, 0.0));
            for x in [-0.62f32, 0.62] {
                g.tex(Tex::Metal).block(Vec3::new(x, 0.55, 0.63), Vec3::new(0.08, 0.55, 0.03), GOLD);
            }
            g.rounded_box(Vec3::new(0.0, 1.0, 0.66), Vec3::new(0.16, 0.18, 0.05), 0.04, GOLD);
        }
        7 => {
            g.tex(Tex::Masonry).lathe(Vec3::ZERO, &[(0.0, 0.0), (0.6, 0.0), (0.9, 1.0), (1.0, 1.02), (1.0, 1.2), (0.85, 1.2), (0.8, 1.0), (0.0, 1.0)], 30, hex(0xd0693c));
            for j in 0..11usize {
                let a = j as f32 * 2.4;
                let r = 0.6 * dice(j + 3).sqrt();
                g.append(&props::flowers(PLAYER_COLORS[j % 8], j as f32), put(a.cos() * r, 1.0, a.sin() * r, a, 0.9));
            }
            g.tex(Tex::Leaf).ellipsoid(Vec3::Y * 1.12, Vec3::new(0.8, 0.35, 0.8), hex(0x4fae4c));
        }
        8 => {
            g.append(&hay(), xyz(0.0, 0.0, 0.0).with_scale(Vec3::splat(1.5)));
        }
        _ => {
            g.append(&props::chest(), xyz(0.0, 0.0, 0.0).with_scale(Vec3::splat(1.6)));
        }
    }
    g
}

/// Diez gajos de 0,2·π dan la vuelta entera.
const PI5: f32 = std::f32::consts::PI;

/// Caja de cristal: el armazón, y las paredes aparte porque son transparentes.
fn glass_box(kit: &mut Kit, at: Vec3) -> Entity {
    let mut g = Geo::new();
    let (w, h, d) = (1.25, 2.1, 0.85);
    g.tex(Tex::Metal);
    for x in [-w, w] {
        for z in [-d, d] {
            g.capsule(Vec3::new(x, 0.05, z), Vec3::new(x, h, z), 0.05, 0.05, GOLD);
        }
        for y in [0.05, h] {
            g.capsule(Vec3::new(x, y, -d), Vec3::new(x, y, d), 0.05, 0.05, GOLD);
        }
    }
    for z in [-d, d] {
        for y in [0.05, h] {
            g.capsule(Vec3::new(-w, y, z), Vec3::new(w, y, z), 0.05, 0.05, GOLD);
        }
    }
    g.tex(Tex::Wood).rounded_box(Vec3::Y * 0.03, Vec3::new(w + 0.1, 0.05, d + 0.1), 0.02, CREAM);
    let frame = kit.toy(g, Transform::from_translation(at));
    let clear = kit.materials.add(StandardMaterial { base_color: Color::srgba(0.72, 0.92, 1.0, 0.22), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.75, reflectance: 0.2, ..default() });
    let mut p = Geo::new();
    p.block(Vec3::Y * h / 2.0, Vec3::new(w, h / 2.0, d), Color::WHITE);
    let panes = kit.geo(p, &clear, Transform::IDENTITY);
    kit.commands.entity(panes).insert(NotShadowCaster);
    kit.adopt(frame, &[panes]);
    frame
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut g = Geo::new();
    meadow(&mut g, Tex::Grass, -0.02, 13.0, 70.0, hex(0x86cf62));
    // Camino de losas y parterres.
    for k in 0..13usize {
        g.tex(Tex::Rock).ellipsoid_res(Vec3::new(0.5 * (k as f32 * 1.7).sin(), 0.0, 7.0 - k as f32 * 1.5), Vec3::new(0.75, 0.04, 0.5), mix(hex(0xe6dcc8), hex(0xcfc2aa), dice(k)), 16, 6);
    }
    // La mansión.
    g.tex(Tex::Masonry).block(Vec3::new(0.0, 3.2, -14.5), Vec3::new(9.0, 3.4, 2.0), hex(0xfff0d6));
    g.tex(Tex::Tiles).prism(&[Vec2::new(-9.8, 0.0), Vec2::new(9.8, 0.0), Vec2::new(7.0, 3.0), Vec2::new(-7.0, 3.0)], 5.2, xyz(0.0, 6.5, -14.5), hex(0xe2705a));
    for x in [-6.6f32, -3.9, 3.9, 6.6] {
        for y in [1.9, 4.9] {
            g.tex(Tex::Plain).rounded_box(Vec3::new(x, y, -12.45), Vec3::new(0.72, 0.95, 0.06), 0.05, Color::WHITE);
            g.tex(Tex::Plain).rounded_box(Vec3::new(x, y, -12.4), Vec3::new(0.56, 0.78, 0.06), 0.03, hex(0x8fd0f0));
            for s in [-1.0f32, 1.0] {
                g.tex(Tex::Wood).block(Vec3::new(x + s * 0.98, y, -12.42), Vec3::new(0.24, 0.92, 0.05), hex(0x4fa8a0));
            }
        }
    }
    for x in [-1.9f32, 1.9] {
        g.append(&column(4.4, 0.32, Color::WHITE), xyz(x, 0.0, -11.6));
    }
    g.tex(Tex::Masonry).prism(&[Vec2::new(-2.7, 0.0), Vec2::new(2.7, 0.0), Vec2::new(0.0, 1.5)], 1.4, xyz(0.0, 4.5, -11.8), Color::WHITE);
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 1.5, -12.42), Vec3::new(1.0, 1.5, 0.08), 0.06, hex(0x9a5a3a));
    for s in [-1.0f32, 1.0] {
        fence(&mut g, Vec3::new(s * 9.6, 0.0, -9.5), Vec3::new(s * 9.6, 0.0, 6.0), 1.1, Color::WHITE);
        fence(&mut g, Vec3::new(s * 9.6, 0.0, -9.5), Vec3::new(s * 2.4, 0.0, -9.5), 1.1, Color::WHITE);
        for k in 0..9usize {
            g.append(&props::flowers(PLAYER_COLORS[(k + 3) % 8], k as f32), put(s * (8.8 - 0.4 * dice(k)), 0.0, -8.6 + k as f32 * 1.6, 0.0, 1.5));
            g.append(&props::bush(hex(0x4fae4c), k as f32), put(s * (3.0 + k as f32 * 0.8), 0.0, -10.2, k as f32, 0.9));
        }
    }
    for k in 0..12usize {
        let s = if k % 2 == 0 { -1.0f32 } else { 1.0 };
        g.append(&props::tree(mix(hex(0x4fae4c), hex(0x9ad454), dice(k)), k as f32), put(s * (12.0 + 6.0 * dice(k + 5)), 0.0, 3.0 - 16.0 * dice(k + 11), k as f32, 1.5 + 0.7 * dice(k)));
    }
    // Una fuente pequeña a un lado.
    g.tex(Tex::Masonry).lathe(Vec3::new(-7.4, 0.0, -7.2), &[(1.3, 0.0), (1.3, 0.5), (1.1, 0.5), (1.1, 0.25), (0.0, 0.25)], 30, hex(0xf3ead8));
    g.tex(Tex::Plain).disc(Vec3::new(-7.4, 0.38, -7.2), 1.1, hex(0x6fd3f2));
    g.append(&column(1.3, 0.18, hex(0xf3ead8)), xyz(-7.4, 0.2, -7.2));
    let mut kids = vec![kit.toy(g, Transform::IDENTITY)];
    kids.extend(crate::sky::spawn(kit, hex(0xdff3ff), hex(0x4fb0f5)));
    kids
}

/// Todos los escondites con su letrero. Devuelve la pieza que se mueve de cada uno.
fn hideouts(kit: &mut Kit, n: usize, names: bool, kids: &mut Vec<Entity>) -> Vec<Entity> {
    (0..n)
        .map(|k| {
            let at = spot(k, n);
            let e = if k == VISIBLE { glass_box(kit, at) } else { kit.toy(hideout(k), Transform::from_translation(at)) };
            kids.push(e);
            if names {
                let text = if k == VISIBLE { "Escondite Visible" } else { NAMES[k] };
                let c = Srgba::hex(INK[k]).map_or(PINK, Color::Srgba);
                let t = crate::ui::world::tag(&mut kit.commands, crate::ui::world::WorldLabel::point(at + Vec3::Y * 2.65), text, 22.0, darken(c, 0.2), Color::WHITE);
                kit.commands.entity(t).insert(DespawnOnExit(Screen::Minigame));
            }
            e
        })
        .collect()
}

fn setup(mut kit: Kit, session: Res<Session>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let solo = run.solo();
    let hiders: Vec<usize> = (0..n).filter(|i| *i != solo).collect();
    let spots = Hunt::spots(hiders.len());
    let mut kids = scenery(&mut kit);
    let lids = hideouts(&mut kit, spots, true, &mut kids);
    for (k, x) in row(hiders.len(), 1.25).into_iter().enumerate() {
        let e = player(&mut kit, &session, hiders[k], put(x, 0.0, 4.6, 0.0, 0.9), Anim::Idle);
        name_over(&mut kit, e, hiders[k], &session, 2.2);
        kids.push(e);
    }
    let e = player(&mut kit, &session, solo, put(-7.4, 0.0, 4.0, 2.4, 0.95), Anim::Sad);
    name_over(&mut kit, e, solo, &session, 2.3);
    kids.push(e);
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 7.6, 13.4), Vec3::new(0.0, 0.9, -0.9), 0.62);
    kit.commands.insert_resource(Garden { solo, vote: Vote::new(n, HIDE, false), hiders, hunt: None, stage: Stage::Hide, clock: 0.0, wait: 1.2, opened: false, lids });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Garden>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level, solo) = (table.n(), table.t(), table.dt(), table.level(), s.solo);
    let h = s.hiders.len();
    let spots = Hunt::spots(h);
    s.clock += dt;
    let options = |able: &dyn Fn(usize) -> bool| (0..spots).map(|k| Choice::new(NAMES[k], INK[k]).off(!able(k))).collect::<Vec<_>>();
    let seeker = table.session.name(solo).to_string();
    let mut pad_done = false;
    match s.stage {
        Stage::Hide => {
            let able: Vec<bool> = (0..n).map(|i| i != solo).collect();
            let already = s.vote.picked.clone();
            let closed = s.vote.run(&mut table, &mut kit, &options(&|_| true), &able, "¿Dónde te escondes?", |_| {
                // De vez en cuando alguien se sacrifica en el visible, y a veces dos comparten.
                if rand::random::<f32>() < by_level(level, [0.12, 0.17, 0.22]) {
                    return VISIBLE as u8;
                }
                let free: Vec<u8> = (1..spots as u8).filter(|k| !already.contains(&Some(*k))).collect();
                if free.is_empty() || rand::random::<f32>() < by_level(level, [0.5, 0.35, 0.2]) { rand::random_range(1..spots as u8) } else { free[rand::random_range(0..free.len())] }
            });
            table.score(solo, "Contando…");
            table.pad(solo, "¡No mires! Se están escondiendo…", false, Pad::Secret { options: options(&|_| true), picked: None });
            pad_done = true;
            if closed {
                let at = s.hiders.iter().map(|i| s.vote.picked[*i].map_or(1, |k| k as usize)).collect();
                let mut hunt = Hunt::new(at);
                let free = hunt.reveal();
                // Humareda y todo el mundo a su sitio.
                for x in row(h, 1.25) {
                    smoke(&mut kit, Vec3::new(x, 0.8, 4.6), Color::WHITE, 0.9);
                }
                sfx(&mut kit.commands, Sfx::Puff);
                let c = spot(VISIBLE, spots) + Vec3::Y * 3.4;
                pop_text(&mut kit, c, if free { "¡Nadie aquí! Descartado gratis" } else { "¡Alguien se sacrifica!" }, 38.0, if free { MINT } else { PINK }, 2.4);
                s.hunt = Some(hunt);
                s.stage = Stage::Reveal;
                s.clock = 0.0;
            }
        }
        Stage::Reveal if s.clock > REVEAL => {
            s.stage = Stage::Seek;
            s.clock = 0.0;
        }
        Stage::Seek => {
            let hunt = s.hunt.as_ref().expect("ya se han escondido");
            let legal: Vec<usize> = (0..spots).filter(|k| hunt.legal(*k)).collect();
            let random = || legal[rand::random_range(0..legal.len())];
            let choice = if table.bot(solo) {
                (s.clock > s.wait).then(|| {
                    // Los buenos se fijan en qué arbusto se mueve.
                    let warm: Vec<usize> = legal.iter().copied().filter(|k| hunt.at.contains(k)).collect();
                    if !warm.is_empty() && rand::random::<f32>() < by_level(level, [0.05, 0.2, 0.35]) { warm[rand::random_range(0..warm.len())] } else { random() }
                })
            } else {
                table.picked().into_iter().find(|(i, k)| *i == solo && legal.contains(&(*k as usize))).map(|p| p.1 as usize).or_else(|| (s.clock > THINK).then(random))
            };
            if let Some(k) = choice.filter(|_| s.clock > 0.25) {
                s.stage = Stage::Open(k);
                s.clock = 0.0;
                s.opened = false;
                sfx(&mut kit.commands, Sfx::Tick);
            }
        }
        Stage::Open(k) => {
            if s.clock > LOOK && !s.opened {
                s.opened = true;
                let hunt = s.hunt.as_mut().expect("ya se han escondido");
                let got = hunt.open(k).unwrap_or_default();
                let at = spot(k, spots);
                smoke(&mut kit, at + Vec3::Y * 0.8, hex(0xfff0d0), 1.0);
                if got.is_empty() {
                    sfx(&mut kit.commands, Sfx::Bad);
                    pop_text(&mut kit, at + Vec3::Y * 3.0, "¡Vacío!", 44.0, GREY, 1.2);
                } else {
                    sfx(&mut kit.commands, Sfx::Fanfare);
                    hooray(&mut kit, at + Vec3::Y * 1.6);
                    let text = if got.len() > 1 { format!("¡{} de golpe!", got.len()) } else { "¡Pillado!".into() };
                    pop_text(&mut kit, at + Vec3::Y * 3.0, &text, 48.0, PINK, 1.2);
                    for i in got {
                        jolt(&mut kit, s.hiders[i]);
                    }
                }
            }
            if s.clock > LOOK + OPEN {
                s.clock = 0.0;
                s.wait = 0.7 + 0.7 * rand::random::<f32>();
                let won = s.hunt.as_ref().and_then(Hunt::result);
                s.stage = won.map_or(Stage::Seek, Stage::Over);
                if let Some(won) = won {
                    sfx(&mut kit.commands, if won { Sfx::Fanfare } else { Sfx::Good });
                    hooray(&mut kit, Vec3::new(0.0, 2.6, 2.0));
                }
            }
        }
        Stage::Over(won) if s.clock > 2.6 => {
            let hunt = s.hunt.as_ref().expect("ya se han escondido");
            let found = hunt.found.iter().filter(|f| **f).count();
            table.record(solo, found as f32);
            let detail = |i: usize| {
                let k = s.hiders.iter().position(|x| *x == i).unwrap_or(0);
                if hunt.found[k] { "Descubierto".to_string() } else { format!("{}: ¡ni rastro!", NAMES[hunt.at[k]]) }
            };
            let out = versus(n, solo, won, format!("Pilló a {found} de {h}"), detail);
            table.run.finish(out);
            return;
        }
        _ => {}
    }

    // Tapas: se abren de un brinco y se quedan volcadas.
    if let Stage::Open(k) = s.stage {
        let at = spot(k, spots);
        if let Ok(mut l) = tf.get_mut(s.lids[k]) {
            let q = (s.clock - LOOK) / 0.6;
            if q < 0.0 {
                l.rotation = Quat::from_rotation_z(0.05 * (s.clock * 40.0).sin());
            } else if k != VISIBLE {
                let q = q.min(1.0);
                l.translation = at + Vec3::new(1.15 * q, 2.4 * 4.0 * q * (1.0 - q), -0.9 * q);
                l.rotation = Quat::from_rotation_z(-1.9 * q);
                l.scale = Vec3::splat(1.0 - 0.35 * q);
            }
        }
    }
    // Al acabar, quien no ha aparecido sale a saludar.
    let over = matches!(s.stage, Stage::Over(_));
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        if i == solo {
            let (goal, rest) = match s.stage {
                Stage::Hide => (Vec3::new(-7.4, 0.0, 4.0), Anim::Sad),
                Stage::Open(k) => (spot(k, spots) + Vec3::Z * 1.7, if s.clock > LOOK { Anim::Present } else { Anim::Think }),
                Stage::Over(won) => (Vec3::new(0.0, 0.0, 3.4), if won { Anim::Party } else { Anim::Sad }),
                _ => (Vec3::new(-1.8, 0.0, 3.4), Anim::Think),
            };
            if s.stage != Stage::Hide {
                // Que llegue siempre antes de abrir, por lejos que esté.
                super::rocket_pick::walk(&mut p, &mut anim, goal, dt * 2.4, rest);
            } else {
                anim.play(rest);
            }
            continue;
        }
        let k = s.hiders.iter().position(|x| *x == i).unwrap_or(0);
        let Some(hunt) = &s.hunt else {
            anim.play(if s.vote.picked[i].is_some() { Anim::Cheer } else { Anim::Think });
            continue;
        };
        let place = hunt.at[k];
        let mates: Vec<usize> = (0..h).filter(|j| hunt.at[*j] == place).collect();
        let x = row(mates.len(), 0.55)[mates.iter().position(|j| *j == k).unwrap_or(0)];
        let home = spot(place, spots) + Vec3::X * x;
        if hunt.found[k] {
            anim.play(Anim::Shock);
            if s.stage != Stage::Open(place) {
                anim.play(Anim::Sad);
            }
            *p = put(home.x, 0.0, home.z, 0.0, 0.85);
        } else if place == VISIBLE {
            *p = put(home.x, 0.05, home.z, 0.0, 0.85);
            anim.play(Anim::Wave);
        } else if over {
            *p = put(home.x, 0.0, home.z + 1.35, 0.0, 0.85);
            anim.play(Anim::Party);
        } else {
            // Muy lejos: ni su nombre puede delatarlo.
            p.translation.y = -60.0;
        }
    }

    let tries = s.hunt.as_ref().map_or(Hunt::tries(h), |x| x.tries);
    if s.stage != Stage::Hide {
        table.clock(match s.stage {
            Stage::Over(true) => "¡Todos descubiertos!".into(),
            Stage::Over(false) => "¡Ganan los escondidos!".into(),
            _ => format!("Intentos: {tries}"),
        });
    }
    if pad_done || t <= 0.0 {
        return;
    }
    let Some(hunt) = &s.hunt else { return };
    let forced = !hunt.opened[VISIBLE];
    let mine = s.stage == Stage::Seek;
    let text = if !mine {
        "¡A ver qué hay…!".to_string()
    } else if forced {
        "Hay alguien en el visible: ¡tienes que gastar ahí un intento!".into()
    } else {
        format!("¿Dónde miras? Te quedan {tries}")
    };
    table.score(solo, format!("{tries} intentos"));
    table.pad(solo, text, mine, Pad::Secret { options: options(&|k| hunt.legal(k)), picked: if let Stage::Open(k) = s.stage { Some(k as u8) } else { None } });
    for (k, i) in s.hiders.iter().enumerate() {
        let found = hunt.found[k];
        table.score(*i, if found { "Pillado" } else { "Escondido" });
        let text = if found { "¡Te han pillado!".to_string() } else { format!("Estás en: {}. ¡Chis! {seeker} te busca…", NAMES[hunt.at[k]]) };
        table.pad(*i, text, false, Pad::Secret { options: options(&|_| false), picked: Some(hunt.at[k] as u8) });
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    hideouts(kit, 6, false, kids);
    kids.push(kit.avatar_playing(&dressed(1, 5), put(0.0, 0.05, 0.5, 0.0, 0.85), Anim::Wave, 0.3));
    kids.push(kit.avatar_playing(&dressed(0, 0), put(2.0, 0.0, 3.0, 3.6, 1.0), Anim::Think, 0.0));
    (Vec3::new(0.8, 4.0, 9.4), Vec3::new(0.0, 1.0, -0.8), 0.62, hex(0x8ad46a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hideouts_and_tries_follow_the_exact_rule() {
        for h in 1..=7 {
            assert_eq!(Hunt::spots(h), (h + 2) + 1, "H + 2 opacos y uno visible");
            assert_eq!(Hunt::tries(h), h + 1);
            assert!(Hunt::spots(h) <= NAMES.len());
            let hunt = Hunt::new(vec![1; h]);
            assert_eq!((hunt.opened.len(), hunt.tries), (h + 3, h + 1));
        }
        // El ejemplo de siempre: 3 escondidos, 5 opacos más el visible y 4 intentos.
        assert_eq!((Hunt::spots(3) - 1, Hunt::tries(3)), (5, 4));
    }

    #[test]
    fn an_empty_visible_spot_is_free() {
        let mut h = Hunt::new(vec![1, 2, 3]);
        assert!(h.reveal());
        assert_eq!(h.tries, 4, "no cuesta nada");
        assert!(!h.legal(VISIBLE) && h.open(VISIBLE).is_none());
        assert!((1..6).all(|k| h.legal(k)));
    }

    #[test]
    fn a_sacrifice_costs_one_try() {
        let mut h = Hunt::new(vec![VISIBLE, 2, 3]);
        assert!(!h.reveal());
        assert!((1..6).all(|k| !h.legal(k) && h.clone().open(k).is_none()), "primero, el visible");
        assert_eq!(h.open(VISIBLE), Some(vec![0]));
        assert_eq!(h.tries, 3, "le queda uno menos para los mismos 5 opacos");
        assert!((1..6).all(|k| h.legal(k)) && h.result().is_none());
        for (k, left) in [(1, 2), (2, 1), (4, 0)] {
            h.open(k);
            assert_eq!(h.tries, left);
        }
        assert_eq!(h.result(), Some(false), "queda uno sin descubrir: ganan los escondidos");
        assert!(h.open(5).is_none(), "sin intentos no se abre nada");
    }

    #[test]
    fn sharing_a_hideout_means_being_caught_together() {
        let mut h = Hunt::new(vec![4, 4, 4]);
        h.reveal();
        assert_eq!(h.open(4), Some(vec![0, 1, 2]));
        assert_eq!(h.result(), Some(true));
        assert!(h.open(4).is_none(), "ya está abierto");
    }

    #[test]
    fn hideouts_do_not_overlap() {
        for h in 1..=7 {
            let n = Hunt::spots(h);
            for a in 0..n {
                assert!(spot(a, n).x.abs() < 8.6);
                assert!((0..a).all(|b| spot(a, n).distance(spot(b, n)) > 2.2), "{h}: {a}");
            }
        }
    }
}
