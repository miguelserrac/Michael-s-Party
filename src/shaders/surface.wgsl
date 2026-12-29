// Superficies del juego: extiende el material PBR de Bevy con las texturas por capas,
// relieve, mezcla de terrenos, agua, lava y luz ambiente hemisférica.

#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{globals, view, lights},
}

struct Surface {
    // x: tipo (0 objetos, 1 terreno, 2 agua, 3 cascada, 4 lava que fluye).
    kind: vec4<f32>,
    // Por capa: rugosidad, reflectancia, relieve, luz propia.
    finish: array<vec4<f32>, 32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> surface: Surface;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var atlas: texture_2d_array<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var atlas_sampler: sampler;

const GRASS: i32 = 1;
const ROCK: i32 = 2;
const SAND: i32 = 3;
const HAIR: i32 = 9;
const BASALT: i32 = 10;
const LAVA: i32 = 11;
const WATER: i32 = 13;
const LAMP: i32 = 25;

fn tap(layer: i32, uv: vec2<f32>) -> vec4<f32> {
    return textureSample(atlas, atlas_sampler, uv, layer);
}

// Inclina la normal según el relieve `h` (en unidades de mundo).
fn bumped(n: vec3<f32>, p: vec3<f32>, h: f32) -> vec3<f32> {
    let dpx = dpdx(p);
    let dpy = dpdy(p);
    let r1 = cross(dpy, n);
    let r2 = cross(n, dpx);
    let det = dot(dpx, r1);
    let g = sign(det) * (dpdx(h) * r1 + dpdy(h) * r2);
    return normalize(abs(det) * n - clamp(g, vec3(-abs(det)), vec3(abs(det))));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let kind = i32(surface.kind.x);
    let p = in.world_position.xyz;
    let t = globals.time;
    // Las miniaturas del menú se montan 900 unidades más abajo (`booth.rs`).
    let booth = p.y < -450.0;
    let level = select(p.y, p.y + 900.0, booth);
    var albedo = pbr.material.base_color;
    var glow = vec3(0.0);
    var height = 0.0;
    var finish = vec4(pbr.material.perceptual_roughness, 0.18, 0.0, 0.0);

    // Las derivadas exigen muestrear fuera de ramas que dependan del píxel.
    if kind == 0 {
#ifdef VERTEX_UVS_B
        // La capa y la posición de la textura viajan en las coordenadas; se proyecta por
        // los tres ejes para que ninguna forma necesite costuras.
        let layer = i32(round(in.uv_b.y));
        let q = vec3(in.uv, in.uv_b.x);
        let facet = abs(cross(dpdx(q), dpdy(q)));
        var w = pow(facet / (facet.x + facet.y + facet.z + 1e-12), vec3(3.0));
        w /= w.x + w.y + w.z + 1e-6;
        let id = max(layer, 0);
        let c = tap(id, q.zy) * w.x + tap(id, q.xz) * w.y + tap(id, q.xy) * w.z;
        if layer >= 0 {
            finish = surface.finish[layer];
            albedo = vec4(albedo.rgb * c.rgb, albedo.a);
            height = c.a * 0.035 * finish.z;
            // Las luces brillan con el color de su vértice; la lava, con el de su textura.
            glow = select(c.rgb * c.rgb, albedo.rgb, layer == LAMP) * finish.w;
        }
#endif
    } else if kind == 1 {
        // Color de vértice: arena, piedra volcánica, sombra al pie de las paredes, verdor.
        let w = in.color;
        let n = normalize(in.world_normal);
        let big = tap(0, p.xz * 0.021).a;
        let g1 = tap(GRASS, p.xz * 0.27);
        let g2 = tap(GRASS, p.zx * 0.083 + 0.37);
        let grass = vec4(mix(g1.rgb, g2.rgb, 0.4) * mix(vec3(0.74, 0.86, 0.62), vec3(1.2, 1.12, 0.92), w.a * 0.55 + big * 0.45), g1.a);
        let sand = tap(SAND, p.xz * 0.31);
        // Las paredes se texturizan de lado, para que las vetas queden horizontales.
        let sx = abs(n.x) / (abs(n.x) + abs(n.z) + 0.001);
        let blend = smoothstep(0.35, 0.65, sx);
        let side = vec4(p.zy, p.xy) * vec4(0.17, 0.2, 0.17, 0.2);
        let rock = mix(tap(ROCK, side.zw), tap(ROCK, side.xy), blend);
        let dark = mix(tap(BASALT, side.zw), tap(BASALT, side.xy), blend);
        let floor_dark = tap(BASALT, p.xz * 0.2);
        let steep = smoothstep(0.86, 0.66, n.y + (g1.a - 0.5) * 0.2 + (big - 0.5) * 0.15);
        let beach = smoothstep(0.35, 0.65, w.r + (sand.a - 0.5) * 0.3);
        var top = mix(grass, sand, beach);
        // La arena solo se sostiene en cuestas suaves: lo vertical es roca.
        var wall = mix(rock, sand, beach * smoothstep(0.5, 0.72, n.y));
        let ashes = smoothstep(0.35, 0.65, w.g + (g1.a - 0.5) * 0.35);
        top = mix(top, floor_dark, ashes);
        wall = mix(wall, dark, ashes);
        let c = mix(top, wall, steep);
        albedo = vec4(c.rgb * (1.0 - 0.5 * w.b), 1.0);
        // Por debajo del nivel del mar todo se vuelve azulado.
        albedo = vec4(mix(albedo.rgb, vec3(0.1, 0.42, 0.5), smoothstep(0.1, -1.6, level)), 1.0);
        finish = mix(surface.finish[GRASS], surface.finish[ROCK], steep);
        height = c.a * mix(0.05, 0.2, steep);
    } else if kind == 2 {
        // Color de vértice rojo: profundidad de 0 (orilla) a 1.
        let depth = in.color.r;
        let a = tap(WATER, p.xz * 0.075 + vec2(t * 0.012, t * 0.009));
        let b = tap(WATER, p.zx * 0.117 + vec2(-t * 0.014, t * 0.011));
        let far = select(smoothstep(30.0, 110.0, length(p.xz)), 0.0, booth);
        var c = mix(vec3(0.17, 0.74, 0.74), vec3(0.02, 0.30, 0.56), smoothstep(0.05, 0.8, depth));
        c = mix(c, vec3(0.012, 0.22, 0.5), far * 0.6);
        c += vec3(0.5, 0.62, 0.6) * a.r * b.r * mix(1.0, 0.22, smoothstep(0.1, 0.9, depth));
        // Espuma: la línea de la orilla y olas que llegan hasta ella.
        let lace = (a.a + b.a) * 0.5;
        let roll = fract(depth * 5.5 + t * 0.16 + lace * 0.5);
        let wave = smoothstep(0.74, 0.97, roll) * smoothstep(0.34, 0.06, depth);
        let shore = smoothstep(0.085 + 0.02 * sin(t * 1.3 + p.x * 0.5), 0.02, depth - lace * 0.05);
        var foam = clamp(max(shore, wave * smoothstep(0.3, 0.62, lace)), 0.0, 1.0);
        // Verde: temporal, con el agua de color plomo. Azul: crestas que rompen en espuma.
        c = mix(c, c * vec3(0.55, 0.42, 0.36) + vec3(0.015, 0.03, 0.04), in.color.g);
        foam = max(foam, in.color.b * smoothstep(0.25, 0.55, lace + in.color.b * 0.22));
        c = mix(c, vec3(0.93, 0.98, 1.0), foam);
        albedo = vec4(c, 1.0);
        finish = mix(surface.finish[WATER], vec4(0.95, 0.1, 0.0, 0.0), foam);
        height = (a.a + b.a) * 0.16 * (1.0 - far);
    } else if kind == 3 {
#ifdef VERTEX_UVS_A
        // Agua que corre: remansos como los del mar y, donde cae, hebras blancas anchas.
        let drop = smoothstep(0.2, 0.75, in.color.r);
        let r1 = tap(WATER, vec2(in.uv.x * 0.17, in.uv.y * 0.085 + t * 0.11));
        let r2 = tap(WATER, vec2(in.uv.x * 0.11 + 0.4, in.uv.y * 0.06 + t * 0.17));
        let s1 = tap(HAIR, vec2(in.uv.x * 0.3, in.uv.y * 0.035 + t * 0.3));
        let s2 = tap(HAIR, vec2(in.uv.x * 0.17 + 0.3, in.uv.y * 0.022 + t * 0.42));
        let calm = clamp(r1.r * r2.r * 1.1 + smoothstep(0.55, 0.85, (r1.a + r2.a) * 0.5) * 0.5, 0.0, 1.0);
        let fast = smoothstep(0.3, 0.8, s1.a * 0.55 + s2.a * 0.45 + 0.12);
        let edge = smoothstep(0.62, 0.95, in.color.g);
        // Azul: hondura. El río se oscurece y la espuma se deshace en encaje.
        let deep = in.color.b;
        let lace = smoothstep(0.34, 0.62, (r1.a + r2.a) * 0.5 + edge * 0.12);
        let s = mix(calm, fast, drop) * (1.0 - 0.62 * deep);
        let bed = mix(mix(vec3(0.07, 0.52, 0.74), vec3(0.2, 0.62, 0.82), drop), mix(vec3(0.05, 0.36, 0.40), vec3(0.008, 0.15, 0.26), deep), step(0.01, deep));
        albedo = vec4(mix(bed, vec3(0.94, 0.98, 1.0), max(s, edge * mix(0.7, lace, step(0.01, deep)))), 1.0);
        finish = vec4(0.5, 0.2, 0.0, 0.0);
        height = s * 0.06;
#endif
    } else {
        let a = tap(LAVA, p.xz * 0.16 + vec2(t * 0.010, t * 0.022));
        let b = tap(LAVA, p.zx * 0.09 + vec2(-t * 0.008, t * 0.012));
        let heat = 0.85 + 0.2 * sin(t * 1.4 + p.x * 0.6 + p.z * 0.4);
        albedo = vec4(a.rgb * 0.5, 1.0);
        glow = max(a.rgb, b.rgb * 0.8) * max(a.rgb, b.rgb * 0.8) * 1.5 * heat;
        finish = surface.finish[LAVA];
        height = a.a * 0.08;
    }

    pbr.material.base_color = alpha_discard(pbr.material, albedo);
    pbr.material.perceptual_roughness = finish.x;
    pbr.material.reflectance = vec3(finish.y);
    pbr.N = bumped(normalize(pbr.N), p, height);

    // Cielo celeste por arriba y rebote cálido por abajo.
    let up = pbr.N.y * 0.5 + 0.5;
    let hemisphere = mix(vec3(0.95, 0.74, 0.52), vec3(0.62, 0.84, 1.12), up);
    let bounce = albedo.rgb * hemisphere * lights.ambient_color.rgb * view.exposure * 0.6;
    pbr.material.emissive = vec4(pbr.material.emissive.rgb + glow + bounce, 0.0);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
