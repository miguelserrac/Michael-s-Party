//! Soga-tira de secuencia: una cuerda, dos equipos y cuatro botones que se encienden.

use super::decor::*;
use super::shared::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::booth::dressed;
use crate::network::Pad;
use crate::props;
use crate::textures::Tex;

const LIMIT: f32 = 30.0;
/// Ventaja con la que se arrastra al rival al barro, y lo que se mueve la cuerda.
const REACH: f32 = 6.0;
const SLIDE: f32 = 2.6;
/// Segundos de traspié al equivocarse.
const TRIP: f32 = 0.6;

/// Fuerza de un acierto según lo que se ha tardado.
fn quick(reaction: f32) -> f32 {
    (1.65 - 0.75 * reaction).clamp(0.45, 1.4)
}

/// La cuerda y lo que tiene encendido cada uno. Positivo: va ganando el azul.
#[derive(Clone, Debug)]
struct Rope {
    lead: f32,
    lit: Vec<u8>,
    since: Vec<f32>,
    trip: Vec<f32>,
    hits: Vec<u32>,
}

impl Rope {
    fn new(n: usize, mut dice: impl FnMut(u8) -> u8) -> Self {
        Self { lead: 0.0, lit: (0..n).map(|_| dice(4)).collect(), since: vec![0.0; n], trip: vec![-9.0; n], hits: vec![0; n] }
    }

    fn tripped(&self, i: usize, t: f32) -> bool {
        t < self.trip[i] + TRIP
    }

    /// Pulsa una tecla. `Some(true)` si acierta; mientras se levanta, no cuenta nada.
    fn press(&mut self, teams: &Teams, i: usize, key: u8, t: f32, mut dice: impl FnMut(u8) -> u8) -> Option<bool> {
        if self.tripped(i, t) {
            return None;
        }
        let way = if teams.side(i) == 1 { 1.0 } else { -1.0 };
        // La cuerda pesa cada vez menos: que no se eternice.
        let k = teams.share(i) * (1.0 + t / 20.0);
        let hit = key == self.lit[i];
        if hit {
            self.lead += way * k * quick(t - self.since[i]);
            self.hits[i] += 1;
            // Siempre se enciende otro distinto.
            self.lit[i] = (self.lit[i] + 1 + dice(3)) % 4;
            self.since[i] = t;
        } else {
            self.lead -= way * k * 0.8;
            self.trip[i] = t;
            self.since[i] = t + TRIP;
        }
        Some(hit)
    }

    /// Equipo que gana, si ya se sabe. Al acabar el tiempo, quien lleve ventaja.
    fn winner(&self, t: f32) -> Option<Option<usize>> {
        if self.lead.abs() >= REACH {
            Some(Some((self.lead > 0.0) as usize))
        } else if t >= LIMIT {
            Some((self.lead.abs() > 0.05).then_some((self.lead > 0.0) as usize))
        } else {
            None
        }
    }
}

#[derive(Resource)]
struct Meadow {
    teams: Teams,
    rope: Rope,
    /// Cuándo reacciona cada CPU.
    due: Vec<f32>,
    skill: Vec<f32>,
    line: Entity,
    shown: f32,
    yank: [f32; 2],
    ended: Option<(f32, Option<usize>)>,
}

pub fn plugin(app: &mut App) {
    install(app, MinigameId::SequenceTug, setup, play);
}

fn rope_geo() -> Geo {
    let mut g = Geo::new();
    let y = |x: f32| 1.02 - 0.13 * (1.0 - (x / 7.4).powi(2)).max(0.0);
    let line: Vec<Vec3> = (0..=32).map(|k| { let x = -7.4 + k as f32 * 14.8 / 32.0; Vec3::new(x, y(x), 0.0) }).collect();
    g.tex(Tex::Cloth).tube(&line, 0.1, hex(0xe2b878));
    for k in 0..52 {
        let x = -7.3 + k as f32 * 0.286;
        g.torus_oriented(Vec3::new(x, y(x), 0.0), Quat::from_rotation_z(1.2), 0.092, 0.028, hex(0xc4934f));
    }
    for (s, c) in [(-1.0f32, TEAM[0]), (1.0, TEAM[1])] {
        g.torus_oriented(Vec3::new(s * 1.7, y(1.7), 0.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), 0.12, 0.07, c);
    }
    g.torus_oriented(Vec3::new(0.0, y(0.0), 0.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), 0.13, 0.08, GOLD);
    g.prism(&[Vec2::new(-0.18, 0.0), Vec2::new(0.18, 0.0), Vec2::new(0.0, -0.55)], 0.05, xyz(0.0, 0.84, 0.1), GOLD);
    g
}

fn scenery(kit: &mut Kit) -> Vec<Entity> {
    let mut g = Geo::new();
    meadow(&mut g, Tex::Grass, -0.03, 14.0, 75.0, hex(0x86d060));
    // Charco de barro bajo la cuerda.
    g.tex(Tex::Sand).surface(44, 5, true, |u, v| {
        let a = -u * std::f32::consts::TAU;
        let r = (1.0 - v) * (1.0 + 0.09 * (a * 5.0).sin() + 0.05 * (a * 9.0).cos());
        Vec3::new(a.cos() * r * 1.75, 0.015, a.sin() * r * 2.5)
    }, |p, _| if Vec2::new(p.x / 1.75, p.z / 2.5).length() > 0.86 { hex(0xa9794c) } else { hex(0x84562f) });
    for k in 0..12usize {
        let a = k as f32 * 2.4;
        let r = dice(k).sqrt();
        g.ellipsoid(Vec3::new(a.cos() * r * 1.3, 0.01, a.sin() * r * 2.0), Vec3::new(0.2 + 0.15 * dice(k + 3), 0.08, 0.2), hex(0x96653c));
    }
    // Campo de cada equipo: alfombra de color bajo los pies.
    for (s, c) in [(-1.0f32, TEAM[0]), (1.0, TEAM[1])] {
        g.tex(Tex::Cloth).block(Vec3::new(s * 5.1, 0.012, 0.0), Vec3::new(3.0, 0.012, 1.25), mix(c, Color::WHITE, 0.45));
        g.block(Vec3::new(s * 5.1, 0.02, 0.0), Vec3::new(2.8, 0.012, 1.05), mix(c, Color::WHITE, 0.2));
        for k in 0..4 {
            g.append(&flag(c, 2.6), put(s * (3.0 + k as f32 * 2.1), 0.0, -2.5, 0.0, 1.0));
        }
        fence(&mut g, Vec3::new(s * 1.4, 0.0, -3.1), Vec3::new(s * 11.5, 0.0, -3.1), 1.0, hex(0xb97f4c));
        fence(&mut g, Vec3::new(s * 11.5, 0.0, -3.1), Vec3::new(s * 11.5, 0.0, 4.5), 1.0, hex(0xb97f4c));
        g.append(&stand(6.2, 3, 5 + (s > 0.0) as usize * 60), put(s * 5.6, -0.1, -4.6, 0.0, 1.0));
        g.append(&hay(), put(s * 9.9, 0.0, 2.7, 0.5 * s, 1.0));
        g.append(&hay(), put(s * 10.3, 0.0, 1.2, -0.3, 1.0));
        g.append(&props::barrel(c), put(s * 9.2, 0.0, -1.9, 0.0, 0.9));
        bunting(&mut g, Vec3::new(s * 11.5, 3.6, -3.3), Vec3::new(0.0, 4.4, -3.6), 0.8);
        for k in 0..6usize {
            g.append(&props::flowers(PLAYER_COLORS[(k + 2) % 8], k as f32), put(s * (2.4 + 1.6 * k as f32), 0.0, 3.4 + 0.8 * dice(k), 0.0, 1.0));
        }
    }
    // Granja y molino a lo lejos.
    g.append(&house(5.4, 4.6, hex(0xe8604c), 4), put(-15.0, 0.2, -17.0, 0.3, 1.2));
    g.tex(Tex::Masonry).lathe(Vec3::new(14.0, 0.0, -18.0), &[(2.2, 0.0), (1.5, 5.6), (0.0, 5.6)], 24, CREAM);
    g.tex(Tex::Tiles).cone(Vec3::new(14.0, 5.6, -18.0), 1.9, 1.8, hex(0xd9604c));
    grove(&mut g, 26, 31, [-30.0, 30.0, -30.0, -12.0], 1.7, false, |p| (p.x.abs() - 14.5).abs() < 4.0);
    hills(&mut g, Tex::Grass, -1.0, -40.0, hex(0x79c25a));
    let mut kids = vec![kit.toy(g, Transform::IDENTITY)];
    let mut m = Geo::new();
    for k in 0..4 {
        let q = Quat::from_rotation_z(k as f32 * std::f32::consts::FRAC_PI_2);
        m.tex(Tex::Wood).block_q(q * Vec3::Y * 1.7, q, Vec3::new(0.07, 1.7, 0.05), WALNUT);
        m.tex(Tex::Cloth).block_q(q * Vec3::new(0.42, 1.9, 0.0), q, Vec3::new(0.36, 1.3, 0.03), Color::WHITE);
    }
    let e = kit.toy(m, xyz(14.0, 5.4, -16.2));
    kit.commands.entity(e).insert(Spin(Vec3::Z * 0.6));
    kids.push(e);
    kids.extend(crate::sky::spawn(kit, hex(0xe4f6ff), hex(0x4cb0f5)));
    kids
}

/// Sitio en la cuerda: el rojo a la izquierda y el azul a la derecha.
fn grip(teams: &Teams, i: usize) -> Vec3 {
    let side = teams.side(i);
    let k = teams.seat(i) as f32;
    let gap = (4.4 / teams.members(side).len() as f32).min(1.35);
    Vec3::new((side as f32 * 2.0 - 1.0) * (2.75 + k * gap), 0.0, if teams.seat(i).is_multiple_of(2) { 0.3 } else { -0.3 })
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, run: Res<Run>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    let n = session.len();
    let teams = run.teams(n);
    let mut kids = scenery(&mut kit);
    let line = kit.toy(rope_geo(), Transform::IDENTITY);
    kids.push(line);
    for i in 0..n {
        let p = grip(&teams, i);
        let yaw = if teams.side(i) == 0 { 1.45 } else { -1.45 };
        let e = player(&mut kit, &session, i, put(p.x, 0.0, p.z, yaw, 0.95), Anim::Idle);
        team_mark(&mut kit, e, i, teams.side(i), &session, 2.4);
        kids.push(e);
    }
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 4.3, 11.8), Vec3::new(0.0, 1.25, 0.0), 0.62);
    let level = lobby.difficulty;
    let skill: Vec<f32> = (0..n).map(|_| by_level(level, [1.02, 0.78, 0.58]) * gauss(1.0, 0.07)).collect();
    kit.commands.insert_resource(Meadow {
        teams, rope: Rope::new(n, |k| rand::random_range(0..k)), due: skill.iter().map(|s| s * gauss(1.0, 0.2)).collect(), skill, line, shown: 0.0, yank: [0.0; 2], ended: None,
    });
}

fn play(mut kit: Kit, mut table: Table, mut s: ResMut<Meadow>, mut actors: Query<(&Actor, &mut Transform, &mut AvatarAnim)>, mut tf: Query<&mut Transform, Without<Actor>>) {
    let s = &mut *s;
    let (n, t, dt, level) = (table.n(), table.t(), table.dt(), table.level());
    let live = s.ended.is_none();
    let mut keys = table.picked();
    for i in (0..n).filter(|i| table.bot(*i)) {
        if t > s.due[i] && !s.rope.tripped(i, t) {
            s.due[i] = t + s.skill[i] * gauss(1.0, 0.18).clamp(0.5, 1.7);
            let miss = rand::random::<f32>() < by_level(level, [0.09, 0.05, 0.025]);
            keys.push((i, if miss { (s.rope.lit[i] + 1) % 4 } else { s.rope.lit[i] }));
        }
    }
    for (i, k) in keys.into_iter().filter(|k| live && k.1 < 4) {
        match s.rope.press(&s.teams, i, k, t, |k| rand::random_range(0..k)) {
            Some(true) => {
                s.yank[s.teams.side(i)] = 1.0;
                if !table.bot(i) {
                    sfx(&mut kit.commands, Sfx::Note(k));
                }
            }
            Some(false) => {
                sfx(&mut kit.commands, Sfx::Bonk);
                jolt(&mut kit, i);
                if table.bot(i) {
                    s.due[i] = t + TRIP + s.skill[i];
                }
            }
            None => {}
        }
    }
    if live && let Some(w) = s.rope.winner(t) {
        s.ended = Some((t, w));
        sfx(&mut kit.commands, Sfx::Fanfare);
        if let Some(w) = w {
            hooray(&mut kit, Vec3::new(w as f32 * 9.0 - 4.5, 2.4, 0.4));
            (0..n).filter(|i| s.teams.side(*i) != w).for_each(|i| jolt(&mut kit, i));
        }
    }
    s.yank.iter_mut().for_each(|y| *y = (*y - 5.0 * dt).max(0.0));
    s.shown += ((s.rope.lead / REACH).clamp(-1.0, 1.0) - s.shown) * (1.0 - (-6.0 * dt).exp());
    let x = s.shown * SLIDE;
    let won = s.ended.and_then(|e| e.1);
    let after = s.ended.map_or(0.0, |e| t - e.0);
    if let Ok(mut p) = tf.get_mut(s.line) {
        p.translation = Vec3::new(x + 0.03 * (s.yank[1] - s.yank[0]) * (t * 45.0).sin(), if s.ended.is_some() { -(after * 2.0).min(0.9) } else { 0.0 }, 0.0);
    }
    for (a, mut p, mut anim) in &mut actors {
        let i = a.0;
        let side = s.teams.side(i);
        let way = side as f32 * 2.0 - 1.0;
        let home = grip(&s.teams, i) + Vec3::X * x;
        if s.ended.is_some() {
            if won.is_none_or(|w| w == side) {
                p.translation.y = 0.0;
                p.rotation = Quat::IDENTITY;
                anim.play(Anim::Party);
            } else {
                // Al charco, uno detrás de otro.
                let q = ((after - 0.12 * s.teams.seat(i) as f32) * 1.5).clamp(0.0, 1.0);
                let mud = Vec3::new(-way * 0.2 + way * 0.45 * s.teams.seat(i) as f32, 0.0, 1.1 - 0.75 * s.teams.seat(i) as f32);
                let was = p.translation.distance(mud) > 0.02;
                p.translation = home.lerp(mud, q) + Vec3::Y * 5.0 * q * (1.0 - q);
                if q >= 1.0 && was {
                    p.translation = mud;
                    burst(&mut kit, mud + Vec3::Y * 0.3, hex(0x84562f), 18, 0.16, 3.6);
                    sfx(&mut kit.commands, Sfx::Splash);
                }
                anim.play(if q < 1.0 { Anim::Tumble } else { Anim::Sad });
            }
            continue;
        }
        let pull = s.yank[side];
        p.translation = home + Vec3::X * way * 0.1 * pull;
        let trip = s.rope.tripped(i, t);
        let lean = if trip { 0.25 } else { -0.24 - 0.2 * pull };
        p.rotation = Quat::from_rotation_y(-way * 1.45) * Quat::from_rotation_x(lean);
        anim.play(if trip { Anim::Slip } else { Anim::Aim });
    }
    table.clock(match s.ended {
        Some((_, Some(w))) => format!("¡Gana el equipo {}!", TEAM_NAME[w].to_lowercase()),
        Some(_) => "¡Empate!".into(),
        None => format!("{}", (LIMIT - t).max(0.0).ceil()),
    });
    for i in 0..n {
        let trip = s.rope.tripped(i, t);
        table.score(i, format!("{} tirones", s.rope.hits[i]));
        let text = if !live { "¡Mira la tele!" } else if trip { "¡Tropezón! Arriba…" } else { "¡El que se enciende!" };
        table.pad(i, text, live && !trip, Pad::Colors { lit: (live && !trip).then_some(s.rope.lit[i]) });
    }
    if let Some((e, w)) = s.ended.filter(|e| t > e.0 + 2.6) {
        (0..n).for_each(|i| table.record(i, s.rope.hits[i] as f32));
        let _ = e;
        let mut out = s.teams.outcomes(w, default());
        out.iter_mut().zip(&s.rope.hits).for_each(|(o, h)| o.detail = format!("{h} tirones"));
        table.run.finish(out);
    }
}

pub fn miniature(kit: &mut Kit, kids: &mut Vec<Entity>) -> (Vec3, Vec3, f32, Color) {
    kids.extend(scenery(kit));
    kids.push(kit.toy(rope_geo(), Transform::IDENTITY));
    for (k, (x, i)) in [(-2.4f32, 1usize), (-3.7, 5), (2.4, 0), (3.7, 6)].into_iter().enumerate() {
        let q = Quat::from_rotation_y(-x.signum() * 1.3) * Quat::from_rotation_x(-0.38);
        kids.push(kit.avatar_playing(&dressed(i, [1, 6, 0, 5][k]), xyz(x, 0.0, if k % 2 == 0 { 0.3 } else { -0.3 }).with_rotation(q), Anim::Aim, k as f32));
    }
    (Vec3::new(0.0, 3.0, 8.8), Vec3::new(0.0, 1.4, 0.0), 0.62, hex(0x86d060))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_pull_and_mistakes_cost() {
        let teams = Teams::new(2, 0);
        let (red, blue) = (teams.members(0)[0], teams.members(1)[0]);
        let mut r = Rope::new(2, |_| 0);
        assert_eq!(r.press(&teams, blue, 0, 0.4, |_| 0), Some(true));
        let fast = r.lead;
        assert!(fast > 0.0, "el azul tira hacia su lado");
        assert_ne!(r.lit[blue], 0, "se enciende otro distinto");
        r.press(&teams, red, 0, 1.4, |_| 0);
        assert!(r.lead > 0.0 && r.lead < fast, "acertar tarde tira menos");
        let before = r.lead;
        let wrong = (r.lit[blue] + 1) % 4;
        assert_eq!(r.press(&teams, blue, wrong, 2.0, |_| 0), Some(false));
        assert!(r.lead < before, "equivocarse resta");
        assert_eq!(r.press(&teams, blue, r.lit[blue], 2.3, |_| 0), None, "aún está en el suelo");
        assert_eq!(r.press(&teams, blue, r.lit[blue], 2.7, |_| 0), Some(true));
        assert!(quick(0.3) > quick(0.9) && quick(9.0) > 0.0);
    }

    #[test]
    fn teams_of_any_size_pull_the_same() {
        for n in 2..=8 {
            for seed in 0..6 {
                let teams = Teams::new(n, seed);
                let mut r = Rope::new(n, |_| 0);
                for k in 1..12 {
                    for i in 0..n {
                        r.press(&teams, i, r.lit[i], k as f32 * 0.8, |_| 1);
                    }
                }
                assert!(r.lead.abs() < 0.01, "{n}: {}", r.lead);
            }
        }
    }

    #[test]
    fn it_ends_in_the_mud_or_when_time_is_up() {
        let mut r = Rope::new(2, |_| 0);
        assert_eq!(r.winner(10.0), None);
        r.lead = -REACH;
        assert_eq!(r.winner(10.0), Some(Some(0)), "gana el rojo");
        r.lead = 0.6;
        assert_eq!(r.winner(LIMIT), Some(Some(1)), "a los 30 s, quien va por delante");
        r.lead = 0.0;
        assert_eq!(r.winner(LIMIT), Some(None), "empate");
    }
}
