//! Simón dice: Michael baila una secuencia cada vez más larga y hay que repetirla.

use super::decor::*;
use super::race::Tapper;
use super::shared::flurry;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim, AvatarSpec};
use crate::booth::dressed;
use crate::network::Pad;
use crate::textures::Tex;

const ROUNDS: usize = 10;
const GAP: f32 = 1.35;
/// Dónde baila Michael.
const HOST: Vec3 = Vec3::new(0.0, 1.9, -3.4);

/// Lo que dura cada paso de la demostración; cada ronda va algo más rápida.
fn step(len: usize) -> f32 {
    (0.66 - 0.03 * len as f32).max(0.38)
}

/// Tiempo para contestar una secuencia.
fn limit(len: usize) -> f32 {
    2.0 + 0.62 * len as f32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Right,
    /// Secuencia completa.
    Complete,
    Wrong,
    Ignored,
}

#[derive(Clone, Debug)]
struct Simon {
    seq: Vec<u8>,
    alive: Vec<bool>,
    /// Pasos acertados en esta ronda.
    at: Vec<usize>,
    /// Rondas superadas.
    rounds: Vec<u32>,
}

impl Simon {
    fn new(n: usize) -> Self {
        Self { seq: vec![], alive: vec![true; n], at: vec![0; n], rounds: vec![0; n] }
    }

    /// Un paso más. Nunca tres iguales seguidos.
    fn grow(&mut self, mut r: impl FnMut() -> u8) {
        let k = loop {
            let k = r() % 4;
            if self.seq.len() < 2 || self.seq[self.seq.len() - 2..] != [k, k] {
                break k;
            }
        };
        self.seq.push(k);
        self.at.fill(0);
    }

    fn answer(&mut self, i: usize, key: u8) -> Answer {
        if !self.alive[i] || self.at[i] >= self.seq.len() {
            return Answer::Ignored;
        }
        if self.seq[self.at[i]] != key {
            self.alive[i] = false;
            return Answer::Wrong;
        }
        self.at[i] += 1;
        if self.at[i] < self.seq.len() {
            return Answer::Right;
        }
        self.rounds[i] += 1;
        Answer::Complete
    }

    /// ¿Han contestado ya todos los que siguen?
    fn settled(&self) -> bool {
        (0..self.alive.len()).all(|i| !self.alive[i] || self.at[i] == self.seq.len())
    }

    /// Se acaba el tiempo: fuera quien no haya terminado. Devuelve a los eliminados.
    fn close(&mut self) -> Vec<usize> {
        let late: Vec<usize> = (0..self.alive.len()).filter(|i| self.alive[*i] && self.at[*i] < self.seq.len()).collect();
        late.iter().for_each(|i| self.alive[*i] = false);
        late
    }

    /// Queda uno, no queda nadie o se han superado las diez rondas. Quien juega solo sigue
    /// hasta fallar.
    fn over(&self) -> bool {
        let left = self.alive.iter().filter(|a| **a).count();
        left == 0 || (left == 1 && self.alive.len() > 1) || self.seq.len() >= ROUNDS
    }

    /// Más rondas superadas, mejor puesto: si caen todos a la vez, empatan.
    fn outcomes(&self) -> Vec<Outcome> {
        places(&self.rounds.iter().map(|r| -(*r as i32)).collect::<Vec<_>>())
            .into_iter()
            .zip(&self.rounds)
            .map(|(place, r)| Outcome { place, detail: if *r == 1 { "1 ronda".into() } else { format!("{r} rondas") } })
            .collect()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Stage {
    Show,
    Answer,
    Verdict,
}

#[derive(Resource)]
struct Show {
    s: Simon,
    stage: Stage,
    t: f32,
    /// Último paso que ha bailado Michael.
    beat: Option<usize>,
    bots: Vec<Tapper>,
    pose: Vec<(u8, f32)>,
    out: Vec<Option<f32>>,
}

#[derive(Component, Clone, Copy)]
enum Part {
    /// Panel encendido de un color.
    Light(u8),
    Host,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::SimonSays, setup, play);
}

/// Símbolo de cada color, para no depender solo del color.
fn emblem(k: usize, r: f32) -> Vec<Vec2> {
    match k {
        0 => heart_outline(r),
        1 => (0..28).map(|i| Vec2::from_angle(i as f32 / 28.0 * std::f32::consts::TAU) * r * 0.85).collect(),
        2 => [2.618f32, 4.712, 6.807].map(|a| Vec2::from_angle(a + std::f32::consts::PI) * r).into(),
        _ => star_outline(5, r, r * 0.48),
    }
}

/// Dónde está el panel de cada color: dos a cada lado de Michael.
fn panel(k: usize) -> Vec3 {
    let x = [-3.05, -1.75, 1.75, 3.05][k];
    Vec3::new(x, if k == 0 || k == 3 { 3.35 } else { 4.55 }, -5.3)
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let set = kit.scenery("simon_says", 0, || {
        let mut g = Geo::new();
        ground(&mut g, Tex::Concrete, -0.42, 50.0, hex(0x4a2f6e));
        // Escenario de baldosas de los cuatro colores.
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, -0.22, -0.6), Vec3::new(7.6, 0.2, 4.6), 0.06, hex(0x7a4a2a));
        for x in 0..13 {
            for z in 0..7 {
                let k = (x * 3 + z * 2 + (x / 2) * z) % 4;
                let c = mix(four(k), hex(0xfff2e2), 0.34);
                g.tex(Tex::Tiles).rounded_box(Vec3::new((x as f32 - 6.0) * 1.14, 0.0, 3.2 - z as f32 * 1.14), Vec3::new(0.53, 0.03, 0.53), 0.025, c);
            }
        }
        for k in 0..38 {
            g.tex(Tex::Lamp).ball(Vec3::new(-7.4 + k as f32 * 0.4, -0.16, 4.02), 0.07, if k % 2 == 0 { hex(0xffe39a) } else { hex(0xff9ac8) });
        }
        // Podio de Michael, por pisos y con bombillas.
        for (r, y, c) in [(1.75, 0.0, hex(0xb8304a)), (1.4, 0.65, hex(0xffc93a)), (1.05, 1.3, hex(0xb8304a))] {
            g.tex(Tex::Velvet).cylinder(Vec3::new(0.0, y, HOST.z), r, 0.6, 0.05, c);
            for k in 0..18 {
                let a = k as f32 / 18.0 * std::f32::consts::TAU;
                g.tex(Tex::Lamp).ball(Vec3::new(a.cos() * r, y + 0.5, HOST.z + a.sin() * r), 0.05, hex(0xffeab0));
            }
        }
        g.append(&star(0.42, hex(0xffe14a)), xyz(0.0, 0.32, HOST.z + 1.78));
        // Sol de rayos dorados detrás de Michael.
        for k in 0..16 {
            let q = Quat::from_rotation_z(k as f32 / 16.0 * std::f32::consts::TAU);
            let far = if k % 2 == 0 { 3.5 } else { 2.9 };
            g.tex(Tex::Metal).prism(&[Vec2::new(-0.1, 1.5), Vec2::new(0.1, 1.5), Vec2::new(0.24, far), Vec2::new(-0.24, far)], 0.06, Transform::from_xyz(0.0, 3.3, -5.75).with_rotation(q), if k % 2 == 0 { hex(0xffcf4a) } else { hex(0xe08a2e) });
        }
        g.tex(Tex::Metal).torus_oriented(Vec3::new(0.0, 3.3, -5.7), Quat::from_rotation_x(1.571), 1.42, 0.09, hex(0xffcf4a));
        for k in 0..24 {
            let a = Vec2::from_angle(k as f32 / 24.0 * std::f32::consts::TAU) * 1.42;
            g.tex(Tex::Lamp).ball(Vec3::new(a.x, 3.3 + a.y, -5.6), 0.06, hex(0xfff0b8));
        }
        // Candilejas al borde del escenario.
        for k in 0..9 {
            let at = Vec3::new((k as f32 - 4.0) * 1.7, 0.0, 3.95);
            g.tex(Tex::Metal).lathe(at + Vec3::Z * 0.1, &[(0.3, 0.0), (0.26, 0.24), (0.0, 0.3)], 18, hex(0xe0a83a));
            g.tex(Tex::Lamp).ellipsoid_res(at + Vec3::new(0.0, 0.14, -0.12), Vec3::new(0.2, 0.12, 0.06), hex(0xffe6a8), 14, 7);
        }
        // Telones, bambalina y arco del escenario.
        for k in 0..4 {
            g.append(&curtain(4.3, 8.6, hex(0xc02a3e)), xyz((k as f32 - 1.5) * 4.2, 0.0, -6.4));
        }
        for s in [-1.0f32, 1.0] {
            g.append(&curtain(2.4, 8.4, hex(0xe0354a)), put(s * 7.2, 0.0, -4.2, -s * 0.5, 1.0));
            g.tex(Tex::Velvet).torus(Vec3::new(s * 7.2, 3.0, -4.1), 0.75, 0.1, hex(0xffc93a));
            g.tex(Tex::Wood).rounded_box(Vec3::new(s * 8.8, 4.2, -3.4), Vec3::new(0.5, 4.4, 0.4), 0.1, hex(0xf2c14e));
            for k in 0..13 {
                g.tex(Tex::Lamp).ball(Vec3::new(s * 8.8, 0.3 + k as f32 * 0.62, -2.96), 0.1, four(k));
            }
            // Orquesta de cartón: altavoces, notas y público en los palcos.
            for k in 0..3 {
                let at = Vec3::new(s * 6.5, 0.45 + k as f32 * 0.98, -2.9);
                g.tex(Tex::Wood).rounded_box(at, Vec3::new(0.55, 0.47, 0.42), 0.06, hex(0x4a3358));
                g.tex(Tex::Velvet).ellipsoid_res(at + Vec3::Z * 0.42, Vec3::new(0.34, 0.34, 0.07), hex(0x241a30), 22, 9);
                g.tex(Tex::Lamp).torus_oriented(at + Vec3::Z * 0.45, Quat::from_rotation_x(1.571), 0.37, 0.022, four(k + 1));
            }
            g.append(&stand(8.0, 4, 90), put(s * 11.2, 0.1, 0.2, -s * 1.1, 1.0));
        }
        for k in 0..12 {
            let x = -8.25 + k as f32 * 1.5;
            let swag: Vec<Vec2> = (0..=12).map(|i| { let a = std::f32::consts::PI * (1.0 + i as f32 / 12.0); Vec2::new(a.cos() * 0.75, a.sin() * 0.7) }).collect();
            g.tex(Tex::Velvet).prism(&swag, 0.2, xyz(x, 7.9, -4.3), if k % 2 == 0 { hex(0xe0354a) } else { hex(0xffc93a) });
        }
        g.tex(Tex::Wood).rounded_box(Vec3::new(0.0, 8.3, -4.3), Vec3::new(9.3, 0.45, 0.4), 0.1, hex(0xf2c14e));
        // Paneles de los cuatro colores, apagados.
        for k in 0..4 {
            let p = panel(k);
            g.tex(Tex::Wood).rounded_box(p, Vec3::new(0.62, 0.62, 0.1), 0.12, hex(0xf2c14e));
            g.tex(Tex::Plain).rounded_box(p + Vec3::Z * 0.08, Vec3::new(0.53, 0.53, 0.06), 0.1, darken(four(k), 0.42));
            g.prism(&emblem(k, 0.33), 0.05, Transform::from_translation(p + Vec3::Z * 0.16), darken(four(k), 0.12));
        }
        g
    });
    let mut kids = vec![set, crate::sky::dome(kit, hex(0x7a3fa8), hex(0x1c0f3c))];
    let light = light_material(kit);
    for k in 0..6usize {
        let x = (k as f32 - 2.5) * 2.9;
        let base = Quat::from_rotation_x(-0.42);
        kids.push(kit.toy(spotlight(four(k)), xyz(x, 7.3, -1.2)));
        let b = kit.geo(beam(darken(four(k), 0.5), 11.0, 1.5), &light, xyz(x, 7.3, -1.2).with_rotation(base));
        kit.commands.entity(b).insert((NotShadowCaster, Sway { base, axis: Vec3::Z, amp: 0.3, speed: 0.7 + 0.1 * k as f32, phase: k as f32 }));
        kids.push(b);
    }
    kids.push(lamp(kit, Vec3::new(0.0, 6.2, 0.4), hex(0xffe6c0), 900_000.0, 14.0));
    let ball = kit.toy(mirror_ball(), xyz(0.0, 6.75, -2.6).with_scale(Vec3::splat(0.6)));
    kit.commands.entity(ball).insert(Spin(Vec3::Y * 0.8));
    kids.push(ball);
    kids.extend(flurry(kit, 46, hex(0xffe2a0), Vec3::new(8.0, 7.0, 4.0), -0.22, 0.032));
    kids
}

/// Cara encendida de un panel.
fn lit_panel(k: usize) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Lamp).rounded_box(Vec3::Z * 0.1, Vec3::new(0.56, 0.56, 0.06), 0.1, four(k));
    g.prism(&emblem(k, 0.36), 0.07, Transform::from_translation(Vec3::Z * 0.2), Color::WHITE);
    g
}

/// Michael, con su chistera.
fn michael() -> AvatarSpec {
    AvatarSpec { hat: 1, height: 3, ..AvatarSpec::michael() }
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let mut kids = scenery(&mut kit);
    let host = kit.avatar_playing(&michael(), Transform::from_translation(HOST).with_scale(Vec3::splat(1.12)), Anim::Wave, 0.0);
    kit.commands.entity(host).insert(Part::Host);
    kids.push(host);
    for k in 0..4 {
        let e = kit.toy(lit_panel(k), Transform::from_translation(panel(k)));
        kit.commands.entity(e).insert((Part::Light(k as u8), Visibility::Hidden));
        // Y tiñe el escenario de su color.
        let wash = lamp(&mut kit, Vec3::new(-panel(k).x * 0.4, -0.6, 4.6), four(k), 2_400_000.0, 15.0);
        kit.adopt(e, &[wash]);
        kids.push(e);
    }
    for (i, x) in row(n, GAP).into_iter().enumerate() {
        kids.push(player(&mut kit, &session, i, xyz(x, 0.04, 0.9), Anim::Idle));
        let mut h = Geo::new();
        halo(&mut h, Vec3::new(x, 0.03, 0.9), 0.52, i);
        kids.push(kit.toy(h, Transform::IDENTITY));
    }
    kit.adopt(root, &kids);
    let home = (Vec3::new(0.0, 3.6, 10.9), Vec3::new(0.0, 2.1, -2.0), 0.6);
    premiere(&mut kit, &mut rig, &[(Vec3::new(1.6, 5.2, 0.6), HOST + Vec3::Y * 1.5, 0.5), (Vec3::new(-4.6, 1.3, 5.4), Vec3::new(0.0, 2.0, -1.2), 0.66)], home);
    let rate = by_level(lobby.difficulty, [2.0, 2.6, 3.3]);
    let mut s = Simon::new(n);
    s.grow(|| rand::random_range(0..4));
    kit.commands.insert_resource(Show { s, stage: Stage::Show, t: -0.4, beat: None, bots: (0..n).map(|_| Tapper::new(rate)).collect(), pose: vec![(0, -9.0); n], out: vec![None; n] });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Show>, mut parts: Query<(&Part, &mut Visibility, Option<&mut AvatarAnim>), Without<Actor>>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim), Without<Part>>) {
    let s = &mut *s;
    let (n, now, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    s.t += dt;
    let len = s.s.seq.len();
    let mut taps = table.picked();
    let mut lit = None;
    let mut fallen = vec![];
    match s.stage {
        Stage::Show => {
            let k = (s.t / step(len)).floor();
            if k >= 0.0 && (k as usize) < len {
                let k = k as usize;
                // Se apaga un instante entre paso y paso: así se notan los repetidos.
                if s.t / step(len) - (k as f32) < 0.8 {
                    lit = Some(s.s.seq[k]);
                }
                if s.beat != Some(k) {
                    s.beat = Some(k);
                    sfx(&mut kit.commands, Sfx::Note(s.s.seq[k]));
                }
            } else if s.t > step(len) * len as f32 + 0.15 {
                (s.stage, s.t, s.beat) = (Stage::Answer, 0.0, None);
                sfx(&mut kit.commands, Sfx::Bell);
                shout(&mut kit.commands, "¡Os toca!", PINK, 0.7);
            }
            table.clock(format!("Ronda {len} · ¡Fíjate!"));
        }
        Stage::Answer => {
            for i in 0..n {
                if table.bot(i) && s.s.alive[i] && s.s.at[i] < len && s.t > 0.45 && s.bots[i].tap(now) {
                    let right = s.s.seq[s.s.at[i]];
                    let miss = by_level(level, [0.02, 0.008, 0.002]) + by_level(level, [0.008, 0.005, 0.0025]) * len as f32;
                    taps.push((i, if rand::random::<f32>() < miss { (right + 1) % 4 } else { right }));
                }
            }
            for (i, key) in taps {
                let a = s.s.answer(i, key);
                if a == Answer::Ignored {
                    continue;
                }
                s.pose[i] = (key, now);
                match a {
                    Answer::Wrong => fallen.push(i),
                    _ if table.bot(i) => {}
                    _ => sfx(&mut kit.commands, Sfx::Note(key)),
                }
                if a == Answer::Complete {
                    pop_text(&mut kit, Vec3::new(row(n, GAP)[i], 2.35, 0.9), "¡Bien!", 28.0, accent(i), 0.9);
                }
            }
            if s.t > limit(len) {
                fallen.extend(s.s.close());
            }
            table.clock(format!("Ronda {len} · {}", (limit(len) - s.t).max(0.0).ceil()));
            if s.s.settled() {
                (s.stage, s.t) = (Stage::Verdict, 0.0);
                for i in 0..n {
                    if s.s.rounds[i] > 0 && (!s.s.alive[i] || s.s.over()) && s.out[i].is_none() {
                        table.record(i, s.s.rounds[i] as f32);
                    }
                }
            }
        }
        Stage::Verdict => {
            if s.s.over() {
                let top = s.s.rounds.iter().max().copied().unwrap_or(0);
                let stars: Vec<Vec3> = (0..n).filter(|i| s.s.rounds[*i] == top && s.out[*i].is_none()).map(|i| Vec3::new(row(n, GAP)[i], 0.0, 0.9)).collect();
                gather(&mut table.rig, &stars, Vec3::new(0.0, 0.16, 1.0), 6.6);
            }
            if s.t > if s.s.over() { 2.0 } else { 0.95 } {
                if s.s.over() {
                    table.run.finish(s.s.outcomes());
                    return;
                }
                s.s.grow(|| rand::random_range(0..4));
                (s.stage, s.t, s.beat) = (Stage::Show, -0.15, None);
            }
            table.clock(if s.s.over() { "¡Se acabó!".into() } else { format!("¡Ronda {len} superada!") });
        }
    }
    let xs = row(n, GAP);
    for i in fallen {
        s.out[i] = Some(now);
        sfx(&mut kit.commands, Sfx::Bonk);
        sfx(&mut kit.commands, Sfx::Whoosh);
        jolt(&mut kit, i);
        burst(&mut kit, Vec3::new(xs[i], 0.4, 0.9), PLAYER_COLORS[i], 16, 0.12, 3.5);
        pop_text(&mut kit, Vec3::new(xs[i], 2.6, 0.9), "¡Fuera!", 34.0, accent(i), 1.3);
    }
    for (p, mut seen, anim) in &mut parts {
        match *p {
            Part::Light(k) => { seen.set_if_neq(if lit == Some(k) { Visibility::Inherited } else { Visibility::Hidden }); }
            Part::Host => if let Some(mut a) = anim {
                a.play(match (s.stage, lit, s.beat) {
                    (Stage::Show, Some(k), _) => Anim::Strike(k),
                    (Stage::Show, None, Some(k)) if k + 1 < len => Anim::Strike(s.s.seq[k]),
                    (Stage::Answer, ..) => Anim::Present,
                    (Stage::Verdict, ..) if s.s.over() => Anim::Party,
                    (Stage::Verdict, ..) => Anim::Cheer,
                    _ => Anim::Idle,
                });
            },
        }
    }
    for (a, mut at, mut anim) in &mut actors {
        let i = a.0;
        match s.out[i] {
            // El suelo de la baldosa era un muelle: sale volando fuera del plató.
            Some(t0) => {
                let t = now - t0;
                let side = if xs[i] < 0.0 { -1.0 } else { 1.0 };
                at.translation = Vec3::new(xs[i] + side * 5.5 * t, 0.04 + 9.5 * t - 7.0 * t * t, 0.9 + 1.5 * t);
                at.rotate_local_z(-side * 7.0 * dt);
                at.scale = Vec3::splat(if t > 1.8 { 0.001 } else { 1.0 });
                anim.play(Anim::Tumble);
            }
            None => anim.play(match s.stage {
                Stage::Verdict => Anim::Cheer,
                Stage::Answer if now - s.pose[i].1 < 0.5 => Anim::Strike(s.pose[i].0),
                Stage::Answer => Anim::Think,
                Stage::Show => Anim::Idle,
            }),
        }
    }
    for i in 0..n {
        let r = s.s.rounds[i];
        let on = s.stage == Stage::Answer && s.s.alive[i] && s.s.at[i] < len;
        let (score, text) = if !s.s.alive[i] {
            ("Eliminado".into(), "¡Te has quedado fuera!".into())
        } else {
            match s.stage {
                Stage::Show => (format!("Ronda {len}"), "Mira la tele y memoriza…".into()),
                Stage::Answer if on => (format!("{}/{len}", s.s.at[i]), format!("¡Repite! Paso {} de {len}", s.s.at[i] + 1)),
                _ => ("¡Perfecto!".into(), format!("¡Perfecto! {r} superadas")),
            }
        };
        table.score(i, score);
        table.pad(i, text, on, Pad::Colors { lit: None });
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.push(kit.avatar_playing(&michael(), Transform::from_translation(HOST).with_scale(Vec3::splat(1.2)), Anim::Strike(3), 0.0));
    for k in [0, 3] {
        kids.push(kit.toy(lit_panel(k), Transform::from_translation(panel(k))));
    }
    for (i, x) in row(3, 1.7).into_iter().enumerate() {
        kids.push(kit.avatar_playing(&dressed(i + 4, [2, 5, 1][i]), xyz(x, 0.04, 1.1), Anim::Strike(3), i as f32));
    }
    (Vec3::new(0.0, 3.0, 8.9), Vec3::new(0.0, 2.35, -1.6), 0.6, hex(0x5a2a78))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(n: usize, seq: &[u8]) -> Simon {
        let mut s = Simon::new(n);
        for k in seq {
            s.grow(|| *k);
        }
        s
    }

    #[test]
    fn one_wrong_key_and_you_are_out() {
        let mut s = game(2, &[0, 2, 1]);
        assert_eq!([0, 2, 1].map(|k| s.answer(0, k)), [Answer::Right, Answer::Right, Answer::Complete]);
        assert_eq!(s.answer(0, 3), Answer::Ignored, "ya ha terminado");
        assert_eq!(s.answer(1, 0), Answer::Right);
        assert_eq!(s.answer(1, 3), Answer::Wrong);
        assert_eq!(s.answer(1, 2), Answer::Ignored);
        assert!(s.settled() && s.over());
        assert_eq!(s.outcomes().iter().map(|o| o.place).collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn falling_together_is_a_tie_and_time_runs_out() {
        let mut s = game(3, &[1]);
        assert_eq!(s.answer(2, 0), Answer::Wrong);
        assert_eq!(s.close(), [0, 1]);
        assert!(s.over() && s.outcomes().iter().all(|o| o.place == 1));
    }

    #[test]
    fn alone_you_go_on_until_ten_rounds() {
        let mut s = Simon::new(1);
        for r in 1..=ROUNDS {
            s.grow(|| rand::random_range(0..4));
            assert_eq!(s.seq.len(), r, "cada ronda, un paso más");
            for k in s.seq.clone() {
                s.answer(0, k);
            }
            assert_eq!(s.over(), r == ROUNDS);
        }
        assert_eq!(s.rounds, [10]);
        assert!(s.seq.windows(3).all(|w| w[0] != w[1] || w[1] != w[2]));
    }

    #[test]
    fn the_whole_show_is_short() {
        let shown: f32 = (1..=ROUNDS).map(|l| step(l) * l as f32 + 1.3).sum();
        assert!(shown < 42.0, "{shown}");
    }
}
