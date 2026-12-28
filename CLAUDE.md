# Michael's Party — guía del proyecto

Juego party 3D nativo (Rust + Bevy 0.18) para 1–8 jugadores con el móvil como mando. Textos de cara al jugador siempre en **español de España**; identificadores del código en inglés y comentarios en español.

## Reglas que no se rompen

1. **Un solo ejecutable.** Nada de archivos externos en tiempo de ejecución: modelos 3D por código (`geo.rs`), texturas pintadas al arrancar (`textures.rs`), web con `include_str!`, fuentes con `include_bytes!`, QR en memoria.
2. **Identidad propia.** Ni nombres, ni logotipos, ni recursos de otras marcas. Los mandos se dibujan como teléfonos.
3. **Todo se puede jugar tocando un botón.** Los sensores del móvil son un extra: casi todos los navegadores los bloquean sin HTTPS.
4. Lo que aún no existe se enseña como «Próximamente»; nunca un botón que no haga nada.
5. Antes de subir: `cargo clippy --all-targets` sin avisos y `cargo test` en verde.
6. Se trabaja directamente en `main`; cada `push` compila el `.exe`.

## Órdenes

```bash
cargo run
cargo test
cargo clippy --all-targets
cargo check --target x86_64-pc-windows-msvc
```

La última, desde Linux, necesita `CARGO_FEATURE_PURE=1` delante para no requerir el ensamblador de Microsoft.

## Arquitectura

| Módulo | Qué hace |
| --- | --- |
| `main.rs` | Arranque, ventana, registro en `michaels-party.log`, F11. `build(app, carpeta)` monta los plugins; las pruebas lo usan sin guardar nada |
| `state.rs` | `Screen`, `Modal`, `Lobby`, `Seats` (8 asientos), `Session` (jugadores de la partida), `Movement`, niveles de CPU |
| `catalog.rs` | Modos y minijuegos: textos, duración, jugadores y si se puede jugar |
| `input.rs` | Teclado y ratón → mensajes `Nav` (menús) y `Press(jugador)` |
| `storage.rs` | `avatars.json` y `records.json` junto al ejecutable |
| `geo.rs` | Colores y constructor de mallas `Geo` con color por vértice |
| `textures.rs` | Texturas procedurales en memoria (hierba, roca, arena, madera, piel, tela, lava, agua…) y `Painter` para dibujar iconos |
| `surface.rs` + `shaders/surface.wgsl` | Material mate del juego: aplica las texturas por capas, el terreno, el agua, la lava y la luz ambiente del cielo |
| `sky.rs` | Sol, sombras, bruma, cúpula y nubes. `Mood` elige el ambiente: `Look::MENU`, `DAY` o `ERUPTION` |
| `props.rs` | Objetos hechos con `Geo`: árboles, palmeras, nubes, barriles, dados… |
| `kit.rs` | `Kit`: atajo de sistema para crear objetos y avatares; fuentes incrustadas |
| `booth.rs` | `Photos`: retratos de avatares y miniaturas de las tarjetas, renderizados a textura |
| `podium.rs` | Podio, confeti y tabla de resultados, comunes a minijuegos y tablero |
| `avatar/` | `spec` (rasgos y validación), `build` (modelo 3D de 1,8 de alto), `face` (cara pintada), `anim` (animaciones por código) |
| `network/` | `server` (axum + tokio en su propio hilo), `protocol` (mensajes), `sync` (asientos, vistas y acciones), `web/index.html` (mando) |
| `ui/` | `mod` (acciones y flujo), `screens`, `overlays` (ventanas), `studio`, `widgets`, `nav` (foco y muelles), `scenery` (cámara y fondos), `world` (rótulos sobre el 3D) |
| `minigames/` | `mod` (marco común) y un archivo por minijuego |
| `board/` | Isla Aventura: `rules` (puras), `terrain` (relieve y camino), `art` (dibujos de las casillas), `models`, `scene` (montaje de la isla), `fx` (movimientos y efectos), `mod` (máquina de estados), `ceremony` |
| `playtest.rs` | Partidas completas sin ventana: recorre todas las pantallas y juega de principio a fin |
| `shots.rs` | Capturas para revisar el aspecto: `SHOTS=carpeta ONLY=bd-ufo,menu cargo test shots -- --ignored` (necesita gráfica o Vulkan por software) |

Flujo: `Title → MainMenu → (HomeParty / MinigameSelect) → Players → Avatars → Config → Board ⇄ Minigame → Ceremony`.

Detalles que conviene saber:

- La interfaz se maqueta en un lienzo de **1280×720** y `UiScale` lo ajusta a la ventana.
- Toda acción pasa por `Activate(UiAction)`, venga del ratón, del teclado o del móvil.
- Lo que pertenece a una escena lleva `SceneRoot` y desaparece al cambiar. `Ttl(segundos)` borra algo pasado un tiempo.
- Un asiento sin móvil lo juega la CPU hasta que alguien pulsa su tecla (`Seat::keyboard`, `Session::automatic`). El asiento 1 siempre espera a su persona, salvo que pierda el móvil. Nada debe quedarse parado esperando a nadie.
- `Geo::tex(Tex::…)` elige la textura de las piezas que se añadan después. En el terreno y el mar, el color de vértice son pesos de mezcla, no colores.
- Toda `Camera3d` lleva su `Tonemapping` explícito: el de Bevy por defecto necesita un recurso que no incluimos.
- `Kit` tiene `ResMut<Assets<Image>>`: no pidas ese recurso en el mismo sistema.
- El servidor no toca el mundo de Bevy: manda `NetEvent` por un canal y `sync` los aplica.

### Añadir un minijuego

1. Crea `src/minigames/nombre.rs` con las reglas en funciones puras y sus pruebas.
2. Añade la variante a `MinigameId`, a `ALL` y a `info()` (reglas y texto del botón).
3. Escribe su `plugin`: monta la escena en `MinigameSet::Setup` con `run_if(is(id))` y juega en `MinigameSet::Play` con `run_if(playing(id))`. Al acabar, `run.finish(...)`: el marco pone podio, récords y premios.
4. Da a la CPU un comportamiento por nivel y a cada móvil su vista con `play_view`.
5. En `catalog.rs`, pasa su entrada de `e(...)` a `ready(...)`, en el mismo orden que `ALL`. `playtest.rs` lo jugará solo.

El marco pone la cuenta atrás de 2,3 s con las reglas a la vista (`Countdown → Play → Results`) y, si se viene del tablero, sigue solo a los 3,5 s de los resultados.

Todos deben funcionar de 1 a 8 jugadores, con un botón y en menos de un minuto.

## Estilo visual

- **Aventura luminosa**: formas redondeadas, colores vivos, sombras suaves y mucho aire. Todo es **mate y con textura**: prohibido el brillo de plástico (rugosidad de 0,72 para arriba, salvo el agua y el oro).
- **Avatares** de proporción humana estilizada, con cuello, torso, brazos y piernas largos y la cara pintada.
- **Luz**: sol cálido con sombras, azul por arriba y rebote cálido por abajo; bruma en el horizonte.
- **Paleta** en `geo.rs`. Cada zona tiene su color: coral (fiesta), ámbar (pareja), menta (casa), rosa (acciones principales), morado (cabeceras).
- **Colores de jugador**: azul, rojo, verde, amarillo, morado, naranja, turquesa y rosa. El color siempre va acompañado de nombre o número.
- **Tipografía** Fredoka. Los títulos llevan contorno blanco y sombra (`Stroke::title`); los textos corridos no.
- **Movimiento**: todo entra con muelle (`Spring`). El foco es un borde azul con un 5 % más de tamaño.
- La tele se ve desde el sofá: textos de juego de 20 px o más sobre el lienzo de 720.
- Tono cercano y con humor, en segunda persona.

## Protocolo móvil ↔ PC

HTTP en el puerto **7878** (o el siguiente libre): `GET /` sirve la web y `GET /ws` abre el WebSocket. Mensajes JSON con el campo `t`. Fuente: `network/protocol.rs`.

### Del móvil al PC

| `t` | Campos | Uso |
| --- | --- | --- |
| `hello` | `token` | Primer mensaje. Vacío la primera vez; con el guardado se recupera el asiento |
| `avatar` | `avatar` | Guarda el avatar editado y lo usa |
| `choose` | `id` | Usa un avatar de la biblioteca |
| `nav` | `dir`: `up` `down` `left` `right` `ok` `back` | Menús; solo se atiende al anfitrión |
| `ready` | `ready` | Listo en la sala |
| `press` | — | Botón de acción |
| `shake` | `power` (m/s²) | Equivale a `press` al tirar el dado |
| `motion` | `x` `y` `z` (m/s²) | Acelerómetro con gravedad |
| `orientation` | `alpha` `beta` `gamma` (grados) | Orientación |
| `ping` | `ts` | Latido cada 2 s |

### Del PC al móvil

| `t` | Campos | Uso |
| --- | --- | --- |
| `welcome` | `seat` `color` `token` `fields` | Asiento asignado y rasgos editables (el editor se construye con ellos) |
| `avatars` | `mine` `library` | Avatar actual y biblioteca |
| `view` | `view` | Qué pantalla mostrar |
| `pong` | `ts` | Respuesta al latido |
| `full` | — | Ya hay 8 móviles |

`view.screen` puede ser `nav` (cruceta), `wait` (espera, con `edit`), `lobby` (sala, con `ready` y `host`), `roll` (dado), `play` (botón del minijuego: `button`, `enabled`, `double`) o `result` (`place`, `host`). La vista se deduce del estado del juego y solo se envía cuando cambia. Todo lo que llega de un móvil se valida: nombres limpios, rasgos dentro de rango y mensajes de tamaño limitado.

## Isla Aventura

73 casillas de la playa a la cima, más 10 en el Inframundo. La fuente es `board/rules.rs` (`tile`), y cada casilla lleva su dibujo pintado (`board/art.rs`).

| Casilla | Qué pasa |
| --- | --- |
| `+4`, `+5`, `+6` | Salto hacia delante |
| `-4` | Cuatro atrás; se encadena si cae en otra |
| Tornado | Un rival al azar tira de 1 a 6 y retrocede eso (no vale en el Inframundo ni en la salida) |
| OVNI | Intercambia el sitio con un rival al azar de la isla |
| Volcán (solo 2) | Erupción de 3 turnos, o 1 ronda en paralelo: casi todas las especiales pasan a ser `-4` |
| Calavera | Al Inframundo: 10 casillas hasta salir, con una de escape a mitad |
| Estatua azul / roja | De +16 a +18 / de −16 a −18 |
| Dinosaurio | Dado especial: pterodáctilo (+10) o T-Rex (de −4 a −9) |

Paradas obligatorias, con un dado propio:

- **Muralla** (22): 4 o más, o se espera al turno siguiente.
- **Puente roto** (46): 3 o más, o se cae al Inframundo.
- **Guardián** (73): 6 o más, con el dado extra sumado; cada intento fallido baja uno el requisito.

Cada ronda: minijuego → dados → casillas. Dado extra: oro (1–6) al 1.º, plata (1–3) al 2.º y bronce (1–2) al 3.º. **Dobles** entre el dado normal y el extra: se repite tirada.

**Clásico por turnos** (recomendado hasta 4) o **en paralelo** (recomendado desde 5). La CPU tira en 0,4 s y resuelve los retos en 0,5 s; una persona tiene 8 s antes de que el dado se pare solo.

Todo lo que ocurre sale en un cartel en la tele y en el móvil de quien lo sufre (`intro`, `outcome` y `victim`).

## Hoja de ruta de modos

| Modo | Grupo | Estado |
| --- | --- | --- |
| Isla Aventura | Fiesta | ✅ |
| Gira mundial, Trío de colores, La rueda de la suerte, El bingo | Fiesta | Pendiente |
| Test de la amistad, Barco balancín, Emparejados | Pareja | Pendiente |
| Extrañas mascotas, El escondite, El mando explosivo, Pasa la bomba, Tú eres el protagonista | Fiesta en casa | Pendiente |

## Hoja de ruta oficial: 25 minijuegos

| N.º | Minijuego | Categoría | Estado |
| --- | --- | --- | --- |
| 1 | Barriles | Todos contra todos | ✅ |
| 2 | Cuenta mental | Todos contra todos | ✅ |
| 3 | Ring sísmico | Todos contra todos | ✅ |
| 4 | Cortar verduras | Todos contra todos | Pendiente |
| 5 | Dormir al bebé | Todos contra todos | Pendiente |
| 6 | Torre de regalos | Todos contra todos | Pendiente |
| 7 | Trineo de pingüinos | Todos contra todos | Pendiente |
| 8 | Feria de vaqueros | Todos contra todos | Pendiente |
| 9 | Balance | Todos contra todos | Pendiente |
| 10 | Liana trepadora | Todos contra todos | Pendiente |
| 11 | Fotografía perfecta | Todos contra todos | Pendiente |
| 12 | Simón dice | Todos contra todos | Pendiente |
| 13 | Pasajeros al tren | Todos contra todos | Pendiente |
| 14 | El gigante dormilón | 1 contra todos | Pendiente |
| 15 | Lluvia de sandías | 1 contra todos | Pendiente |
| 16 | El faro vigilante | 1 contra todos | Pendiente |
| 17 | Remo a dos bandas | Por equipos | Pendiente |
| 18 | Sube la carpa | Por equipos | Pendiente |
| 19 | Relevos con tarta | Por equipos | Pendiente |
| 20 | Duelo de almohadas | 1 contra 1 | Pendiente |
| 21 | Sumo de gelatina | 1 contra 1 | Pendiente |
| 22 | Escaleras traicioneras | Azar | Pendiente |
| 23 | Cohetes | Azar | Pendiente |
| 24 | 50/50 | Azar | Pendiente |
| 25 | Número prohibido | Azar | Pendiente |

El orden y las categorías salen de `catalog.rs`; si cambian allí, cambia esta tabla.
