# Michael's Party — guía del proyecto

Juego party 3D nativo (Rust + Bevy 0.18) para 1–8 jugadores con el móvil como mando. Textos de cara al jugador siempre en **español de España**; identificadores del código en inglés y comentarios en español.

## Reglas que no se rompen

1. **Un solo ejecutable.** Nada de archivos externos en tiempo de ejecución: modelos 3D por código (`geo.rs`), texturas pintadas al arrancar (`textures.rs`), web con `include_str!`, fuentes con `include_bytes!`, QR en memoria. La única excepción es la carpeta de música, que es opcional y la pone cada cual: el repositorio **no lleva ninguna canción** (`.gitignore` las rechaza) y sin ella el juego va igual.
2. **Identidad propia.** Ni nombres, ni logotipos, ni recursos de otras marcas. Los mandos se dibujan como teléfonos.
3. **Todo se puede jugar tocando la pantalla.** Los sensores del móvil son un extra: los navegadores los bloquean sin HTTPS, y cada mando de movimiento lleva su control táctil equivalente, que entra solo.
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

La última es para Windows. Desde Linux necesita `CARGO_FEATURE_PURE=1` y, desde que está `ring` (HTTPS), también un compilador de C para ese destino: `CC_x86_64_pc_windows_msvc=clang AR_x86_64_pc_windows_msvc=llvm-lib` y las cabeceras de C en `CFLAGS_x86_64_pc_windows_msvc=-I…` (valen unas mínimas, porque no se enlaza). El `.exe` de verdad lo compila GitHub Actions.

## Arquitectura

| Módulo | Qué hace |
| --- | --- |
| `main.rs` | Arranque, ventana, registro en `michaels-party.log`, F11. `build(app, carpeta)` monta los plugins; las pruebas lo usan sin guardar nada |
| `state.rs` | `Screen`, `Modal`, `Lobby`, `Seats` (8 asientos y el reparto entre personas y CPU), `Session` (jugadores de la partida), `Movement`, niveles de CPU |
| `catalog.rs` | Modos de juego, pestañas del menú de minijuegos (`Filter`: todos, todos contra todos, 1 contra todos, por equipos y duelos) y lo que falta por hacer (`SOON`) |
| `input.rs` | Teclado y ratón → `Nav` (menús), `Press(jugador)`, `Pick(jugador, tecla)` y `Motion` (inclinación, palanca, puntería, mantener y agitación) |
| `storage.rs` | `avatars.json`, `records.json` y `settings.json` (música y volúmenes) junto al ejecutable |
| `audio.rs` | Efectos de sonido sintetizados al arrancar (`Sfx`), con `sfx(&mut commands, Sfx::…)` y `Volume`. Sin tarjeta de sonido, calla |
| `music.rs` | Banda sonora desde la carpeta de cada cual: escaneo, `Cue` (qué toca en cada pantalla) e hilo de lectura |
| `deck.rs` | El tocadiscos: reproduce una canción desde donde haga falta, la repite desde otro punto y cambia de una a otra con un fundido corto y un filtro paso-bajo |
| `ask.rs` | Preguntas a un jugador en mitad de la partida (el río, una carta, un personaje…): `Ask` la hace y `Question` guarda la respuesta. Se contesta en el móvil o en el PC, y nunca espera para siempre |
| `geo.rs` | Colores y constructor de mallas `Geo` con color por vértice |
| `textures.rs` | Texturas procedurales en memoria (hierba, roca, arena, madera, piel, tela, lava, agua…) y `Painter` para dibujar iconos |
| `surface.rs` + `shaders/surface.wgsl` | Material mate del juego: aplica las texturas por capas, el terreno, el agua, la lava y la luz ambiente del cielo |
| `sky.rs` | Sol, sombras, bruma, cúpula y nubes. `Mood` elige el ambiente: `Look::MENU`, `DAY`, `ERUPTION`, `INDOOR`, `NIGHT`, `STAGE`, `ARCTIC`, `SUNSET`, `JUNGLE` o `SPACE` |
| `props.rs` | Objetos hechos con `Geo`: árboles, palmeras, nubes, barriles, dados… |
| `kit.rs` | `Kit`: atajo de sistema para crear objetos y avatares, con mallas y materiales guardados por nombre; fuentes incrustadas |
| `booth.rs` | `Photos`: retratos de avatares y miniaturas de las tarjetas, renderizados a textura |
| `podium.rs` | Podio, confeti y tabla de resultados, comunes a minijuegos y tablero |
| `avatar/` | `spec` (rasgos y validación), `rig` (los 23 huesos y el cosido de la malla), `body` (cuerpo, ropa y calzado en una sola malla), `hair` (peinados), `build` (cabeza, sombreros y montaje; 1,8 de alto), `face` (cara pintada), `anim` (animaciones por código) |
| `network/` | `server` (axum + tokio en su propio hilo, por HTTP y HTTPS), `tls` (certificado autofirmado en memoria), `protocol` (mensajes), `outbox` (buzón de salida de cada móvil), `menu` (botones de cada pantalla para el móvil 1), `sync` (asientos, vistas, acciones, reacciones y vibración), `web/index.html` (mando) |
| `ui/` | `mod` (acciones y flujo), `screens`, `overlays` (ventanas), `studio`, `widgets`, `nav` (foco y muelles), `corner` (botones de la esquina: sonido, ver isla y pausa), `scenery` (cámara y fondos), `world` (rótulos sobre el 3D) |
| `minigames/` | `mod` (marco común: fases, récords, partículas y cámara), `info` (ficha de cada uno: textos, categoría, marca, ambiente y mando), `table` (`Table`: marcador, entrada y vistas de cada jugador), `shared` (papeles, equipos, duelos, movimiento con palanca, partículas y piezas de decorado), `race` (carreras de pulsaciones), `vote` (elecciones secretas), `decor` (piezas de decorado) y un archivo por minijuego |
| `modes/` | Los otros modos de fiesta: `mod` (lo común: `Party`, ir y volver de un minijuego, carteles, marcador y final), `globe_trot` y `globe_map` (Gira mundial y su mapa), `color_trio`, `spin_off` (La rueda de la suerte) y `bingo` |
| `board/` | Isla Aventura: `rules` (puras), `terrain` (relieve, río y camino), `art` (dibujos de las casillas), `models`, `scene` (montaje de la isla), `fx` (movimientos y efectos), `hud` (clasificación y aviso del volcán), `minimap` (lo que se manda al minimapa), `emotes` (bocadillos), `mod` (máquina de estados), `ceremony` |
| `playtest.rs` | Partidas completas sin ventana: recorre todas las pantallas y juega de principio a fin |
| `shots.rs` | Capturas para revisar el aspecto: `SHOTS=carpeta ONLY=bd-ufo,menu cargo test shots -- --ignored` (necesita gráfica o Vulkan por software) |

Flujo: `Title → MainMenu → (HomeParty / MinigameSelect) → Players → Avatars → Config → (Board o Party) ⇄ Minigame → Ceremony`.

Detalles que conviene saber:

- La interfaz se maqueta en un lienzo de **1280×720** y `UiScale` lo ajusta a la ventana.
- Toda acción pasa por `Activate(UiAction)`, venga del ratón, del teclado o del móvil.
- Lo que pertenece a una escena lleva `SceneRoot` y desaparece al cambiar. `Ttl(segundos)` borra algo pasado un tiempo.
- Un minijuego se lanza en dos toques: su tarjeta y «¡Jugar ya!» (`UiAction::Quick`), con la gente que hay y los últimos ajustes. «Elegir jugadores» pasa por la sala.
- **Número de jugadores**: `Lobby::players` es el total `N`, no los rivales. Con `H` personas (`Seats::humans`), la partida son `H` personas y `N - H` CPU, ni una más. `N` nunca baja de `H`: esos botones salen apagados y, si entra otro móvil, `N` sube solo. Hay un pedestal por jugador, con «J1» o «CPU 1» y su nombre.
- Un asiento sin móvil lo juega la CPU hasta que alguien pulsa su tecla (`Seat::keyboard`, `Session::automatic`). El asiento 1 siempre espera a su persona, salvo que pierda el móvil. Nada debe quedarse parado esperando a nadie.
- `Geo::tex(Tex::…)` elige la textura de las piezas que se añadan después. En el terreno y el mar, el color de vértice son pesos de mezcla, no colores.
- Toda `Camera3d` lleva su `Tonemapping` explícito: el de Bevy por defecto necesita un recurso que no incluimos.
- **Nada de mallas ni materiales nuevos en cada golpe**: lo que se repite sale de `kit.cached`, `kit.cached_kind` o `kit.material`, que lo crean una sola vez. Una sola luz con sombras por escena, el sol; la única excepción es El foco cazador, donde la sombra de las estatuas protege de verdad.
- `Kit` tiene `ResMut<Assets<Image>>`: no pidas ese recurso en el mismo sistema.
- Con una ventana abierta en partida, `Time<Virtual>` se para: así funciona la pausa. La interfaz y el sonido usan `Time<Real>`.
- `Focusable::mouse(…)` crea un botón solo para el ratón, fuera del foco de flechas e Intro.
- `Geo::build` comprueba en las pruebas que no haya vértices `NaN`: uno solo hace desaparecer la malla entera. Ojo con `powf` de un seno.
- En `Geo::surface`, la cara visible la da du × dv; si algo no se ve desde fuera, es que está del revés.
- La letra del juego no tiene flechas, corazones, estrellas ni círculos: en la tele, con palabras o dibujados.
- Para sentir algo en la mano: `Buzz(asiento, Haptic::…)`. Para que suene: `sfx`.
- El servidor no toca el mundo de Bevy: manda `NetEvent` por un canal y `sync` los aplica.

### Añadir un minijuego

1. Crea `src/minigames/nombre.rs` con las reglas en funciones puras y sus pruebas.
2. En `minigames/info.rs`, añade la variante a `MinigameId` y a `ALL`, y rellena su ficha: `info()`, `family()` (su pestaña), `mark()` (récord), `look()` (ambiente) y `resting_view()` (mando en reposo). Apunta su canción en `Cue::songs` (`music.rs`).
3. Escribe su `plugin` con `install(app, MinigameId::Nombre, setup, play)`. `setup` monta la escena bajo `scene_root`; `play` pide un `Table` y, al acabar, llama a `table.run.finish(...)`: el marco pone podio, récords y premios.
4. En `play`, da a cada jugador su mando y su marcador con `table.pad` o `table.button` y `table.score`, y a la CPU (`table.bot(i)`) un comportamiento por nivel con `by_level`.
5. Escribe su `miniature` y engánchala en `minigames/mod.rs`: es la foto de su tarjeta.
6. Quita su nombre de `SOON` en `catalog.rs`. `playtest.rs` lo jugará solo, con 1 y con 8.

El decorado se hace con `decor.rs`, `props.rs` y las texturas de `textures.rs`. Nada de escenarios vacíos ni cubos lisos: cada minijuego es un pequeño mundo.

El marco recorre `Instructions → Countdown → Play → Results`. Las instrucciones esperan **sin límite** a que el jugador 1 pulse «¡Comenzar!» (`UiAction::Begin`: móvil 1, clic, Espacio o Intro); es la única espera sin tope del juego. Después, `3, 2, 1, ¡YA!` en 2,6 s. Los resultados duran 5 s si se viene del tablero, o hasta «Continuar».

Todos funcionan hasta 8 jugadores, se manejan con el móvil o el teclado y duran menos de un minuto. Con uno solo también, salvo los que necesitan rival (`min_players`).

### Añadir un modo de fiesta

1. Crea `src/modes/nombre.rs`: la partida en su propio recurso, con las reglas en funciones puras y sus pruebas.
2. Escribe su `plugin` con `install(app, Mode::Nombre, setup, play, (hud, phones))` y apúntalo en `modes/mod.rs`. `setup` monta la escena cada vez que se entra, también al volver de un minijuego; `play` recibe un `Stage`, con el que se habla (`say`), se pregunta (`ask` y `answer`) y se va a un minijuego (`launch`).
3. Al acabar, deja el resultado en `party.finale`: la ceremonia, la revancha y la salida son comunes.
4. Mételo en `Mode::PARTY` (`catalog.rs`), dale su `Tune` en `music.rs` y añádelo a `parties!` en `playtest.rs`, con 2 y con 8.

### Papeles, equipos y duelos

`Run::roles` dice quién hace de qué y `shared.rs` lo reparte para cualquier número de jugadores, de 2 a 8. En las instrucciones se ve el papel de cada uno y un botón los cambia (`UiAction::Recast`); «Otra vez» también los rota.

- **1 contra todos** (`run.solo()`, `versus`): el resto suma lo mismo sean 1 o 7; la fuerza y los objetivos se escalan con su número.
- **Por equipos** (`Teams`): Rojo y Azul. Si son impares, `Teams::share` compensa al equipo con uno menos.
- **Duelos** (`run.duelists()`, `duel`): los demás miran desde la grada (`audience`) y animan con sus reacciones.

## Estilo visual

- **Aventura luminosa**: formas redondeadas, colores vivos, sombras suaves y mucho aire. Todo es **mate y con textura**: prohibido el brillo de plástico (rugosidad de 0,72 para arriba, salvo el agua y el oro).
- **Avatares** de proporción humana estilizada, con cuello, manos y zapatillas, y la cara pintada, con iris y brillo. Cada uno es `Chico` o `Chica` (lo primero del Estudio; Trío de colores lo necesita), con cuerpo y ropa propios, y una `Prenda` (`cut`): a juego, pantalón largo o corto y, solo Chica, falda o vestido. `AvatarSpec::sanitize` corrige lo que no cuadre y un `avatars.json` antiguo se carga igual. Tiene más de 15 peinados, 8 colores de ojos, vello o pecas, gafas y sombreros. La lista vive en `avatar/spec.rs`; el móvil la recibe en `welcome`.
- **Luz**: sol cálido con sombras, azul por arriba y rebote cálido por abajo; bruma en el horizonte.
- **Paleta** en `geo.rs`. Cada zona tiene su color: coral (fiesta), ámbar (pareja), menta (casa), rosa (acciones principales), morado (cabeceras).
- **Colores de jugador**: azul, rojo, verde, amarillo, morado, naranja, turquesa y rosa. El color siempre va acompañado de nombre o número.
- **Tipografía** Outfit, en dos pesos (Medium y ExtraBold), también en los móviles: el servidor la da en `/assets/font-regular.ttf` y `/assets/font-bold.ttf`. Los títulos van limpios (`Stroke::title`, `Stroke::light`); el contorno (`Stroke::hero`, `tag`) se guarda para lo que flota sobre el 3D.
- **Paneles** de cristal: claro en menús y ventanas (`window`, `block`), oscuro en partida (`dark_glass`), con esquinas de 14 a 24 px, filo de luz (`RIM`) y sombra suave. Los datos cortos van en `chip`.
- **Movimiento**: todo entra con muelle (`Spring`). El foco es un borde azul con un 5 % más de tamaño.
- La tele se ve desde el sofá: textos de juego de 20 px o más sobre el lienzo de 720.
- Tono cercano y con humor, en segunda persona.

## Protocolo móvil ↔ PC

HTTP en el puerto **7878** y HTTPS en el **7443** (o los siguientes libres), con la misma web y el mismo protocolo: `GET /` sirve la página y `GET /ws` abre el WebSocket (`wss` por HTTPS). El certificado se genera en memoria al arrancar. En la ventana del QR se elige entre **Modo Estándar (HTTP)** y **Modo Sensores (HTTPS)**; un móvil que ya está dentro pasa de una a otra con «Activar sensores» sin perder el sitio (`https://…/#t=<token>`). Mensajes JSON con el campo `t`. Fuente: `network/protocol.rs`.

### Conexión

- Cada WebSocket tiene un `conn_id` que solo crece. Al volver con el mismo `player_token`, el nuevo sustituye al anterior, que se cierra con el código 4000. Lo que diga o haga después una conexión sustituida no toca al jugador. Una pestaña que no se ve (`hidden`) recupera su sitio si está libre, pero no se lo quita a otra.
- **Margen al cortarse** (`Seats::hold`): el asiento sigue contando como conectado 10 s en partida y 4 s fuera. Después entra la CPU, y el sitio queda guardado para su `player_token`.
- **Latido**: el servidor manda un `Ping` cada 5 s y cierra a los 15 s sin recibir nada. La web manda el suyo cada 3 s y renueva la conexión a los 8 s sin noticias. El eco lo da el hilo del servidor (`protocol::pong`), **nunca Bevy**: mientras carga una pantalla, el juego no contesta.
- **Buzón** (`Outbox`): guarda solo lo último de cada tipo de mensaje. Un móvil lento no acumula cola ni se desconecta. Los textos de los mandos y las fichas salen como mucho 12 veces por segundo (`FLOW_GAP`); lo demás, en el acto.
- La web tiene **un solo** WebSocket: todo pasa por `conecta()`, que antes suelta el anterior con `desenchufa()`. No crees otro por tu cuenta. Reintenta siempre, salvo que el mando esté en otra pestaña del mismo móvil.
- Cada apertura, sustitución y cierre queda en `michaels-party.log` con su `conn_id`, su motivo y si era HTTP o HTTPS.

### Del móvil al PC

| `t` | Campos | Uso |
| --- | --- | --- |
| `hello` | `token` `hidden` | Primer mensaje. Token vacío la primera vez; el móvil lo guarda como `player_token` en `localStorage` y con él recupera asiento y avatar |
| `avatar` | `avatar` | Guarda el avatar editado y lo usa |
| `choose` | `id` | Usa un avatar de la biblioteca |
| `nav` | `dir`: `up` `down` `left` `right` `ok` `back` | Cruceta; solo se atiende al anfitrión |
| `ready` | `ready` | Listo en la sala |
| `press` | — | Botón de acción |
| `shake` | `power` (m/s²) | Equivale a `press` al tirar el dado |
| `pick` | `key` (desde 0) | Tecla del mando actual: color, lado, hueco o elección secreta |
| `sensors` | `tilt_x` `tilt_y` (−1 a 1) `shake_intensity` (m/s²) `shake_pulse` | Movimiento ya suavizado, a 25 Hz como mucho, solo en los mandos de movimiento. Llega igual de los sensores que del control táctil. En `shake`, `shake_pulse` vale por un `press` |
| `aim` | `x` `y` (−1 a 1) `tap` | Dedo sobre el mapa de `arena`; `tap` si acaba de tocar |
| `hold` | `on` | Mantiene o suelta el botón de `hold` |
| `action` | `id` | Pulsa un botón de los que ofrece la vista actual; cualquier otro se ignora |
| `emote` | `id` (0–3: 😂 😱 👏 🔥) | Reacción sobre el avatar, en la isla o al mirar un duelo, y una cada 2 s |
| — | `type`: `"ping"`, `t` | Latido cada 3 s. Es el único que va con `type` |

### Del PC al móvil

| `t` | Campos | Uso |
| --- | --- | --- |
| `welcome` | `seat` `color` `token` `fields` `look` `secure` | Asiento, puerto HTTPS (`secure`), rasgos editables y aspecto de prendas e iris. El editor y el dibujo del avatar salen de aquí: la web no lleva listas propias. La prenda es `look.cuts[cut]`; con `cut` 0, la de su ropa: `outfits[].bottom` para Chico y `outfits[].girl` para Chica. Un Chico solo puede llevar las `look.boy_cuts` primeras |
| `avatars` | `mine` `library` | Avatar actual y biblioteca; se reenvía a todos en cuanto cambia |
| `view` | `view` `tools` `board` `cheer` | Qué pantalla mostrar, atajos del anfitrión en partida (ver isla, pausa), si se está en la isla y si se está animando un duelo |
| `board_map` | `isle` `under` `exit` `kinds` | Trazado del minimapa y qué es cada tipo de casilla |
| `board_state` | `round` `tiles` `under` `players` `turn` `volcano` | Situación de la partida, con las casillas como estén ahora mismo |
| `buzz` | `pattern` (ms) | Vibración |
| — | `type`: `"pong"`, `t` | Respuesta al latido, con su misma `t` |
| `full` | — | Ya hay 8 móviles |

`view.screen` puede ser `menu` (grupos de botones de la pantalla de la tele, solo móvil 1), `wait` (espera, con `edit`), `lobby` (sala, con `ready`), `instructions` (reglas: `buttons` para el móvil 1 y `wait` para el resto), `roll` (dado), `play` (botón del minijuego: `button`, `enabled`, `double`), `pad` (mando a medida: `enabled` y `pad`), `party` (modos de fiesta y preguntas: `stats`, `sections` y `action`, un botón enorme que también se pulsa agitando) o `result` (`place`, `buttons`).

En `party`, cada sección lleva `title`, `look` (`cartas`, `caras`, `carton`, `carton mini` o `lista`), `cols` y `cells`. Una celda puede llevar `icon`, `label`, `sub`, `color`, `face` (un avatar), `back` (boca abajo), `marked`, `hot`, `picked` y `off`; si lleva `key`, se toca y contesta con `pick`. Cada botón lleva `id`, `label`, `style`, `on`, `off` (ahora no se puede) y `soon` («Próximamente»). La vista se deduce del estado del juego y solo se envía cuando cambia. Todo lo que llega de un móvil se valida: nombres limpios, rasgos dentro de rango y mensajes de tamaño limitado.

### Mandos de los minijuegos

`view.pad.kind` elige el mando. Todos se manejan también desde el PC (`input.rs`): el jugador 1 con Espacio, flechas o WASD, números y ratón.

| `kind` | Nombre | Campos | Minijuegos |
| --- | --- | --- | --- |
| — | SingleAction | la vista `play` | Barriles, Cuenta mental, Ring sísmico, Trineo de pingüinos, Fotografía perfecta, Pasajeros al tren, Salto a la comba, Patata caliente |
| `mash` | MashButton | `label` | ¡A toda mecha!, Vagoneta |
| `colors` | FourColorPad | `lit` (0 rojo, 1 azul, 2 verde, 3 amarillo) | Simón dice, Teclas relámpago, Soga-tira, Cerradura relámpago |
| `sides` | LeftRightPad | — | Liana trepadora, Remo sincronizado |
| `shake` | ShakePad | `rhythm` (`beat` y `bpm`: el corazón late cuando cambia `beat`) | Cortar verduras, Dormir al bebé, Agitar el refresco, Tira y afloja colosal |
| `tilt` | TiltPad | `flat` (solo izquierda y derecha) | Torre de regalos, Bola en equilibrio, Bolas chocadoras |
| `secret` | SecretChoice | `options` (`label`, `color`, `off`) y `picked` | Escaleras traicioneras, Elegir cohetes, 50/50, Número prohibido, Detonador, Escondite explosivo, Portero imbatible, Pelea en el tronco |
| `targets` | TargetTap | `cols` y `holes` (0 vacío, 1 vaquero, 2 princesa, 3 tumbado) | Feria de vaqueros |
| `joystick` | JoystickPad | `action` (botón opcional) y `ready` | Libro aplastante, Lucha de focos, Pilla-pilla zombi, Avalancha de pingüinos, Torre de pizzas y quienes huyen en Foco cazador y Lluvia de trampas |
| `arena` | TouchArenaPad | `round`, `hint` y `marks` (obstáculos, de −1 a 1) | Quien va solo en Foco cazador y Lluvia de trampas |
| `dirs` | DirectionPad4 | `picked` | Maestro de poses, ¡No mires! |
| `hold` | HoldBalance | `label` | Reparto peligroso |
| `flick` | GyroFlickUp | `label` y `balance` (además, inclinar a los lados) | Salto de esquí, Duelo en el Oeste |

## Música

El juego no trae canciones. `music.rs` lee una carpeta de cada cual (`.mp3`, `.ogg`, `.wav` y `.flac`, con subcarpetas) y ordena los archivos por el número de tres cifras con el que empieza su nombre, de `001` a `121`.

- **Qué suena**: cada pantalla y cada momento es un `Cue`, y `Cue::songs` da sus números por orden de preferencia. Si falta uno, prueba el siguiente; si no hay ninguno, silencio. Cuando dos archivos comparten número, decide una palabra de su nombre.
- **Cuándo**: volcán encendido, `006`; apagado, `005`; con alguien en la casilla 68 o más, `007`. Las instrucciones de cualquier minijuego, `037`. Las fanfarrias suenan una vez; lo demás, en bucle.
- **La `005` tiene presentación**: sus 10 primeros segundos (`ISLAND_LOOP`) son solo para el vuelo sobre la isla al empezar una partida. Si se salta, la música salta con él. Al volver de un minijuego, al apagarse el volcán y al repetirse, entra por el segundo 10.
- **Modos de fiesta** (`Tune`): Gira mundial `009`, prórroga `010` y foto `077`; Trío de colores `011` y, a uno de cerrar, `012`; La rueda `013`, batalla por el banco `014`, final `015` y premios `078` a `080`; El bingo `016`.
- **De una a otra**: fundido de 0,35 s con un filtro paso-bajo que se cierra al salir y se abre al entrar (`deck.rs`), sin cortes ni chasquidos.
- **Ajustes** (`settings.json`): `music_folder`, `music_prompt_shown`, `music_volume` (0,65), `sfx_volume` (0,85) y `sound`, el botón de la esquina. `music_folder` vacía significa «sin música»; sin decidir, se usa la carpeta `music/` que haya junto al ejecutable.
- La primera vez se pregunta. Después se cambia desde «Música / Ajustes», en el menú principal y en la pausa. El selector de carpetas nativo (`rfd`) solo existe en Windows; en cualquier sistema se puede escribir la ruta.
- En el código, las canciones se nombran solo por su número: nada de títulos ajenos.

## Isla Aventura

76 casillas de la playa a la cima, más 10 en el Inframundo: unos 45 minutos. La fuente es `board/rules.rs` (`tile`), y cada casilla lleva su dibujo pintado (`board/art.rs`). El camino serpentea por seis zonas (`board/terrain.rs`): playa y palmeral, ruinas, valle del río, meseta del puente roto, cuesta del dragón con el volcán y cumbre dorada.

| Casilla | Qué pasa |
| --- | --- |
| `+4`, `+5`, `+6` | Salto hacia delante |
| `-4` | Cuatro atrás |
| Tornado | Un rival al azar tira de 1 a 6 y retrocede eso (no vale en el Inframundo ni en la salida) |
| OVNI | Intercambia el sitio con un rival al azar de la isla |
| Volcán (solo 2) | Erupción de **3 tiradas en total**, sean de quien sean: casi todas las especiales pasan a ser `-4` |
| Calavera | Al Inframundo: 10 casillas hasta salir, con una de escape a mitad |
| Tótem azul (23, solo 1) | De +16 a +18; siempre acaba en una casilla normal |
| Tótem rojo (68, solo 1) | De −16 a −18 |
| Dinosaurio | Dado especial: pterodáctilo (+10) o T-Rex (de −4 a −9) |
| Contra todos (21, 43 y 65) | Minijuego de 1 contra todos: si gana, +6; si pierde, −3 |
| Duelo (28 y 54) | Duelo con el rival más cercano (a igual distancia, el que va delante): quien gane, +5 |

**Nada se encadena**: donde te deja un tótem, un `+4/+5/+6`, un `-4`, el tornado, el OVNI o el dinosaurio, la casilla no se activa y se acaba el turno. La única excepción es la erupción: mientras dura, un `-4` que cae en otro sí se encadena, con 0,8 s entre rebotes y tope en la salida.

La erupción (`Island::volcano_rolls_remaining`) pierde una con cada tirada de avance de cualquier jugador; en paralelo se descuentan en orden, una por jugador. Al llegar a 0, el volcán se apaga y las casillas vuelven a ser las de siempre.

En las casillas de reto el tablero se queda como está (`Run::challenge`), se juega y se vuelve a la misma casilla con el resultado (`Board::challenge_done`). No dan dados ni gastan ronda. Si el premio de un duelo pilla a su ganador ante un obstáculo, lo supera; ante el Guardián, lo cansa un poco.

Paradas obligatorias, en orden. Todas guardan los pasos que quedaban:

- **Primer Muro** (19): 4 o más. Hay uno solo para todos: quien lo rompe lo quita para el resto de la partida, y sigue con sus pasos y lo que le sobre del dado.
- **Río** (35): ¿barriles o cajas? Uno de los dos puentes, al azar en cada intento, aguanta: se cruza y se sigue. El otro se hunde: se llega a la otra orilla, a remojo y sin pasos.
- **Puente roto** (49): 3 o más, o se cae al Inframundo.
- **Boca del Dragón** (62): 5 o más. Si no, escupe una bola que rueda 10 casillas cuesta abajo y se lleva otras 10 a todos los que pille.
- **Guardián** (76): 6 o más, con el dado extra sumado; cada intento fallido baja uno el requisito.

Cada ronda: minijuego → dados → casillas. El minijuego sale al azar entre los 27 de todos contra todos que no estén entre los 13 últimos; con 4, 6 u 8 jugadores, uno de cada cinco es por equipos (`Board::next_minigame`). Dado extra: oro (1–6) al 1.º, plata (1–3) al 2.º y bronce (1–2) al 3.º. **Dobles** entre el dado normal y el extra: se repite tirada.

**Clásico por turnos** (recomendado hasta 4) o **en paralelo** (recomendado desde 5). La CPU espera de 1,1 a 1,4 s para tirar y 1 s en los retos; una persona tiene 8 s antes de que el dado se pare solo.

Ritmo (constantes en `board/mod.rs` y `board/fx.rs`): enfoque 0,75 s, dado girando 0,95 s y número a la vista 0,9 s, 0,42 s por casilla, vuelos largos 1,8 s y unos 2,6 s para cada evento. La partida se abre con un vuelo de 10 s sobre la isla (`OPENING`), que se salta desde el móvil 1 o con Espacio.

Todo lo que ocurre sale en un cartel en la tele y en el móvil de quien lo sufre (`intro`, `outcome` y `victim`).

## Los otros modos de fiesta

De 2 a 8 jugadores, con los minijuegos de todos contra todos como motor. La fuente es cada archivo de `modes/` y sus pruebas.

| Modo | En qué consiste | Cómo se gana |
| --- | --- | --- |
| **Gira mundial** (60 min) | Mapamundi con anillos por continente, 3 aeropuertos y 3 puertos. Minijuego (10, 5, 3 y 1 monedas), una carta por turno y cruces a elegir. Tres destinos activos de la misma categoría: cada foto cuesta 10 monedas | Más fotos tras 10 rondas; a igualdad, más monedas. Después, prórroga: la primera foto vale una más y termina la partida |
| **Trío de colores** (40 min) | Dos filas de tres personajes. Se elige por orden de minijuego entre los de la tarima, la mitad con el color tapado, y de vez en cuando un Limpiador, un Intercambio o un Comodín | Más puntos en 3 o 5 series. Trío 1, cerrar 3, solo chicos o chicas 1, las dos filas 2, tu color 2, platino 3, un solo color 5 |
| **La rueda de la suerte** (40 min) | Rueda de 22 sectores que cambia en cuatro fases (`MIX`). Banco común de 500 medallas y tope de 99.999 | Más medallas tras 10 rondas; con empate, prórroga |
| **El bingo** (15 min) | Cartones de 4×4 con 36 caras, 36 bolas de personaje y 10 de minijuego, nunca la primera ni dos seguidas | Primera línea de 4, en horizontal, vertical o diagonal. Se puede compartir |

- En Gira mundial y en la rueda, desde la ronda 8 quien va último elige el minijuego.
- Las mitades de la rueda se redondean hacia arriba.
- «Mi color» es, por orden, azul, rojo, verde, amarillo y morado; los jugadores 6 a 8 vuelven a empezar.

## Hoja de ruta de modos

| Modo | Grupo | Estado |
| --- | --- | --- |
| Isla Aventura, Gira mundial, Trío de colores, La rueda de la suerte, El bingo | Fiesta | ✅ |
| Test de la amistad, Barco balancín, Emparejados | Pareja | Pendiente |
| Extrañas mascotas, El escondite, El mando explosivo, Pasa la bomba, Tú eres el protagonista | Fiesta en casa | Pendiente |

## Catálogo oficial de minijuegos

Es el definitivo: manda sobre cualquier lista anterior. *Hexágonos de Lava* y *Banderas Locas* están **eliminados** y no se harán.

### Jugables: 44

**Todos contra todos (27)**

| N.º | Minijuego | Cómo se gana |
| --- | --- | --- |
| 1 | Barriles | Parar el barril lo más cerca de la cabeza |
| 2 | Cuenta mental | Pulsar en el segundo exacto |
| 3 | Ring sísmico | Saltar las ondas y ser el último en pie |
| 4 | Cortar verduras | Agitar: 35 rodajas antes que nadie |
| 5 | Dormir al bebé | Mecer en cada latido; acertar baja el pulso y fallar lo sube |
| 6 | Torre de regalos | Inclinar contra el viento y la bici; aguanta 30 s |
| 7 | Bola en equilibrio | Inclinar hasta la meta; caer te devuelve al último arco |
| 8 | Trineo de pingüinos | Frenar cerca del borde sin caer al agua |
| 9 | Feria de vaqueros | +1 por vaquero, −1 por princesa, 25 s |
| 10 | Liana trepadora | Izquierda o derecha según la hoja: acierto +1, error −1, 30 hojas |
| 11 | ¡A toda mecha! | 60 pulsaciones para reventar el globo |
| 12 | Teclas relámpago | El color encendido avanza 1 baldosa y los otros la retroceden; 25 baldosas |
| 13 | Fotografía perfecta | Un único disparo en 10 s: más sonrisas de 7; desempata la rapidez |
| 14 | Simón dice | Repetir la secuencia; tope de 10 rondas |
| 15 | Pasajeros al tren | Contar pasajeros: gana quien más se acerque |
| 16 | Escaleras traicioneras | 1, 3 o 5 en secreto; si dos coinciden, ninguno sube. Meta en el 17 |
| 17 | Elegir cohetes | Un cohete por jugador, con combustible oculto |
| 18 | 50/50 | Rojo o azul: 3 plataformas y 2 vidas |
| 19 | Número prohibido | Repetir número quita 1 de 3 vidas; 6 rondas y muerte súbita |
| 20 | Bolas chocadoras | Inclinar para echar a los demás al agua |
| 21 | Salto de esquí | Equilibrio en la rampa y despegar justo en el borde |
| 22 | El libro aplastante | Meterse en los huecos de las páginas que caen |
| 23 | Lucha de focos | Más tiempo dentro de la luz en 30 s |
| 24 | Pilla-pilla zombi | Esquivar 30 s o ser el último en pie |
| 25 | Detonador explosivo | Pulsadores por turnos: uno explota |
| 26 | Avalancha de pingüinos | Colarse por los huecos 30 s |
| 27 | Agitar el refresco | 10 s agitando: gana el chorro más alto |

**1 contra todos (6)**

| N.º | Minijuego | Cómo se gana |
| --- | --- | --- |
| 28 | ¡Escondite explosivo! | Mecánica exacta debajo |
| 29 | El foco cazador | El foco elimina con 0,7 s de luz; el grupo gana si alguien aguanta 25 s |
| 30 | Lluvia de trampas | Bombas y sandías con 0,7 s de aviso; el grupo gana si alguien aguanta 25 s |
| 31 | Tira y afloja colosal | Robot contra el resto, con la fuerza igualada |
| 32 | Maestro de poses | 3 rondas de 4 poses; quien falla la copia queda fuera |
| 33 | Portero imbatible | 3 tandas a 5 zonas: goles contra paradas |

**Por equipos (6)**

| N.º | Minijuego | Cómo se gana |
| --- | --- | --- |
| 34 | Soga-tira de secuencia | El color encendido da un tirón y los otros restan; al barro o con ventaja a los 30 s |
| 35 | Remo sincronizado | Remar los dos lados a la vez |
| 36 | Torre de pizzas | Unos mueven la bandeja y otros sueltan; la más alta en 30 s |
| 37 | Salto a la comba | 3 corazones por equipo, 30 s |
| 38 | Vagoneta a toda pastilla | Bombea solo quien tiene el turno |
| 39 | Patata caliente en equipo | Devolver la bomba en la zona verde; al mejor de 3 |

**Duelos (5)**

| N.º | Minijuego | Cómo se gana |
| --- | --- | --- |
| 40 | Duelo en el Oeste | Primero en reaccionar al gong, tras 0 a 2 señales falsas; adelantarse es perder |
| 41 | ¡No mires! | Señalar y mirar en secreto: coincidir cuesta 1 de 3 corazones |
| 42 | Pelea en el tronco | Empujar > Finta > Esquivar > Empujar; al mejor de 3 |
| 43 | Reparto peligroso | Mantener para correr, soltar para equilibrar |
| 44 | Cerradura relámpago | 3 cofres de 5 símbolos |

**Escondite explosivo.** Con `H` escondidos hay `H + 2` escondites opacos y 1 **visible para todos**, y quien busca tiene `H + 1` intentos para pillar a **todos**. Varios pueden compartir un opaco: al abrirlo caen juntos.

- Si nadie se esconde en el visible, se descarta gratis.
- Si alguien se sacrifica y se esconde ahí, quien busca está obligado a gastar un intento en pillarle. Así le quedan menos para los opacos.

### Más adelante

El gigante dormilón (1 contra todos); Sube la carpa y Relevos con tarta (por equipos); Duelo de almohadas y Sumo de gelatina (1 contra 1).

La fuente es `MinigameId::ALL` para los jugables y `SOON` en `catalog.rs` para el resto; si cambian allí, cambia esta lista.
