# Michael's Party

Juego party en 3D para **1 a 8 jugadores** en el que **vuestros móviles son los mandos**. Un ordenador conectado a la tele, un código QR y a jugar: sin instalar nada en los móviles, sin cuentas y sin internet.

Hecho en Rust con [Bevy](https://bevy.org). Software libre con licencia MIT.

## Qué trae

- **Cinco modos de fiesta**:
  - **Isla Aventura** (45 min): 76 casillas de la playa a la cima, con un muro que derribar, un río que cruzar sobre barriles o cajas, un puente roto, un dragón de piedra que suelta una bola y os hace correr a todos cuesta abajo, un volcán y un Guardián al final. Si caes en el Inframundo, toca salir andando, y se vuelve a la casilla de la caída.
  - **Gira mundial** (60 min): recorre el mapamundi en tren, globo, avión o barco y hazte fotos en los destinos antes que nadie.
  - **Trío de colores** (40 min): completa tus dos filas de personajes del mismo color.
  - **La rueda de la suerte** (40 min): gira un tambor de 22 sectores y pelea por el bote.
  - **El bingo** (15 min): caras en vez de números, un bombo de verdad en su propio teatro y el cartón en tu móvil.
- **Tres modos en pareja**, para dos (o para ti y la CPU, menos el test):
  - **Test de la amistad**: preguntas en secreto, un minijuego a dúo y una nota de 0 a 100.
  - **Barco balancín**: subid a la tripulación al palo sin que el barco vuelque, con mar en calma, al atardecer, en plena tormenta o a contrarreloj.
  - **Emparejados**: memoria en una plaza llena de paseantes con camiseta negra. ¿Quién va con quién?
- En la isla, los minijuegos dan dados de oro, plata y bronce (si empatáis, os los jugáis a una tirada), y hay casillas que te enfrentan a todos los demás o te llevan a un duelo.
- **67 minijuegos** completos, que también se pueden jugar sueltos:
  - **Todos contra todos (33)**: *Barriles*, *Bolas chocadoras*, *Pilla-pilla zombi*, *Aterrizaje Lunar*, *¡Luz Verde, Luz Roja!*, *Caza de Perlas*, *Lluvia de Meteoritos*, *Pinta el Suelo*…
  - **1 contra todos (9)**: *¡Escondite explosivo!*, *El foco cazador*, *Lluvia de trampas*, *Tira y afloja colosal*, *Maestro de poses*, *Portero imbatible*, *Bolera Humana*, *Puente de Trampillas* y *El gigante dormilón*.
  - **Por equipos (8)**: *Soga-tira de secuencia*, *Remo sincronizado*, *Torre de pizzas*, *Salto a la comba*, *Vagoneta a toda pastilla*, *Patata caliente en equipo*, *Sube la carpa* y *Relevos con tarta*.
  - **Duelos (9)**: *Duelo en el Oeste*, *¡No mires!*, *Pelea en el tronco*, *Reparto peligroso*, *Cerradura relámpago*, *Ping-Pong Relámpago*, *Batalla Naval Exprés*, *Duelo de almohadas* y *Sumo de gelatina*. Los demás animan desde el móvil.
  - **Cooperativos (8)**, para dos: *Barca Remadora*, *Triples en Pareja*, *Montaña Rusa de Globos*, *Templo en Dos Niveles*, *Fábrica de Colores*, *Linternas contra Fantasmas*, *Laberinto Inclinado* y *Pulso Sincronizado*. Se superan juntos, con nota de la A a la D.
- **Estudio de avatares**: crea el tuyo en el ordenador o desde el propio móvil.
- **CPU** con tres niveles de rival. Eliges cuántos vais a ser en total y solo rellena los sitios que faltan: con 2 móviles y 3 jugadores, juegan 2 personas y 1 CPU. En cada partida salen personajes distintos.
- **Tu móvil, tu mando**: los botones de la tele en el móvil del anfitrión, un mando distinto para cada minijuego, minimapa de la isla, tu mano de cartas o tu cartón, reacciones (😂 😱 👏 🔥) y vibración.
- **Récords** y sugerencias de Michael, el anfitrión.

Los modos que faltan aparecen en los menús como **«Próximamente»**. La hoja de ruta está en [`CLAUDE.md`](CLAUDE.md). Trae efectos de sonido, pero ninguna canción: la música la ponéis vosotros.

## Descargar y jugar (Windows)

1. Descarga `michaels-party-windows-x86_64.zip` desde **Releases** (o desde el artefacto de la última ejecución en **Actions**).
2. Descomprímelo donde quieras y abre `michaels-party.exe`. No hay instalador ni archivos adicionales.
3. Windows puede mostrar dos avisos la primera vez:
   - **SmartScreen**, porque el ejecutable no está firmado: *Más información → Ejecutar de todas formas*.
   - **Firewall**: permite el acceso en **redes privadas**. Sin ese permiso los móviles no podrán conectarse.

Hace falta Windows 10 u 11 de 64 bits y una gráfica compatible con DirectX 12 o Vulkan.

El juego guarda junto al ejecutable `avatars.json`, `records.json`, `settings.json` (la música y los volúmenes) y el registro `michaels-party.log`.

## Poner vuestra música

El juego no incluye canciones, pero puede usar las vuestras. La primera vez que lo abras te preguntará por una carpeta; también puedes dejar una llamada `music` junto a `michaels-party.exe` y la encontrará sola.

- Valen `.mp3`, `.ogg`, `.wav` y `.flac`, también en subcarpetas.
- El nombre de cada archivo tiene que **empezar por un número de tres cifras**, que decide dónde suena: `005 - Lo que quieras.mp3` es la isla, `006` la erupción, `009` la Gira mundial, `037` las instrucciones… La lista completa está en `Cue::songs`, en [`src/music.rs`](src/music.rs).
- En **Música / Ajustes** (menú principal y pausa) puedes cambiar o quitar la carpeta, ver cuántas canciones ha encontrado y ajustar por separado la música y los efectos.

Si falta alguna canción, o todas, no pasa nada: ese momento se queda sin música.

## Conectar los móviles

1. Conecta los móviles a la **misma red Wi-Fi** que el ordenador.
2. En el juego, pulsa **Mandos / QR** y escanea el código con la cámara.
3. Se abre una página web y ya estás dentro. El primer móvil en entrar maneja los menús, empieza los minijuegos y puede poner la pausa.

Si se corta la conexión, se bloquea el móvil o recargas la página, vuelve solo a su sitio con su avatar, aunque la partida esté a medias.

**¿No conecta?**

- Revisa que el móvil no esté usando los datos ni una red de invitados.
- Permite `michaels-party.exe` en el firewall de Windows.
- Si el ordenador tiene varias redes (cable, Wi-Fi, VPN), cambia la dirección desde la pantalla del QR.
- El juego usa los puertos `7878` (HTTP) y `7443` (HTTPS); si están ocupados, prueba con los siguientes. La pantalla del QR muestra siempre el bueno.

**¿Se corta a media partida?**

- Junto al nombre verás el estado: verde (*Conectado*), amarillo (*Reconectando…*) o rojo (*Sin conexión*). El móvil reintenta solo y tu sitio se guarda; si tocas el estado, reconecta en el acto. No hace falta cerrar el navegador.
- En el Modo Sensores, si cierras y abres el juego hay que volver a aceptar el certificado: toca **Recargar la página**.
- Con el Modo Sensores (HTTPS), el móvil mantiene la pantalla encendida. Con el normal, el navegador no lo permite: si se te apaga, sube el tiempo de espera en los ajustes del móvil.
- Si aun así se repite, `michaels-party.log` dice cuándo y por qué se cerró cada conexión.

### Jugar moviendo el móvil (opcional)

Inclinar y agitar el móvil funciona en algunos minijuegos, pero los navegadores solo dan los sensores a páginas HTTPS. Hay dos formas de activarlos:

- En la pantalla del QR, elige **Modo Sensores (HTTPS)** y escanea el código nuevo.
- O, si ya estás dentro, toca **Activar sensores** en el móvil: conservas tu sitio y tu avatar.

El navegador avisará de que no conoce el certificado. Es normal: lo crea tu propio ordenador al abrir el juego y no sale de tu red. En Android, *Configuración avanzada → Continuar*; en iPhone, *Mostrar detalles → Visitar este sitio web*, y después **Activar sensores** para dar el permiso.

Si prefieres no hacerlo, no te pierdes nada: todos esos minijuegos tienen un mando táctil que sale solo.

## Controles en el ordenador

| Acción | Tecla |
| --- | --- |
| Moverse por los menús | Flechas o ratón |
| Aceptar | Intro, Espacio o clic |
| Volver | Esc |
| Pausa en partida | Esc o el botón de la esquina |
| Volumen | Botón de la esquina; por separado, en **Música / Ajustes** |
| Ver toda la isla | Botón **Ver isla** |
| Pantalla completa | F11 |
| Medidor de rendimiento (FPS y memoria) | F3 |

Quien no tenga móvil puede jugar con el teclado: pulsa tu tecla en la sala o en plena partida y el sitio es tuyo. Mientras nadie lo ocupe, lo juega la CPU. Cada jugador tiene su botón:

El jugador 1 tiene además las flechas o WASD, las teclas del 1 al 9 y el ratón para los minijuegos que piden dirección, colores o elegir una opción; el jugador 2, IJKL para la dirección. Las instrucciones de cada uno dicen qué usar.

| Jugador | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Tecla | Espacio | L | A | P | Q | M | Z | T |

## Compilar

Necesitas [Rust](https://rustup.rs) estable. En Windows, además, las *Build Tools* de Visual Studio con la carga de trabajo de C++.

```bash
cargo run --release
```

```bash
cargo test
```

En Debian o Ubuntu instala antes las dependencias del sistema:

```bash
sudo apt-get install libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev
```

GitHub Actions ejecuta las pruebas y compila el ejecutable de Windows con cada `push` a `main`. Al publicar una Release, compila su etiqueta y le adjunta `michaels-party-windows-x86_64.zip`.

## Licencia

Código bajo licencia [MIT](LICENSE). La tipografía [Outfit](https://github.com/Outfitio/Outfit-Fonts) se distribuye con la [SIL Open Font License](assets/fonts/OFL.txt).

Michael's Party es un proyecto independiente con personajes, modelos y textos propios. No está afiliado a ninguna compañía de videojuegos ni contiene material suyo.
