//! El bombo: las bolas se mezclan dentro con gravedad, arrastre de la jaula y choques entre
//! ellas; una baja por el tubo, se hace de rogar en la copa y salta a primer plano con su cara.

use super::stage::{Part, gain, light_disc};
use super::*;
use crate::modes::spin_stage::{Word, gilded, gold, rgb, smooth, vivid};
use crate::textures::shaded;
use bevy::asset::uuid_handle;
use bevy::render::render_resource::Face as Side;

/// Radio de la jaula, de cada bola y centro del bombo.
pub const R: f32 = 2.5;
pub const BALL: f32 = 0.37;
pub const DRUM: Vec3 = Vec3::new(0.0, 4.72, 0.0);
/// Copa en la que la bola espera a que se sepa quién es.
pub const CUP: Vec3 = Vec3::new(0.0, 1.72, 3.2);
/// Primer plano de la bola que ha salido, y su radio ahí.
pub const HERO: Vec3 = Vec3::new(0.0, 4.36, 9.5);
pub const HERO_R: f32 = 1.2;
/// Lo que tarda en verse la cara desde que la bola deja el bombo.
pub const REVEAL: f32 = 1.75;
/// Vueltas del bombo, en radianes por segundo: lanzado y de paseo.
pub const FAST: f32 = 3.5;
pub const IDLE: f32 = 0.4;

const G: f32 = 17.0;
const STEP: f32 = 1.0 / 120.0;
/// Bolas que se quedan a la vista en el carril de delante.
pub const RACK: usize = 5;

// ---------------------------------------------------------------- Física

/// Una bola dentro del bombo. `id` es su puesto en el orden de salida.
pub struct Body {
    pub id: usize,
    pub p: Vec3,
    v: Vec3,
    pub q: Quat,
}

#[derive(Resource, Default)]
pub struct Cage {
    pub bodies: Vec<Body>,
    pub speed: f32,
    pub angle: f32,
    /// Resto de tiempo sin simular.
    left: f32,
    /// La que está llamada a salir: va derecha a la trampilla.
    pub called: Option<usize>,
}

fn golden(k: usize, r: f32) -> Vec3 {
    let (a, z) = (k as f32 * 2.399_963, 1.0 - 2.0 * (k as f32 * 0.618_034).fract());
    let s = (1.0 - z * z).sqrt();
    Vec3::new(a.cos() * s, a.sin() * s, z) * r
}

impl Cage {
    /// Mete las bolas y las deja caer y asentarse.
    pub fn fill(&mut self, ids: std::ops::Range<usize>) {
        *self = Self { speed: IDLE, ..default() };
        let n = ids.len().max(1);
        self.bodies = ids
            .enumerate()
            .map(|(k, id)| Body { id, p: golden(k, (R - BALL) * (0.25 + 0.7 * (k as f32 + 0.5) / n as f32).min(0.95)), v: Vec3::ZERO, q: posture(id) })
            .collect();
        (0..200).for_each(|_| self.tick());
        self.bodies.iter_mut().for_each(|b| b.q = posture(b.id));
    }

    /// Avanza `dt` segundos con el bombo tirando hacia la velocidad `want`.
    pub fn run(&mut self, dt: f32, want: f32) {
        self.speed += (want - self.speed) * (1.0 - (-3.2 * dt).exp());
        self.angle = (self.angle + self.speed * dt).rem_euclid(TAU);
        self.left = (self.left + dt).min(0.12);
        while self.left >= STEP {
            self.left -= STEP;
            self.tick();
        }
    }

    /// Llama a la bola `id`. Con el bombo lanzado cambia su sitio con la que esté más abajo, y
    /// así llega a la trampilla sin cruzar por medio de las demás.
    pub fn call(&mut self, id: usize) {
        self.called = Some(id);
        let low = (0..self.bodies.len()).min_by(|a, b| self.bodies[*a].p.distance_squared(gate()).total_cmp(&self.bodies[*b].p.distance_squared(gate())));
        if let (Some(low), Some(me)) = (low, self.bodies.iter().position(|b| b.id == id)) {
            let other = self.bodies[low].id;
            self.bodies[low].id = id;
            self.bodies[me].id = other;
        }
    }

    pub fn take(&mut self, id: usize) {
        self.bodies.retain(|b| b.id != id);
        self.called = None;
    }

    fn tick(&mut self) {
        let h = STEP;
        let wild = (self.speed / FAST).clamp(0.0, 1.3);
        let old: Vec<Vec3> = self.bodies.iter().map(|b| b.p).collect();
        for b in &mut self.bodies {
            let mut a = Vec3::NEG_Y * G;
            let k = b.id as f32;
            if self.called == Some(b.id) {
                a = (gate() - b.p) * 90.0 - b.v * 17.0;
            } else if wild > 0.35 {
                // El soplador de abajo las lanza hacia arriba, y un remolino las baraja de fondo.
                let off = Vec2::new(b.p.x - 0.35, b.p.z).length();
                if off < 1.0 && b.p.y < 0.6 {
                    a.y += 62.0 * wild * (1.0 - off).max(0.0);
                }
                a.z += 5.0 * wild * (self.angle * 2.0 + k * 1.7).sin();
            }
            b.v = (b.v + a * h) * (1.0 - 0.45 * h);
            b.p += b.v * h;
        }
        let n = self.bodies.len();
        let fixed = |b: &Body, called: Option<usize>| called == Some(b.id);
        for _ in 0..4 {
            for i in 0..n {
                for j in i + 1..n {
                    let d = self.bodies[j].p - self.bodies[i].p;
                    let l = d.length_squared();
                    if l >= 4.0 * BALL * BALL {
                        continue;
                    }
                    let l = l.sqrt();
                    let push = d / l.max(1e-4) * (2.0 * BALL - l);
                    // La llamada se abre paso; las demás se reparten el empujón.
                    let (wi, wj) = match (fixed(&self.bodies[i], self.called), fixed(&self.bodies[j], self.called)) {
                        (true, _) => (0.0, 1.0),
                        (_, true) => (1.0, 0.0),
                        _ => (0.5, 0.5),
                    };
                    self.bodies[i].p -= push * wi;
                    self.bodies[j].p += push * wj;
                }
            }
            self.bodies.iter_mut().for_each(|b| b.p = b.p.clamp_length_max(R - BALL));
        }
        let (speed, calm) = (self.speed, 1.0 - smooth(0.25, 0.5, wild));
        for (b, from) in self.bodies.iter_mut().zip(old) {
            b.v = ((b.p - from) / h).clamp_length_max(13.0);
            if b.p.length() > R - BALL - 0.03 {
                // Roce con la jaula, que las arrastra en su giro.
                let out = b.p.normalize_or(Vec3::NEG_Y);
                let wall = Vec3::Z.cross(b.p) * speed;
                let slide = b.v - out * b.v.dot(out);
                b.v += (wall - slide) * (1.0 - (-7.0 * h).exp());
            }
            if calm > 0.5 && b.v.length_squared() < 0.05 {
                b.v *= 0.9;
            }
            // Ruedan según avanzan; en calma, el peso del fondo les va dejando la cara delante.
            let roll = Vec3::Y.cross(b.v) / BALL * 0.75;
            b.q = (Quat::from_scaled_axis(roll.clamp_length_max(12.0) * h) * b.q).normalize();
            b.q = b.q.slerp(posture(b.id), 1.0 - (-1.6 * calm * h).exp());
        }
    }
}

/// Trampilla del fondo, vista desde el centro del bombo.
fn gate() -> Vec3 {
    Vec3::NEG_Y * (R - BALL)
}

/// Cómo se queda cada bola cuando el bombo va de paseo: ladeada, pero enseñando la cara.
fn posture(id: usize) -> Quat {
    let k = id as f32;
    Quat::from_euler(EulerRot::YXZ, 0.55 * (k * 2.3).sin(), 0.32 * (k * 3.7).sin() - 0.05, 0.5 * (k * 1.3).sin())
}

// ---------------------------------------------------------------- Salida de la bola

/// Camino de la bola que sale: tubo, copa y salto a primer plano. Devuelve sitio, giro y radio.
pub fn hero(t: f32) -> Transform {
    const TUBE: f32 = 0.5;
    const LEAP: f32 = 1.12;
    if t < TUBE {
        let (p, _) = chute((t / TUBE).powf(1.4));
        // Rueda de espaldas: aún no se puede saber quién es.
        return Transform::from_translation(p).with_scale(Vec3::splat(BALL)).with_rotation(Quat::from_rotation_y(PI) * Quat::from_rotation_z(t * 13.0));
    }
    if t < LEAP {
        let k = (t - TUBE) / (LEAP - TUBE);
        let hop = 0.42 * (k * PI * 2.0).sin().abs() * (1.0 - k);
        let shiver = 0.2 * k * (t * 47.0).sin();
        return Transform::from_translation(CUP + Vec3::Y * (BALL * 0.5 + hop)).with_scale(Vec3::splat(BALL * (1.0 + 0.12 * k))).with_rotation(Quat::from_rotation_y(PI + shiver) * Quat::from_rotation_z(6.5 + shiver));
    }
    let k = ((t - LEAP) / (REVEAL - LEAP)).clamp(0.0, 1.0);
    let s = k * k * (3.0 - 2.0 * k);
    // Llega girando como una peonza y se planta de cara.
    let turn = PI + (1.0 - (1.0 - k).powi(3)) * 5.0 * PI;
    let after = (t - REVEAL).max(0.0);
    let pop = 1.0 + 0.16 * (-5.0 * after).exp() * (after * 17.0).sin();
    let from = CUP + Vec3::Y * BALL * 0.5;
    let at = from.lerp(HERO, s) + Vec3::Y * 1.1 * (s * PI).sin();
    Transform::from_translation(at + Vec3::Y * 0.05 * (after * 2.2).sin())
        .with_scale(Vec3::splat((BALL * 1.12 + (HERO_R - BALL * 1.12) * s) * if k >= 1.0 { pop } else { 1.0 }))
        .with_rotation(Quat::from_rotation_y(turn + 0.13 * (after * 1.5).sin()) * Quat::from_rotation_z(6.5 * (1.0 - s)))
}

/// Eje del tubo, de la trampilla (0) a la copa (1), y hacia dónde va.
fn chute(k: f32) -> (Vec3, Vec3) {
    let top = DRUM + gate();
    let p = [top, top + Vec3::new(0.0, -0.75, 0.1), CUP + Vec3::new(0.0, 1.0, -1.0), CUP + Vec3::Y * (BALL * 0.5)];
    let at = |k: f32| {
        let m = 1.0 - k;
        p[0] * m * m * m + p[1] * 3.0 * m * m * k + p[2] * 3.0 * m * k * k + p[3] * k * k * k
    };
    (at(k), (at((k + 0.01).min(1.0)) - at((k - 0.01).max(0.0))).normalize_or(Vec3::NEG_Y))
}

/// Hueco `k` del carril: la última que ha salido, a la derecha.
pub fn rack(k: usize) -> Vec3 {
    Vec3::new((RACK as f32 - 1.0) * 0.39 - k as f32 * 0.78, 0.92, 5.4)
}

// ---------------------------------------------------------------- Mallas y materiales

const PRIZE: Handle<StandardMaterial> = uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000001");
const PRIZE_IMAGE: Handle<Image> = uuid_handle!("6b1e5a10-2f44-4c0e-9d3a-51b160000002");
/// Medio ángulo de la pegatina de la cara.
const STICKER: f32 = 0.86;

/// Casquete de una bola de radio 1, de cara a +Z, con su lámina estirada encima.
pub fn cap(r: f32, angle: f32) -> Geo {
    let mut g = Geo::new();
    g.surface(36, 8, true, |u, v| {
        let (a, b) = (-u * TAU, v * angle);
        Vec3::new(a.cos() * b.sin(), a.sin() * b.sin(), b.cos()) * r
    }, |_, _| Color::WHITE);
    let s = angle.sin() * r;
    g.map_uv(|p| Vec2::new(0.5 + p.x / s * 0.5, 0.5 - p.y / s * 0.5));
    g
}

/// El cuerpo de una bola: su color, el redondel claro de la pegatina y un filo.
fn shell(c: Color, prize: bool) -> Geo {
    let mut g = Geo::new();
    g.tex(Tex::Plain).ellipsoid_res(Vec3::ZERO, Vec3::ONE, c, 40, 26);
    if !prize {
        let mut w = cap(1.006, STICKER + 0.05);
        w.paint(|_, _| hex(0xfff8ea));
        g.append(&w, Transform::IDENTITY);
        // Por detrás, dos bandas blancas: de espaldas también es una bola de bingo.
        for b in [-0.62f32, 0.62] {
            let arc: Vec<Vec3> = (0..=24)
                .map(|k| (k as f32 / 24.0 * 2.0 - 1.0) * 1.5)
                .map(|a| Vec3::new(a.sin() * b.cos(), b.sin(), -a.cos() * b.cos()) * 0.985)
                .collect();
            g.tube(&arc, 0.045, hex(0xfff8ea));
        }
    }
    g.torus_oriented(Vec3::Z * (STICKER + 0.06).cos(), Quat::from_rotation_x(PI / 2.0), (STICKER + 0.06).sin(), 0.036, if prize { hex(0xfff3c4) } else { darken(c, 0.25) });
    g
}

/// La lámina de las bolas de minijuego: estallido rosa, estrella y su letrero.
pub fn prize(kit: &mut Kit) -> Handle<StandardMaterial> {
    if !kit.materials.contains(&PRIZE) {
        let (word, star) = (Word::new("¡JUEGO!"), star_outline(5, 0.5, 0.23));
        let image = shaded(512, false, |uv| {
            let p = (uv * 2.0 - 1.0) * Vec2::new(1.0, -1.0);
            let a = p.x.atan2(p.y);
            let ray = 0.5 + 0.5 * (a * 14.0).sin().signum() * smooth(0.1, 0.4, p.length());
            let mut c = rgb(hex(0xd81374)).lerp(rgb(hex(0xff6ab0)), ray * 0.75);
            let d = crate::textures::outline(p - Vec2::new(0.0, 0.24), std::slice::from_ref(&star));
            c = c.lerp(rgb(hex(0x6a0a4a)), 0.7 * smooth(0.09, 0.0, d));
            c = c.lerp(rgb(hex(0xffe24a)).lerp(Vec3::ONE, 0.5 * smooth(0.2, 0.6, p.y)), smooth(0.008, -0.008, d));
            let h = 0.25;
            let d = word.at((p + Vec2::Y * 0.45) / h) * h;
            c = c.lerp(rgb(hex(0x5a083f)), smooth(0.075, 0.05, d));
            c.lerp(Vec3::ONE, smooth(0.008, -0.008, d)).extend(1.0)
        });
        kit.images.insert(&PRIZE_IMAGE, image).ok();
        let m = StandardMaterial { base_color_texture: Some(PRIZE_IMAGE), emissive_texture: Some(PRIZE_IMAGE), emissive: LinearRgba::rgb(0.5, 0.5, 0.5), perceptual_roughness: 0.75, reflectance: 0.2, ..default() };
        kit.materials.insert(&PRIZE, m).ok();
    }
    PRIZE
}

/// Una bola suelta, con lo que lleva pintado.
pub fn ball(kit: &mut Kit, faces: &[Mug], b: Ball, at: Transform) -> Entity {
    let toy = kit.mats.toy.clone();
    let (body, sticker) = match b {
        Ball::Face(f) => {
            let c = f as usize % 8;
            (kit.cached_kind("bola de bingo", c, || shell(PLAYER_COLORS[c], false)), faces[f as usize].ball.clone())
        }
        Ball::Minigame => (kit.cached_kind("bola de bingo", 8, || shell(hex(0xffbe1a), true)), prize(kit)),
    };
    // A la cara se le deja un poco de aire por arriba: la pegatina es redonda y los sombreros, no.
    let real = matches!(b, Ball::Face(_));
    let face = kit.cached_kind("pegatina de bingo", usize::from(real), || {
        let mut g = cap(1.014, STICKER);
        if real {
            let s = STICKER.sin() * 1.014;
            g.map_uv(|p| Vec2::new(0.5 + p.x / s * 0.54, 0.5 - p.y / s * 0.54));
        }
        g
    });
    let e = kit.commands.spawn((Mesh3d(body), MeshMaterial3d(toy), at)).id();
    let s = kit.commands.spawn((Mesh3d(face), MeshMaterial3d(sticker), Transform::IDENTITY, NotShadowCaster)).id();
    kit.adopt(e, &[s]);
    e
}

/// Aros, meridianos y ejes de la jaula, en oro.
fn bars() -> Geo {
    let mut g = Geo::new();
    for k in 0..10 {
        let a = k as f32 / 10.0 * TAU;
        let pts: Vec<Vec3> = (0..=22).map(|j| {
            let b = 0.2 + (PI - 0.4) * j as f32 / 22.0;
            Vec3::new(a.cos() * b.sin(), a.sin() * b.sin(), b.cos()) * (R + 0.02)
        }).collect();
        g.tube(&pts, 0.04, Color::WHITE);
    }
    for z in [-1.0f32, 1.0] {
        let b = 0.2f32;
        g.torus_oriented(Vec3::Z * z * b.cos() * (R + 0.02), Quat::from_rotation_x(PI / 2.0), b.sin() * R, 0.055, Color::WHITE);
        let b = 0.95f32;
        g.torus_oriented(Vec3::Z * z * b.cos() * (R + 0.02), Quat::from_rotation_x(PI / 2.0), b.sin() * (R + 0.02), 0.03, Color::WHITE);
    }
    gilded(g)
}

/// Aro fijo, brazos, peana de la copa y carril.
fn mount() -> Geo {
    let mut g = Geo::new();
    let z = Quat::from_rotation_x(PI / 2.0);
    for d in [-0.17f32, 0.17] {
        g.torus_oriented(DRUM + Vec3::Z * d, z, R + 0.27, 0.09, Color::WHITE);
    }
    for s in [-1.0f32, 1.0] {
        let hold = DRUM + Vec3::new(s * (R + 0.3) * 0.94, -(R + 0.3) * 0.34, 0.0);
        g.tube_tapered(&[Vec3::new(s * 1.55, 1.0, 0.0), Vec3::new(s * 2.45, 1.75, 0.0), Vec3::new(s * 2.85, 2.8, 0.0), hold], |v| 0.24 - 0.09 * v, Color::WHITE);
        g.lathe(Vec3::new(s * 1.55, 0.98, 0.0), &[(0.62, 0.0), (0.62, 0.1), (0.42, 0.18), (0.3, 0.34), (0.0, 0.36)], 28, Color::WHITE);
        g.sphere(hold, 0.25, Color::WHITE);
    }
    // Collarín del tubo y copa.
    let (top, _) = chute(0.0);
    g.lathe(Vec3::new(top.x, DRUM.y - R - 0.42, top.z), &[(0.52, 0.0), (0.56, 0.08), (0.62, 0.36), (0.55, 0.42)], 32, Color::WHITE);
    for k in [0.45f32, 0.86] {
        let (p, d) = chute(k);
        g.torus_oriented(p, Quat::from_rotation_arc(Vec3::Y, d), BALL + 0.1, 0.05, Color::WHITE);
    }
    g.lathe(Vec3::new(CUP.x, 0.72, CUP.z), &[(0.66, 0.0), (0.66, 0.08), (0.4, 0.16), (0.2, 0.3), (0.17, 0.62), (0.3, 0.72), (0.5, 0.88), (0.58, 1.06), (0.6, 1.16), (0.54, 1.16), (0.48, 1.02), (0.0, 0.84)], 36, Color::WHITE);
    let (a, b) = (rack(RACK - 1).x - 0.5, rack(0).x + 0.5);
    for dz in [-0.26f32, 0.3] {
        g.tube(&[Vec3::new(a, 0.66, rack(0).z + dz), Vec3::new(b, 0.66, rack(0).z + dz)], 0.055, Color::WHITE);
    }
    for x in [a, b] {
        g.sphere(Vec3::new(x, 0.66, rack(0).z + 0.3), 0.11, Color::WHITE).sphere(Vec3::new(x, 0.66, rack(0).z - 0.26), 0.11, Color::WHITE);
    }
    gilded(g)
}

/// Rueda dentada de cada costado, que gira con el bombo.
fn cog() -> Geo {
    let mut g = Geo::new();
    g.append(&crate::minigames::decor::gear(0.62, 12, Color::WHITE), Transform::IDENTITY);
    gilded(g)
}

/// Dónde muerden las dos ruedas dentadas.
const COGS: [Vec3; 2] = [Vec3::new(-2.5, -1.75, 0.42), Vec3::new(2.5, -1.75, 0.42)];

/// Cristal: casi nada de frente y algo más hacia el canto, con su reflejo.
fn glass(kit: &mut Kit) -> Vec<Entity> {
    let m = kit.material("cristal del bombo", hex(0xcfeaff), |c| StandardMaterial { base_color: c.with_alpha(0.035), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.12, reflectance: 0.45, cull_mode: Some(Side::Back), ..default() });
    let mesh = kit.cached("bombo: cristal", || {
        let mut g = Geo::new();
        g.ellipsoid_res(Vec3::ZERO, Vec3::splat(R), Color::WHITE, 48, 32);
        g
    });
    let light = crate::minigames::decor::light_material(kit);
    // Canto azulado y dos lunas de luz arriba a la izquierda.
    let shine = kit.cached("bombo: reflejo", || {
        let mut g = Geo::new();
        g.surface(64, 5, true, |u, v| {
            let a = -u * TAU;
            Vec3::new(a.cos(), a.sin(), 0.0) * (R * (0.72 + 0.28 * v))
        }, |p, _| hex(0x9fd8ff).with_alpha(0.34 * ((p.length() / R - 0.72) / 0.28).clamp(0.0, 1.0).powi(3)));
        for (a0, a1, r0, r1, k) in [(1.75f32, 2.65f32, 0.8f32, 0.9f32, 0.5f32), (2.75, 2.95, 0.82, 0.89, 0.42)] {
            g.surface(18, 3, false, |u, v| {
                let a = a1 + (a0 - a1) * u;
                let thin = (u * PI).sin().max(0.0).sqrt();
                let mid = (r0 + r1) / 2.0;
                Vec3::new(a.cos(), a.sin(), 0.0) * R * (mid + (v - 0.5) * (r1 - r0) * thin) + Vec3::Z * R * 0.45
            }, |_, _| Color::WHITE.with_alpha(k));
        }
        g
    });
    let a = kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_translation(DRUM), NotShadowCaster)).id();
    let b = kit.commands.spawn((Mesh3d(shine), MeshMaterial3d(light), Transform::from_translation(DRUM + Vec3::Z * 0.3), NotShadowCaster)).id();
    vec![a, b]
}

/// Monta el bombo con sus bolas dentro.
pub fn build(kit: &mut Kit, cage: &Cage, faces: &[Mug], balls: &[Ball]) -> Vec<Entity> {
    let rich = gold(kit, false);
    let mut kids = glass(kit);
    let mesh = kit.cached("bombo: soporte", mount);
    kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(rich.clone()), Transform::IDENTITY)).id());
    let mesh = kit.cached("bombo: jaula", bars);
    kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(rich.clone()), Transform::from_translation(DRUM).with_rotation(Quat::from_rotation_z(cage.angle)), Part::Cage, NotShadowCaster)).id());
    let mesh = kit.cached("bombo: engranaje", cog);
    for (k, at) in COGS.into_iter().enumerate() {
        kids.push(kit.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(rich.clone()), Transform::from_translation(DRUM + at), Part::Cog(if k == 0 { 0.0 } else { 0.26 }))).id());
    }
    // Bombillas del aro, en tres turnos.
    let bulb = kit.material("bombilla", Color::WHITE, |_| vivid(3.0, 3.0, 3.0));
    for part in 0..3 {
        let mesh = kit.cached_kind("bombo: bombillas", part, || {
            let mut g = Geo::new();
            for k in (part..48).step_by(3) {
                let a = k as f32 / 48.0 * TAU;
                g.ball(DRUM + Vec3::new(a.cos() * (R + 0.27), a.sin() * (R + 0.27), 0.22), 0.085, [hex(0xfff2b8), hex(0xff9ad8), hex(0x9ff0ff)][part]);
            }
            g
        });
        kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(bulb.clone()), Transform::IDENTITY, Part::Bulb(part, 3), NotShadowCaster)).id());
    }
    // El tubo de cristal, del collarín a la copa.
    let ice = kit.material("tubo de bingo", hex(0xbfe8ff), |c| StandardMaterial { base_color: c.with_alpha(0.26), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.2, reflectance: 0.6, ..default() });
    let mesh = kit.cached("bombo: tubo", || {
        let mut g = Geo::new();
        let pts: Vec<Vec3> = (0..=16).map(|k| chute(0.12 + 0.74 * k as f32 / 16.0).0).collect();
        g.surface(20, 16, true, |u, v| {
            let i = (v * 16.0).round() as usize;
            let d = chute(0.12 + 0.74 * i as f32 / 16.0).1;
            let n = d.cross(Vec3::X).normalize_or(Vec3::Z);
            let a = u * TAU;
            pts[i] + (Vec3::X * a.cos() + n * a.sin()) * (BALL + 0.06)
        }, |_, _| Color::WHITE);
        g
    });
    kids.push(kit.commands.spawn((Mesh3d(mesh), MeshMaterial3d(ice), Transform::IDENTITY, NotShadowCaster)).id());
    for b in &cage.bodies {
        let e = ball(kit, faces, balls[b.id], Transform::from_translation(DRUM + b.p).with_scale(Vec3::splat(BALL)).with_rotation(b.q));
        kit.commands.entity(e).insert(Part::Loose(b.id));
        kids.push(e);
    }
    // Destello que gira detrás de la bola en primer plano.
    let rays = light_disc(kit);
    let m = kit.material("destello de bingo", Color::WHITE, |_| StandardMaterial { base_color: gain(1.0), unlit: true, fog_enabled: false, alpha_mode: AlphaMode::Add, cull_mode: None, ..default() });
    kids.push(kit.commands.spawn((Mesh3d(rays), MeshMaterial3d(m), Transform::from_translation(HERO - Vec3::Z * 0.9).with_scale(Vec3::ZERO), Part::Rays, NotShadowCaster)).id());
    kids
}

/// Bola que ya ha salido: en camino, en primer plano o en el carril.
#[derive(Component)]
pub struct Drawn(pub usize);

#[cfg(test)]
mod tests {
    use super::*;

    fn deepest(c: &Cage) -> f32 {
        let mut worst = 0.0f32;
        for i in 0..c.bodies.len() {
            for j in i + 1..c.bodies.len() {
                worst = worst.max(2.0 * BALL - c.bodies[i].p.distance(c.bodies[j].p));
            }
        }
        worst / (2.0 * BALL)
    }

    #[test]
    fn balls_stay_inside_and_do_not_go_through_each_other() {
        let mut c = Cage::default();
        c.fill(0..46);
        assert!(deepest(&c) < 0.12, "asentadas: {}", deepest(&c));
        let height = |c: &Cage| c.bodies.iter().map(|b| b.p.y).sum::<f32>() / c.bodies.len() as f32;
        let calm = height(&c);
        let (mut wild, mut worst) = (0.0f32, 0.0f32);
        for k in 0..150 {
            c.run(1.0 / 60.0, FAST);
            assert!(c.bodies.iter().all(|b| b.p.is_finite() && b.p.length() <= R - BALL + 1e-3));
            worst = worst.max(deepest(&c));
            if k > 60 {
                wild = wild.max(height(&c));
            }
        }
        assert!(worst < 0.3, "se atraviesan: {worst}");
        assert!(wild > calm + 0.45, "no se mezclan: {calm} -> {wild}");
        // Y al parar vuelven a posarse.
        (0..240).for_each(|_| c.run(1.0 / 60.0, 0.0));
        assert!(height(&c) < calm + 0.2);
        assert!(c.bodies.iter().all(|b| b.v.length() < 1.5));
    }

    #[test]
    fn the_called_ball_is_at_the_gate_when_its_time_comes() {
        let mut c = Cage::default();
        for id in 0..45 {
            c.fill(id..46);
            (0..90).for_each(|_| c.run(1.0 / 60.0, FAST));
            c.call(id);
            (0..48).for_each(|_| c.run(1.0 / 60.0, IDLE));
            let me = c.bodies.iter().find(|b| b.id == id).unwrap();
            assert!(me.p.distance(gate()) < 0.25, "{id}: {}", me.p.distance(gate()));
            let n = c.bodies.len();
            c.take(id);
            assert_eq!(c.bodies.len(), n - 1);
        }
    }

    #[test]
    fn the_ball_that_comes_out_ends_facing_the_camera() {
        let toward = |t: f32| (hero(t).rotation * Vec3::Z).z;
        // Hasta el salto va de espaldas: no se sabe quién es.
        assert!((0..110).all(|k| toward(k as f32 * 0.01) < -0.7));
        assert!((0..60).all(|k| toward(REVEAL + k as f32 * 0.05) > 0.95));
        // Sin saltos de un tramo al siguiente.
        for k in 0..300 {
            let (a, b) = (hero(k as f32 * 0.01), hero((k + 1) as f32 * 0.01));
            assert!(a.translation.distance(b.translation) < 0.35, "{k}");
        }
        assert!((hero(9.0).translation - HERO).length() < 0.1);
    }
}
