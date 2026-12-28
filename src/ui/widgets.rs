//! Piezas de interfaz: textos con contorno, botones pastilla, tarjetas, paneles…
//! Todo se diseña sobre un lienzo de 1280×720 que `UiScale` adapta a la ventana.

use bevy::prelude::*;

use crate::geo::{darken, hex, lighten, mix};
use crate::kit::BOLD;
use crate::state::PLAYER_COLORS;
use crate::ui::nav::{Focusable, Spring};
use crate::ui::UiAction;

pub const CANVAS: Vec2 = Vec2::new(1280.0, 720.0);

pub const PINK: Color = hex(0xff2f92);
pub const PLUM: Color = hex(0x7d1846);
pub const INK: Color = hex(0x4a4350);
pub const CORAL: Color = hex(0xff6675);
pub const AMBER: Color = hex(0xffa41c);
pub const MINT: Color = hex(0x6ccf7c);
pub const SKY: Color = hex(0x36b4f4);
pub const VIOLET: Color = hex(0xb45cf5);
pub const GOLD: Color = hex(0xffc21a);
pub const GREY: Color = hex(0xaeb2bf);

pub type Ui<'a> = ChildSpawnerCommands<'a>;

pub fn alpha(c: Color, a: f32) -> Color {
    c.with_alpha(a)
}

pub fn vertical(top: Color, bottom: Color) -> BackgroundGradient {
    BackgroundGradient::from(LinearGradient::to_bottom(vec![ColorStop::auto(top), ColorStop::auto(bottom)]))
}

pub fn soft_shadow(a: f32) -> BoxShadow {
    BoxShadow::new(Color::srgba(0.35, 0.1, 0.2, a), px(0.0), px(5.0), px(0.0), px(9.0))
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
    TextFont::from_font_size(size)
}

pub fn bold(size: f32) -> TextFont {
    font(size).with_font(BOLD)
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

/// Texto con contorno grueso y, opcionalmente, sombra dura: el sello visual de los títulos.
#[derive(Clone, Copy)]
pub struct Stroke {
    pub size: f32,
    pub fill: Color,
    pub outline: Color,
    pub width: f32,
    pub shadow: Option<Color>,
}

impl Stroke {
    pub fn title(size: f32, fill: Color) -> Self {
        Self { size, fill, outline: Color::WHITE, width: size * 0.075, shadow: Some(alpha(hex(0x3a1626), 0.75)) }
    }

    pub fn light(size: f32, outline: Color) -> Self {
        Self { size, fill: Color::WHITE, outline, width: (size * 0.07).max(1.5), shadow: None }
    }
}

pub fn stroked(p: &mut Ui, text: &str, s: Stroke) {
    stroked_in(p, text, s, None);
}

/// `max_width` permite que el texto salte de línea dentro de una tarjeta.
pub fn stroked_in(p: &mut Ui, text: &str, s: Stroke, max_width: Option<f32>) {
    let copy = |p: &mut Ui, x: f32, y: f32, color: Color, flow: bool| {
        let node = Node {
            position_type: if flow { PositionType::Relative } else { PositionType::Absolute },
            left: px(x),
            top: px(y),
            max_width: max_width.map_or(Val::Auto, px),
            ..default()
        };
        p.spawn((
            Text::new(text),
            bold(s.size),
            TextColor(color),
            TextLayout::new_with_justify(Justify::Center),
            node,
        ));
    };
    p.spawn(Node { flex_shrink: 0.0, justify_content: JustifyContent::Center, ..default() })
        .with_children(|p| {
            let w = s.width;
            if let Some(c) = s.shadow {
                for x in [-w, 0.0, w] {
                    copy(p, x, w + s.size * 0.06, c, false);
                }
            }
            for i in 0..12 {
                let d = Vec2::from_angle(i as f32 / 12.0 * std::f32::consts::TAU) * w;
                copy(p, d.x, d.y, s.outline, false);
            }
            copy(p, 0.0, 0.0, s.fill, true);
        });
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
    Btn { text: text.into(), size: 26.0, color, radius: 18.0, action, node, selected: false, enabled: true }
}

impl Btn {
    pub fn size(mut self, s: f32) -> Self {
        self.size = s;
        self
    }
    pub fn round(mut self) -> Self {
        self.radius = 200.0;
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
        let color = if self.enabled { self.color } else { GREY };
        let node = Node {
            border: UiRect::all(px(4.0)),
            border_radius: BorderRadius::all(px(self.radius)),
            ..centered(self.node.clone())
        };
        let mut e = p.spawn((
            node,
            vertical(darken(color, 0.1), lighten(color, 0.34)),
            BorderColor::all(if self.selected { hex(0xfff27a) } else { Color::WHITE }),
            soft_shadow(0.3),
            Spring::default(),
            Outline::new(px(4.0), px(1.0), Color::NONE),
        ));
        if self.enabled {
            e.insert((Focusable::new(self.action), Interaction::None));
        }
        e.with_children(|p| {
            gloss(p, self.radius);
            if !self.text.is_empty() {
                stroked(p, &self.text, Stroke::light(self.size, darken(color, 0.52)));
            }
        });
    }
}

/// Reflejo superior de los botones.
pub fn gloss(p: &mut Ui, radius: f32) {
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            top: px(3.0),
            left: Val::Percent(4.0),
            right: Val::Percent(4.0),
            height: Val::Percent(34.0),
            border_radius: BorderRadius::all(px((radius - 5.0).max(4.0))),
            ..default()
        },
        vertical(alpha(Color::WHITE, 0.55), alpha(Color::WHITE, 0.12)),
    ));
}

/// Botón circular rosa con flecha de volver.
pub fn back_button(p: &mut Ui, x: f32, y: f32, action: UiAction) {
    let node = Node {
        border: UiRect::all(px(5.0)),
        border_radius: BorderRadius::MAX,
        ..centered(at(x, y, 108.0, 108.0))
    };
    p.spawn((
        node,
        vertical(hex(0xe0559f), hex(0xffa9da)),
        BorderColor::all(Color::WHITE),
        soft_shadow(0.32),
        Spring::default(),
        Outline::new(px(4.0), px(1.0), Color::NONE),
        Focusable::new(action),
        Interaction::None,
    ))
    .with_children(|p| {
        gloss(p, 60.0);
        // Flecha hecha con dos barras giradas y un asta.
        for (y, a) in [(-10.0f32, -0.78f32), (10.0, 0.78)] {
            p.spawn((
                Node { border_radius: BorderRadius::MAX, ..at(23.0, 45.0 + y, 32.0, 9.0) },
                BackgroundColor(Color::WHITE),
                UiTransform::from_rotation(Rot2::radians(a)),
            ));
        }
        p.spawn((
            Node { border_radius: BorderRadius::MAX, ..at(30.0, 45.0, 42.0, 9.0) },
            BackgroundColor(Color::WHITE),
        ));
        p.spawn(Node { justify_content: JustifyContent::Center, ..at(0.0, 104.0, 98.0, 30.0) })
            .with_children(|p| stroked(p, "Volver", Stroke::light(21.0, hex(0xb02a72))));
    });
}

/// Panel blanco redondeado de las ventanas.
pub fn window(p: &mut Ui, x: f32, y: f32, w: f32, h: f32, body: impl FnOnce(&mut Ui)) {
    p.spawn((
        Node { border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(32.0)), ..at(x, y, w, h) },
        vertical(hex(0xfff0f3), Color::WHITE),
        BorderColor::all(hex(0xcfc6cc)),
        BoxShadow::new(Color::srgba(0.25, 0.08, 0.15, 0.42), px(0.0), px(7.0), px(0.0), px(14.0)),
        Spring::pop(0.0),
    ))
    .with_children(body);
}

/// Bloque de color con cabecera (los del menú principal).
pub fn block(p: &mut Ui, r: [f32; 4], color: Color, header: f32, delay: f32, body: impl FnOnce(&mut Ui)) {
    let [x, y, w, h] = r;
    p.spawn((
        Node { border: UiRect::all(px(4.0)), border_radius: BorderRadius::all(px(18.0)), ..at(x, y, w, h) },
        BackgroundColor(alpha(lighten(color, 0.42), 0.88)),
        BorderColor::all(lighten(color, 0.25)),
        soft_shadow(0.32),
        Spring::pop(delay),
    ))
    .with_children(|p| {
        p.spawn((
            Node {
                border_radius: BorderRadius::px(13.0, 13.0, 0.0, 0.0),
                ..at(0.0, 0.0, w - 8.0, header)
            },
            vertical(color, mix(color, Color::WHITE, 0.12)),
        ));
        body(p);
    });
}

/// Tarjeta blanca con título y miniatura 3D.
pub fn card(p: &mut Ui, r: [f32; 4], title: &str, color: Color, image: Handle<Image>, footer: Option<&str>, soon: bool, action: UiAction) {
    let [x, y, w, h] = r;
    let foot = if footer.is_some() { 34.0 } else { 0.0 };
    p.spawn((
        Node { border: UiRect::all(px(3.0)), border_radius: BorderRadius::all(px(16.0)), ..at(x, y, w, h) },
        vertical(Color::WHITE, hex(0xe9e6ea)),
        BorderColor::all(Color::WHITE),
        soft_shadow(0.34),
        Spring::default(),
        Outline::new(px(4.0), px(1.0), Color::NONE),
        Focusable::new(action),
        Interaction::None,
    ))
    .with_children(|p| {
        let size = if title.chars().count() > 14 { 19.0 } else { 23.0 };
        p.spawn(centered(at(2.0, 1.0, w - 10.0, 46.0))).with_children(|p| {
            p.spawn((
                Text::new(title),
                bold(size),
                TextColor(darken(color, 0.22)),
                TextLayout::new_with_justify(Justify::Center),
                bevy::text::LineHeight::RelativeToFont(0.92),
                Node { max_width: px(w - 14.0), ..default() },
            ));
        });
        let ih = h - 60.0 - foot;
        p.spawn((
            Node { border_radius: BorderRadius::all(px(11.0)), overflow: Overflow::clip(), ..at(6.0, 47.0, w - 18.0, ih) },
            BackgroundColor(lighten(color, 0.5)),
        ))
        .with_children(|p| {
            // La miniatura es 8:5; se recorta lo que sobre por arriba y por abajo.
            let (iw, full) = (w - 18.0, (w - 18.0) * 0.625);
            p.spawn((at(0.0, (ih - full) / 2.0, iw, full), ImageNode::new(image)));
        });
        if soon {
            p.spawn((
                Node {
                    border: UiRect::all(px(2.0)),
                    border_radius: BorderRadius::MAX,
                    ..centered(at((w - 126.0) / 2.0, 47.0 + ih - 29.0, 120.0, 25.0))
                },
                BackgroundColor(alpha(hex(0x5b4a62), 0.86)),
                BorderColor::all(Color::WHITE),
            ))
            .with_children(|p| label(p, "Próximamente", 14.0, Color::WHITE));
        }
        if let Some(f) = footer {
            p.spawn(centered(at(0.0, h - foot - 9.0, w - 6.0, foot)))
                .with_children(|p| label(p, f, 24.0, INK));
        }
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

/// Cabecera morada de la sala: título a la izquierda en pestaña y paso a la derecha.
pub fn lobby_header(p: &mut Ui, title: &str, step: &str) {
    p.spawn((
        Node { border: UiRect::bottom(px(4.0)), ..at(-800.0, -400.0, 2880.0, 528.0) },
        BackgroundGradient::from(LinearGradient::to_right(vec![
            ColorStop::auto(hex(0xec8fd3)),
            ColorStop::auto(hex(0xb573e6)),
        ])),
        BorderColor::all(Color::WHITE),
    ));
    p.spawn((
        Node {
            align_items: AlignItems::Center,
            padding: UiRect::left(px(870.0)),
            border_radius: BorderRadius::px(0.0, 46.0, 0.0, 0.0),
            ..at(-800.0, 62.0, 1290.0, 62.0)
        },
        BackgroundColor(alpha(Color::WHITE, 0.72)),
    ))
    .with_children(|p| stroked(p, title, Stroke::title(37.0, PINK)));
    p.spawn(Node {
        align_items: AlignItems::Center,
        justify_content: JustifyContent::End,
        ..at(500.0, 62.0, 700.0, 62.0)
    })
    .with_children(|p| stroked(p, step, Stroke::light(34.0, PLUM)));
}
