//! Sombras sin trabajo de más. El sol reparte sus sombras en tres zonas, de cerca a lejos, y el
//! motor dibuja en cada una todo lo que cabe en su caja, también lo que solo daría sombra donde
//! nadie mira. Aquí se quita de cada zona lo que es imposible que oscurezca un solo píxel; lo que
//! se ve no cambia en nada.
//!
//! Para saberlo se mira la escena desde el sol, con una rejilla: en cada casilla se apunta lo más
//! lejos del sol que hay algo a la vista de la cámara, dentro del tramo de distancias de esa zona.
//! Un objeto hace falta si está delante de alguna de esas casillas. Todas las cuentas se redondean
//! hacia el lado de dejarlo: ante la duda, se dibuja.

use std::any::TypeId;

use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{CascadesVisibleEntities, NoFrustumCulling, VisibleEntities, VisibilitySystems};
use bevy::light::{CascadeShadowConfig, Cascades, DirectionalLightShadowMap, NotShadowReceiver, SimulationLightSystems};
use bevy::math::Affine3A;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::prelude::*;

use crate::avatar::rig::FLESH;

/// Casillas por lado de la rejilla.
const N: usize = 64;
/// Margen alrededor de cada cosa que recibe sombra, en puntos del mapa de sombras: el filtro
/// mira hasta 4 más allá y el sombreador desplaza cada punto menos de 2.
const FILTER: f32 = 8.0;

/// Con esta escala, algo está escondido: el juego encoge así las chispas, el humo y los cartones
/// que esperan su turno. No llegan a ocupar ni un punto, pero se dibujaban enteros.
const SPECK: f32 = 2e-3;

fn speck(at: &GlobalTransform) -> bool {
    let m = at.affine().matrix3;
    m.x_axis.length_squared().max(m.y_axis.length_squared()).max(m.z_axis.length_squared()) < SPECK * SPECK
}

pub fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, specks.after(VisibilitySystems::CheckVisibility).before(SimulationLightSystems::CheckLightVisibility));
    app.add_systems(PostUpdate, spare.after(SimulationLightSystems::CheckLightVisibility).before(VisibilitySystems::MarkNewlyHiddenEntitiesInvisible));
}

/// Semiespacio: dentro está lo que cumple `n·p <= d`.
#[derive(Clone, Copy)]
struct Side {
    n: Vec3,
    d: f32,
}

impl Side {
    /// Lo más que se acerca a este lado el rectángulo `lo..hi`, sin contar la profundidad.
    fn near(&self, lo: Vec2, hi: Vec2) -> f32 {
        (self.n.x * lo.x).min(self.n.x * hi.x) + (self.n.y * lo.y).min(self.n.y * hi.y) - self.d
    }
}

/// Caja girada, vista desde el sol: el centro y sus tres semiejes.
#[derive(Clone, Copy)]
struct Block {
    c: Vec3,
    axes: [Vec3; 3],
}

impl Block {
    fn upright(lo: Vec3, hi: Vec3) -> Self {
        let h = (hi - lo) / 2.0;
        Self { c: lo + h, axes: [Vec3::X * h.x, Vec3::Y * h.y, Vec3::Z * h.z] }
    }

    fn reach(&self) -> Vec3 {
        self.axes[0].abs() + self.axes[1].abs() + self.axes[2].abs()
    }

    fn sides(&self) -> [Side; 6] {
        let [a, b, c] = self.axes;
        let pair = |n: Vec3, along: Vec3| {
            let n = n.normalize_or_zero();
            let r = n.dot(along).abs();
            let m = n.dot(self.c);
            [Side { n, d: m + r }, Side { n: -n, d: r - m }]
        };
        let [[p, q], [r, s], [t, u]] = [pair(b.cross(c), a), pair(c.cross(a), b), pair(a.cross(b), c)];
        [p, q, r, s, t, u]
    }
}

/// Tramo de profundidades que ocupa, como mucho, un cuerpo convexo dentro de una casilla.
fn span(sides: &[Side], lo: Vec2, hi: Vec2) -> Option<(f32, f32)> {
    let (mut low, mut high) = (f32::MIN, f32::MAX);
    for s in sides {
        let near = s.near(lo, hi);
        if s.n.z < -1e-5 {
            low = low.max(near / -s.n.z);
        } else if s.n.z > 1e-5 {
            high = high.min(-near / s.n.z);
        } else if near > 1e-2 {
            return None;
        }
    }
    (low <= high).then_some((low, high))
}

/// Una zona de sombra vista desde el sol: X e Y en casillas, y Z en unidades del mundo, creciendo
/// hacia el sol.
struct Zone {
    from_world: Affine3A,
    /// Casillas por unidad del mundo.
    fine: f32,
    /// El trozo de lo que ve la cámara que usa esta zona, y su caja.
    slice: [Side; 6],
    low: Vec3,
    high: Vec3,
    pad: Vec2,
    sink: f32,
    /// Lo más lejos del sol que se ve algo en cada casilla.
    depth: Vec<f32>,
    /// Hay algo que puede recibir sombra.
    used: bool,
}

impl Zone {
    /// `corners`, las ocho esquinas del tramo: cuatro de la cara cercana y cuatro de la lejana.
    fn new(cascade: &bevy::light::cascade::Cascade, corners: [Vec3; 8], texels: f32) -> Self {
        let fine = N as f32 / (cascade.texel_size * texels);
        let half = N as f32 / 2.0;
        let look = Affine3A::from_mat4(cascade.world_from_cascade).inverse();
        let from_world = Affine3A::from_scale_rotation_translation(Vec3::new(fine, fine, 1.0), Quat::IDENTITY, Vec3::new(half, half, 0.0)) * look;
        let c = corners.map(|p| from_world.transform_point3(p));
        let middle = c.iter().sum::<Vec3>() / 8.0;
        let side = |i: usize, j: usize, k: usize| {
            let n = (c[j] - c[i]).cross(c[k] - c[i]).normalize_or_zero();
            let n = if n.dot(middle - c[i]) > 0.0 { -n } else { n };
            Side { n, d: n.dot(c[i]) + 1e-3 }
        };
        let slice = [side(0, 1, 2), side(4, 5, 6), side(0, 1, 5), side(1, 2, 6), side(2, 3, 7), side(3, 0, 4)];
        let (low, high) = (c.iter().copied().fold(Vec3::MAX, Vec3::min), c.iter().copied().fold(Vec3::MIN, Vec3::max));
        let margin = FILTER * cascade.texel_size;
        Self { from_world, fine, slice, low, high, pad: Vec2::splat(margin * fine + 0.02), sink: margin + 0.05, depth: vec![f32::MAX; N * N], used: false }
    }

    fn block(&self, at: &Affine3A, center: Vec3, half: Vec3) -> Block {
        let m = self.from_world * *at;
        Block { c: m.transform_point3(center), axes: [Vec3::X, Vec3::Y, Vec3::Z].map(|a| m.transform_vector3(a * half.max(Vec3::splat(1e-3)))) }
    }

    /// Caja de un cuerpo cosido a sus huesos: va donde van ellos, no donde esté su entidad.
    fn flesh(&self, skin: &SkinnedMesh, joints: &Query<&GlobalTransform>) -> Block {
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for (j, (center, r)) in joints.iter_many(&skin.joints).zip(FLESH) {
            let m = j.affine();
            let r = r * m.matrix3.x_axis.length().max(m.matrix3.y_axis.length()).max(m.matrix3.z_axis.length());
            let (c, r) = (self.from_world.transform_point3(m.transform_point3(center)), Vec3::new(r * self.fine, r * self.fine, r));
            (lo, hi) = (lo.min(c - r), hi.max(c + r));
        }
        Block::upright(lo, hi)
    }

    /// Casillas que toca un rectángulo.
    fn cells(lo: Vec2, hi: Vec2) -> Option<[usize; 4]> {
        let top = N as f32;
        if hi.x < 0.0 || hi.y < 0.0 || lo.x > top || lo.y > top {
            return None;
        }
        let at = |v: f32| (v.max(0.0) as usize).min(N - 1);
        Some([at(lo.x), at(lo.y), at(hi.x), at(hi.y)])
    }

    /// Apunta algo que se ve, ocupe lo que ocupe del tramo de esta zona.
    fn receive(&mut self, b: &Block) {
        let r = b.reach();
        let (lo, hi) = ((b.c - r).max(self.low), (b.c + r).min(self.high));
        if lo.cmpgt(hi).any() || self.slice.iter().any(|s| s.n.dot(b.c) - b.axes.iter().map(|a| s.n.dot(*a).abs()).sum::<f32>() > s.d) {
            return;
        }
        let Some([x0, y0, x1, y1]) = Self::cells(lo.truncate() - self.pad, hi.truncate() + self.pad) else { return };
        self.used = true;
        let small = (x1 - x0) * (y1 - y0) <= 9;
        let mut sides = [Side { n: Vec3::ZERO, d: 0.0 }; 12];
        sides[..6].copy_from_slice(&b.sides());
        sides[6..].copy_from_slice(&self.slice);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let cell = Vec2::new(x as f32, y as f32);
                let low = if small { lo.z } else {
                    match span(&sides, cell - self.pad, cell + 1.0 + self.pad) {
                        Some((low, _)) => low.max(lo.z),
                        None => continue,
                    }
                };
                let d = &mut self.depth[y * N + x];
                *d = d.min(low - self.sink);
            }
        }
    }

    /// Cuando no se sabe cuánto ocupa algo que se ve: puede estar en cualquier parte del tramo.
    fn receive_anywhere(&mut self) {
        self.receive(&Block::upright(self.low, self.high));
    }

    /// ¿Puede dar sombra a algo de lo apuntado?
    fn needs(&self, b: &Block) -> bool {
        let r = b.reach() + Vec3::new(0.02, 0.02, 0.01);
        let (lo, hi) = (b.c - r, b.c + r);
        // Para algo pequeño basta su caja; con algo grande se mira casilla a casilla.
        let sides = (r.x * r.y > 4.0).then(|| b.sides());
        let Some([x0, y0, x1, y1]) = Self::cells(lo.truncate(), hi.truncate()) else { return false };
        (y0..=y1).any(|y| (x0..=x1).any(|x| {
            let d = self.depth[y * N + x];
            hi.z > d && sides.is_none_or(|s| {
                let cell = Vec2::new(x as f32, y as f32);
                span(&s, cell, cell + 1.0).is_some_and(|(_, high)| high > d)
            })
        }))
    }
}

/// Quita de cada cámara lo que está encogido hasta no verse.
fn specks(mut views: Query<&mut VisibleEntities>, bodies: Query<&GlobalTransform, With<Mesh3d>>) {
    for mut seen in &mut views {
        if let Some(list) = seen.entities.get_mut(&TypeId::of::<Mesh3d>()) {
            list.retain(|e| bodies.get(*e).map_or(true, |at| !speck(at)));
        }
    }
}

type Body<'a> = (Option<&'a Aabb>, &'a GlobalTransform, Option<&'a SkinnedMesh>, Has<NoFrustumCulling>, Has<NotShadowReceiver>, Option<&'a MeshMaterial3d<StandardMaterial>>);

fn spare(
    size: Res<DirectionalLightShadowMap>,
    mut suns: Query<(&CascadeShadowConfig, &Cascades, &mut CascadesVisibleEntities)>,
    views: Query<(&GlobalTransform, &Projection, &VisibleEntities)>,
    bodies: Query<Body, With<Mesh3d>>,
    joints: Query<&GlobalTransform>,
    materials: Res<Assets<StandardMaterial>>,
) {
    for (config, cascades, mut lists) in &mut suns {
        for (view, lists) in &mut lists.entities {
            let (Some(cascades), Ok((eye, lens, seen))) = (cascades.cascades.get(view), views.get(*view)) else { continue };
            if lists.iter().all(|l| l.entities.is_empty()) {
                continue;
            }
            let eye = eye.affine();
            let mut near = config.minimum_distance;
            let mut zones: Vec<Zone> = cascades.iter().zip(&config.bounds).map(|(c, far)| {
                // Un pelo más por cada lado, por el redondeo.
                let corners = lens.get_frustum_corners(-near * 0.99, -far * 1.01);
                near = far * (1.0 - config.overlap_proportion);
                Zone::new(c, corners.map(|p| eye.transform_point3(p.into())), size.size as f32)
            }).collect();
            let block = |z: &Zone, aabb: Option<&Aabb>, at: &GlobalTransform, skin: Option<&SkinnedMesh>, loose: bool| match (skin, aabb) {
                (Some(skin), _) => Some(z.flesh(skin, &joints)),
                (_, Some(b)) if !loose => Some(z.block(&at.affine(), b.center.into(), b.half_extents.into())),
                _ => None,
            };
            for (aabb, at, skin, loose, mute, mat) in bodies.iter_many(seen.iter(TypeId::of::<Mesh3d>())) {
                // Lo que no lleva luz tampoco recibe sombras.
                if mute || mat.is_some_and(|m| materials.get(&m.0).is_some_and(|m| m.unlit)) {
                    continue;
                }
                for z in &mut zones {
                    match block(z, aabb, at, skin, loose) {
                        Some(b) => z.receive(&b),
                        None => z.receive_anywhere(),
                    }
                }
            }
            for (z, list) in zones.iter().zip(lists) {
                if !z.used {
                    list.entities.clear();
                    continue;
                }
                list.entities.retain(|e| {
                    bodies.get(*e).map_or(true, |(aabb, at, skin, loose, ..)| !speck(at) && block(z, aabb, at, skin, loose).is_none_or(|b| z.needs(&b)))
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::light::CascadeShadowConfigBuilder;
    use bevy::light::cascade::build_directional_light_cascades;

    use super::*;

    /// A lo bruto: se tiran rayos desde puntos a la vista hacia el sol, y lo que tocan tiene que
    /// seguir en la zona a la que pertenece ese punto.
    #[test]
    fn whatever_shades_a_visible_point_is_kept() {
        let mut seed = 7u32;
        let mut r = move |a: f32, b: f32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            a + (b - a) * (seed >> 8) as f32 / (1u32 << 24) as f32
        };
        let (mut hits, mut kept, mut all) = (0, 0, 0);
        for round in 0..40 {
            let mut w = World::new();
            w.insert_resource(DirectionalLightShadowMap::default());
            let eye = Transform::from_xyz(r(-30.0, 30.0), r(2.0, 40.0), r(10.0, 60.0)).looking_at(Vec3::new(r(-5.0, 5.0), r(0.0, 5.0), 0.0), Vec3::Y);
            let lens = Projection::Perspective(PerspectiveProjection { fov: 0.62, far: 480.0, aspect_ratio: 16.0 / 9.0, ..default() });
            let view = w.spawn((Camera::default(), lens.clone(), GlobalTransform::from(eye))).id();
            let sun = Transform::from_xyz(5.5, 11.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y);
            let config = CascadeShadowConfigBuilder { num_cascades: 3, first_cascade_far_bound: 14.0, maximum_distance: 95.0, ..default() }.build();
            let light = w.spawn((GlobalTransform::from(sun), DirectionalLight { shadows_enabled: true, ..default() }, config.clone(), Cascades::default())).id();
            w.run_system_once(build_directional_light_cascades).unwrap();
            let cascades = w.get::<Cascades>(light).unwrap().cascades[&view].clone();
            // Un suelo enorme y fino, y cajas de todos los tamaños.
            let mut boxes = vec![(Affine3A::from_translation(Vec3::NEG_Y * 0.1), Vec3::new(60.0, 0.1, 60.0))];
            for _ in 0..60 {
                let q = Quat::from_euler(EulerRot::XYZ, r(0.0, 3.0), r(0.0, 3.0), r(0.0, 3.0));
                let size = if round % 2 == 0 { 1.0 } else { 6.0 };
                boxes.push((Affine3A::from_rotation_translation(q, Vec3::new(r(-40.0, 40.0), r(0.0, 12.0), r(-40.0, 40.0))), Vec3::new(r(0.01, size), r(0.05, size), r(0.05, size))));
            }
            let mut near = config.minimum_distance;
            let to_sun: Vec3 = sun.back().into();
            for (c, far) in cascades.iter().zip(&config.bounds) {
                let corners = lens.get_frustum_corners(-near * 0.99, -far * 1.01);
                let mut z = Zone::new(c, corners.map(|p| eye.compute_affine().transform_point3(p.into())), 2048.0);
                let blocks: Vec<Block> = boxes.iter().map(|(at, h)| z.block(at, Vec3::ZERO, *h)).collect();
                blocks.iter().for_each(|b| z.receive(b));
                let needed: Vec<bool> = blocks.iter().map(|b| z.needs(b)).collect();
                all += needed.len();
                kept += needed.iter().filter(|n| **n).count();
                let slice = lens.get_frustum_corners(-near, -far).map(|p| eye.compute_affine().transform_point3(p.into()));
                for _ in 0..4000 {
                    // Un punto del tramo, sobre alguna caja.
                    let (at, h) = boxes[(r(0.0, 1.0).powi(2) * boxes.len() as f32) as usize % boxes.len()];
                    let p = at.transform_point3(h * Vec3::new(r(-1.0, 1.0), r(-1.0, 1.0), r(-1.0, 1.0)));
                    let q = eye.compute_affine().inverse().transform_point3(p);
                    let (x, y) = (0.31f32.tan() * 16.0 / 9.0 * -q.z, 0.31f32.tan() * -q.z);
                    if -q.z < near || -q.z > *far || q.x.abs() > x || q.y.abs() > y {
                        continue;
                    }
                    for (k, (at, h)) in boxes.iter().enumerate() {
                        let inv = at.inverse();
                        let (o, d) = (inv.transform_point3(p), inv.transform_vector3(to_sun));
                        let (a, b) = ((-*h - o) / d, (*h - o) / d);
                        let (enter, leave) = (a.min(b).max_element(), a.max(b).min_element());
                        if leave > enter.max(0.0) {
                            hits += 1;
                            assert!(needed[k], "la caja {k} da sombra a {p} y se ha quitado (tramo {slice:?})");
                        }
                    }
                }
                near = far * 0.8;
            }
        }
        // Y quita mucho: si no, no sirve de nada.
        assert!(hits > 10_000, "{hits}");
        assert!(kept * 2 < all, "{kept} de {all}");
    }
}
