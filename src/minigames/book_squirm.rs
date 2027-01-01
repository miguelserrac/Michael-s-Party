//! El libro aplastante: páginas gigantes que caen con huecos recortados.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::textures::Tex;

/// La página es una cuadrícula de 14 por 8 casillas de una unidad.
const COLS: usize = 14;
const ROWS: usize = 8;
const HIGH: f32 = 9.0;
/// Lo que se queda la página en el suelo y lo que tarda en irse.
const REST: f32 = 0.8;
const MAX_PAGES: usize = 14;

/// Huecos de una página: casillas libres.
#[derive(Clone, Debug, PartialEq)]
struct Page([[bool; COLS]; ROWS]);

impl Page {
    /// Los huecos miden 2 × 2 y no se pisan. `dice(k)` da un número menor que `k`.
    fn new(holes: usize, mut dice: impl FnMut(usize) -> usize) -> Self {
        let mut p = Self([[false; COLS]; ROWS]);
        let mut left = holes;
        for _ in 0..200 {
            if left == 0 {
                break;
            }
            let (c, r) = (dice(COLS - 1), dice(ROWS - 1));
            // Con una casilla de margen, para que no se junten.
            let near = (r.saturating_sub(1)..(r + 3).min(ROWS)).any(|y| (c.saturating_sub(1)..(c + 3).min(COLS)).any(|x| p.0[y][x]));
            if !near {
                for (y, x) in [(r, c), (r, c + 1), (r + 1, c), (r + 1, c + 1)] {
                    p.0[y][x] = true;
                }
                left -= 1;
            }
        }
        p
    }

    fn cell(at: Vec2) -> (usize, usize) {
        let k = at + Vec2::new(COLS as f32, ROWS as f32) / 2.0;
        ((k.y.max(0.0) as usize).min(ROWS - 1), (k.x.max(0.0) as usize).min(COLS - 1))
    }

    fn safe(&self, at: Vec2) -> bool {
        let (r, c) = Self::cell(at);
        self.0[r][c]
    }

    /// Centros de los huecos.
    fn holes(&self) -> Vec<Vec2> {
        let mut v = vec![];
        for r in 0..ROWS - 1 {
            for c in 0..COLS - 1 {
                let first = self.0[r][c] && !(r > 0 && self.0[r - 1][c]) && !(c > 0 && self.0[r][c - 1]);
                if first {
                    v.push(Vec2::new(c as f32 + 1.0 - COLS as f32 / 2.0, r as f32 + 1.0 - ROWS as f32 / 2.0));
                }
            }
        }
        v
    }
}

/// Segundos de aviso y de caída de la página `k`: cada vez menos.
fn pace(k: usize) -> (f32, f32) {
    let q = (k as f32 / 10.0).min(1.0);
    (2.5 - 1.35 * q, 0.75 - 0.38 * q)
}

fn holes_for(k: usize, alive: usize) -> usize {
    (alive.div_ceil(2) + 1).saturating_sub(k / 4).clamp(1, 5)
}

#[derive(Resource)]
struct Library {
    all: Vec<Mover>,
    lost: Vec<Option<f32>>,
    page: Page,
    count: usize,
    /// Segundos desde que se anunció esta página.
    clock: f32,
    crushed: bool,
    sheet: Entity,
    shade: Entity,
    ink: Handle<StandardMaterial>,
    /// Hueco al que va cada CPU, cuándo reacciona y a qué velocidad.
    plan: Vec<(Vec2, f32)>,
    ended: Option<f32>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::BookSquirm, setup, play);
}

/// Estantería cargada de libros, de cara a +Z.
fn bookcase(w: f32, seed: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).block(Vec3::new(0.0, 4.0, -0.55), Vec3::new(w / 2.0, 4.0, 0.08), darken(WALNUT, 0.3));
    for s in [-1.0f32, 1.0] {
        g.rounded_box(Vec3::new(s * w / 2.0, 4.0, 0.0), Vec3::new(0.14, 4.1, 0.6), 0.05, WALNUT);
    }
    for r in 0..5 {
        let y = r as f32 * 1.6;
        g.tex(Tex::Wood).block(Vec3::new(0.0, y + 0.08, 0.0), Vec3::new(w / 2.0, 0.08, 0.6), OAK);
        let mut x = -w / 2.0 + 0.22;
        let mut k = seed * 97 + r * 41;
        while x < w / 2.0 - 0.35 {
            let (t, h) = (0.09 + 0.1 * dice(k), 0.85 + 0.45 * dice(k + 1));
            let c = [hex(0xc8433c), hex(0x2f6fb0), hex(0x3a8f5c), hex(0xd99a2b), hex(0x7a4ba8), hex(0x9c5a35), hex(0x2f8f95)][(dice(k + 2) * 6.99) as usize];
            if dice(k + 3) > 0.08 {
                g.tex(Tex::Cloth).rounded_box(Vec3::new(x + t, y + 0.16 + h / 2.0, 0.1), Vec3::new(t * 0.94, h / 2.0, 0.36), 0.03, c);
                g.tex(Tex::Plain).block(Vec3::new(x + t, y + 0.16 + h * 0.78, 0.465), Vec3::new(t * 0.7, 0.03, 0.005), GOLD);
            }
            x += t * 2.0 + 0.015;
            k += 5;
        }
    }
    g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 8.15, 0.05), Vec3::new(w / 2.0 + 0.25, 0.16, 0.75), 0.06, WALNUT);
    g
}

/// Renglones de letra de mentira en una hoja.
fn lines(g: &mut Geo, y: f32, z: f32) {
    g.tex(Tex::Plain);
    for side in [-1.0f32, 1.0] {
        for k in 0..9 {
            let w = if k % 4 == 3 { 1.6 } else { 2.7 };
            let x = side * 3.6 - (2.7 - w);
            g.block(Vec3::new(x, y, z - 3.1 + k as f32 * 0.76), Vec3::new(w, 0.004, 0.06), hex(0xcdbd9c));
        }
    }
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("book_squirm", 0, || {
        let mut g = Geo::new();
        // El libro abierto: tapas, lomo y dos bloques de hojas con su curva.
        let (hx, hz) = (COLS as f32 / 2.0, ROWS as f32 / 2.0);
        g.tex(Tex::Cloth).rounded_box(Vec3::Y * -0.62, Vec3::new(hx + 0.6, 0.14, hz + 0.55), 0.1, hex(0xa8323c));
        for s in [-1.0f32, 1.0] {
            for (x, z) in [(hx + 0.35, hz + 0.3), (hx + 0.35, -hz - 0.3)] {
                g.tex(Tex::Plain).rounded_box(Vec3::new(s * x, -0.6, z), Vec3::new(0.32, 0.18, 0.32), 0.08, GOLD);
            }
        }
        for k in 0..7 {
            let y = -0.48 + k as f32 * 0.07;
            g.tex(Tex::Plain).rounded_box(Vec3::new(0.0, y, 0.0), Vec3::new(hx + 0.12 - 0.02 * (k % 3) as f32, 0.034, hz + 0.1 - 0.015 * (k % 2) as f32), 0.02, if k % 2 == 0 { hex(0xfff4d8) } else { hex(0xead9b2) });
        }
        g.tex(Tex::Cloth).block(Vec3::Y * -0.012, Vec3::new(hx + 0.08, 0.012, hz + 0.06), hex(0xfff6de));
        lines(&mut g, 0.004, 0.0);
        // Orla miniada y dibujos entintados: es un libro de cuentos.
        let flat = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        for s in [-1.0f32, 1.0] {
            for (r, c) in [(0.0f32, hex(0xd8a23a)), (0.16, hex(0x3f7fb8)), (0.27, hex(0xc8504a))] {
                let (a, b, w) = (3.42 - r, hz - 0.12 - r, if r == 0.0 { 0.05 } else { 0.028 });
                for d in [-1.0f32, 1.0] {
                    g.tex(Tex::Plain).block(Vec3::new(s * 3.55, 0.006, d * b), Vec3::new(a, 0.004, w), c);
                    g.block(Vec3::new(s * 3.55 + d * a, 0.006, 0.0), Vec3::new(w, 0.004, b), c);
                }
            }
            for (x, z, k) in [(0.75f32, -1.0f32, 0usize), (6.35, 1.0, 1), (0.75, 1.0, 2), (6.35, -1.0, 3)] {
                let at = Transform::from_xyz(s * x, 0.012, z * (hz - 0.75)).with_rotation(flat);
                let c = [hex(0x4f9b6a), hex(0xd8703a), hex(0x8a5fb8), hex(0xd8a23a)][(k + (s > 0.0) as usize) % 4];
                match k {
                    0 | 3 => g.prism(&star_outline(5, 0.42, 0.18), 0.006, at, c),
                    1 => g.prism(&heart_outline(0.36), 0.006, at, c),
                    _ => g.prism(&star_outline(8, 0.42, 0.28), 0.006, at, c),
                };
            }
        }
        g.tex(Tex::Plain).block(Vec3::Y * 0.003, Vec3::new(0.05, 0.004, hz), hex(0xd8c49a));
        g.tex(Tex::Cloth).tube(&[Vec3::new(0.3, 0.0, hz), Vec3::new(0.5, -0.4, hz + 0.8), Vec3::new(0.3, -1.2, hz + 1.3)], 0.12, hex(0xd8434c));
        // Mesa y suelo de la biblioteca.
        g.tex(Tex::Wood).rounded_box(Vec3::Y * -1.0, Vec3::new(15.0, 0.24, 8.4), 0.12, WALNUT);
        g.tex(Tex::Parquet).disc(Vec3::Y * -5.0, 60.0, hex(0xc9986a));
        for k in 0..7 {
            let x = (k as f32 - 3.0) * 6.2;
            g.append(&bookcase(5.6, k), put(x, -4.8, -13.0, 0.0, 1.75));
        }
        for s in [-1.0f32, 1.0] {
            g.append(&bookcase(5.6, 11 + s as i32 as usize % 5), put(s * 20.0, -4.8, -6.0, -s * 1.1, 1.75));
        }
        // Sobre la mesa: pilas de libros, tintero con pluma, velas y unas gafas.
        for (k, (x, z)) in [(-11.2, -4.6), (11.4, -4.8), (12.2, 3.0), (-12.0, 2.6)].into_iter().enumerate() {
            for j in 0..3 + k % 2 {
                let c = [hex(0x2f6fb0), hex(0x3a8f5c), hex(0xd99a2b), hex(0x7a4ba8)][(j + k) % 4];
                let mut b = Geo::new();
                b.tex(Tex::Cloth).rounded_box(Vec3::ZERO, Vec3::new(1.5, 0.26, 1.05), 0.08, c);
                b.tex(Tex::Plain).block(Vec3::new(0.06, 0.0, 0.02), Vec3::new(1.46, 0.19, 1.06), hex(0xfff1d0));
                g.append(&b, put(x, -0.5 + j as f32 * 0.53, z, 0.35 * j as f32 - 0.2 * k as f32, 1.0));
            }
        }
        // Lupa y gafas de leer, en primer término.
        g.tex(Tex::Metal).torus(Vec3::new(-9.3, -0.62, 6.0), 1.15, 0.13, GOLD);
        g.tex(Tex::Wood).capsule(Vec3::new(-10.3, -0.62, 6.75), Vec3::new(-12.1, -0.62, 7.9), 0.17, 0.22, hex(0x8a3a2a));
        for x in [7.2f32, 9.3] {
            g.tex(Tex::Metal).torus(Vec3::new(x, -0.6, 6.7), 0.85, 0.08, COAL);
        }
        g.tube(&[Vec3::new(8.0, -0.6, 6.6), Vec3::new(8.25, -0.45, 6.5), Vec3::new(8.5, -0.6, 6.6)], 0.07, COAL);
        g.tex(Tex::Plain).lathe(Vec3::new(9.4, -0.76, 4.6), &[(0.0, 0.0), (0.75, 0.0), (0.8, 0.5), (0.35, 0.85), (0.35, 1.05), (0.24, 1.05)], 22, hex(0x3a4a7a));
        g.tex(Tex::Hair).tube_tapered(&[Vec3::new(9.4, 0.1, 4.6), Vec3::new(9.9, 1.8, 4.5), Vec3::new(10.9, 3.2, 4.3)], |k| 0.04 + 0.26 * (k * 3.1).sin().max(0.0), Color::WHITE);
        for (x, z) in [(-9.6, -5.6), (9.6, -5.6), (-10.0, 5.2)] {
            g.tex(Tex::Plain).cylinder(Vec3::new(x, -0.76, z), 0.55, 0.16, 0.05, GOLD).cylinder(Vec3::new(x, -0.62, z), 0.24, 1.3, 0.05, hex(0xfff3dc));
        }
        // Lámparas colgantes.
        for x in [-7.0f32, 7.0] {
            g.tex(Tex::Metal).capsule(Vec3::new(x, 9.0, -7.6), Vec3::new(x, 16.0, -7.6), 0.05, 0.05, COAL);
            g.tex(Tex::Metal).lathe(Vec3::new(x, 8.0, -7.6), &[(1.3, 0.0), (0.9, 0.6), (0.2, 1.05), (0.0, 1.1)], 24, hex(0x2f7a5c));
            g.tex(Tex::Lamp).ball(Vec3::new(x, 8.05, -7.6), 0.42, hex(0xffe2a0));
        }
        g
    });
    let mut kids = vec![];
    for (x, z) in [(-9.6, -5.6), (9.6, -5.6), (-10.0, 5.2)] {
        flame(kit, Vec3::new(x, 0.72, z), 1.3, 120_000.0, &mut kids);
    }
    for x in [-7.0f32, 7.0] {
        kids.push(lamp(kit, Vec3::new(x, 7.0, -6.4), hex(0xffd08a), 500_000.0, 18.0));
    }
    kids.push(set);
    kids.push(crate::sky::dome(kit, hex(0x7a4a34), hex(0x3a2230)));
    kids.extend(flurry(kit, 80, hex(0xffd87a), Vec3::new(12.0, 8.0, 7.0), -0.4, 0.055));
    kids
}

/// La hoja con sus huecos, centrada en el origen.
fn sheet(p: &Page) -> Geo {
    let mut g = Geo::new();
    for r in 0..ROWS {
        let mut c = 0;
        while c < COLS {
            if p.0[r][c] {
                c += 1;
                continue;
            }
            // Tiras largas en vez de casillas sueltas: menos malla y sin juntas.
            let from = c;
            while c < COLS && !p.0[r][c] {
                c += 1;
            }
            let (w, x) = ((c - from) as f32 / 2.0, (from + c) as f32 / 2.0 - COLS as f32 / 2.0);
            let z = r as f32 + 0.5 - ROWS as f32 / 2.0;
            g.tex(Tex::Cloth).block(Vec3::new(x, 0.07, z), Vec3::new(w, 0.07, 0.5), hex(0xfff8e6));
            g.tex(Tex::Plain).block(Vec3::new(x, 0.143, z), Vec3::new((w - 0.25).max(0.1), 0.004, 0.06), hex(0xb9a27a));
        }
    }
    for h in p.holes() {
        for (dx, dz, a, b) in [(0.0f32, 1.0f32, 1.06f32, 0.06f32), (0.0, -1.0, 1.06, 0.06), (1.0, 0.0, 0.06, 1.06), (-1.0, 0.0, 0.06, 1.06)] {
            g.tex(Tex::Cloth).block(Vec3::new(h.x + dx, 0.09, h.y + dz), Vec3::new(a, 0.085, b), hex(0xe0524c));
        }
    }
    g
}

fn shade(p: &Page) -> Geo {
    let mut g = Geo::new();
    for r in 0..ROWS {
        for c in (0..COLS).filter(|c| !p.0[r][*c]) {
            g.block(Vec3::new(c as f32 + 0.5 - COLS as f32 / 2.0, 0.02, r as f32 + 0.5 - ROWS as f32 / 2.0), Vec3::new(0.5, 0.002, 0.5), Color::WHITE);
        }
    }
    g
}

fn setup(mut kit: Kit, session: Res<Session>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    let all: Vec<Mover> = (0..n).map(|i| Mover::new(Vec2::new(row(n, 1.4)[i], if i % 2 == 0 { 0.7 } else { -0.7 }))).collect();
    for (i, m) in all.iter().enumerate() {
        let e = player(&mut kit, &session, i, put(m.at.x, 0.0, m.at.y, 0.0, 0.72), Anim::Idle);
        name_over(&mut kit, e, i, &session, 2.2);
        kids.push(e);
    }
    let page = Page::new(holes_for(0, n), |k| rand::random_range(0..k));
    let sheet_e = kit.toy(sheet(&page), xyz(0.0, 60.0, 0.0));
    let ink = kit.materials.add(StandardMaterial { base_color: hex(0x3a1c4a).with_alpha(0.0), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    let shade_e = kit.geo(shade(&page), &ink, Transform::IDENTITY);
    kit.commands.entity(shade_e).insert(NotShadowCaster);
    kids.extend([sheet_e, shade_e]);
    kit.adopt(root, &kids);
    premiere(&mut kit, &mut rig, &[(Vec3::new(-7.5, 1.8, 7.0), Vec3::new(0.0, 1.2, -1.0), 0.7), (Vec3::new(-2.0, 5.2, 10.6), Vec3::new(0.0, 1.0, -0.5), 0.68)], (Vec3::new(0.0, 11.2, 11.0), Vec3::new(0.0, 0.0, 0.45), 0.64));
    kit.commands.insert_resource(Library { all, lost: vec![None; n], page, count: 0, clock: 0.0, crushed: false, sheet: sheet_e, shade: shade_e, ink, plan: vec![(Vec2::ZERO, 0.0); n], ended: None });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Library>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<(&mut Transform, &mut Mesh3d), Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let (warn, fall) = pace(s.count);
    if s.clock == 0.0 {
        // Cada CPU se fija en un hueco; las torpes tardan más y a veces se equivocan.
        for i in 0..n {
            let me = s.all[i].at;
            let holes = s.page.holes();
            let miss = rand::random::<f32>() < by_level(level, [0.2, 0.09, 0.035]);
            let goal = holes.iter().copied().min_by(|a, b| (a.distance(me) + 1.5 * dice(i + s.count)).total_cmp(&(b.distance(me) + 1.5 * dice(i + s.count + 7)))).unwrap_or(Vec2::ZERO);
            let off = Vec2::new(dice(i * 3 + s.count) - 0.5, dice(i * 5 + s.count) - 0.5) * 0.9;
            s.plan[i] = (if miss { goal + Vec2::new(1.7, 0.4) } else { goal + off }, gauss(by_level(level, [0.62, 0.42, 0.28]), 0.1) * warn.min(1.6));
        }
    }
    s.clock += dt;
    let land = warn + fall;
    let over = s.ended.is_some();
    for i in 0..n {
        if s.all[i].out {
            continue;
        }
        let stick = if over || (s.crushed && s.clock < land + 0.25) {
            Vec2::ZERO
        } else if table.bot(i) {
            if s.clock < s.plan[i].1 { Vec2::ZERO } else { seek(s.all[i].at, s.plan[i].0) }
        } else {
            table.stick(i)
        };
        s.all[i].drive(stick, 5.4, 11.0, dt);
        s.all[i].at = s.all[i].at.clamp(Vec2::new(-6.7, -3.7), Vec2::new(6.7, 3.7));
    }
    jostle(&mut s.all, 0.3);
    let y = if s.clock < warn { HIGH } else if s.clock < land { HIGH * (1.0 - ((s.clock - warn) / fall).powi(2)) } else { 0.0 };
    let gone = ((s.clock - land - REST) / 0.45).clamp(0.0, 1.0);
    if let Ok((mut p, _)) = tf.get_mut(s.sheet) {
        // Baja planeando y se va volteada, como al pasar página.
        let flutter = (y / HIGH) * 0.06 * (t * 5.0).sin();
        p.translation = Vec3::new(-gone * 15.0, y + 6.0 * (gone * std::f32::consts::PI).sin(), 0.0);
        p.rotation = Quat::from_rotation_z(flutter + gone * 2.6);
    }
    if let Some(m) = kit.materials.get_mut(&s.ink) {
        m.base_color.set_alpha(if s.crushed { 0.0 } else { 0.12 + 0.42 * (s.clock / land).min(1.0) });
    }
    if s.clock >= land && !s.crushed {
        s.crushed = true;
        table.rig.shake = 0.28;
        sfx(&mut kit.commands, Sfx::Quake);
        burst(&mut kit, Vec3::new(0.0, 0.2, 4.0), hex(0xfff1d0), 22, 0.16, 4.0);
        for i in 0..n {
            if !s.all[i].out && !s.page.safe(s.all[i].at) {
                s.all[i].out = true;
                s.lost[i] = Some(t);
                jolt(&mut kit, i);
                pop_text(&mut kit, Vec3::new(s.all[i].at.x, 1.2, s.all[i].at.y), "¡Chof!", 40.0, accent(i), 1.2);
                sfx(&mut kit.commands, Sfx::Bad);
            }
        }
        let alive = s.all.iter().filter(|m| !m.out).count();
        if (n > 1 && alive <= 1) || alive == 0 || s.count + 1 >= MAX_PAGES {
            s.ended = Some(t);
            for m in s.all.iter().filter(|m| !m.out) {
                hooray(&mut kit, Vec3::new(m.at.x, 1.8, m.at.y));
            }
        }
    } else if gone >= 1.0 && s.ended.is_none() {
        s.count += 1;
        s.clock = 0.0;
        s.crushed = false;
        let alive = s.all.iter().filter(|m| !m.out).count();
        s.page = Page::new(holes_for(s.count, alive), |k| rand::random_range(0..k));
        for (e, g) in [(s.sheet, sheet(&s.page)), (s.shade, shade(&s.page))] {
            if let Ok((mut p, mut mesh)) = tf.get_mut(e) {
                mesh.0 = kit.meshes.add(g.build());
                if e == s.sheet {
                    *p = xyz(0.0, HIGH, 0.0);
                }
            }
        }
        sfx(&mut kit.commands, Sfx::Whoosh);
    }
    for (a, mut at, mut anim) in &mut actors {
        let m = &s.all[a.0];
        if m.out {
            anim.play(Anim::Squashed);
            at.translation = Vec3::new(m.at.x, if s.crushed && gone < 0.2 && s.clock < land + REST { 0.16 } else { 0.02 }, m.at.y);
        } else {
            m.pose(&mut at, &mut anim, 0.0);
            if over {
                anim.play(Anim::Party);
            } else if s.clock > warn && y < 4.0 && !s.crushed && m.vel.length() < 0.5 {
                anim.play(Anim::Slam);
            }
        }
    }
    table.clock(format!("Página {}", s.count + 1));
    for i in 0..n {
        let on = !s.all[i].out && !over;
        table.score(i, if s.all[i].out { "Planchado" } else { "En pie" });
        table.joystick(i, if s.all[i].out { "¡Te has quedado planchado!" } else if s.page.safe(s.all[i].at) { "¡Ahí, ahí! Quieto en el hueco" } else { "¡Corre a un hueco!" }, on, None);
    }
    if s.ended.is_some_and(|e| t > e + 0.5) {
        let kings: Vec<Vec3> = s.all.iter().filter(|m| !m.out).map(|m| Vec3::new(m.at.x, 0.0, m.at.y)).collect();
        gather(&mut table.rig, &kings, Vec3::new(0.0, 0.5, 1.0), 6.6);
    }
    if s.ended.is_some_and(|e| t > e + 2.2) {
        (0..n).for_each(|i| table.record(i, s.lost[i].unwrap_or(t)));
        table.run.finish(last_standing(&s.lost));
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    let mut k = 0;
    let page = Page::new(3, |m| { k += 1; [3, 2, 8, 4, 11, 1][k % 6] % m });
    kids.push(kit.toy(sheet(&page), xyz(0.0, 3.1, -0.4).with_rotation(Quat::from_rotation_z(0.06))));
    for (i, (x, z)) in [(-2.4, 2.6), (0.6, 3.0), (3.2, 2.2)].into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i, [0, 5, 6][i]), put(x, 0.0, z, [-0.6, 0.2, 0.9][i], 0.95), [Anim::Run, Anim::LookUp, Anim::Run][i], i as f32 * 0.5));
    }
    (Vec3::new(0.0, 4.6, 12.4), Vec3::new(0.0, 1.6, 0.0), 0.6, hex(0x7a4a34))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_a_way_out() {
        for k in 0..400 {
            let holes = k % 5 + 1;
            let p = Page::new(holes, |m| rand::random_range(0..m));
            let found = p.holes();
            assert_eq!(found.len(), holes, "{p:?}");
            assert!(found.iter().all(|h| p.safe(*h) && p.safe(*h + 0.9) && p.safe(*h - 0.9)));
            assert_eq!(p.0.iter().flatten().filter(|c| **c).count(), holes * 4);
        }
    }

    #[test]
    fn pages_speed_up_and_holes_run_out() {
        for k in 1..MAX_PAGES {
            assert!(pace(k).0 <= pace(k - 1).0 && pace(k).1 <= pace(k - 1).1);
            assert!(holes_for(k, 8) <= holes_for(k - 1, 8) && holes_for(k, 1) >= 1);
        }
        let total: f32 = (0..MAX_PAGES).map(|k| pace(k).0 + pace(k).1 + REST + 0.45).sum();
        assert!(total < 60.0, "{total}");
    }
}
