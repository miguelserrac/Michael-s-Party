# Michael's Party — guía del proyecto

Juego party 3D nativo (Rust + Bevy 0.18) para 1–8 jugadores con el móvil como mando. Textos de cara al jugador siempre en **español de España**; identificadores del código en inglés y comentarios en español.

## Reglas que no se rompen

1. **Un solo ejecutable.** Nada de archivos externos en tiempo de ejecución: modelos 3D por código (`geo.rs`), texturas pintadas al arrancar (`textures.rs`), web con `include_str!`, fuentes con `include_bytes!`, QR en memoria.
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
| `catalog.rs` | Modos de juego, pestañas del menú de minijuegos (`Filter`) y lo que falta por hacer (`SOON`) |
| `input.rs` | Teclado y ratón → `Nav` (menús), `Press(jugador)`, `Pick(jugador, tecla)` y `Motion` (inclinación y agitación) |
| `storage.rs` | `avatars.json`, `records.json` y `settings.json` (volumen) junto al ejecutable |
| `audio.rs` | Efectos de sonido sintetizados al arrancar (`Sfx`), con `sfx(&mut commands, Sfx::…)` y `Volume`. Sin música. Sin tarjeta de sonido, calla |
| `geo.rs` | Colores y constructor de mallas `Geo` con color por vértice |
| `textures.rs` | Texturas procedurales en memoria (hierba, roca, arena, madera, piel, tela, lava, agua…) y `Painter` para dibujar iconos |
| `surface.rs` + `shaders/surface.wgsl` | Material mate del juego: aplica las texturas por capas, el terreno, el agua, la lava y la luz ambiente del cielo |
| `sky.rs` | Sol, sombras, bruma, cúpula y nubes. `Mood` elige el ambiente: `Look::MENU`, `DAY`, `ERUPTION`, `INDOOR`, `NIGHT`, `STAGE`, `ARCTIC`, `SUNSET`, `JUNGLE` o `SPACE` |
| `props.rs` | Objetos hechos con `Geo`: árboles, palmeras, nubes, barriles, dados… |
| `kit.rs` | `Kit`: atajo de sistema para crear objetos y avatares; fuentes incrustadas |
| `booth.rs` | `Photos`: retratos de avatares y miniaturas de las tarjetas, renderizados a textura |
| `podium.rs` | Podio, confeti y tabla de resultados, comunes a minijuegos y tablero |
| `avatar/` | `spec` (rasgos y validación), `build` (modelo 3D de 1,8 de alto), `face` (cara pintada), `anim` (animaciones por código) |
| `network/` | `server` (axum + tokio en su propio hilo, por HTTP y HTTPS), `tls` (certificado autofirmado en memoria), `protocol` (mensajes), `outbox` (buzón de salida de cada móvil), `menu` (botones de cada pantalla para el móvil 1), `sync` (asientos, vistas, acciones, reacciones y vibración), `web/index.html` (mando) |
| `ui/` | `mod` (acciones y flujo), `screens`, `overlays` (ventanas), `studio`, `widgets`, `nav` (foco y muelles), `corner` (botones de la esquina: sonido, ver isla y pausa), `scenery` (cámara y fondos), `world` (rótulos sobre el 3D) |
| `minigames/` | `mod` (marco común: fases, récords, partículas y cámara), `info` (ficha de cada uno: textos, categoría, marca, ambiente y mando), `table` (`Table`: marcador, entrada y vistas de cada jugador), `race` (carreras de pulsaciones), `vote` (elecciones secretas), `decor` (piezas de decorado) y un archivo por minijuego |
| `board/` | Isla Aventura: `rules` (puras), `terrain` (relieve y camino), `art` (dibujos de las casillas), `models`, `scene` (montaje de la isla), `fx` (movimientos y efectos), `hud` (clasificación y aviso del volcán), `minimap` (lo que se manda al minimapa), `emotes` (bocadillos), `mod` (máquina de estados), `ceremony` |
| `playtest.rs` | Partidas completas sin ventana: recorre todas las pantallas y juega de principio a fin |
| `shots.rs` | Capturas para revisar el aspecto: `SHOTS=carpeta ONLY=bd-ufo,menu cargo test shots -- --ignored` (necesita gráfica o Vulkan por software) |

Flujo: `Title → MainMenu → (HomeParty / MinigameSelect) → Players → Avatars → Config → Board ⇄ Minigame → Ceremony`.

Detalles que conviene saber:

- La interfaz se maqueta en un lienzo de **1280×720** y `UiScale` lo ajusta a la ventana.
- Toda acción pasa por `Activate(UiAction)`, venga del ratón, del teclado o del móvil.
- Lo que pertenece a una escena lleva `SceneRoot` y desaparece al cambiar. `Ttl(segundos)` borra algo pasado un tiempo.
- Un minijuego se lanza en dos toques: su tarjeta y «¡Jugar ya!» (`UiAction::Quick`), con la gente que hay y los últimos ajustes. «Elegir jugadores» pasa por la sala.
- **Número de jugadores**: `Lobby::players` es el total `N`, no los rivales. Con `H` personas (`Seats::humans`), la partida son `H` personas y `N - H` CPU, ni una más. `N` nunca baja de `H`: esos botones salen apagados y, si entra otro móvil, `N` sube solo. Hay un pedestal por jugador, con «J1» o «CPU 1» y su nombre.
- Un asiento sin móvil lo juega la CPU hasta que alguien pulsa su tecla (`Seat::keyboard`, `Session::automatic`). El asiento 1 siempre espera a su persona, salvo que pierda el móvil. Nada debe quedarse parado esperando a nadie.
- `Geo::tex(Tex::…)` elige la textura de las piezas que se añadan después. En el terreno y el mar, el color de vértice son pesos de mezcla, no colores.
- Toda `Camera3d` lleva su `Tonemapping` explícito: el de Bevy por defecto necesita un recurso que no incluimos.
- `Kit` tiene `ResMut<Assets<Image>>`: no pidas ese recurso en el mismo sistema.
- Con una ventana abierta en partida, `Time<Virtual>` se para: así funciona la pausa. La interfaz y el sonido usan `Time<Real>`.
- `Focusable::mouse(…)` crea un botón solo para el ratón, fuera del foco de flechas e Intro.
- Para sentir algo en la mano: `Buzz(asiento, Haptic::…)`. Para que suene: `sfx`.
- El servidor no toca el mundo de Bevy: manda `NetEvent` por un canal y `sync` los aplica.

### Añadir un minijuego

1. Crea `src/minigames/nombre.rs` con las reglas en funciones puras y sus pruebas.
2. En `minigames/info.rs`, añade la variante a `MinigameId` y a `ALL`, y rellena su ficha: `info()`, `family()`, `mark()` (récord), `look()` (ambiente) y `resting_view()` (mando en reposo).
3. Escribe su `plugin` con `install(app, MinigameId::Nombre, setup, play)`. `setup` monta la escena bajo `scene_root`; `play` pide un `Table` y, al acabar, llama a `table.run.finish(...)`: el marco pone podio, récords y premios.
4. En `play`, da a cada jugador su mando y su marcador con `table.pad` o `table.button` y `table.score`, y a la CPU (`table.bot(i)`) un comportamiento por nivel con `by_level`.
5. Escribe su `miniature` y engánchala en `minigames/mod.rs`: es la foto de su tarjeta.
6. Quita su nombre de `SOON` en `catalog.rs`. `playtest.rs` lo jugará solo, con 1 y con 8.

El decorado se hace con `decor.rs`, `props.rs` y las texturas de `textures.rs`. Nada de escenarios vacíos ni cubos lisos: cada minijuego es un pequeño mundo.

El marco recorre `Instructions → Countdown → Play → Results`. Las instrucciones esperan **sin límite** a que el jugador 1 pulse «¡Comenzar!» (`UiAction::Begin`: móvil 1, clic, Espacio o Intro); es la única espera sin tope del juego. Después, `3, 2, 1, ¡YA!` en 2,6 s. Los resultados duran 5 s si se viene del tablero, o hasta «Continuar».

Todos funcionan hasta 8 jugadores, se manejan con el móvil o el teclado y duran menos de un minuto. Con uno solo también, salvo los que consisten en no coincidir (`min_players`).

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
| `action` | `id` | Pulsa un botón de los que ofrece la vista actual; cualquier otro se ignora |
| `emote` | `id` (0–3: 😂 😱 👏 🔥) | Reacción sobre el avatar, solo en la isla y una cada 2 s |
| — | `type`: `"ping"`, `t` | Latido cada 3 s. Es el único que va con `type` |

### Del PC al móvil

| `t` | Campos | Uso |
| --- | --- | --- |
| `welcome` | `seat` `color` `token` `fields` `look` `secure` | Asiento, puerto HTTPS (`secure`), rasgos editables y aspecto de prendas e iris. El editor y el dibujo del avatar salen de aquí: la web no lleva listas propias |
| `avatars` | `mine` `library` | Avatar actual y biblioteca; se reenvía a todos en cuanto cambia |
| `view` | `view` `tools` `board` | Qué pantalla mostrar, atajos del anfitrión en partida (ver isla, pausa) y si se está en la isla |
| `board_map` | `isle` `under` `exit` `kinds` | Trazado del minimapa y qué es cada tipo de casilla |
| `board_state` | `round` `tiles` `under` `players` `turn` `volcano` | Situación de la partida, con las casillas como estén ahora mismo |
| `buzz` | `pattern` (ms) | Vibración |
| — | `type`: `"pong"`, `t` | Respuesta al latido, con su misma `t` |
| `full` | — | Ya hay 8 móviles |

`view.screen` puede ser `menu` (grupos de botones de la pantalla de la tele, solo móvil 1), `wait` (espera, con `edit`), `lobby` (sala, con `ready`), `instructions` (reglas: `buttons` para el móvil 1 y `wait` para el resto), `roll` (dado), `play` (botón del minijuego: `button`, `enabled`, `double`), `pad` (mando a medida: `enabled` y `pad`) o `result` (`place`, `buttons`). Cada botón lleva `id`, `label`, `style`, `on`, `off` (ahora no se puede) y `soon` («Próximamente»). La vista se deduce del estado del juego y solo se envía cuando cambia. Todo lo que llega de un móvil se valida: nombres limpios, rasgos dentro de rango y mensajes de tamaño limitado.

### Mandos de los minijuegos

`view.pad.kind` elige el mando. Todos se manejan también desde el PC (`input.rs`): el jugador 1 con Espacio, flechas o WASD, números y ratón.

| `kind` | Nombre | Campos | Minijuegos |
| --- | --- | --- | --- |
| — | SingleAction | la vista `play` | Barriles, Cuenta mental, Ring sísmico, Trineo de pingüinos, Fotografía perfecta, Pasajeros al tren |
| `mash` | MashButton | `label` | ¡A toda mecha! |
| `colors` | FourColorPad | `lit` (0 rojo, 1 azul, 2 verde, 3 amarillo) | Simón dice, Teclas relámpago |
| `sides` | LeftRightPad | — | Liana trepadora |
| `shake` | ShakePad | `rhythm` (`beat` y `bpm`: el corazón late cuando cambia `beat`) | Cortar verduras, Dormir al bebé |
| `tilt` | TiltPad | `flat` (solo izquierda y derecha) | Torre de regalos, Bola en equilibrio |
| `secret` | SecretChoice | `options` (`label`, `color`, `off`) y `picked` | Escaleras traicioneras, Elegir cohetes, 50/50, Número prohibido |
| `targets` | TargetTap | `cols` y `holes` (0 vacío, 1 vaquero, 2 princesa, 3 tumbado) | Feria de vaqueros |

## Isla Aventura

73 casillas de la playa a la cima, más 10 en el Inframundo. La fuente es `board/rules.rs` (`tile`), y cada casilla lleva su dibujo pintado (`board/art.rs`).

| Casilla | Qué pasa |
| --- | --- |
| `+4`, `+5`, `+6` | Salto hacia delante |
| `-4` | Cuatro atrás y ahí se queda: **no se encadena**, salvo con el volcán activo |
| Tornado | Un rival al azar tira de 1 a 6 y retrocede eso (no vale en el Inframundo ni en la salida) |
| OVNI | Intercambia el sitio con un rival al azar de la isla |
| Volcán (solo 2) | Erupción de **3 tiradas en total**, sean de quien sean: casi todas las especiales pasan a ser `-4` |
| Calavera | Al Inframundo: 10 casillas hasta salir, con una de escape a mitad |
| Estatua azul / roja | De +16 a +18 / de −16 a −18 |
| Dinosaurio | Dado especial: pterodáctilo (+10) o T-Rex (de −4 a −9) |

La erupción (`Island::volcano_rolls_remaining`) pierde una con cada tirada de avance de cualquier jugador; en paralelo se descuentan en orden, una por jugador. Mientras dura, un `-4` que cae en otro **sí** se encadena, con 0,8 s entre rebotes y tope en la salida. Al llegar a 0, el volcán se apaga y las casillas vuelven a ser las de siempre.

Paradas obligatorias, con un dado propio:

- **Muralla** (22): 4 o más, o se espera al turno siguiente.
- **Puente roto** (46): 3 o más, o se cae al Inframundo.
- **Guardián** (73): 6 o más, con el dado extra sumado; cada intento fallido baja uno el requisito.

Cada ronda: minijuego → dados → casillas. El minijuego sale al azar entre los que hace más que no se juegan y, si se puede, de otra categoría que el anterior (`Board::next_minigame`). Dado extra: oro (1–6) al 1.º, plata (1–3) al 2.º y bronce (1–2) al 3.º. **Dobles** entre el dado normal y el extra: se repite tirada.

**Clásico por turnos** (recomendado hasta 4) o **en paralelo** (recomendado desde 5). La CPU espera de 1,1 a 1,4 s para tirar y 1 s en los retos; una persona tiene 8 s antes de que el dado se pare solo.

Ritmo (constantes en `board/mod.rs` y `board/fx.rs`): enfoque 0,75 s, dado girando 0,95 s y número a la vista 0,9 s, 0,42 s por casilla, vuelos largos 1,8 s y unos 2,6 s para cada evento.

Todo lo que ocurre sale en un cartel en la tele y en el móvil de quien lo sufre (`intro`, `outcome` y `victim`).

## Hoja de ruta de modos

| Modo | Grupo | Estado |
| --- | --- | --- |
| Isla Aventura | Fiesta | ✅ |
| Gira mundial, Trío de colores, La rueda de la suerte, El bingo | Fiesta | Pendiente |
| Test de la amistad, Barco balancín, Emparejados | Pareja | Pendiente |
| Extrañas mascotas, El escondite, El mando explosivo, Pasa la bomba, Tú eres el protagonista | Fiesta en casa | Pendiente |

## Catálogo oficial de minijuegos

Es el definitivo: manda sobre cualquier lista anterior. *Hexágonos de Lava* y *Banderas Locas* están **eliminados** y no se harán.

### Jugables: 19

| N.º | Minijuego | Categoría | Cómo se gana |
| --- | --- | --- | --- |
| 1 | Barriles | Habilidad | Parar el barril lo más cerca de la cabeza |
| 2 | Cuenta mental | Memoria | Pulsar en el segundo exacto |
| 3 | Ring sísmico | Habilidad | Saltar las ondas y ser el último en pie |
| 4 | Cortar verduras | Sensores | Agitar: 35 rodajas antes que nadie |
| 5 | Dormir al bebé | Sensores | Mecer en cada latido; acertar baja el pulso y fallar lo sube |
| 6 | Torre de regalos | Sensores | Inclinar contra el viento y la bici; aguanta 30 s |
| 7 | Bola en equilibrio | Sensores | Inclinar hasta la meta; caer te devuelve al último arco |
| 8 | Trineo de pingüinos | Habilidad | Frenar cerca del borde sin caer al agua |
| 9 | Feria de vaqueros | Habilidad | +1 por vaquero, −1 por princesa, 25 s |
| 10 | Liana trepadora | Habilidad | Izquierda o derecha según la hoja: acierto +1, error −1, 30 hojas |
| 11 | ¡A toda mecha! | Habilidad | 60 pulsaciones para reventar el globo |
| 12 | Teclas relámpago | Habilidad | El color encendido avanza 1 baldosa y los otros la retroceden; 25 baldosas |
| 13 | Fotografía perfecta | Memoria | Un único disparo en 10 s: más sonrisas de 7; desempata la rapidez |
| 14 | Simón dice | Memoria | Repetir la secuencia; tope de 10 rondas |
| 15 | Pasajeros al tren | Memoria | Contar pasajeros: gana quien más se acerque |
| 16 | Escaleras traicioneras | Azar | 1, 3 o 5 en secreto; si dos coinciden, ninguno sube. Meta en el 17 |
| 17 | Elegir cohetes | Azar | Un cohete por jugador, con combustible oculto |
| 18 | 50/50 | Azar | Rojo o azul: 3 plataformas y 2 vidas |
| 19 | Número prohibido | Azar | Del 1 al N: repetir quita 1 de 3 vidas; 6 rondas |

### Oleada 2

| Minijuego | Notas |
| --- | --- |
| Bolas chocadoras | Acelerómetro y giroscopio, con control táctil |
| Salto de esquí | Acelerómetro y giroscopio, con control táctil |
| Soga-tira de secuencia | Por equipos: cada uno repite su parte de la secuencia de teclas para tirar de la cuerda |
| Escondite explosivo | 1 contra todos; mecánica exacta debajo |

**Escondite explosivo.** Un jugador busca y los demás se esconden. Uno de los escondites es **visible para todos**:

- Si nadie se esconde ahí, el buscador lo descarta gratis.
- Si alguien se sacrifica y se esconde ahí, el buscador está obligado a gastar uno de sus intentos, que son limitados, en pillarle. Así le quedan menos para encontrar al resto en los escondites ocultos.

### Más adelante

El gigante dormilón, Lluvia de sandías y El faro vigilante (1 contra todos); Remo a dos bandas, Sube la carpa y Relevos con tarta (por equipos); Duelo de almohadas y Sumo de gelatina (1 contra 1).

La fuente es `MinigameId::ALL` para los jugables y `SOON` en `catalog.rs` para el resto; si cambian allí, cambia esta lista.
