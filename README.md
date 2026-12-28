# Michael's Party

Juego party en 3D para **1 a 8 jugadores** en el que **vuestros móviles son los mandos**. Un ordenador conectado a la tele, un código QR y a jugar: sin instalar nada en los móviles, sin cuentas y sin internet.

Hecho en Rust con [Bevy](https://bevy.org). Software libre con licencia MIT.

## Qué trae la versión 1.0

- **Isla Aventura**, el juego de tablero completo: 73 casillas de la playa a la cima, con volcán en erupción, tornados, ovnis, dinosaurios, estatuas, una muralla, un puente roto y un Guardián de piedra al final. Si caes en el Inframundo, toca salir andando. Los minijuegos dan dados de oro, plata y bronce.
- **3 minijuegos** completos: *Barriles*, *Cuenta mental* y *Ring sísmico*. También se pueden jugar sueltos.
- **Estudio de avatares**: crea el tuyo en el ordenador o desde el propio móvil.
- **CPU** con tres niveles de rival, para completar la partida o jugar en solitario.
- **Tu móvil, tu mando**: los botones de la tele en el móvil del anfitrión, minimapa de la isla, reacciones (😂 😱 👏 🔥) y vibración.
- **Récords** y sugerencias de Michael, el anfitrión.

El resto de modos y minijuegos aparecen en los menús como **«Próximamente»**. La hoja de ruta está en [`CLAUDE.md`](CLAUDE.md). Hay efectos de sonido, pero no música: esa la ponéis vosotros.

## Descargar y jugar (Windows)

1. Descarga `michaels-party-windows-x86_64.zip` desde **Releases** (o desde el artefacto de la última ejecución en **Actions**).
2. Descomprímelo donde quieras y abre `michaels-party.exe`. No hay instalador ni archivos adicionales.
3. Windows puede mostrar dos avisos la primera vez:
   - **SmartScreen**, porque el ejecutable no está firmado: *Más información → Ejecutar de todas formas*.
   - **Firewall**: permite el acceso en **redes privadas**. Sin ese permiso los móviles no podrán conectarse.

Hace falta Windows 10 u 11 de 64 bits y una gráfica compatible con DirectX 12 o Vulkan.

El juego guarda junto al ejecutable `avatars.json`, `records.json`, `settings.json` (el volumen) y el registro `michaels-party.log`.

## Conectar los móviles

1. Conecta los móviles a la **misma red Wi-Fi** que el ordenador.
2. En el juego, pulsa **Mandos / QR** y escanea el código con la cámara.
3. Se abre una página web y ya estás dentro. El primer móvil en entrar maneja los menús, empieza los minijuegos y puede poner la pausa.

Si se corta la conexión, se bloquea el móvil o recargas la página, vuelve solo a su sitio con su avatar, aunque la partida esté a medias.

**¿No conecta?**

- Revisa que el móvil no esté usando los datos ni una red de invitados.
- Permite `michaels-party.exe` en el firewall de Windows.
- Si el ordenador tiene varias redes (cable, Wi-Fi, VPN), cambia la dirección desde la pantalla del QR.
- El juego usa el puerto `7878`; si está ocupado, prueba con los siguientes. La pantalla del QR muestra siempre el bueno.

**Agitar el móvil para tirar el dado** depende del navegador: muchos solo dan acceso al sensor de movimiento en páginas HTTPS y esta se sirve por HTTP dentro de tu red. No hace falta para jugar: el botón en pantalla siempre funciona.

## Controles en el ordenador

| Acción | Tecla |
| --- | --- |
| Moverse por los menús | Flechas o ratón |
| Aceptar | Intro, Espacio o clic |
| Volver | Esc |
| Pausa en partida | Esc o el botón de la esquina |
| Volumen de los efectos | Botón de la esquina o menú de pausa |
| Ver toda la isla | Botón **Ver isla** |
| Pantalla completa | F11 |

Quien no tenga móvil puede jugar con el teclado: pulsa tu tecla en la sala o en plena partida y el sitio es tuyo. Mientras nadie lo ocupe, lo juega la CPU. Cada jugador tiene un único botón:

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

GitHub Actions ejecuta las pruebas y compila el ejecutable de Windows con cada `push` a `main`. Al publicar una etiqueta `v*`, adjunta el zip a la Release.

## Licencia

Código bajo licencia [MIT](LICENSE). La tipografía [Fredoka](https://github.com/hafontia/Fredoka-One) se distribuye con la [SIL Open Font License](assets/fonts/OFL.txt).

Michael's Party es un proyecto independiente con personajes, modelos y textos propios. No está afiliado a ninguna compañía de videojuegos ni contiene material suyo.
