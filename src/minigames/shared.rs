//! Lo que comparten los minijuegos de la Oleada 2: papeles (uno contra todos, equipos y
//! duelos), gente que se mueve por un escenario con la palanca, puntería sobre el suelo,
//! efectos y piezas grandes de decorado.

use std::f32::consts::{PI, TAU};

use super::decor::*;
use super::table::*;
use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::catalog::Filter;
use crate::input::Motion;
use crate::network::Pad;
use crate::props;
use crate::textures::Tex;
use crate::ui::scenery::MainCamera;

// ---------------------------------------------------------------- Papeles

/// Rojo y azul, con su nombre.
pub const TEAM: [Color; 2] = [hex(0xf0434c), hex(0x2f7bf0)];
pub const TEAM_NAME: [&str; 2] = ["Rojo", "Azul"];

/// Equipo rojo y equipo azul. Con gente impar, cada uno del equipo pequeño vale algo más.
#[derive(Clone, Debug, PartialEq)]
pub struct Teams {
    side: Vec<usize>,
}

impl Teams {
    /// Cada `seed` es un reparto distinto, siempre con una persona de diferencia como mucho.
    pub fn new(n: usize, seed: usize) -> Self {
        let all = Self::splits(n);
        let mask = all[seed % all.len()];
        Self { side: (0..n).map(|i| (mask >> i & 1) as usize).collect() }
    }

    fn splits(n: usize) -> Vec<u32> {
        let half = [n as u32 / 2, (n as u32).div_ceil(2)];
        (1..(1u32 << n) - 1).filter(|m| half.contains(&m.count_ones())).collect()
    }

    pub fn side(&self, i: usize) -> usize {
        self.side[i]
    }

    pub fn members(&self, side: usize) -> Vec<usize> {
        (0..self.side.len()).filter(|i| self.side[*i] == side).collect()
    }

    /// Puesto dentro de su equipo.
    pub fn seat(&self, i: usize) -> usize {
        self.side[..i].iter().filter(|s| **s == self.side[i]).count()
    }

    /// Cuánto pesa el esfuerzo de cada uno: entre todo el equipo siempre suman 1.
    pub fn share(&self, i: usize) -> f32 {
        1.0 / self.side.iter().filter(|s| **s == self.side[i]).count() as f32
    }

    /// Gana un equipo entero, o los dos si empatan.
    pub fn outcomes(&self, winner: Option<usize>, detail: [String; 2]) -> Vec<Outcome> {
        self.side.iter().map(|s| Outcome { place: if winner.is_none_or(|w| w == *s) { 1 } else { 2 }, detail: detail[*s].clone() }).collect()
    }
}

/// Uno contra todos: gana el solitario o ganan los demás.
pub fn versus(n: usize, solo: usize, solo_won: bool, alone: String, rest: impl Fn(usize) -> String) -> Vec<Outcome> {
    (0..n).map(|i| Outcome { place: if (i == solo) == solo_won { 1 } else { 2 }, detail: if i == solo { alone.clone() } else { rest(i) } }).collect()
}

/// Duelo: el público queda detrás de los duelistas.
pub fn duel(n: usize, pair: [usize; 2], winner: Option<usize>, detail: [String; 2]) -> Vec<Outcome> {
    (0..n)
        .map(|i| match pair.iter().position(|p| *p == i) {
            Some(k) => Outcome { place: if winner.is_none_or(|w| w == k) { 1 } else { 2 }, detail: detail[k].clone() },
            None => Outcome { place: 3, detail: "Animando".into() },
        })
        .collect()
}

/// Reparte los papeles de una partida nueva. En un duelo se baten personas si las hay, y en
/// los equipos se reparten entre los dos bandos. `dice(k)` da un número menor que `k`.
pub fn cast(family: Filter, n: usize, human: &[bool], mut dice: impl FnMut(usize) -> usize) -> Option<(usize, usize)> {
    match family {
        Filter::OneVsAll => Some((dice(n), 0)),
        Filter::Duels => {
            let mut pool: Vec<usize> = (0..n).collect();
            let first = dice(n);
            pool.rotate_left(first);
            pool.sort_by_key(|i| !human[*i]);
            Some((pool[0].min(pool[1]), pool[0].max(pool[1])))
        }
        Filter::Teams => {
            let gap = |seed: &usize| {
                let t = Teams::new(n, *seed);
                let count = |s| t.members(s).into_iter().filter(|i| human[*i]).count() as i32;
                (count(0) - count(1)).abs()
            };
            let all: Vec<usize> = (0..Teams::splits(n).len()).collect();
            let best = all.iter().map(gap).min().unwrap_or(0);
            let fair: Vec<usize> = all.into_iter().filter(|s| gap(s) == best).collect();
            Some((fair[dice(fair.len())], 0))
        }
        _ => None,
    }
}

/// El siguiente reparto: otro solitario, otra pareja u otros equipos.
pub fn recast(family: Filter, n: usize, now: (usize, usize)) -> (usize, usize) {
    match family {
        Filter::OneVsAll => ((now.0 + 1) % n, 0),
        Filter::Duels if now.1 + 1 < n => (now.0, now.1 + 1),
        Filter::Duels if now.0 + 2 < n => (now.0 + 1, now.0 + 2),
        Filter::Duels => (0, 1),
        _ => ((now.0 + 1) % Teams::splits(n).len(), 0),
    }
}

/// Lo que se enseña a cada uno en las instrucciones.
pub fn role(run: &Run, i: usize, n: usize) -> Option<(String, Color)> {
    if run.id.family() == Filter::Coop {
        return Some((run.id.coop_role(i).into(), [PINK, VIOLET][i.min(1)]));
    }
    let (a, b) = run.roles?;
    Some(match run.id.family() {
        Filter::OneVsAll if i == a => ("¡Tú contra todos!".into(), PINK),
        Filter::OneVsAll => ("En grupo".into(), SKY),
        Filter::Duels if i == a || i == b => ("Duelista".into(), PINK),
        Filter::Duels => ("Público".into(), GREY),
        _ => {
            let s = Teams::new(n, a).side(i);
            (format!("Equipo {}", TEAM_NAME[s]), TEAM[s])
        }
    })
}

/// Aro de equipo bajo los pies y nombre con su color.
pub fn team_mark(kit: &mut Kit, e: Entity, i: usize, side: usize, session: &Session, height: f32) {
    let mut g = Geo::new();
    g.tex(Tex::Lamp).lathe(Vec3::Y * 0.03, &[(0.62, 0.0), (0.44, 0.0)], 30, TEAM[side]);
    let ring = kit.toy(g, Transform::IDENTITY);
    kit.commands.entity(ring).insert(NotShadowCaster);
    kit.adopt(e, &[ring]);
    let size = if session.len() > 5 { 16.0 } else { 20.0 };
    let t = crate::ui::world::tag(&mut kit.commands, crate::ui::world::WorldLabel::over(e, height), session.name(i), size, TEAM[side], Color::WHITE);
    kit.commands.entity(t).insert(DespawnOnExit(Screen::Minigame));
}

/// Quien mira el duelo, repartido a los lados y de cara al centro.
pub fn audience(kit: &mut Kit, session: &Session, pair: [usize; 2], at: impl Fn(usize) -> Transform) -> Vec<Entity> {
    (0..session.len())
        .filter(|i| !pair.contains(i))
        .enumerate()
        .map(|(k, i)| {
            let e = player(kit, session, i, at(k), if k % 2 == 0 { Anim::Cheer } else { Anim::Wave });
            name_over(kit, e, i, session, 2.3);
            e
        })
        .collect()
}

// ---------------------------------------------------------------- Moverse por la arena

/// Alguien que corre por el suelo. El plano es (x, z), con z hacia la cámara.
#[derive(Clone, Debug, Default)]
pub struct Mover {
    pub at: Vec2,
    pub vel: Vec2,
    /// Hacia dónde mira, en radianes.
    pub face: f32,
    pub out: bool,
    /// Segundos sin poder gobernarse tras un empujón.
    pub stun: f32,
    /// Lo que falta para volver a empujar.
    pub wait: f32,
}

impl Mover {
    pub fn new(at: Vec2) -> Self {
        Self { at, ..default() }
    }

    /// Acelera hacia `stick` (también en el plano del suelo). `grip`: cuánto agarra el piso.
    pub fn drive(&mut self, stick: Vec2, speed: f32, grip: f32, dt: f32) {
        self.stun = (self.stun - dt).max(0.0);
        self.wait = (self.wait - dt).max(0.0);
        let want = if self.stun > 0.0 { Vec2::ZERO } else { stick.clamp_length_max(1.0) * speed };
        let grip = if self.stun > 0.0 { grip * 0.35 } else { grip };
        self.vel += (want - self.vel) * (1.0 - (-grip * dt).exp());
        self.at += self.vel * dt;
        if want.length() > 0.4 {
            self.face = turn_to(self.face, want.x.atan2(want.y), 12.0 * dt);
        }
    }

    /// Lleva el avatar a su sitio, corriendo o quieto.
    pub fn pose(&self, t: &mut Transform, anim: &mut AvatarAnim, y: f32) {
        t.translation = Vec3::new(self.at.x, y, self.at.y);
        t.rotation = Quat::from_rotation_y(self.face);
        if self.stun > 0.15 {
            anim.play(Anim::Slip);
        } else if self.vel.length() > 0.5 {
            anim.play(Anim::Run);
        } else {
            anim.play(Anim::Idle);
        }
    }
}

/// Gira de `a` hacia `b` por el lado corto.
pub fn turn_to(a: f32, b: f32, k: f32) -> f32 {
    let d = (b - a + PI).rem_euclid(TAU) - PI;
    a + d * k.clamp(0.0, 1.0)
}

/// Nadie pisa a nadie: separa a quien se solapa.
pub fn jostle(all: &mut [Mover], r: f32) {
    for i in 1..all.len() {
        let (head, tail) = all.split_at_mut(i);
        let b = &mut tail[0];
        for a in head.iter_mut().filter(|a| !a.out) {
            let d = b.at - a.at;
            let far = d.length();
            if b.out || far >= 2.0 * r {
                continue;
            }
            let out = if far > 1e-3 { d / far } else { Vec2::X };
            let gap = (2.0 * r - far) / 2.0;
            a.at -= out * gap;
            b.at += out * gap;
        }
    }
}

/// Empuja a quien esté al alcance. Devuelve a quién ha dado, o nada si aún no puede.
pub fn shove(all: &mut [Mover], who: usize, reach: f32, power: f32, wait: f32) -> Option<Vec<usize>> {
    if all[who].wait > 0.0 || all[who].out || all[who].stun > 0.0 {
        return None;
    }
    all[who].wait = wait;
    let from = all[who].at;
    let mut hit = vec![];
    for (j, m) in all.iter_mut().enumerate() {
        let d = m.at - from;
        if j != who && !m.out && d.length() < reach {
            m.vel = d.normalize_or(Vec2::X) * power;
            m.stun = 0.45;
            hit.push(j);
        }
    }
    Some(hit)
}

/// Sitios en corro, el primero al frente.
pub fn ring(n: usize, r: f32) -> Vec<Vec2> {
    (0..n).map(|i| Vec2::from_angle(PI / 2.0 + i as f32 / n as f32 * TAU) * r).collect()
}

/// Palanca para ir de `from` a `to`, frenando al llegar.
pub fn seek(from: Vec2, to: Vec2) -> Vec2 {
    let d = to - from;
    if d.length() < 0.12 { Vec2::ZERO } else { d.normalize() * (d.length() / 0.6).min(1.0) }
}

impl Table<'_, '_> {
    /// Palanca de una persona, ya en el plano del suelo.
    pub fn stick(&self, i: usize) -> Vec2 {
        let v = self.tilt(i);
        if v.length() < 0.12 { Vec2::ZERO } else { Vec2::new(v.x, -v.y) }
    }

    pub fn joystick(&mut self, i: usize, text: impl Into<String>, on: bool, action: Option<(&str, bool)>) {
        self.pad(i, text, on, Pad::Joystick { action: action.map(|a| a.0.into()), ready: action.is_none_or(|a| a.1) });
    }
}

// ---------------------------------------------------------------- Puntería sobre el suelo

/// Trozo de suelo que representa el mapa táctil: centro y mitad de cada lado.
#[derive(Resource, Clone, Copy)]
pub struct AimPlane {
    pub center: Vec3,
    pub half: Vec2,
}

impl AimPlane {
    /// Del mapa (de -1 a 1, con y hacia arriba) al suelo (x, z).
    pub fn ground(&self, aim: Vec2) -> Vec2 {
        Vec2::new(self.center.x + aim.x * self.half.x, self.center.z - aim.y * self.half.y)
    }

    fn unground(&self, p: Vec3) -> Vec2 {
        Vec2::new((p.x - self.center.x) / self.half.x, (self.center.z - p.z) / self.half.y).clamp(-Vec2::ONE, Vec2::ONE)
    }
}

/// En el PC, el jugador 1 señala con el ratón sobre el propio escenario.
fn mouse_aim(
    plane: Option<Res<AimPlane>>,
    run: Res<Run>,
    session: Res<Session>,
    seats: Res<Seats>,
    views: Res<PhoneViews>,
    window: Query<&Window>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    mut motion: ResMut<Motion>,
    mut last: Local<Option<Vec2>>,
) {
    let aiming = matches!(&views.0[0], Some(PhoneView::Pad { pad: Pad::Arena { .. }, .. }));
    let (Some(plane), Ok(w), Ok((cam, view))) = (plane, window.single(), camera.single()) else { return };
    let now = w.cursor_position();
    if !aiming || run.phase != Phase::Play || seats.0[0].online() || run.bot(&session, &seats, 0) || now == *last {
        return;
    }
    *last = now;
    let ray = now.and_then(|p| cam.viewport_to_world(view, p).ok());
    if let Some(p) = ray.and_then(|r| Some(r.get_point(r.intersect_plane(plane.center, InfinitePlane3d::new(Vec3::Y))?))) {
        motion.aim[0] = plane.unground(p);
    }
}

// ---------------------------------------------------------------- Efectos

/// Cae despacio y vuelve a empezar arriba: nieve, hojas, chispas.
#[derive(Component)]
pub struct Flake {
    pub velocity: Vec3,
    pub low: f32,
    pub high: f32,
}

/// Late como una llama.
#[derive(Component)]
pub struct Flicker(pub Vec3, pub f32);

fn ambience(time: Res<Time>, mut flakes: Query<(&Flake, &mut Transform)>, mut flames: Query<(&Flicker, &mut Transform), Without<Flake>>) {
    let (dt, now) = (time.delta_secs(), time.elapsed_secs());
    for (f, mut t) in &mut flakes {
        t.translation += f.velocity * dt;
        t.translation.x += 0.35 * (now * 0.9 + t.translation.z * 3.0).sin() * dt;
        if t.translation.y < f.low {
            t.translation.y = f.high;
        } else if t.translation.y > f.high {
            t.translation.y = f.low;
        }
    }
    for (f, mut t) in &mut flames {
        let k = (now * 9.0 + f.1).sin() * 0.12 + (now * 23.0 + f.1 * 2.0).sin() * 0.06;
        t.scale = f.0 * Vec3::new(1.0 - k * 0.5, 1.0 + k, 1.0 - k * 0.5);
    }
}

/// Zambullida: surtidor y espuma.
pub fn splash(kit: &mut Kit, at: Vec3) {
    burst(kit, at, hex(0xeaf9ff), 22, 0.16, 5.0);
    burst(kit, at, hex(0x7fd0f2), 12, 0.22, 3.4);
    sfx(&mut kit.commands, Sfx::Splash);
}

/// Humareda blandita.
pub fn smoke(kit: &mut Kit, at: Vec3, c: Color, size: f32) {
    burst(kit, at, c, 12, 0.34 * size, 2.0 * size);
    burst(kit, at + Vec3::Y * 0.3 * size, lighten(c, 0.35), 8, 0.26 * size, 1.5 * size);
}

/// Explosión de dibujos animados: fogonazo, chispas y humo.
pub fn boom(kit: &mut Kit, at: Vec3, size: f32) {
    burst(kit, at, hex(0xffd23f), 16, 0.3 * size, 5.0 * size);
    burst(kit, at, hex(0xff6a1f), 14, 0.36 * size, 3.8 * size);
    smoke(kit, at + Vec3::Y * 0.4, hex(0x6a6470), size * 1.1);
    sfx(&mut kit.commands, Sfx::Burst);
    sfx(&mut kit.commands, Sfx::Quake);
}

/// Copos (o chispas, si suben) por todo el escenario.
pub fn flurry(kit: &mut Kit, n: usize, c: Color, half: Vec3, fall: f32, size: f32) -> Vec<Entity> {
    let [r, green, b, _] = c.to_srgba().to_u8_array().map(usize::from);
    let mesh = kit.cached_kind("copo", r << 16 | green << 8 | b, || {
        let mut g = Geo::new();
        g.ellipsoid_res(Vec3::ZERO, Vec3::ONE, c, 8, 6);
        g
    });
    let m = kit.mats.glow.clone();
    (0..n)
        .map(|k| {
            let at = Vec3::new((dice(k) * 2.0 - 1.0) * half.x, dice(k + 400) * half.y, (dice(k + 800) * 2.0 - 1.0) * half.z);
            let s = size * (0.6 + 0.8 * dice(k + 77));
            kit.commands
                .spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(m.clone()),
                    Transform::from_translation(at).with_scale(Vec3::splat(s)),
                    Flake { velocity: Vec3::new(0.2 * dice(k + 5), -fall * (0.7 + 0.6 * dice(k + 9)), 0.0), low: -0.2, high: half.y },
                    NotShadowCaster,
                ))
                .id()
        })
        .collect()
}

// ---------------------------------------------------------------- Decorado grande

/// Mar o río animado a la altura `y`. `calm` baja la profundidad (y el color) cerca del centro.
pub fn water(kit: &mut Kit, y: f32, half: Vec2, calm: f32) -> Entity {
    let mut g = Geo::new();
    g.tex(Tex::Water).surface(40, 40, false, |u, v| Vec3::new((u * 2.0 - 1.0) * half.x, y, (1.0 - 2.0 * v) * half.y), |_, _| Color::WHITE);
    g.weigh(|p, _| Vec4::new(((Vec2::new(p.x, p.z).length() - calm) / (calm * 1.4 + 6.0)).clamp(0.12, 1.0), 0.0, 0.0, 1.0));
    let m = kit.mats.sea.clone();
    kit.geo(g, &m, Transform::IDENTITY)
}

/// Llama viva; con `power`, también alumbra.
pub fn flame(kit: &mut Kit, at: Vec3, size: f32, power: f32, kids: &mut Vec<Entity>) {
    let glow = kit.mats.glow.clone();
    let s = Vec3::splat(size);
    let e = kit.geo(props::flame(), &glow, Transform::from_translation(at).with_scale(s));
    kit.commands.entity(e).insert((Flicker(s, at.x * 3.0 + at.z), NotShadowCaster));
    kids.push(e);
    if power > 0.0 {
        kids.push(lamp(kit, at + Vec3::Y * 0.5 * size, hex(0xffa648), power, 12.0));
    }
}

/// Valla de postes y dos travesaños.
pub fn fence(g: &mut Geo, a: Vec3, b: Vec3, h: f32, c: Color) {
    let n = (a.distance(b) / 1.3).ceil().max(1.0) as usize;
    g.tex(Tex::Wood);
    for k in 0..=n {
        let p = a.lerp(b, k as f32 / n as f32);
        g.capsule(p, p + Vec3::Y * h, 0.07, 0.06, c);
    }
    for y in [0.42, 0.82] {
        g.capsule(a + Vec3::Y * h * y, b + Vec3::Y * h * y, 0.045, 0.045, lighten(c, 0.12));
    }
}

/// Bandera en su mástil, ondeando hacia +X.
pub fn flag(c: Color, h: f32) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Wood).capsule(Vec3::ZERO, Vec3::Y * h, 0.06, 0.05, CREAM);
    g.tex(Tex::Plain).ball(Vec3::Y * (h + 0.06), 0.1, GOLD);
    g.tex(Tex::Cloth).surface(12, 5, false, |u, v| Vec3::new(u * h * 0.42, h - 0.08 - (1.0 - v) * h * 0.27, 0.07 * (u * 7.0).sin() * u), |_, _| c);
    g.surface(12, 5, false, |u, v| Vec3::new((1.0 - u) * h * 0.42, h - 0.08 - (1.0 - v) * h * 0.27, 0.07 * ((1.0 - u) * 7.0).sin() * (1.0 - u) - 0.01), |_, _| darken(c, 0.08));
    g
}

/// Prado con ondulaciones suaves, plano en el centro.
pub fn meadow(g: &mut Geo, t: Tex, y: f32, flat: f32, r: f32, c: Color) {
    g.tex(t).surface(56, 24, true, |u, v| {
        let (a, d) = (-u * TAU, (1.0 - v) * r);
        let k = ((d - flat) / 14.0).clamp(0.0, 1.0);
        Vec3::new(a.cos() * d, y + k * (0.5 * (a * 5.0 + d * 0.3).sin() + 0.4 * (a * 9.0).cos() + 0.3), a.sin() * d)
    }, move |p, _| mix(c, darken(c, 0.14), 0.5 + 0.5 * (p.x * 0.33 + (p.z * 0.27).sin() * 2.0).sin()));
}

/// Globo aerostático o dirigible sencillo, con su cesta.
pub fn blimp(c: Color) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Cloth).ellipsoid(Vec3::Y * 1.2, Vec3::new(2.1, 0.95, 0.95), c);
    for k in 0..3 {
        g.torus_oriented(Vec3::new(-0.9 + k as f32 * 0.9, 1.2, 0.0), Quat::from_rotation_z(PI / 2.0), [0.87, 0.95, 0.87][k], 0.035, CREAM);
    }
    for q in 0..4 {
        let a = q as f32 * PI / 2.0;
        g.prism(&[Vec2::new(0.0, 0.0), Vec2::new(0.75, 0.3), Vec2::new(0.75, 0.85), Vec2::new(0.1, 0.75)], 0.05, Transform::from_xyz(1.45, 1.2, 0.0).with_rotation(Quat::from_rotation_x(a)), darken(c, 0.12));
    }
    g.tex(Tex::Wood).rounded_box(Vec3::Y * -0.05, Vec3::new(0.7, 0.26, 0.36), 0.08, WALNUT);
    g.rounded_box(Vec3::Y * 0.2, Vec3::new(0.76, 0.05, 0.42), 0.04, OAK);
    for (x, z) in [(-0.55, -0.3), (0.55, -0.3), (-0.55, 0.3), (0.55, 0.3)] {
        g.capsule(Vec3::new(x, 0.2, z), Vec3::new(x * 1.1, 0.65, z), 0.02, 0.02, COAL);
    }
    g
}

/// Sombra redonda de aviso para lo que va a caer.
pub fn target_ring(kit: &mut Kit, c: Color) -> Entity {
    let m = kit.material("aviso", c, |c| StandardMaterial { base_color: c.with_alpha(0.5), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    let mut g = Geo::new();
    g.disc(Vec3::Y * 0.01, 0.92, Color::WHITE).lathe(Vec3::Y * 0.03, &[(1.0, 0.0), (0.86, 0.0)], 36, Color::WHITE);
    let e = kit.geo(g, &m, Transform::from_scale(Vec3::splat(1e-3)));
    kit.commands.entity(e).insert(NotShadowCaster);
    e
}

/// Esconde algo sin borrarlo.
pub const HIDDEN: Vec3 = Vec3::splat(1e-3);

/// Corazones de vida en fila, centrados en el origen: devuelve uno por vida.
pub fn hearts(kit: &mut Kit, n: usize, at: Vec3, s: f32, c: Color) -> Vec<Entity> {
    let h = s * 0.68;
    row(n, h * 2.1).into_iter().map(|x| kit.toy(props::heart(c), Transform::from_translation(at + Vec3::X * x).with_scale(Vec3::splat(h)))).collect()
}

/// Bola translúcida de radio `r` con franjas de su color, para que se note que rueda.
pub fn shell(kit: &mut Kit, c: Color, r: f32, at: Transform) -> Entity {
    let clear = kit.material("pompa", c, |c| StandardMaterial { base_color: lighten(c, 0.3).with_alpha(0.42), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.75, reflectance: 0.2, ..default() });
    let mut g = Geo::new();
    g.ellipsoid(Vec3::ZERO, Vec3::splat(r), Color::WHITE);
    let ball = kit.geo(g, &clear, at);
    let mut bands = Geo::new();
    for (k, q) in [Quat::IDENTITY, Quat::from_rotation_x(PI / 2.0), Quat::from_rotation_z(PI / 2.0)].into_iter().enumerate() {
        bands.tex(Tex::Cloth).torus_oriented(Vec3::ZERO, q, r, 0.055, if k == 0 { Color::WHITE } else { c });
    }
    for s in [-1.0f32, 1.0] {
        bands.tex(Tex::Cloth).ellipsoid(Vec3::X * s * r * 0.97, Vec3::new(0.05, 0.2, 0.2), c);
    }
    let b = kit.toy(bands, Transform::IDENTITY);
    kit.commands.entity(ball).insert(NotShadowCaster);
    kit.adopt(ball, &[b]);
    ball
}

/// Gaviota planeando hacia +X.
pub fn gull() -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).ellipsoid(Vec3::ZERO, Vec3::new(0.34, 0.1, 0.1), Color::WHITE).ball(Vec3::new(0.32, 0.05, 0.0), 0.09, Color::WHITE);
    g.cone(Vec3::new(0.4, 0.03, 0.0), 0.035, 0.06, hex(0xff9a2e));
    for s in [-1.0f32, 1.0] {
        g.tube(&[Vec3::new(0.05, 0.05, s * 0.05), Vec3::new(0.0, 0.24, s * 0.42), Vec3::new(-0.12, 0.16, s * 0.85)], 0.05, hex(0xe8eef5));
    }
    g
}

/// Clasifica por aguante: `None` es que sigue en pie, y si no, cuándo cayó.
pub fn last_standing(out: &[Option<f32>]) -> Vec<Outcome> {
    let score: Vec<f32> = out.iter().map(|o| -o.unwrap_or(f32::MAX)).collect();
    places(&score)
        .into_iter()
        .zip(out)
        .map(|(place, o)| Outcome { place, detail: o.map_or("¡En pie!".into(), |t| format!("{} s", decimal(t, 1))) })
        .collect()
}

pub fn plugin(app: &mut App) {
    app.add_systems(Update, (ambience, super::decor::take_off.run_if(in_state(Screen::Minigame)))).add_systems(Update, mouse_aim.before(MinigameSet::Play).run_if(in_state(Screen::Minigame)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teams_split_any_party_from_two_to_eight() {
        for n in 2..=8 {
            for seed in 0..Teams::splits(n).len() * 2 {
                let t = Teams::new(n, seed);
                let (a, b) = (t.members(0), t.members(1));
                assert_eq!(a.len() + b.len(), n);
                assert!(a.len().abs_diff(b.len()) <= 1 && !a.is_empty() && !b.is_empty(), "{n} {seed}");
                // El esfuerzo de los dos equipos vale lo mismo, sean los que sean.
                for side in [a, b] {
                    assert!((side.iter().map(|i| t.share(*i)).sum::<f32>() - 1.0).abs() < 1e-5);
                    assert!(side.iter().enumerate().all(|(k, i)| t.seat(*i) == k));
                }
            }
            // Dando vueltas salen todos los repartos.
            let all: std::collections::HashSet<_> = (0..Teams::splits(n).len()).map(|s| Teams::new(n, s).side).collect();
            assert_eq!(all.len(), Teams::splits(n).len());
        }
        let t = Teams::new(3, 0);
        let o = t.outcomes(Some(1), ["a".into(), "b".into()]);
        assert!((0..3).all(|i| o[i].place == if t.side(i) == 1 { 1 } else { 2 }));
        assert!(t.outcomes(None, default()).iter().all(|o| o.place == 1));
    }

    #[test]
    fn roles_prefer_people_and_rotate() {
        let human = [false, true, false, true];
        for k in 0..4 {
            assert_eq!(cast(Filter::Duels, 4, &human, |n| k % n), Some((1, 3)), "se baten las personas");
            let (seed, _) = cast(Filter::Teams, 4, &human, |n| k % n).unwrap();
            let t = Teams::new(4, seed);
            assert_ne!(t.side(1), t.side(3), "una persona en cada equipo");
        }
        assert_eq!(cast(Filter::Everyone, 4, &human, |_| 0), None);
        for n in 2..=8 {
            // Dando vueltas, a todos les toca ser el solitario y salen todas las parejas.
            let mut now = (0, 0);
            let solos: std::collections::HashSet<_> = (0..n).map(|_| { now = recast(Filter::OneVsAll, n, now); now.0 }).collect();
            assert_eq!(solos.len(), n);
            let mut now = (0, 1);
            let pairs: std::collections::HashSet<_> = (0..n * (n - 1) / 2).map(|_| { now = recast(Filter::Duels, n, now); assert!(now.0 < now.1 && now.1 < n); now }).collect();
            assert_eq!(pairs.len(), n * (n - 1) / 2);
        }
    }

    #[test]
    fn everybody_gets_a_place() {
        for n in 2..=8 {
            let o = versus(n, n - 1, true, "solo".into(), |_| "grupo".into());
            assert!(o.len() == n && o[n - 1].place == 1 && o[..n - 1].iter().all(|x| x.place == 2));
            let o = duel(n, [0, 1], Some(1), ["a".into(), "b".into()]);
            assert!(o.len() == n && o[0].place == 2 && o[1].place == 1 && o[2..].iter().all(|x| x.place == 3));
        }
    }

    #[test]
    fn whoever_lasts_longest_wins() {
        let o = last_standing(&[Some(3.0), None, Some(8.25), None]);
        assert_eq!(o.iter().map(|o| o.place).collect::<Vec<_>>(), [4, 1, 3, 1]);
        assert_eq!(o[2].detail, "8,2 s");
    }

    #[test]
    fn pushing_moves_others_and_needs_a_rest() {
        let mut m = vec![Mover::new(Vec2::ZERO), Mover::new(Vec2::X), Mover::new(Vec2::X * 5.0)];
        assert_eq!(shove(&mut m, 0, 1.6, 6.0, 1.0), Some(vec![1]));
        assert_eq!(shove(&mut m, 0, 1.6, 6.0, 1.0), None, "aún se está recargando");
        assert!(m[1].vel.x > 5.0 && m[1].stun > 0.0 && m[2].vel == Vec2::ZERO);
        for _ in 0..90 {
            m.iter_mut().for_each(|m| m.drive(Vec2::X, 4.0, 8.0, 0.016));
        }
        assert!((m[0].vel.x - 4.0).abs() < 0.1 && m[0].wait == 0.0 && (m[0].face - PI / 2.0).abs() < 0.1);
        let mut close = vec![Mover::new(Vec2::ZERO), Mover::new(Vec2::ZERO)];
        jostle(&mut close, 0.4);
        assert!((close[0].at.distance(close[1].at) - 0.8).abs() < 1e-4);
    }

    #[test]
    fn the_touch_map_covers_the_floor() {
        let p = AimPlane { center: Vec3::new(1.0, 0.0, 2.0), half: Vec2::new(4.0, 3.0) };
        assert_eq!(p.ground(Vec2::ONE), Vec2::new(5.0, -1.0));
        assert_eq!(p.unground(Vec3::new(5.0, 0.0, -1.0)), Vec2::ONE);
        assert_eq!(p.unground(Vec3::new(90.0, 0.0, 2.0)), Vec2::new(1.0, 0.0));
    }
}
