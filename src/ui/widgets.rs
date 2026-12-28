//! Piezas de interfaz: cristal claro con borde de luz, botones limpios, tarjetas y paneles.
//! Todo se diseña sobre un lienzo de 1280×720 que `UiScale` adapta a la ventana.

use bevy::prelude::*;

use crate::geo::{darken, hex, lighten, mix};
use crate::kit::BOLD;
use crate::state::PLAYER_COLORS;
use crate::ui::nav::{Focusable, Spring};
use crate::ui::UiAction;

pub const CANVAS: Vec2 = Vec2::new(1280.0, 720.0);

pub const PINK: Color = hex(0xef3e7f);
/// Violeta casi negro: cristal oscuro y textos sobre fondos claros de color.
pub const PLUM: Color = hex(0x32285c);
pub const INK: Color = hex(0x242a45);
pub const CORAL: Color = hex(0xfa6a63);
pub const AMBER: Color = hex(0xf5962a);
pub const MINT: Color = hex(0x27b183);
pub const SKY: Color = hex(0x2c84f2);
pub const VIOLET: Color = hex(0x7857ea);
pub const GOLD: Color = hex(0xf6b21b);
pub const GREY: Color = hex(0x8d95ac);
/// Cristal oscuro del marcador en partida.
pub const NIGHT: Color = hex(0x151a33);
/// Filo de luz de los paneles.
pub const RIM: f32 = 1.5;

pub type Ui<'a> = ChildSpawnerCommands<'a>;

pub fn alpha(c: Color, a: f32) -> Color {
    c.with_alpha(a)
}

pub fn vertical(top: Color, bottom: Color) -> BackgroundGradient {
    BackgroundGradient::from(LinearGradient::to_bottom(vec![ColorStop::auto(top), ColorStop::auto(bottom)]))
}

pub fn soft_shadow(a: f32) -> BoxShadow {
    BoxShadow::new(Color::srgba(0.09, 0.1, 0.27, a * 0.75), px(0.0), px(6.0), px(-1.0), px(18.0))
}

/// Fondo y borde de un panel de cristal oscuro, para lo que va sobre la partida.
pub fn dark_glass(a: f32) -> impl Bundle {
    (BackgroundColor(alpha(NIGHT, a)), BorderColor::all(alpha(Color::WHITE, 0.18)), soft_shadow(0.35))
}

/// Texto que se lee sobre un color: blanco, o tinta si el fondo es muy claro.
pub fn on(c: Color) -> Color {
    if c.to_linear().luminance() > 0.62 { INK } else { Color::WHITE }
}

/// Nodo absoluto en coordenadas del lienzo.
pub fn at(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(x),
        top: px(y),
        width: px(w),
        height: px(h),
        ..default()
    }
}

pub fn centered(mut n: Node) -> Node {
    n.align_items = AlignItems::Center;
    n.justify_content = JustifyContent::Center;
    n
}

pub fn font(size: f32) -> TextFont {
    TextFont { weight: FontWeight(500), ..TextFont::from_font_size(size) }
}

/// Los dos pesos son de la misma familia, y el motor de texto escoge entre ellos por el peso
/// que se le pide, no por el archivo: hay que decírselo.
pub fn bold(size: f32) -> TextFont {
    TextFont { font: BOLD, weight: FontWeight(800), ..TextFont::from_font_size(size) }
}

pub fn label(p: &mut Ui, text: impl Into<String>, size: f32, color: Color) {
    p.spawn((
        Text::new(text),
        bold(size),
        TextColor(color),
        TextLayout::new_with_justify(Justify::Center),
    ));
}

pub fn paragraph(p: &mut Ui, text: impl Into<String>, size: f32, color: Color, width: f32) {
    p.spawn((
        Text::new(text),
        font(size),
        TextColor(color),
        Node { width: px(width), ..default() },
    ));
}

/// Texto destacado. Los títulos van limpios; el contorno se guarda para lo que flota sobre el
/// 3D y tiene que leerse encima de cualquier cosa.
#[derive(Clone, Copy)]
pub struct Stroke {
    pub size: f32,
    pub fill: Color,
    pub outline: Color,
    pub width: f32,
    pub shadow: Option<Color>,
}

impl Stroke {
    /// Título sobre un panel claro.
    pub fn title(size: f32, fill: Color) -> Self {
        Self { size, fill, outline: Color::WHITE, width: 0.0, shadow: None }
    }

    /// Texto blanco sobre un botón o una cabecera de color.
    pub fn light(size: f32, shade: Color) -> Self {
        Self { size, fill: Color::WHITE, outline: shade, width: 0.0, shadow: Some(alpha(shade, 0.35)) }
    }

    /// Rótulo enorme sobre la partida: blanco, con filo del color y sombra.
    pub fn hero(size: f32, color: Color) -> Self {
        Self { size, fill: Color::WHITE, outline: darken(color, 0.12), width: size * 0.055, shadow: Some(alpha(NIGHT, 0.55)) }
    }
}

pub fn stroked(p: &mut Ui, text: &str, s: Stroke) {
    stroked_in(p, text, s, None);
}

/// `max_width` permite que el texto salte de línea dentro de una tarjeta.
pub fn stroked_in(p: &mut Ui, text: &str, s: Stroke, max_width: Option<f32>) {
    let piece = |x: f32, y: f32, color: Color, flow: bool| {
        (
            Text::new(text),
            bold(s.size),
            TextColor(color),
            TextLayout::new_with_justify(Justify::Center),
            Node {
                position_type: if flow { PositionType::Relative } else { PositionType::Absolute },
                left: px(x),
                top: px(y),
                max_width: max_width.map_or(Val::Auto, px),
                ..default()
            },
        )
    };
    let drop = Vec2::new(0.0, (s.size * 0.045).max(1.0) + s.width);
    p.spawn(Node { flex_shrink: 0.0, justify_content: JustifyContent::Center, ..default() }).with_children(|p| {
        if s.width > 0.0 {
            for i in 0..8 {
                let d = Vec2::from_angle(i as f32 / 8.0 * std::f32::consts::TAU) * s.width;
                let mut e = p.spawn(piece(d.x, d.y, s.outline, false));
                if i == 2 && let Some(color) = s.shadow {
                    e.insert(TextShadow { offset: drop, color });
                }
            }
        }
        let mut e = p.spawn(piece(0.0, 0.0, s.fill, true));
        if s.width == 0.0 && let Some(color) = s.shadow {
            e.insert(TextShadow { offset: drop, color });
        }
    });
}

/// Ficha pequeña con un dato: jugadores, minutos, ronda…
pub fn chip(p: &mut Ui, text: impl Into<String>, size: f32, back: Color, ink: Color) {
    p.spawn((
        Node { padding: UiRect::axes(px(size * 0.62), px(size * 0.24)), border_radius: BorderRadius::MAX, flex_shrink: 0.0, ..centered(Node::default()) },
        BackgroundColor(back),
    ))
    .with_children(|p| label(p, text, size, ink));
}

#[derive(Clone)]
pub struct Btn {
    pub text: String,
    pub size: f32,
    pub color: Color,
    pub radius: f32,
    pub action: UiAction,
    pub node: Node,
    /// Resaltado permanente de opción elegida.
    pub selected: bool,
    pub enabled: bool,
}

pub fn btn(text: impl Into<String>, color: Color, action: UiAction, node: Node) -> Btn {
    Btn { text: text.into(), size: 26.0, color, radius: 16.0, action, node, selected: false, enabled: true }
}

impl Btn {
    pub fn size(mut self, s: f32) -> Self {
        self.size = s;
        self
    }
    pub fn round(mut self) -> Self {
        self.radius = 20.0;
        self
    }
    pub fn radius(mut self, r: f32) -> Self {
        self.radius = r;
        self
    }
    pub fn selected(mut self, s: bool) -> Self {
        self.selected = s;
        self
    }
    pub fn enabled(mut self, e: bool) -> Self {
        self.enabled = e;
        self
    }

    pub fn spawn(self, p: &mut Ui) {
        let color = if self.enabled { self.color } else { mix(GREY, Color::WHITE, 0.35) };
        let node = Node {
            border: UiRect::all(px(if self.selected { 4.0 } else { RIM })),
            border_radius: BorderRadius::all(px(self.radius)),
            ..centered(self.node.clone())
        };
        let mut e = p.spawn((
            node,
            vertical(lighten(color, 0.13), darken(color, 0.04)),
            BorderColor::all(if self.selected { Color::WHITE } else { alpha(Color::WHITE, 0.6) }),
            BoxShadow::new(alpha(darken(color, 0.35), if self.enabled { 0.38 } else { 0.12 }), px(0.0), px(6.0), px(-2.0), px(16.0)),
            Spring::default(),
            Outline::new(px(4.0), px(2.0), Color::NONE),
        ));
        if self.enabled {
            e.insert((Focusable::new(self.action), Interaction::None));
        }
        e.with_children(|p| {
            if !self.text.is_empty() {
                let s = Stroke::light(self.size, darken(color, 0.5));
                stroked(p, &self.text, if on(color) == INK { Stroke { fill: INK, shadow: None, ..s } } else { s });
            }
        });
    }
}

/// Pastilla de cristal con flecha para volver. `x` e `y` son la esquina de su hueco de 108.
pub fn back_button(p: &mut Ui, x: f32, y: f32, action: UiAction) {
    let node = Node {
        border: UiRect::all(px(RIM)),
        border_radius: BorderRadius::all(px(20.0)),
        ..at(x - 14.0, y + 32.0, 142.0, 58.0)
    };
    p.spawn((
        node,
        vertical(alpha(Color::WHITE, 0.96), alpha(hex(0xeef1fb), 0.94)),
        BorderColor::all(Color::WHITE),
        soft_shadow(0.3),
        Spring::default(),
        Outline::new(px(4.0), px(2.0), Color::NONE),
        Focusable::new(action),
        Interaction::None,
    ))
    .with_children(|p| {
        // Punta hecha con dos barras giradas.
        for (y, a) in [(-4.6f32, -0.78f32), (4.6, 0.78)] {
            p.spawn((
                Node { border_radius: BorderRadius::MAX, ..at(20.0, 25.0 + y, 17.0, 5.0) },
                BackgroundColor(PLUM),
                UiTransform::from_rotation(Rot2::radians(a)),
            ));
        }
        p.spawn(Node { align_items: AlignItems::Center, ..at(48.0, 0.0, 90.0, 55.0) }).with_children(|p| label(p, "Volver", 23.0, PLUM));
    });
}

/// Ventana: cristal claro casi opaco.
pub fn window(p: &mut Ui, x: f32, y: f32, w: f32, h: f32, body: impl FnOnce(&mut Ui)) {
    p.spawn((
        Node { border: UiRect::all(px(RIM)), border_radius: BorderRadius::all(px(24.0)), ..at(x, y, w, h) },
        vertical(alpha(Color::WHITE, 0.97), alpha(hex(0xf1f3fc), 0.96)),
        BorderColor::all(Color::WHITE),
        BoxShadow::new(Color::srgba(0.07, 0.08, 0.24, 0.34), px(0.0), px(14.0), px(-4.0), px(38.0)),
        Spring::pop(0.0),
    ))
    .with_children(body);
}

/// Panel de cristal con cabecera de color (los del menú principal).
pub fn block(p: &mut Ui, r: [f32; 4], color: Color, header: f32, delay: f32, body: impl FnOnce(&mut Ui)) {
    let [x, y, w, h] = r;
    p.spawn((
        Node { border: UiRect::all(px(RIM)), border_radius: BorderRadius::all(px(20.0)), ..at(x, y, w, h) },
        vertical(alpha(mix(color, Color::WHITE, 0.72), 0.72), alpha(mix(color, Color::WHITE, 0.86), 0.62)),
        BorderColor::all(alpha(Color::WHITE, 0.95)),
        soft_shadow(0.3),
        Spring::pop(delay),
    ))
    .with_children(|p| {
        p.spawn((
            Node { border_radius: BorderRadius::px(18.0, 18.0, 0.0, 0.0), ..at(0.0, 0.0, w - 2.0 * RIM, header) },
            BackgroundGradient::from(LinearGradient::to_right(vec![ColorStop::auto(darken(color, 0.03)), ColorStop::auto(mix(color, Color::WHITE, 0.24))])),
        ));
        body(p);
    });
}

/// Tarjeta con la miniatura 3D a sangre, el título debajo y, si hay, un dato en la esquina.
pub fn card(p: &mut Ui, r: [f32; 4], title: &str, color: Color, image: Handle<Image>, footer: Option<&str>, soon: bool, action: UiAction) {
    let [x, y, w, h] = r;
    let bar = if h > 180.0 { 48.0 } else { 40.0 };
    p.spawn((
        Node { border: UiRect::all(px(2.5)), border_radius: BorderRadius::all(px(16.0)), ..at(x, y, w, h) },
        BackgroundColor(Color::WHITE),
        BorderColor::all(Color::WHITE),
        soft_shadow(0.32),
        Spring::default(),
        Outline::new(px(4.0), px(2.0), Color::NONE),
        Focusable::new(action),
        Interaction::None,
    ))
    .with_children(|p| {
        let (iw, ih) = (w - 5.0, h - 5.0 - bar);
        p.spawn((
            Node { border_radius: BorderRadius::px(13.5, 13.5, 0.0, 0.0), overflow: Overflow::clip(), ..at(0.0, 0.0, iw, ih) },
            BackgroundColor(lighten(color, 0.5)),
        ))
        .with_children(|p| {
            // La miniatura es 8:5; se recorta lo que sobre por arriba y por abajo.
            let full = (iw * 0.625).max(ih);
            let wide = full * 1.6;
            p.spawn((Node { border_radius: BorderRadius::px(13.5, 13.5, 0.0, 0.0), ..at((iw - wide) / 2.0, (ih - full) / 2.0, wide, full) }, ImageNode::new(image)));
        });
        p.spawn((at(0.0, ih, iw, 3.0), BackgroundColor(color)));
        p.spawn(centered(at(0.0, ih + 3.0, iw, bar - 3.0))).with_children(|p| {
            let size = (iw * 1.62 / title.chars().count().max(8) as f32).clamp(15.0, 22.0);
            p.spawn((
                Text::new(title),
                bold(size),
                TextColor(INK),
                TextLayout::new_with_justify(Justify::Center),
                bevy::text::LineHeight::RelativeToFont(0.96),
                Node { max_width: px(w - 12.0), ..default() },
            ));
        });
        p.spawn(Node { justify_content: JustifyContent::End, ..at(6.0, 6.0, iw - 12.0, 26.0) }).with_children(|p| {
            if soon {
                chip(p, "Próximamente", 14.0, alpha(NIGHT, 0.72), Color::WHITE);
            } else if let Some(f) = footer {
                chip(p, f, 15.0, alpha(Color::WHITE, 0.93), INK);
            }
        });
    });
}

/// Iconito de persona (cabeza y cuerpo).
pub fn person(p: &mut Ui, s: f32, color: Color) {
    p.spawn(Node { width: px(s), height: px(s * 1.3), flex_shrink: 0.0, ..default() }).with_children(|p| {
        p.spawn((
            Node { border_radius: BorderRadius::MAX, ..at(s * 0.12, 0.0, s * 0.76, s * 0.76) },
            BackgroundColor(color),
            ZIndex(1),
        ));
        p.spawn((
            Node {
                border_radius: BorderRadius::px(s * 0.3, s * 0.3, s * 0.08, s * 0.08),
                ..at(s * 0.24, s * 0.66, s * 0.52, s * 0.62)
            },
            BackgroundColor(color),
        ));
    });
}

pub fn people(p: &mut Ui, n: usize, s: f32, color: Color) {
    p.spawn(Node { column_gap: px(s * 0.08), flex_shrink: 0.0, ..default() })
        .with_children(|p| (0..n).for_each(|_| person(p, s, color)));
}

/// Icono de móvil. Encendido lleva el color del jugador en la pantalla.
pub fn phone(p: &mut Ui, w: f32, player: usize, on: bool) {
    let h = w * 1.85;
    p.spawn((
        Node {
            width: px(w),
            height: px(h),
            flex_shrink: 0.0,
            border: UiRect::all(px((w * 0.08).max(2.0))),
            border_radius: BorderRadius::all(px(w * 0.24)),
            ..centered(Node::default())
        },
        BackgroundColor(if on { Color::WHITE } else { hex(0x74757f) }),
        BorderColor::all(hex(0x2e2c36)),
        soft_shadow(0.2),
    ))
    .with_children(|p| {
        let c = PLAYER_COLORS[player];
        p.spawn((
            Node {
                width: Val::Percent(82.0),
                height: Val::Percent(74.0),
                border_radius: BorderRadius::all(px(w * 0.1)),
                ..centered(Node::default())
            },
            if on { vertical(lighten(c, 0.35), c) } else { vertical(hex(0x55565f), hex(0x4a4b54)) },
        ))
        .with_children(|p| {
            label(p, format!("{}", player + 1), w * 0.52, if on { Color::WHITE } else { hex(0x8d8e99) })
        });
    });
}

/// Robotito: marca los sitios que juega la CPU. La fuente incluida no trae emojis.
pub fn robot(p: &mut Ui, s: f32, color: Color) {
    p.spawn(Node { width: px(s), height: px(s), flex_shrink: 0.0, ..default() }).with_children(|p| {
        let part = |p: &mut Ui, r: [f32; 4], round: f32, c: Color| {
            let [x, y, w, h] = r.map(|v| v * s);
            p.spawn((Node { border_radius: BorderRadius::all(px(round * s)), ..at(x, y, w, h) }, BackgroundColor(c)));
        };
        part(p, [0.46, 0.0, 0.08, 0.24], 0.04, color);
        part(p, [0.4, 0.0, 0.2, 0.18], 0.1, hex(0xff5f8a));
        part(p, [0.0, 0.46, 1.0, 0.26], 0.08, darken(color, 0.25));
        part(p, [0.09, 0.22, 0.82, 0.74], 0.2, color);
        part(p, [0.24, 0.4, 0.18, 0.22], 0.1, Color::WHITE);
        part(p, [0.58, 0.4, 0.18, 0.22], 0.1, Color::WHITE);
        part(p, [0.3, 0.74, 0.4, 0.08], 0.04, Color::WHITE);
    });
}

/// Aro con aspa o visto bueno para indicar "listo".
pub fn check(p: &mut Ui, x: f32, y: f32, s: f32) {
    p.spawn((
        Node { border: UiRect::all(px(3.0)), border_radius: BorderRadius::MAX, ..at(x, y, s, s) },
        BackgroundColor(hex(0x2fbf62)),
        BorderColor::all(Color::WHITE),
    ))
    .with_children(|p| {
        let bar = |p: &mut Ui, x: f32, y: f32, w: f32, a: f32| {
            p.spawn((
                Node { border_radius: BorderRadius::MAX, ..at(x * s, y * s, w * s, s * 0.13) },
                BackgroundColor(Color::WHITE),
                UiTransform::from_rotation(Rot2::radians(a)),
            ));
        };
        bar(p, 0.1, 0.47, 0.3, 0.78);
        bar(p, 0.24, 0.38, 0.52, -0.9);
    });
}

/// Retrato redondo de un avatar con aro de color.
pub fn portrait(p: &mut Ui, s: f32, color: Color, image: Handle<Image>) {
    p.spawn((
        Node {
            width: px(s),
            height: px(s),
            flex_shrink: 0.0,
            border: UiRect::all(px((s * 0.05).max(2.0))),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        vertical(lighten(color, 0.55), color),
        BorderColor::all(Color::WHITE),
        soft_shadow(0.22),
    ))
    .with_children(|p| {
        p.spawn((
            Node { width: Val::Percent(100.0), height: Val::Percent(100.0), border_radius: BorderRadius::MAX, ..default() },
            ImageNode::new(image),
        ));
    });
}

/// Cabecera de la sala: a qué se juega a la izquierda y en qué paso se está a la derecha.
pub fn lobby_header(p: &mut Ui, title: &str, step: &str) {
    p.spawn((
        Node { border: UiRect::bottom(px(RIM)), ..at(-800.0, -400.0, 2880.0, 512.0) },
        BackgroundGradient::from(LinearGradient::to_right(vec![ColorStop::percent(hex(0x5a45d6), 25.0), ColorStop::percent(hex(0x8a5cf0), 75.0)])),
        BorderColor::all(alpha(Color::WHITE, 0.7)),
        soft_shadow(0.3),
    ));
    p.spawn(Node { align_items: AlignItems::Center, ..at(70.0, 30.0, 700.0, 66.0) }).with_children(|p| stroked(p, title, Stroke::light(42.0, PLUM)));
    p.spawn(Node { align_items: AlignItems::Center, justify_content: JustifyContent::End, ..at(560.0, 30.0, 630.0, 66.0) })
        .with_children(|p| chip(p, step, 25.0, alpha(Color::WHITE, 0.2), Color::WHITE));
}
