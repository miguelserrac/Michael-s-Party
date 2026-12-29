//! El atlas de Gira mundial: la proyección, las costas dibujadas a mano en longitud y latitud, y
//! el relieve con sus climas. De aquí salen las mallas de la tierra, los bosques y el mar.

use std::sync::OnceLock;

use bevy::prelude::*;

use super::globe_map as globe;
use crate::geo::*;
use crate::minigames::decor::{dice, put};
use crate::textures::Tex;

// ---------------------------------------------------------------- Proyección

/// Unidades de mundo por grado en cada tramo: Europa y los trópicos se ensanchan y los polos se
/// encogen, para que haya sitio donde hay casillas.
const LON: [(f32, f32); 9] = [(-172.0, 0.12), (-130.0, 0.2), (-34.0, 0.165), (-13.0, 0.265), (42.0, 0.235), (56.0, 0.19), (100.0, 0.235), (156.0, 0.15), (182.0, 0.15)];
/// Lo mismo para la latitud, de norte a sur (en negativo, para que crezca).
const LAT: [(f32, f32); 7] = [(-86.0, 0.1), (-72.0, 0.15), (-66.0, 0.33), (-34.0, 0.245), (36.0, 0.16), (60.0, 0.1), (90.0, 0.1)];
/// Lo que hay del borde del mapa a su centro.
const MIDDLE: Vec2 = Vec2::new(35.5, 17.3);

fn stretch(t: &[(f32, f32)], v: f32) -> f32 {
    let mut x = 0.0;
    for (k, (from, d)) in t.iter().enumerate() {
        let to = t.get(k + 1).map_or(f32::MAX, |n| n.0);
        if v < to {
            return x + (v - from) * d;
        }
        x += (to - from) * d;
    }
    x
}

fn shrink(t: &[(f32, f32)], x: f32) -> f32 {
    let mut left = x;
    for (k, (from, d)) in t.iter().enumerate() {
        let wide = t.get(k + 1).map_or(f32::MAX, |n| (n.0 - from) * d);
        if left < wide {
            return from + left / d;
        }
        left -= wide;
    }
    0.0
}

/// De (longitud, latitud) al tablero.
pub fn project((lon, lat): (f32, f32)) -> Vec2 {
    Vec2::new(stretch(&LON, lon), stretch(&LAT, -lat)) - MIDDLE
}

/// Y vuelta: longitud en `x` y latitud en `y`.
fn degrees(p: Vec2) -> Vec2 {
    let p = p + MIDDLE;
    Vec2::new(shrink(&LON, p.x), -shrink(&LAT, p.y))
}

// ---------------------------------------------------------------- Costas

/// Costas, en (longitud, latitud). Algo caricaturescas: Florida, Italia o Japón se ven más grandes.
const COASTS: &[&[(f32, f32)]] = &[
    // América del Norte
    &[
        (-166.0, 68.5), (-156.0, 71.3), (-141.0, 69.7), (-128.0, 70.0), (-115.0, 68.0), (-95.0, 68.0), (-94.0, 72.0), (-88.0, 68.0), (-82.0, 69.0), 
        (-81.0, 67.0), (-86.0, 66.0), (-87.0, 64.5), (-94.0, 61.0), (-94.5, 58.8), (-88.0, 56.7), (-82.3, 55.2), (-82.0, 52.8), (-79.0, 51.5), (-78.5, 54.6), 
        (-76.5, 57.5), (-78.0, 60.0), (-78.0, 62.3), (-73.0, 62.0), (-69.0, 61.0), (-69.5, 58.8), (-65.5, 60.0), (-62.0, 57.5), (-59.0, 54.5), (-56.0, 52.5), 
        (-59.5, 50.2), (-66.5, 50.0), (-70.0, 47.4), (-64.5, 48.7), (-65.0, 47.0), (-61.0, 46.0), (-64.0, 44.0), (-67.0, 44.6), (-70.5, 43.0), (-69.5, 41.5), 
        (-74.0, 40.6), (-76.0, 37.5), (-75.5, 35.3), (-78.5, 33.5), (-80.5, 31.5), (-78.6, 27.0), (-79.2, 24.3), (-81.6, 24.6), (-83.0, 28.0), (-85.0, 29.6), 
        (-89.5, 29.4), (-94.0, 29.2), (-97.5, 27.0), (-97.8, 23.0), (-96.0, 19.3), (-93.5, 18.0), (-91.3, 18.6), (-91.0, 21.3), (-86.0, 22.0), (-86.8, 18.0), 
        (-88.0, 15.9), (-83.0, 15.4), (-83.0, 11.0), (-80.5, 9.2), (-77.0, 9.0), (-77.0, 6.5), (-80.0, 6.2), (-84.0, 8.0), (-87.0, 11.6), (-92.5, 13.6), 
        (-96.0, 15.4), (-100.5, 16.6), (-105.8, 19.5), (-106.0, 22.0), (-109.5, 26.8), (-112.8, 31.2), (-114.8, 31.6), (-112.6, 27.5), (-109.6, 23.2), 
        (-111.0, 21.9), (-114.5, 24.5), (-118.0, 29.5), (-119.0, 33.0), (-121.5, 34.6), (-123.5, 38.0), (-125.0, 41.0), (-125.0, 46.0), (-124.0, 48.8), 
        (-128.0, 51.0), (-131.0, 54.5), (-134.5, 57.7), (-140.0, 59.5), (-147.0, 60.8), (-151.5, 59.5), (-156.0, 56.5), (-165.0, 53.6), (-160.0, 57.2), 
        (-157.5, 58.9), (-163.0, 58.7), (-166.5, 61.2), (-165.0, 63.2), (-161.0, 64.5), (-168.0, 65.5),
    ],
    // Baffin
    &[
        (-62.0, 66.0), (-66.0, 62.5), (-72.0, 64.0), (-78.0, 64.8), (-74.0, 68.5), (-90.0, 72.0), (-88.0, 74.0), (-80.0, 74.0), (-69.0, 71.0),
    ],
    // Victoria
    &[
        (-118.0, 70.5), (-105.0, 69.6), (-101.0, 73.0), (-114.0, 74.0), (-124.0, 73.5),
    ],
    // Ellesmere
    &[
        (-94.0, 76.5), (-78.0, 77.0), (-66.0, 82.0), (-80.0, 83.0), (-96.0, 81.0),
    ],
    // Groenlandia
    &[
        (-72.0, 78.0), (-58.0, 76.0), (-54.0, 70.0), (-53.0, 65.0), (-44.0, 59.3), (-39.5, 65.0), (-23.0, 69.5), (-18.0, 74.0), (-14.0, 80.0), (-32.0, 83.6), 
        (-58.0, 82.5),
    ],
    // Terranova
    &[
        (-60.0, 47.5), (-53.0, 46.3), (-54.0, 49.5), (-56.5, 51.5),
    ],
    // Cuba
    &[
        (-86.0, 21.6), (-83.0, 23.8), (-77.0, 22.6), (-73.3, 20.0), (-78.0, 19.3),
    ],
    // La Española
    &[
        (-73.6, 17.6), (-72.6, 20.3), (-67.8, 19.0), (-68.5, 17.4),
    ],
    // Hawái
    &[
        (-160.0, 22.0), (-155.0, 20.4), (-156.0, 18.3), (-161.0, 20.6),
    ],
    // América del Sur
    &[
        (-79.5, 8.4), (-75.5, 11.2), (-71.5, 12.4), (-67.0, 10.8), (-62.0, 10.7), (-57.0, 6.5), (-51.5, 4.6), (-49.5, 0.5), (-44.0, -2.0), (-38.5, -3.2), 
        (-34.6, -5.0), (-34.4, -9.0), (-38.5, -13.0), (-38.8, -18.0), (-41.0, -22.4), (-46.5, -24.3), (-48.3, -27.5), (-53.4, -34.0), (-57.8, -34.4), 
        (-56.8, -37.2), (-61.8, -39.4), (-64.6, -41.5), (-63.8, -43.5), (-66.8, -46.0), (-65.8, -48.5), (-68.6, -51.5), (-66.6, -55.5), (-70.5, -56.2), 
        (-74.5, -52.5), (-75.5, -47.0), (-73.6, -41.0), (-73.8, -36.0), (-71.8, -30.0), (-70.6, -19.0), (-76.0, -15.0), (-79.4, -8.0), (-81.8, -5.0), 
        (-80.8, -1.5), (-80.2, 1.5), (-77.8, 5.0),
    ],
    // Malvinas
    &[
        (-62.0, -51.0), (-58.0, -51.0), (-58.5, -52.8), (-61.5, -52.8),
    ],
    // Eurasia
    &[
        (-9.4, 43.4), (-9.9, 38.7), (-9.2, 36.6), (-5.6, 35.9), (-2.0, 36.6), (0.3, 38.6), (3.4, 42.0), (5.5, 43.2), (8.6, 44.2), (10.3, 43.0), (12.0, 41.4), 
        (15.2, 39.6), (15.6, 37.4), (17.0, 38.4), (18.8, 40.2), (16.4, 41.8), (13.8, 43.4), (12.6, 45.1), (14.0, 45.0), (16.0, 43.6), (19.2, 41.6), 
        (19.8, 39.6), (21.4, 36.6), (23.4, 36.0), (24.0, 38.0), (23.0, 40.0), (25.4, 40.6), (26.6, 39.0), (27.6, 36.6), (31.0, 36.3), (36.0, 36.4), 
        (34.8, 32.0), (34.0, 31.2), (32.6, 31.0), (33.0, 29.4), (34.4, 27.4), (35.4, 28.6), (38.0, 24.0), (40.0, 20.0), (43.0, 16.0), (43.6, 12.4), 
        (46.0, 12.8), (52.0, 15.4), (55.6, 17.0), (60.4, 22.3), (57.0, 25.8), (53.6, 24.0), (51.5, 25.4), (48.5, 29.2), (50.4, 30.2), (52.6, 27.8), 
        (57.0, 26.9), (61.5, 25.0), (67.0, 24.6), (69.6, 21.0), (72.6, 20.0), (73.4, 15.0), (76.8, 8.0), (78.4, 8.0), (80.6, 12.8), (81.0, 15.6), 
        (86.8, 20.2), (91.0, 22.3), (94.0, 18.0), (94.6, 15.6), (97.4, 16.4), (98.2, 12.0), (98.0, 8.0), (100.5, 4.6), (103.4, 1.0), (104.4, 1.4), 
        (103.8, 5.0), (101.0, 7.6), (100.0, 11.0), (100.6, 13.2), (102.6, 11.8), (105.0, 8.4), (109.6, 11.6), (107.6, 17.0), (106.6, 20.0), (109.0, 21.4), 
        (114.0, 22.0), (119.4, 25.3), (122.4, 30.0), (120.0, 35.0), (122.8, 37.0), (118.6, 38.8), (121.5, 40.2), (124.6, 39.6), (124.8, 37.5), (126.0, 34.0), 
        (129.8, 35.0), (128.4, 39.4), (131.5, 42.6), (136.0, 44.0), (141.0, 48.5), (141.4, 53.0), (136.5, 54.8), (143.0, 59.0), (155.0, 59.2), (160.0, 61.2), 
        (156.2, 57.0), (156.4, 50.5), (160.0, 52.5), (164.0, 59.8), (168.0, 61.5), (172.0, 60.0), (177.0, 62.4), (182.0, 64.8), (181.0, 67.0), (176.0, 69.4), 
        (168.0, 70.2), (160.0, 70.0), (140.0, 72.6), (130.0, 71.2), (113.0, 74.2), (104.0, 78.0), (87.0, 75.5), (80.0, 73.0), (71.0, 73.0), (66.0, 69.0), 
        (54.0, 69.0), (44.0, 68.4), (43.5, 66.4), (39.5, 64.8), (34.5, 64.6), (33.0, 66.6), (41.0, 66.8), (40.0, 68.4), (30.0, 71.4), (20.0, 70.4), 
        (13.5, 68.0), (10.0, 64.0), (4.6, 62.0), (5.0, 58.8), (8.0, 57.8), (10.4, 59.0), (12.0, 57.6), (13.0, 55.2), (16.0, 55.8), (17.0, 58.6), 
        (18.8, 60.2), (17.4, 62.0), (21.6, 65.4), (25.0, 65.6), (21.2, 63.0), (21.0, 60.6), (23.0, 59.7), (29.6, 60.0), (28.0, 59.2), (23.6, 59.2), 
        (24.0, 57.4), (21.0, 57.0), (20.0, 54.8), (14.0, 54.2), (10.9, 54.2), (10.6, 57.8), (8.0, 57.2), (8.6, 54.0), (4.7, 53.2), (2.8, 51.3), (1.0, 50.0), 
        (-1.6, 49.6), (-5.2, 48.6), (-1.8, 46.4), (-1.6, 43.7),
    ],
    // Gran Bretaña
    &[
        (-6.6, 49.8), (1.6, 50.8), (2.6, 52.8), (0.2, 54.0), (-1.0, 56.0), (-1.0, 57.6), (-2.4, 59.4), (-6.0, 59.0), (-7.0, 56.8), (-5.2, 55.0), 
        (-3.2, 54.0), (-5.2, 53.2), (-5.8, 51.8), (-3.0, 51.6),
    ],
    // Irlanda
    &[
        (-7.0, 51.4), (-11.8, 51.0), (-11.4, 54.2), (-8.4, 56.0), (-6.6, 54.6),
    ],
    // Islandia
    &[
        (-23.5, 63.6), (-18.5, 62.8), (-13.0, 64.8), (-15.5, 66.8), (-22.0, 67.0), (-25.0, 65.3),
    ],
    // Sicilia
    &[
        (11.8, 37.4), (14.8, 37.2), (14.4, 35.6), (12.6, 36.2),
    ],
    // Córcega y Cerdeña
    &[
        (7.8, 38.6), (9.8, 38.8), (9.6, 43.0), (8.0, 42.0),
    ],
    // Creta
    &[
        (23.6, 35.2), (27.4, 34.9), (26.0, 33.9), (23.8, 34.3),
    ],
    // Svalbard
    &[
        (13.0, 79.0), (24.0, 78.5), (26.0, 81.0), (12.0, 81.0),
    ],
    // Nueva zembla
    &[
        (51.0, 71.5), (57.0, 71.0), (69.0, 77.0), (60.0, 77.0),
    ],
    // África
    &[
        (-6.2, 35.4), (1.0, 36.4), (10.0, 37.4), (11.2, 33.8), (15.0, 32.0), (20.0, 30.4), (22.0, 32.6), (29.0, 31.0), (32.6, 31.0), (32.4, 29.4), 
        (35.0, 24.0), (36.8, 20.5), (38.8, 15.5), (42.6, 11.6), (51.8, 12.0), (48.6, 4.5), (42.0, -2.0), (39.4, -6.0), (41.0, -11.0), (40.8, -15.0), 
        (35.2, -19.8), (35.6, -24.0), (33.0, -26.0), (31.2, -30.0), (26.0, -34.4), (19.2, -35.2), (17.6, -32.0), (14.6, -26.5), (11.6, -17.5), (13.4, -11.0), 
        (11.8, -5.5), (8.6, -0.8), (9.2, 3.8), (6.0, 4.0), (3.0, 6.0), (-3.0, 4.8), (-8.0, 4.0), (-13.4, 8.6), (-17.2, 12.8), (-17.8, 15.0), (-17.0, 20.0), 
        (-15.0, 26.0), (-10.6, 30.0), (-9.8, 32.5),
    ],
    // Madagascar
    &[
        (52.0, -11.4), (54.2, -16.0), (50.6, -26.4), (45.8, -26.2), (44.8, -22.0), (46.4, -16.6),
    ],
    // Australia
    &[
        (113.6, -22.0), (117.0, -20.4), (122.0, -17.6), (125.0, -14.0), (130.0, -11.4), (133.0, -10.6), (137.0, -11.8), (135.6, -15.0), (139.0, -17.6), 
        (141.0, -17.0), (141.7, -12.0), (142.8, -10.0), (145.6, -15.0), (149.4, -20.5), (153.4, -25.5), (153.8, -29.5), (151.4, -34.0), (150.0, -38.2), 
        (146.3, -39.6), (141.0, -38.8), (138.4, -35.4), (137.4, -33.4), (136.0, -35.4), (131.2, -31.9), (124.0, -33.4), (118.0, -35.6), (114.6, -34.6), 
        (115.2, -31.0), (113.0, -25.5),
    ],
    // Tasmania
    &[
        (144.4, -41.0), (149.0, -41.0), (147.0, -44.6),
    ],
    // Nueva Zelanda, norte
    &[
        (169.0, -32.0), (176.0, -34.0), (184.5, -36.8), (182.0, -41.0), (175.6, -42.4), (171.6, -39.2), (172.4, -36.4),
    ],
    // Nueva Zelanda, sur
    &[
        (170.6, -40.8), (179.0, -43.2), (177.0, -47.8), (170.6, -51.6), (163.4, -49.6), (166.0, -43.4),
    ],
    // Japón
    &[
        (130.4, 33.8), (130.6, 30.2), (133.4, 31.0), (134.4, 33.0), (137.6, 33.2), (142.4, 33.8), (145.2, 35.4), (146.4, 40.0), (145.4, 42.0), (140.2, 41.6), 
        (138.6, 38.4), (136.4, 36.8), (134.0, 35.4),
    ],
    // Hokkaido
    &[
        (143.4, 43.0), (147.2, 42.6), (151.0, 44.6), (146.6, 47.4), (144.8, 45.6),
    ],
    // Sajalín
    &[
        (143.6, 48.6), (145.4, 50.6), (144.4, 55.0), (143.0, 53.0),
    ],
    // Taiwán
    &[
        (120.8, 22.0), (122.6, 25.0), (121.0, 25.4), (119.8, 23.0),
    ],
    // Luzon
    &[
        (120.0, 14.0), (120.0, 18.8), (122.6, 18.6), (122.4, 14.4), (125.0, 12.0), (123.0, 11.6),
    ],
    // Mindanao
    &[
        (121.6, 7.0), (125.5, 10.0), (127.0, 6.4), (124.0, 5.2),
    ],
    // Sumatra
    &[
        (94.6, 6.2), (98.8, 4.0), (104.4, -1.6), (106.6, -3.4), (105.8, -6.0), (102.0, -4.6), (98.0, 1.0),
    ],
    // Java
    &[
        (105.0, -7.2), (110.5, -7.0), (115.0, -8.4), (110.0, -9.4),
    ],
    // Borneo
    &[
        (108.8, 1.8), (112.0, 3.4), (116.6, 7.6), (119.6, 5.0), (118.0, 1.0), (116.2, -4.4), (110.2, -3.4),
    ],
    // Célebes
    &[
        (119.2, -5.8), (120.0, 1.4), (125.4, 2.0), (125.0, 0.4), (121.6, 0.0), (123.0, -4.8), (121.0, -3.4), (120.6, -6.0),
    ],
    // Nueva guinea
    &[
        (130.6, -0.6), (135.0, -2.4), (141.0, -2.0), (148.4, -6.0), (151.4, -10.6), (146.0, -9.4), (143.0, -8.6), (138.0, -8.4), (137.4, -5.4), 
        (132.6, -3.8),
    ],
    // Singapur, con sitio para sus torres
    &[
        (106.0, 8.0), (107.4, 4.4), (111.0, 3.0), (114.6, 5.0), (115.0, 9.0), (112.4, 12.0), (108.4, 11.6),
    ],
    // Isla de Pascua
    &[
        (-112.0, -25.0), (-107.4, -25.4), (-107.6, -29.4), (-111.6, -29.6),
    ],
    // Antártida
    &[
        (-230.0, -70.0), (-160.0, -72.0), (-128.0, -70.0), (-100.0, -72.0), (-78.0, -69.0), (-62.0, -63.0), (-56.0, -65.0), (-58.0, -72.0), (-36.0, -76.0),
        (-14.0, -70.0), (20.0, -68.0), (54.0, -65.5), (84.0, -67.0), (112.0, -65.5), (146.0, -67.0), (168.0, -71.0), (190.0, -73.0), (240.0, -68.0), (240.0, -200.0), (-230.0, -200.0),
    ],
    // Ceilán
    &[
        (80.0, 9.8), (82.6, 7.6), (81.4, 5.4), (79.6, 6.6),
    ],
];

/// Mares interiores y grandes lagos.
const LAKES: &[&[(f32, f32)]] = &[
    // Grandes lagos
    &[
        (-92.5, 46.8), (-88.0, 48.6), (-84.0, 47.0), (-80.0, 45.6), (-81.8, 42.8), (-84.0, 45.0), (-85.8, 41.4), (-88.2, 41.8), (-87.6, 45.6),
    ],
    // Negro
    &[
        (28.0, 43.4), (30.6, 46.4), (34.0, 45.8), (34.0, 44.6), (37.4, 45.4), (41.8, 42.0), (38.0, 40.9), (33.0, 41.8), (28.8, 41.0),
    ],
    // Caspio
    &[
        (47.0, 45.8), (52.0, 47.2), (53.6, 45.0), (51.2, 42.8), (54.0, 40.0), (54.2, 36.8), (49.6, 37.0), (49.4, 40.6),
    ],
    // Victoria lago
    &[
        (32.0, 0.4), (34.4, 0.2), (33.4, -2.8), (31.8, -2.2),
    ],
    // Baikal
    &[
        (104.0, 51.6), (109.6, 55.6), (108.0, 52.6),
    ],
];

/// Cordilleras: por dónde van, alto y ancho.
const RANGES: &[(&[(f32, f32)], f32, f32)] = &[
    // Alaska y Rocosas
    (&[(-156.0, 61.5), (-147.0, 63.0), (-138.0, 61.0)], 1.3, 0.7),
    (&[(-131.0, 57.5), (-123.5, 51.0), (-113.0, 47.5), (-110.0, 41.5), (-107.5, 35.5), (-104.0, 30.0)], 1.35, 0.8),
    (&[(-88.0, 35.0), (-82.0, 38.0)], 0.5, 0.5),
    // Andes
    (&[(-78.4, 0.0), (-79.0, -6.0), (-77.0, -10.0), (-69.6, -18.0), (-70.4, -29.0), (-71.6, -36.0), (-72.5, -44.0), (-71.4, -51.0)], 1.45, 0.55),
    (&[(-46.0, -14.0), (-44.0, -17.0)], 0.5, 0.6),
    // Pirineos, Alpes, Cárpatos, Escandinavia, Cáucaso y Urales
    (&[(-0.6, 42.9), (2.2, 42.7)], 0.5, 0.3),
    (&[(6.4, 45.4), (9.6, 47.0), (14.6, 47.2)], 1.05, 0.5),
    (&[(21.0, 48.6), (25.4, 48.0)], 0.6, 0.45),
    (&[(8.0, 60.0), (13.6, 64.6), (18.0, 68.0)], 0.9, 0.5),
    (&[(40.4, 43.4), (46.4, 42.0)], 0.9, 0.4),
    (&[(61.0, 67.0), (59.0, 61.0), (57.0, 56.0)], 0.7, 0.45),
    // Himalaya y Tíbet, Tian Shan, Altái y Siberia
    (&[(70.0, 38.0), (78.0, 35.0), (86.0, 32.0), (94.0, 31.6), (99.0, 30.0)], 2.0, 0.95),
    (&[(70.0, 43.0), (80.0, 44.0), (88.0, 46.0)], 0.95, 0.6),
    (&[(90.0, 51.0), (100.0, 52.0)], 0.8, 0.6),
    (&[(128.0, 65.0), (140.0, 64.0), (150.0, 63.0), (162.0, 66.0)], 0.95, 0.7),
    (&[(158.0, 58.0), (158.6, 53.0)], 0.9, 0.4),
    // Zagros y Yemen
    (&[(52.0, 30.6), (46.0, 35.0)], 0.7, 0.5),
    (&[(44.0, 15.0), (42.0, 19.0)], 0.6, 0.4),
    // Atlas, Hoggar, Etiopía, Kilimanjaro y Drakensberg
    (&[(-6.6, 30.4), (-1.0, 33.6)], 0.75, 0.4),
    (&[(5.0, 23.0), (8.0, 24.0)], 0.5, 0.6),
    (&[(38.0, 11.6), (39.6, 9.0)], 0.9, 0.6),
    (&[(36.6, -3.4), (37.0, -3.4)], 1.5, 0.45),
    (&[(28.6, -28.6), (30.0, -27.0)], 0.6, 0.4),
    // Australia y las islas
    (&[(145.6, -18.4), (149.4, -26.0)], 0.5, 0.45),
    (&[(150.0, -33.4), (147.6, -36.4)], 0.5, 0.35),
    (&[(169.0, -45.6), (171.0, -43.4)], 0.8, 0.35),
    (&[(114.6, 3.6), (117.0, 5.4)], 0.6, 0.45),
    (&[(136.0, -4.2), (145.0, -6.4)], 0.85, 0.4),
    (&[(99.0, 1.6), (103.6, -3.6)], 0.55, 0.3),
    (&[(-19.4, 64.8), (-18.6, 64.8)], 0.9, 0.35),
    // Hielo de Groenlandia y de la Antártida
    (&[(-46.0, 66.0), (-42.0, 74.0), (-44.0, 80.0)], 0.9, 1.1),
    (&[(-120.0, -82.0), (0.0, -84.0), (140.0, -80.0)], 0.9, 1.2),
];

type Oval = [f32; 4];

/// Climas: óvalos de (longitud, latitud, radios).
const JUNGLE: &[Oval] = &[
    [-62.0, -4.0, 17.0, 11.0], [-86.0, 14.0, 9.0, 5.0], [-43.0, -19.0, 5.0, 9.0], [20.0, 0.0, 13.0, 7.0], [-6.0, 7.0, 10.0, 3.6], [108.0, 6.0, 20.0, 17.0], [140.0, -6.0, 12.0, 6.0], [76.0, 12.0, 4.0, 6.0], [95.0, 21.0, 6.0, 6.0],
    [51.0, -17.0, 3.4, 8.0], [-78.0, 21.0, 12.0, 4.0], [122.0, 12.0, 6.0, 9.0], [146.0, -15.0, 2.6, 6.0],
];
const SAVANNA: &[Oval] = &[
    [10.0, 13.0, 30.0, 4.6], [35.0, -7.0, 9.0, 13.0], [25.0, -21.0, 12.0, 9.0], [66.0, 48.0, 22.0, 5.0], [-101.0, 39.0, 7.0, 10.0], [-63.0, -34.0, 8.0, 7.0], [-49.0, -13.0, 8.0, 7.0], [133.0, -16.0, 14.0, 4.4], [146.0, -25.0, 5.0, 8.0],
    [-4.0, 39.0, 5.0, 3.0], [34.0, 39.0, 8.0, 3.0], [79.0, 21.0, 7.0, 6.0], [-104.0, 25.0, 6.0, 6.0], [47.0, -22.0, 2.6, 6.0],
];
const DESERT: &[Oval] = &[
    [8.0, 24.0, 28.0, 9.0], [28.0, 25.0, 10.0, 7.0], [47.0, 22.0, 13.0, 10.0], [58.0, 34.0, 13.0, 6.0], [64.0, 41.0, 9.0, 4.0], [97.0, 41.6, 17.0, 5.4], [128.0, -25.4, 13.0, 7.4], [18.0, -25.0, 6.0, 6.0], [-70.6, -21.0, 3.0, 8.0],
    [-112.0, 34.0, 6.6, 7.4], [-68.0, -47.0, 5.0, 6.0], [70.0, 27.0, 5.0, 4.0], [48.0, 9.0, 5.0, 5.0],
];

// ---------------------------------------------------------------- Ruido

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) >> 8) as f32 / (1u32 << 24) as f32
}

/// Ruido suave de 0 a 1.
fn noise(p: Vec2) -> f32 {
    let i = p.floor();
    let f = p - i;
    let f = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let (x, y) = (i.x as i32, i.y as i32);
    let a = hash(x, y) + (hash(x + 1, y) - hash(x, y)) * f.x;
    let b = hash(x, y + 1) + (hash(x + 1, y + 1) - hash(x, y + 1)) * f.x;
    a + (b - a) * f.y
}

/// Tres octavas, de -0,5 a 0,5.
fn fbm(p: Vec2) -> f32 {
    noise(p) * 0.55 + noise(p * 2.1 + 17.0) * 0.3 + noise(p * 4.3 + 31.0) * 0.15 - 0.5
}

pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let (pa, ba) = (p - a, b - a);
    (pa - ba * (pa.dot(ba) / ba.length_squared().max(1e-9)).clamp(0.0, 1.0)).length()
}

// ---------------------------------------------------------------- El campo

/// De qué está hecho el suelo. El orden es el de sus pesos.
const GROUND: [Tex; 4] = [Tex::Grass, Tex::Sand, Tex::Rock, Tex::Snow];
/// Color medio de cada textura, para teñirla hasta el color que se quiere.
const MEAN: [Vec3; 4] = [Vec3::new(0.36, 0.60, 0.22), Vec3::new(0.93, 0.83, 0.62), Vec3::new(0.52, 0.47, 0.40), Vec3::new(0.93, 0.96, 1.0)];

const CELL: f32 = 0.16;
const EDGE: Vec2 = Vec2::new(41.6, 21.6);
const COLS: usize = (EDGE.x * 2.0 / CELL) as usize;
const ROWS: usize = (EDGE.y * 2.0 / CELL) as usize;

/// Un punto del mapa ya calculado.
#[derive(Clone, Copy, Default)]
struct Spot {
    /// Cuánto se adentra en tierra; en el mar, negativo.
    shore: f32,
    height: f32,
    color: Vec3,
    /// Pesos de hierba, arena, roca y nieve.
    ground: [f32; 4],
    /// Bosque: de coníferas, de hoja ancha y de palmeras.
    forest: Vec3,
}

/// Costas en unidades de tablero, con su caja para descartar deprisa.
struct Shape {
    pts: Vec<Vec2>,
    lo: Vec2,
    hi: Vec2,
}

fn shapes(list: &[&[(f32, f32)]]) -> Vec<Shape> {
    list.iter()
        .map(|c| {
            let pts: Vec<Vec2> = c.iter().map(|d| project(*d)).collect();
            Shape { lo: pts.iter().copied().fold(Vec2::MAX, Vec2::min), hi: pts.iter().copied().fold(Vec2::MIN, Vec2::max), pts }
        })
        .collect()
}

/// Lo dentro que está un punto de la más cercana de unas formas.
fn inside(p: Vec2, all: &[Shape]) -> f32 {
    let mut best = -6.0f32;
    for s in all {
        let out = (s.lo - p).max(p - s.hi).max(Vec2::ZERO).length();
        if -out <= best {
            continue;
        }
        let (mut d, mut odd) = (f32::MAX, false);
        for i in 0..s.pts.len() {
            let (a, b) = (s.pts[i], s.pts[(i + 1) % s.pts.len()]);
            d = d.min(segment(p, a, b));
            if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
                odd = !odd;
            }
        }
        best = best.max(if odd { d } else { -d });
    }
    best
}

/// Cuánto pesa un clima en un punto, con el borde difuminado.
fn over(at: Vec2, all: &[Oval]) -> f32 {
    all.iter().map(|[x, y, rx, ry]| 1.0 - smooth(0.75, 1.15, ((at - Vec2::new(*x, *y)) / Vec2::new(*rx, *ry)).length())).fold(0.0, f32::max)
}

struct Maker {
    coasts: Vec<Shape>,
    lakes: Vec<Shape>,
    ranges: Vec<(Vec<Vec2>, f32, f32)>,
    /// Caminos entre casillas vecinas.
    lanes: Vec<(Vec2, Vec2)>,
}

impl Maker {
    fn shore(&self, p: Vec2) -> f32 {
        let s = inside(p, &self.coasts).min(-inside(p, &self.lakes));
        // La costa, mordida por el mar.
        s + 0.2 * fbm(p * 0.9) + 0.12 * fbm(p * 2.7 + 9.0)
    }

    fn spot(&self, p: Vec2) -> Spot {
        let s = self.shore(p);
        if s < -0.7 {
            return Spot { shore: s, height: -1.2, ..default() };
        }
        let clear = globe::clear(p);
        let sight = (0..globe::COUNTRIES).map(|c| globe::monument_at(c).distance(p)).fold(f32::MAX, f32::min);
        let lane = self.lanes.iter().map(|(a, b)| segment(p, *a, *b)).fold(f32::MAX, f32::min);
        // Junto a casillas, caminos y monumentos el suelo es llano y despejado.
        let free = smooth(0.8, 1.5, clear) * smooth(1.2, 1.9, sight);
        // Y delante de cada monumento no crece nada que se cuele en la foto.
        let stage = (0..globe::COUNTRIES).map(|c| p - globe::monument_at(c)).any(|d| d.x.abs() < 1.5 + d.y * 0.1 && (0.0..5.0).contains(&d.y));
        let open = free * (0.35 + 0.65 * smooth(0.2, 0.8, lane));

        let wild = degrees(p) + Vec2::new(fbm(p * 0.7 + 40.0), fbm(p * 0.7 + 80.0)) * Vec2::new(9.0, 7.0);
        let polar = wild.y.abs();
        let inland = smooth(0.1, 0.9, s);
        let mut peak = 0.0f32;
        for (path, high, wide) in &self.ranges {
            let d = path.windows(2).map(|w| segment(p, w[0], w[1])).fold(f32::MAX, f32::min) / wide;
            if d < 2.2 {
                // Aristas: el ruido plegado hace crestas y valles.
                let ridge = 1.0 - (noise(p * 1.7 + 5.0) * 2.0 - 1.0).abs() * 0.75 - (noise(p * 3.9) * 2.0 - 1.0).abs() * 0.35;
                peak = peak.max(high * (-d * d * 1.1).exp() * (0.55 + 0.6 * ridge));
            }
        }
        let peak = peak * open * smooth(0.05, 0.5, s) * if stage { 0.12 } else { 1.0 };
        let hills = (0.16 + 0.5 * fbm(p * 0.8 + 60.0) + 0.16 * fbm(p * 2.6)).max(0.0) * open * inland;
        let height = if s <= 0.0 { (s * 0.9).max(-1.2) } else { 0.3 * smooth(0.0, 0.4, s) + 0.08 * inland + hills + peak };

        // Clima.
        let jungle = over(wild, JUNGLE);
        let dry = over(wild, SAVANNA) * (1.0 - 0.6 * jungle);
        let desert = over(wild, DESERT);
        let outback = desert * smooth(105.0, 115.0, wild.x) * smooth(-8.0, -14.0, wild.y);
        let taiga = smooth(50.0, 57.0, wild.y) * (1.0 - smooth(64.0, 69.0, polar));
        let tundra = smooth(62.0, 67.0, polar);
        let mut snow = smooth(67.0, 71.5, polar);
        // En la Antártida, todo blanco.
        if wild.y < -50.0 {
            snow = 1.0;
        }
        if (-75.0..-12.0).contains(&wild.x) && wild.y > 60.0 {
            snow = snow.max(smooth(61.0, 64.0, wild.y) * smooth(-60.0, -52.0, wild.x) * smooth(-22.0, -28.0, wild.x));
        }
        let v = |c: u32| Vec3::from_array(hex(c).to_srgba().to_f32_array_no_alpha());
        let patch = 0.5 + fbm(p * 1.3 + 3.0);
        let mut c = v(0x7cc144).lerp(v(0x9bd052), patch);
        c = c.lerp(v(0x4f9a4a).lerp(v(0x6aae54), patch), taiga);
        c = c.lerp(v(0xb7bd84), tundra * 0.8);
        c = c.lerp(v(0xc6c552).lerp(v(0xdfcc6a), patch), dry * 0.85);
        c = c.lerp(v(0x2f9238).lerp(v(0x4cab3f), patch), jungle);
        let gold = v(0xf2c062).lerp(v(0xfbd98a), patch).lerp(v(0xe27f3e).lerp(v(0xf0a05a), patch), outback);
        c = c.lerp(gold, desert);
        c = c.lerp(v(0xf4f9ff), snow);
        // Cumbres: roca y, por encima de la cota de nieve, blanco.
        let line = 1.02 - 0.55 * smooth(25.0, 62.0, polar) + 0.22 * fbm(p * 3.0);
        let stone = smooth(0.24, 0.5, peak);
        let cap = smooth(line - 0.12, line + 0.1, height) * smooth(0.2, 0.4, peak);
        c = c.lerp(v(0x9c8a78).lerp(v(0xb09a82), patch).lerp(v(0xc98a5a), desert * 0.7), stone);
        c = c.lerp(v(0xfbfdff), cap);
        // Playa, más ancha donde hace calor; en los polos, hielo hasta el agua.
        let beach = (1.0 - smooth(0.16, 0.34, s + 0.12 * fbm(p * 2.0 + 70.0))) * (1.0 - snow) * (1.0 - 0.45 * tundra);
        c = c.lerp(v(0xf7dfa4), beach);
        c = c.lerp(v(0xc9a877), beach * smooth(0.07, 0.0, s) * 0.7);
        let white = snow.max(cap);
        let ground = [
            0.75 + 0.2 * jungle + 0.2 * taiga - 0.9 * desert,
            (desert * 1.2).max(beach * 1.35) - 0.4 * snow,
            stone * 1.45,
            white * 1.7,
        ];
        let life = if stage { 0.0 } else { 1.0 } * open * smooth(0.3, 0.6, s) * (1.0 - beach) * (1.0 - smooth(0.3, 0.6, peak)) * (1.0 - snow);
        let clump = smooth(-0.12, 0.1, fbm(p * 0.75 + 21.0));
        let forest = Vec3::new(
            (taiga * 0.85 + 0.25 * smooth(40.0, 50.0, polar) * clump) * (1.0 - dry),
            (jungle * 0.95).max(clump * 0.55 * (1.0 - taiga)) * (1.0 - 0.75 * dry),
            0.10 * smooth(38.0, 28.0, polar),
        ) * life * (1.0 - desert * 0.97) * (1.0 - tundra * 0.7);
        Spot { shore: s, height, color: c, ground, forest }
    }
}

struct Field(Vec<Spot>);

impl Field {
    fn at(&self, i: usize, j: usize) -> &Spot {
        &self.0[j.min(ROWS) * (COLS + 1) + i.min(COLS)]
    }

    /// Mezcla los cuatro puntos que rodean a `p`.
    fn read(&self, p: Vec2, f: impl Fn(&Spot) -> f32) -> f32 {
        let q = ((p + EDGE) / CELL).clamp(Vec2::ZERO, Vec2::new(COLS as f32 - 0.01, ROWS as f32 - 0.01));
        let (i, j) = (q.x as usize, q.y as usize);
        let t = q - Vec2::new(i as f32, j as f32);
        let row = |j: usize| f(self.at(i, j)) * (1.0 - t.x) + f(self.at(i + 1, j)) * t.x;
        row(j) * (1.0 - t.y) + row(j + 1) * t.y
    }
}

fn corner(i: usize, j: usize) -> Vec2 {
    Vec2::new(i as f32, j as f32) * CELL - EDGE
}

/// El mapa entero, calculado una sola vez y repartido entre hilos.
fn field() -> &'static Field {
    static FIELD: OnceLock<Field> = OnceLock::new();
    FIELD.get_or_init(|| {
        let nodes = globe::map();
        let maker = Maker {
            coasts: shapes(COASTS),
            lakes: shapes(LAKES),
            ranges: RANGES.iter().map(|(p, h, w)| (p.iter().map(|d| project(*d)).collect(), *h, *w)).collect(),
            lanes: nodes.iter().enumerate().flat_map(|(i, n)| n.next.iter().filter(move |j| **j > i).map(move |j| (n.at, nodes[*j].at))).collect(),
        };
        let rows: Vec<usize> = (0..=ROWS).collect();
        let maker = &maker;
        Field(std::thread::scope(|t| {
            let jobs: Vec<_> = rows.chunks(ROWS / 8 + 1).map(|r| t.spawn(move || r.iter().flat_map(|j| (0..=COLS).map(|i| maker.spot(corner(i, *j)))).collect::<Vec<_>>())).collect();
            jobs.into_iter().flat_map(|j| j.join().expect("el mapa no falla")).collect()
        }))
    })
}

/// Cuánto se adentra un punto en tierra: positivo dentro, negativo en el mar.
pub fn shore(p: Vec2) -> f32 {
    field().read(p, |s| s.shore)
}

/// Altura del suelo; el mar está a cero.
pub fn height(p: Vec2) -> f32 {
    field().read(p, |s| s.height)
}

// ---------------------------------------------------------------- Mallas

/// Los continentes. Cada clima va en su propia capa con su textura; donde manda uno, los demás
/// quedan un pelo por debajo, así que las fronteras salen solas y sin costuras.
pub fn land() -> Geo {
    let f = field();
    let mut g = Geo::new();
    let main: Vec<u8> = f.0.iter().map(|s| if s.shore < -0.1 { 9 } else { (0..4).fold(0, |b, k| if s.ground[k] > s.ground[b] { k } else { b }) as u8 }).collect();
    for (k, t) in GROUND.into_iter().enumerate() {
        g.tex(t).grid(COLS, ROWS, |i, j| {
            // Hace falta allí donde manda y en la fila de alrededor.
            let near = (i.saturating_sub(1)..=(i + 1).min(COLS)).any(|x| (j.saturating_sub(1)..=(j + 1).min(ROWS)).any(|y| main[y * (COLS + 1) + x] == k as u8));
            if !near {
                return None;
            }
            let s = f.at(i, j);
            let h = |i: usize, j: usize| f.at(i, j).height;
            let n = Vec3::new(h(i.saturating_sub(1), j) - h(i + 1, j), 2.0 * CELL, h(i, j.saturating_sub(1)) - h(i, j + 1)).normalize();
            let best = s.ground.iter().copied().fold(f32::MIN, f32::max);
            let p = corner(i, j);
            let c = s.color.max(Vec3::splat(0.02)).powf(2.2) / MEAN[k].powf(2.2);
            let shade = 1.0 - 0.35 * smooth(0.95, 0.6, n.y);
            let c = c.min(Vec3::splat(2.6)) * shade;
            Some((Vec3::new(p.x, s.height - 0.12 * (best - s.ground[k]).min(1.0), p.y), n, Color::linear_rgb(c.x, c.y, c.z)))
        });
    }
    g
}

/// El mar, con la profundidad en el rojo de cada vértice. Va más allá del mapa, hasta el horizonte.
pub fn sea() -> Geo {
    let f = field();
    let (nu, nv) = (380usize, 220usize);
    // Fino sobre el mapa y cada vez más ancho hacia fuera.
    let axis = |k: usize, n: usize, edge: f32| {
        let t = k as f32 / n as f32 * 2.0 - 1.0;
        let a = t.abs();
        t.signum() * if a < 0.86 { a / 0.86 * edge } else { edge + 170.0 * ((a - 0.86) / 0.14).powi(2) + edge * (a - 0.86) }
    };
    let mut g = Geo::new();
    g.tex(Tex::Water).grid(nu, nv, |i, j| {
        let p = Vec2::new(axis(i, nu, EDGE.x), axis(j, nv, EDGE.y));
        let out = p.abs().cmpgt(EDGE).any();
        let s = if out { -4.0 } else { f.read(p, |s| s.shore) };
        (s < 0.7).then(|| (Vec3::new(p.x, 0.0, p.y), Vec3::Y, Color::WHITE))
    });
    g.weigh(|p, _| {
        let p = Vec2::new(p.x, p.z);
        let s = if p.abs().cmpgt(EDGE).any() { 4.0 } else { -f.read(p, |s| s.shore) };
        // Plataforma turquesa junto a la costa y fosas azules mar adentro.
        let deep = 0.95 + 0.4 * fbm(p * 0.16 + 12.0) + 0.14 * fbm(p * 0.6);
        Vec4::new((0.03 + 0.42 * smooth(0.0, 0.8, s) + (deep - 0.45) * smooth(0.5, 2.4, s)).clamp(0.02, 1.0), 0.0, 0.0, 1.0)
    });
    g
}

fn conifer(g: &mut Geo, at: Vec3, s: f32, c: Color) {
    g.lathe(at - Vec3::Y * 0.04, &[(0.24 * s, 0.12 * s), (0.1 * s, 0.55 * s), (0.17 * s, 0.5 * s), (0.0, 1.05 * s)], 6, c);
}

fn broadleaf(g: &mut Geo, at: Vec3, s: f32, c: Color, seed: usize) {
    let r = Vec3::new(0.3 + 0.08 * dice(seed), 0.27 + 0.08 * dice(seed + 1), 0.3 + 0.08 * dice(seed + 2)) * s;
    let k = seed as f32;
    g.surface(8, 5, true, |u, v| {
        let d = sphere_dir(u, v);
        at + Vec3::Y * 0.22 * s + d * r * (1.0 + 0.14 * (d.x * 5.0 + k).sin() * (d.z * 5.0 + k * 1.7).cos())
    }, |_, n| mix(darken(c, 0.34), lighten(c, 0.12), (0.45 + 0.6 * n.y).clamp(0.0, 1.0)));
}

/// Palmerita de pocos polígonos.
pub fn little_palm(g: &mut Geo, at: Vec3, s: f32, seed: usize) {
    let lean = Vec3::new(dice(seed) - 0.5, 0.0, dice(seed + 1) - 0.5) * 0.3 * s;
    g.tex(Tex::Bark).capsule(at, at + lean + Vec3::Y * 0.62 * s, 0.045 * s, 0.028 * s, hex(0xb98a5a));
    let top = at + lean + Vec3::Y * 0.62 * s;
    g.tex(Tex::Leaf);
    for k in 0..6 {
        let a = k as f32 * 1.047 + seed as f32;
        let (d, side) = (Vec3::new(a.cos(), 0.0, a.sin()), Vec3::new(-a.sin(), 0.0, a.cos()));
        for up in [1.0f32, -1.0] {
            g.surface(2, 3, false, |u, v| {
                let w = 0.09 * (v * 2.6 + 0.3).sin() * (u * 2.0 - 1.0) * up;
                top + (d * 0.42 * v + side * w + Vec3::Y * (0.16 * (v * 2.4).sin() - 0.2 * v * v - 0.05 * (u * 2.0 - 1.0).abs())) * s
            }, |_, _| mix(hex(0x3f9a3c), hex(0x79c24a), dice(seed + k)));
        }
    }
}

/// Bosques: taiga al norte, selva en el trópico, arboledas en medio y palmeras en la costa.
pub fn woods() -> Geo {
    let f = field();
    let mut g = Geo::new();
    const STEP: f32 = 0.36;
    let (nx, nz) = ((EDGE.x * 2.0 / STEP) as usize, (EDGE.y * 2.0 / STEP) as usize);
    for j in 0..nz {
        for i in 0..nx {
            let k = j * nx + i;
            let p = Vec2::new((i as f32 + dice(k * 3)) * STEP, (j as f32 + dice(k * 3 + 1)) * STEP) - EDGE;
            let q = ((p + EDGE) / CELL + 0.5).as_uvec2();
            let s = f.at(q.x as usize, q.y as usize);
            if s.shore < 0.25 {
                continue;
            }
            let at = Vec3::new(p.x, height(p) - 0.03, p.y);
            let (d, size, tone) = (dice(k * 3 + 2), 0.62 + 0.45 * dice(k + 7), dice(k + 11));
            if d < s.forest.x {
                conifer(g.tex(Tex::Leaf), at, size * 0.95, mix(hex(0x2c7a48), hex(0x5aa35a), tone));
            } else if d < s.forest.x + s.forest.y {
                let jungle = s.color.x < 0.34;
                broadleaf(g.tex(Tex::Leaf), at, size * if jungle { 1.12 } else { 0.95 }, if jungle { mix(hex(0x238038), hex(0x4aac3c), tone) } else { mix(hex(0x5aa83a), hex(0x93c84a), tone) }, k);
            } else if d < s.forest.x + s.forest.y + s.forest.z {
                little_palm(&mut g, at, size * 0.95, k);
            }
        }
    }
    g
}

/// Témpanos, bancos de hielo y otras cosas que solo dependen del relieve.
pub fn ice() -> Geo {
    let mut g = Geo::new();
    for (k, d) in [(-76.0f32, 75.5f32), (-14.0, 74.0), (2.0, 76.5), (34.0, 76.0), (92.0, 80.5), (134.0, 77.0), (166.0, 74.5), (-150.0, 75.0), (-44.0, -60.5), (4.0, -61.0), (70.0, -60.0), (128.0, -60.0), (-96.0, -63.0), (-140.0, -64.0)].into_iter().enumerate() {
        let p = project(d);
        if shore(p) < -0.35 {
            g.append(&crate::minigames::decor::iceberg(k + 2), put(p.x, -0.1, p.y, k as f32, 0.34 + 0.24 * dice(k)));
        }
        for j in 0..5 {
            let q = p + Vec2::from_angle(j as f32 * 1.3 + k as f32) * (0.9 + 1.3 * dice(k * 7 + j));
            if shore(q) < -0.25 {
                let r = 0.14 + 0.2 * dice(k * 5 + j);
                g.tex(Tex::Snow).cylinder(Vec3::new(q.x, -0.05, q.y), r, 0.09, 0.03, hex(0xf4faff));
            }
        }
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_goes_and_comes_back() {
        for d in [(-120.0, 50.0), (0.0, 0.0), (139.0, 36.0), (-70.0, -45.0), (25.0, 71.0)] {
            let back = degrees(project(d));
            assert!((back - Vec2::new(d.0, d.1)).length() < 0.01, "{d:?} vuelve como {back}");
        }
    }

    /// Las siluetas se reconocen porque la tierra y el mar están donde deben.
    #[test]
    fn land_and_sea_are_where_they_should() {
        for (name, d) in [("Florida", (-81.5, 27.8)), ("Alaska", (-152.0, 65.0)), ("Groenlandia", (-42.0, 72.0)), ("Italia", (14.0, 41.6)), ("Iberia", (-4.0, 40.0)), ("Cuerno de África", (47.0, 9.0)), ("India", (77.5, 14.0)), ("Japón", (141.0, 36.0)), ("Australia", (134.0, -25.0)), ("Madagascar", (49.0, -20.0))] {
            assert!(shore(project(d)) > 0.0, "{name} se ha hundido: {}", shore(project(d)));
        }
        for (name, d) in [("Golfo de México", (-90.0, 25.0)), ("Hudson", (-86.0, 60.0)), ("Atlántico", (-40.0, 30.0)), ("Mediterráneo", (18.0, 34.5)), ("mar Negro", (35.0, 43.4)), ("golfo de Bengala", (88.0, 14.0)), ("mar del Japón", (134.0, 39.5)), ("Índico", (75.0, -15.0))] {
            assert!(shore(project(d)) < 0.0, "{name} se ha secado: {}", shore(project(d)));
        }
    }

    /// El mapa se monta de una vez al entrar: no puede costar una eternidad ni pesar de más.
    #[test]
    fn the_world_fits_in_memory() {
        let t = std::time::Instant::now();
        field();
        println!("campo: {:?}", t.elapsed());
        let parts: [(&str, fn() -> Geo, usize); 4] = [("tierra", land, 260_000), ("bosques", woods, 420_000), ("mar", sea, 90_000), ("hielo", ice, 50_000)];
        for (name, make, most) in parts {
            let t = std::time::Instant::now();
            let n = make().vertex_count();
            println!("{name}: {n} vértices en {:?}", t.elapsed());
            assert!((1000..most).contains(&n), "{name}: {n} vértices");
        }
    }
}
