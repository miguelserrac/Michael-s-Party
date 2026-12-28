//! Ring sísmico: salta las ondas ajenas y lanza las tuyas con el salto bomba.
//!
//! `Sim` es la simulación pura (sin Bevy); el resto solo la dibuja.

use bevy::prelude::*;

use super::*;
use crate::avatar::{Anim, AvatarAnim};
use crate::props;
use crate::ui::world::{WorldLabel, tag};

pub const RADIUS: f32 = 6.0;
const STAND: f32 = 5.1;
const JUMP: f32 = 7.2;
const GRAVITY: f32 = 16.5;
const SLAM: f32 = 15.0;
/// Por encima de esta altura las ondas pasan por debajo.
const CLEAR: f32 = 0.28;
/// Tras una bomba se tarda en poder saltar otra vez: atacar tiene riesgo.
const RECOVER: f32 = 0.42;
/// A partir de aquí el propio ring lanza ondas, cada vez más seguidas.
const SUDDEN: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Body {
    Ground,
    Air,
    Slam,
    Recover(f32),
    Out,
}

#[derive(Clone, Debug)]
pub struct Fighter {
    pub pos: Vec2,
    pub y: f32,
    pub vy: f32,
    pub body: Body,
    pub out_at: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Wave {
    pub id: u32,
    pub origin: Vec2,
    pub r: f32,
    pub speed: f32,
    /// `None` si la lanza el propio ring.
    pub owner: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Wave(u32),
    /// Jugador golpeado y dirección en la que sale volando.
    Hit(usize, Vec2),
}

#[derive(Clone, Debug)]
pub struct Sim {
    pub t: f32,
    pub fighters: Vec<Fighter>,
    pub waves: Vec<Wave>,
    next_id: u32,
    next_center: f32,
}

impl Sim {
    pub fn new(n: usize) -> Self {
        let fighters = (0..n)
            .map(|i| {
                // El jugador 1 abajo, de cara a la cámara el resto.
                let a = std::f32::consts::FRAC_PI_2 + i as f32 / n as f32 * std::f32::consts::TAU;
                Fighter { pos: Vec2::from_angle(a) * STAND, y: 0.0, vy: 0.0, body: Body::Ground, out_at: None }
            })
            .collect();
        Self { t: 0.0, fighters, waves: vec![], next_id: 0, next_center: SUDDEN }
    }

    pub fn alive(&self) -> usize {
        self.fighters.iter().filter(|f| f.out_at.is_none()).count()
    }

    pub fn over(&self) -> bool {
        self.alive() <= 1
    }

    /// Un toque: salta desde el suelo o cae en bomba si ya está en el aire.
    pub fn tap(&mut self, i: usize) {
        let f = &mut self.fighters[i];
        match f.body {
            Body::Ground => {
                f.vy = JUMP;
                f.body = Body::Air;
            }
            Body::Air if f.y > 0.15 => {
                f.vy = -SLAM;
                f.body = Body::Slam;
            }
            _ => {}
        }
    }

    fn wave(&mut self, origin: Vec2, owner: Option<usize>, events: &mut Vec<Event>) {
        let speed = 5.6 + (self.t * 0.07).min(4.0);
        self.waves.push(Wave { id: self.next_id, origin, r: 0.3, speed, owner });
        events.push(Event::Wave(self.next_id));
        self.next_id += 1;
    }

    pub fn step(&mut self, dt: f32) -> Vec<Event> {
        let mut events = Vec::new();
        self.t += dt;
        for i in 0..self.fighters.len() {
            let f = &mut self.fighters[i];
            match &mut f.body {
                Body::Air | Body::Slam => {
                    if f.body == Body::Air {
                        f.vy -= GRAVITY * dt;
                    }
                    f.y += f.vy * dt;
                    if f.y <= 0.0 {
                        f.y = 0.0;
                        f.vy = 0.0;
                        if f.body == Body::Slam {
                            f.body = Body::Recover(RECOVER);
                            let pos = f.pos;
                            self.wave(pos, Some(i), &mut events);
                        } else {
                            f.body = Body::Ground;
                        }
                    }
                }
                Body::Recover(left) => {
                    *left -= dt;
                    if *left <= 0.0 {
                        f.body = Body::Ground;
                    }
                }
                Body::Ground | Body::Out => {}
            }
        }
        if self.t >= self.next_center {
            let gap = (3.2 - (self.t - SUDDEN) * 0.055).max(0.55);
            self.next_center = self.t + gap;
            self.wave(Vec2::ZERO, None, &mut events);
        }
        let now = self.t;
        for w in &mut self.waves {
            let before = w.r;
            w.r += w.speed * dt;
            for (i, f) in self.fighters.iter_mut().enumerate() {
                let d = f.pos.distance(w.origin);
                let crossed = d > before && d <= w.r;
                if crossed && w.owner != Some(i) && f.out_at.is_none() && f.y < CLEAR {
                    f.out_at = Some(now);
                    f.body = Body::Out;
                    let away = (f.pos - w.origin).normalize_or(f.pos.normalize_or(Vec2::Y));
                    // Siempre hacia fuera del ring.
                    let dir = (away + f.pos.normalize_or(Vec2::Y) * 1.2).normalize_or(Vec2::Y);
                    events.push(Event::Hit(i, dir));
                }
            }
        }
        self.waves.retain(|w| w.r < RADIUS * 2.1);
        events
    }

    /// Más tiempo en pie es mejor; caer a la vez es empate.
    pub fn outcomes(&self) -> Vec<Outcome> {
        let score: Vec<f32> = self.fighters.iter().map(|f| -f.out_at.unwrap_or(f32::INFINITY)).collect();
        places(&score)
            .into_iter()
            .zip(&self.fighters)
            .map(|(place, f)| Outcome {
                place,
                detail: match f.out_at {
                    None => "¡Último en pie!".into(),
                    Some(t) => format!("Aguantó {} s", decimal(t, 1)),
                },
            })
            .collect()
    }
}

/// Reflejos de la CPU: decide una vez por onda si la ve y con cuánta antelación salta.
#[derive(Clone, Debug)]
pub struct Bot {
    difficulty: Difficulty,
    /// (onda, antelación con la que saltará; `None` = despistado).
    seen: Vec<(u32, Option<f32>)>,
    next_attack: f32,
    slam_at: Option<f32>,
}

impl Bot {
    pub fn new(difficulty: Difficulty) -> Self {
        Self { difficulty, seen: vec![], next_attack: 0.8 + 2.5 * rand::random::<f32>(), slam_at: None }
    }

    pub fn wants_tap(&mut self, sim: &Sim, i: usize) -> bool {
        let f = &sim.fighters[i];
        if f.out_at.is_some() {
            return false;
        }
        let (miss, noise) = self.difficulty.pick((0.2, 0.13), (0.09, 0.075), (0.035, 0.04));
        let mut soon = f32::INFINITY;
        let mut dodge = false;
        for w in sim.waves.iter().filter(|w| w.owner != Some(i)) {
            let eta = (f.pos.distance(w.origin) - w.r) / w.speed;
            if eta < 0.0 {
                continue;
            }
            let plan = match self.seen.iter().find(|s| s.0 == w.id) {
                Some(s) => s.1,
                None => {
                    let lead = (rand::random::<f32>() > miss).then(|| gauss(0.34, noise));
                    self.seen.push((w.id, lead));
                    lead
                }
            };
            soon = soon.min(eta);
            dodge |= plan.is_some_and(|lead| eta <= lead);
        }
        self.seen.retain(|s| sim.waves.iter().any(|w| w.id == s.0));
        match f.body {
            Body::Ground if dodge => true,
            Body::Ground if sim.t >= self.next_attack && soon > 1.1 => {
                self.next_attack = sim.t + self.difficulty.pick(3.2, 2.4, 1.7) * (0.6 + 0.9 * rand::random::<f32>());
                self.slam_at = Some(sim.t + 0.22 + 0.2 * rand::random::<f32>());
                true
            }
            Body::Air => match self.slam_at {
                // No se lanza si justo llega una onda.
                Some(t) if sim.t >= t => {
                    self.slam_at = None;
                    soon > 0.55
                }
                _ => false,
            },
            _ => false,
        }
    }
}

#[derive(Resource)]
struct Ring {
    sim: Sim,
    bots: Vec<Bot>,
    wave_material: Handle<StandardMaterial>,
    /// Segundos desde que solo queda uno.
    ending: f32,
}

#[derive(Component)]
struct WaveView(u32);
#[derive(Component)]
struct Flying(Vec3);
#[derive(Component)]
struct Splash(f32);

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Minigame), setup.in_set(MinigameSet::Setup).run_if(is(MinigameId::SeismicRing)))
        .add_systems(Update, (play, flying).chain().in_set(MinigameSet::Play).run_if(playing(MinigameId::SeismicRing)));
}

fn setup(mut kit: Kit, session: Res<Session>, lobby: Res<Lobby>, mut rig: ResMut<CameraRig>) {
    let root = scene_root(&mut kit);
    sky(&mut kit, root, hex(0xdaf6ff), hex(0x3fb4ff), 2.0);
    let mut kids = Vec::new();
    let mut sea = Geo::new();
    // Rojo del vértice = profundidad: la espuma rompe contra el ring.
    let r = |v: f32| 5.0 + 215.0 * (1.0 - v).powi(3);
    sea.surface(96, 40, true, |u, v| { let p = Vec2::from_angle(-u * std::f32::consts::TAU) * r(v); Vec3::new(p.x, -3.0, p.y) }, |_, _| Color::WHITE);
    sea.weigh(|p, _| Vec4::new(((p.xz().length() - 7.0) / 9.0).clamp(0.0, 1.0), 0.0, 0.0, 1.0));
    let water = kit.mats.sea.clone();
    kids.push(kit.geo(sea, &water, Transform::IDENTITY));
    let gloss = kit.mats.satin.clone();
    kids.push(kit.geo(props::ring(RADIUS), &gloss, Transform::IDENTITY));
    for (i, (x, y, z)) in [(-12.0, 1.0, -9.0), (12.5, 0.4, -10.0), (-9.0, -2.3, 5.0), (10.0, -2.2, 4.0), (1.0, 1.8, -17.0)].into_iter().enumerate() {
        kids.push(kit.toy(props::cloud(0), Transform::from_xyz(x, y, z).with_scale(Vec3::splat(1.5 + 0.2 * i as f32))));
    }
    let sim = Sim::new(session.len());
    for (i, p) in session.players.iter().enumerate() {
        let f = &sim.fighters[i];
        let at = Vec3::new(f.pos.x, 0.0, f.pos.y);
        let look = Quat::from_rotation_y((-at.x).atan2(-at.z));
        let a = kit.avatar_playing(&p.spec, Transform::from_translation(at).with_rotation(look).with_scale(Vec3::splat(1.12)), Anim::Idle, i as f32);
        kit.commands.entity(a).insert(Actor(i));
        kids.push(a);
        let mut g = Geo::new();
        g.lathe(Vec3::ZERO, &[(0.62, 0.0), (0.46, 0.0)], 32, PLAYER_COLORS[i]);
        let glow = kit.mats.glow.clone();
        kids.push(kit.geo(g, &glow, Transform::from_translation(at + Vec3::Y * 0.015)));
        let e = tag(&mut kit.commands, WorldLabel::over(a, 2.35), &p.spec.name, 21.0, accent(i), Color::WHITE);
        kit.commands.entity(e).insert((DespawnOnExit(Screen::Minigame), NameTag(i)));
    }
    kit.adopt(root, &kids);
    rig.cut_to(Vec3::new(0.0, 11.5, 14.6), Vec3::new(0.0, 0.1, 0.75), 0.58);
    let wave_material = kit.materials.add(StandardMaterial { unlit: true, alpha_mode: AlphaMode::Blend, cull_mode: None, ..default() });
    kit.commands.insert_resource(Ring {
        bots: (0..sim.fighters.len()).map(|_| Bot::new(lobby.difficulty)).collect(),
        sim,
        wave_material,
        ending: 0.0,
    });
}

/// Cresta de anchura constante cuyo filo exterior es justo el que golpea, recortada
/// en el borde de la lona.
fn wave_geo(w: &Wave) -> Geo {
    let c = w.owner.map_or(hex(0xff5a4a), |i| PLAYER_COLORS[i]);
    let rows = [
        (-1.1, 0.0, c.with_alpha(0.0)),
        (-0.42, 0.34, c.with_alpha(0.8)),
        (-0.16, 0.5, lighten(c, 0.6).with_alpha(0.95)),
        (0.0, 0.0, darken(c, 0.12).with_alpha(0.95)),
    ];
    let mut g = Geo::new();
    for pair in rows.windows(2) {
        for (k, segment) in [(0.0, 0.5), (0.5, 1.0)].into_iter().enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let shade = mix(a.2, b.2, k as f32 * 0.5 + 0.25);
            g.surface(
                72,
                1,
                true,
                |u, v| {
                    let t = segment.0 + (segment.1 - segment.0) * v;
                    let r = (w.r + a.0 + (b.0 - a.0) * t).max(0.0);
                    let p = w.origin + Vec2::from_angle(-u * std::f32::consts::TAU) * r;
                    let q = p.clamp_length_max(RADIUS - 0.12);
                    let y = if p == q { a.1 + (b.1 - a.1) * t } else { 0.0 };
                    Vec3::new(q.x, 0.03 + y, q.y)
                },
                |_, _| shade,
            );
        }
    }
    g
}

#[derive(Component)]
struct NameTag(usize);

fn play(
    mut kit: Kit,
    time: Res<Time>,
    mut run: ResMut<Run>,
    mut ring: ResMut<Ring>,
    session: Res<Session>,
    seats: Res<Seats>,
    mut records: ResMut<Records>,
    mut rig: ResMut<CameraRig>,
    mut views: ResMut<PhoneViews>,
    mut presses: MessageReader<Press>,
    mut actors: Query<(Entity, &Actor, &mut Transform, &mut AvatarAnim)>,
    waves: Query<(Entity, &WaveView, &Mesh3d)>,
    tags: Query<(Entity, &NameTag)>,
) {
    let ring = &mut *ring;
    let n = session.len();
    for Press(i) in presses.read() {
        if *i < n && !session.automatic(&seats, *i) {
            ring.sim.tap(*i);
        }
    }
    // Paso fijo pequeño: el resultado no depende de los fotogramas por segundo.
    let mut left = time.delta_secs().min(0.25);
    let mut events = Vec::new();
    while left > 0.0 && ring.ending == 0.0 {
        let dt = left.min(1.0 / 120.0);
        left -= dt;
        for i in 0..n {
            if session.automatic(&seats, i) && ring.bots[i].wants_tap(&ring.sim, i) {
                ring.sim.tap(i);
            }
        }
        events.extend(ring.sim.step(dt));
        if ring.sim.over() {
            break;
        }
    }
    for e in events {
        match e {
            Event::Wave(id) => {
                let Some(w) = ring.sim.waves.iter().find(|w| w.id == id) else { continue };
                let mesh = kit.meshes.add(wave_geo(w).build());
                kit.commands.spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(ring.wave_material.clone()),
                    Transform::IDENTITY,
                    WaveView(id),
                    bevy::light::NotShadowCaster,
                    SceneRoot,
                    DespawnOnExit(Screen::Minigame),
                ));
                rig.shake = rig.shake.max(0.14);
                sfx(&mut kit.commands, Sfx::Quake);
                let at = Vec3::new(w.origin.x, 0.1, w.origin.y);
                burst(&mut kit, at, w.owner.map_or(hex(0xff8a7a), accent), 14, 0.13, 2.6);
            }
            Event::Hit(i, dir) => {
                for (e, a, _, mut anim) in &mut actors {
                    if a.0 == i {
                        anim.play(Anim::Tumble);
                        kit.commands.entity(e).insert(Flying(Vec3::new(dir.x * 7.5, 9.5, dir.y * 7.5)));
                    }
                }
                tags.iter().filter(|t| t.1.0 == i).for_each(|t| kit.commands.entity(t.0).despawn());
                rig.shake = 0.24;
                sfx(&mut kit.commands, Sfx::Bonk);
                jolt(&mut kit, i);
                let p = ring.sim.fighters[i].pos;
                let at = Vec3::new(p.x, 0.9, p.y);
                burst(&mut kit, at, hex(0xffd23a), 18, 0.11, 4.0);
                let t = tag(&mut kit.commands, WorldLabel::point(at + Vec3::Y * 1.8), "¡Fuera!", 34.0, accent(i), Color::WHITE);
                kit.commands.entity(t).insert((Ttl(0.9), SceneRoot, DespawnOnExit(Screen::Minigame)));
                if let Some(t) = ring.sim.fighters[i].out_at {
                    record(&mut records, &session, i, |r| &mut r.ring_seconds, t, false);
                }
            }
        }
    }

    for (_, a, mut t, mut anim) in &mut actors {
        let f = &ring.sim.fighters[a.0];
        if f.out_at.is_some() {
            continue;
        }
        t.translation.y = f.y;
        if ring.ending == 0.0 {
            anim.play(match f.body {
                Body::Air => Anim::Jump,
                Body::Slam | Body::Recover(_) => Anim::Slam,
                _ => Anim::Idle,
            });
        }
    }
    for (e, v, mesh) in &waves {
        match ring.sim.waves.iter().find(|w| w.id == v.0) {
            Some(w) => {
                let _ = kit.meshes.insert(mesh.id(), wave_geo(w).build());
            }
            None => kit.commands.entity(e).despawn(),
        }
    }

    if ring.sim.over() {
        if ring.ending == 0.0 {
            shout(&mut kit.commands, "¡Se acabó!", PINK, 1.6);
            for (i, f) in ring.sim.fighters.iter().enumerate() {
                if f.out_at.is_none() {
                    record(&mut records, &session, i, |r| &mut r.ring_seconds, ring.sim.t, false);
                }
            }
            waves.iter().for_each(|w| kit.commands.entity(w.0).despawn());
            ring.sim.waves.clear();
        }
        ring.ending += time.delta_secs();
        for (_, a, mut t, mut anim) in &mut actors {
            if ring.sim.fighters[a.0].out_at.is_none() {
                t.translation.y *= 0.8;
                anim.play(Anim::Party);
            }
        }
        if ring.ending > 1.6 {
            run.finish(ring.sim.outcomes());
        }
    }
    for i in 0..n {
        let f = &ring.sim.fighters[i];
        let (text, on) = match f.body {
            _ if f.out_at.is_some() => ("¡Al agua!", false),
            Body::Air => ("¡Otra vez para la BOMBA!", true),
            _ => ("Toque: salto · doble toque: bomba", true),
        };
        let mut v = play_view(MinigameId::SeismicRing, text, on);
        if let (PhoneView::Play { button, .. }, Body::Air) = (&mut v, f.body) {
            *button = "¡BOMBA!".into();
        }
        views.0[i] = Some(v);
    }
}

/// Los eliminados vuelan en parábola y caen al agua con salpicadura.
fn flying(
    mut kit: Kit,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Flying, &mut Transform), Without<Splash>>,
    mut splashes: Query<(Entity, &mut Splash, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (e, mut f, mut t) in &mut q {
        f.0.y -= 15.0 * dt;
        t.translation += f.0 * dt;
        if t.translation.y < -3.2 {
            let mut g = Geo::new();
            g.lathe(Vec3::ZERO, &[(1.0, 0.0), (0.92, 0.5), (0.8, 0.0)], 32, Color::WHITE);
            let glow = kit.mats.glow.clone();
            let s = kit.geo(g, &glow, Transform::from_xyz(t.translation.x, -2.95, t.translation.z));
            kit.commands.entity(s).insert((Splash(0.0), SceneRoot, DespawnOnExit(Screen::Minigame)));
            kit.commands.entity(e).remove::<Flying>().insert(Visibility::Hidden);
            burst(&mut kit, t.translation.with_y(-2.9), hex(0xe8f8ff), 22, 0.16, 4.6);
            sfx(&mut kit.commands, Sfx::Splash);
        }
    }
    for (e, mut s, mut t) in &mut splashes {
        s.0 += dt;
        let k = s.0 / 0.8;
        t.scale = Vec3::new(0.4 + 2.2 * k, (1.0 - k).max(0.01) * 1.6, 0.4 + 2.2 * k);
        if k >= 1.0 {
            kit.commands.entity(e).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 120.0;

    fn run_for(s: &mut Sim, seconds: f32) -> Vec<Event> {
        (0..(seconds / DT) as usize).flat_map(|_| s.step(DT)).collect()
    }

    #[test]
    fn double_tap_slams_and_wave_eliminates_standing_rivals() {
        let mut s = Sim::new(4);
        s.tap(0);
        run_for(&mut s, 0.2);
        assert_eq!(s.fighters[0].body, Body::Air);
        s.tap(0);
        assert_eq!(s.fighters[0].body, Body::Slam);
        let ev = run_for(&mut s, 3.0);
        assert_eq!(ev[0], Event::Wave(0));
        assert_eq!(s.alive(), 1);
        assert!(s.fighters[0].out_at.is_none(), "la onda propia no hace daño");
        let o = s.outcomes();
        assert_eq!(o[0].place, 1);
        // El de enfrente está más lejos: aguanta más que los de los lados, que empatan.
        assert_eq!((o[2].place, o[1].place, o[3].place), (2, 3, 3));
    }

    #[test]
    fn single_jump_does_not_attack_and_timed_jump_dodges() {
        let mut s = Sim::new(2);
        s.tap(0);
        assert!(run_for(&mut s, 1.5).is_empty());
        assert_eq!(s.fighters[0].body, Body::Ground);

        s.tap(0);
        run_for(&mut s, 0.3);
        s.tap(0);
        while s.waves.is_empty() {
            s.step(DT);
        }
        let d = s.fighters[0].pos.distance(s.fighters[1].pos);
        while (d - s.waves[0].r) / s.waves[0].speed > 0.35 {
            s.step(DT);
        }
        s.tap(1);
        run_for(&mut s, 1.0);
        assert_eq!(s.alive(), 2);
    }

    #[test]
    fn cannot_spam_after_a_slam() {
        let mut s = Sim::new(2);
        s.tap(0);
        run_for(&mut s, 0.2);
        s.tap(0);
        while !matches!(s.fighters[0].body, Body::Recover(_)) {
            s.step(DT);
        }
        s.tap(0);
        assert!(matches!(s.fighters[0].body, Body::Recover(_)));
        run_for(&mut s, RECOVER + 0.05);
        s.tap(0);
        assert_eq!(s.fighters[0].body, Body::Air);
    }

    #[test]
    fn idle_players_are_flushed_out_by_the_ring() {
        let mut s = Sim::new(8);
        run_for(&mut s, SUDDEN + 3.0);
        assert_eq!(s.alive(), 0);
        assert!(s.outcomes().iter().all(|o| o.place == 1), "caen a la vez: empate");
    }

    fn bot_match(levels: &[Difficulty]) -> Sim {
        let mut s = Sim::new(levels.len());
        let mut bots: Vec<Bot> = levels.iter().map(|d| Bot::new(*d)).collect();
        while !s.over() && s.t < 200.0 {
            for (i, b) in bots.iter_mut().enumerate() {
                if b.wants_tap(&s, i) {
                    s.tap(i);
                }
            }
            s.step(DT);
        }
        s
    }

    #[test]
    fn bot_matches_always_end_in_reasonable_time() {
        for d in Difficulty::ALL {
            for n in [2, 4, 8] {
                let times: Vec<f32> = (0..12).map(|_| bot_match(&vec![d; n]).t).collect();
                let max = times.iter().copied().fold(0.0, f32::max);
                assert!(max < 90.0, "{d:?} con {n}: {max}");
            }
        }
    }

    #[test]
    fn skilled_bots_win_more() {
        use Difficulty::*;
        let wins = (0..60)
            .filter(|_| {
                let o = bot_match(&[Hard, Easy, Hard, Easy]).outcomes();
                o[0].place.min(o[2].place) < o[1].place.min(o[3].place)
            })
            .count();
        assert!(wins > 36, "{wins}/60");
    }
}
