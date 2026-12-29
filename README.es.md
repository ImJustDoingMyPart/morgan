# morgan

[English](README.md) · **Español**

Un shell de escritorio para [Umbriel](https://github.com/noctalia-dev/umbriel), escrito en Rust y dibujado por su propio motor (vello_gpu sobre wgpu):
barra, centro de control, notificaciones, launcher, OSD, pantalla de bloqueo e idle, en un
solo proceso y con un mismo aspecto. También corre en [Hyprland](https://hyprland.org) (ver [Requisitos](#requisitos)).

https://github.com/user-attachments/assets/2c7eb327-ed32-4eef-89ac-40cdce4034c0

## Por qué morgan

Armé morgan para mi propio escritorio, después de vivir con las dos formas habituales de
armar uno en un escritorio Wayland:

- **Los shells completos**, como Noctalia y DankMaterialShell. Se ven muy bien y hacen
  mucho, pero el aspecto y el comportamiento son los suyos: ir más allá de las opciones que
  ofrecen era pelearse con ellos en lugar de configurarlos.
- **Un shell hecho de programas sueltos**: rofi o walker, swaync o mako, Waybar, SwayOSD,
  hyprlock. Cada uno se puede estilar, pero cada uno es una caja cerrada. Un botón guarda
  su propio estado en vez de preguntarle al sistema, así que dos salidas de audio que se
  excluyen pueden quedar marcadas a la vez. No hay audio por aplicación, los paneles no
  crecen con su contenido ni respetan el borde de la pantalla, el estilo llega hasta donde
  llega cada programa, cada menú es un proceso nuevo, y ninguno sabe lo que hacen los demás.

morgan es un solo proceso, con un solo aspecto, que le pregunta al sistema qué está pasando
y dibuja todo como yo lo quería.

## Antes que nada: está hecho para mí

morgan cubre **mis** necesidades, en **mi** máquina, y con esa vara se hizo. **No es muy
personalizable**: no hay módulos para agregar o reordenar, la disposición es fija, y el
aspecto cambia con los colores del tema, no con una hoja de estilos propia. Algunas
decisiones solo tienen sentido para cómo uso yo la computadora. Si buscás un shell para
moldear a tu gusto, Noctalia, DankMaterialShell o un armado modular te van a servir más. Si
lo que ves acá es lo que querés, bienvenido.

## Qué trae

- **Barra** con los workspaces, la bandeja, el reloj (con un calendario y el clima) y un
  indicador de privacidad cuando el micrófono o una captura de pantalla están en uso.
- **Dock** con las apps más usadas y las abiertas, un punto por ventana y sus títulos al pasar
  el mouse. Puede ocultarse solo; nunca aparece sobre un juego.
- **Centro de control**: red, Bluetooth, No molestar, caffeine, luz nocturna, energía,
  cuotas de IA, volumen por aplicación, micrófono, brillo, la batería de la notebook, el reproductor y las
  notificaciones. [Más abajo](#el-centro-de-control).
- **Notificaciones**: un servidor completo de la especificación freedesktop, con No molestar
  y un modo juego que hace silencio mientras se juega.
- **Launcher**: aplicaciones, símbolos y emoji, historial del portapapeles, calculadora y
  los atajos de teclado.
- **Menú de sistema**: los ajustes de morgan y del compositor mismo, Umbriel o Hyprland (apariencia, entrada,
  atajos, fecha y hora…), escritos en la config. Ahí también se crean atajos propios (para
  abrir una app o correr un comando) y reglas por app (workspace, flotante, tamaño,
  opacidad).
- **Pantalla de bloqueo e idle** (`morgan-lock`): reemplaza a hyprlock y a hypridle. Bloquea
  a través de logind, así que `loginctl lock-session` funciona, y puede bloquear antes de
  suspender.
- **Pantalla de inicio de sesión** (`morgan-greet`, opcional): la del bloqueo, para entrar,
  sobre greetd. [Más abajo](#pantalla-de-inicio-de-sesión).
- **OSD** de volumen, brillo y Bloq Mayús; una **vista de ventanas** (`Super+Tab` o el mouse en la esquina superior izquierda); un
  **selector de fondos**; un **calendario** que lee las URL iCal de cada uno.
- **Temas**: nueve paletas incluidas (morgan, Catppuccin, Dracula, Everforest, Gruvbox,
  Kanagawa, Nord, Rosé Pine, Tokyo Night) o los colores del fondo de pantalla, aplicados a
  morgan y, si se elige, a Umbriel, Hyprland, GTK, kitty, btop y más.
- **Pedidos de clave** para las acciones de administrador: morgan es el agente de polkit,
  así que reemplaza a hyprpolkitagent.
- **Inglés y castellano**, según el idioma del sistema.

## Dibujado por su propio motor

Desde octubre de 2026 morgan no usa GTK. Cada superficie (barra, centro de control,
notificaciones, launcher, menú de sistema, OSD, pantalla de bloqueo) la dibuja morgan mismo,
con [vello_gpu](https://github.com/linebender/vello) en la GPU. Eso es lo que deja que las
animaciones corran en un hilo propio, para que un momento de trabajo nunca trabe un panel, y
que cada panel mida lo que tiene adentro. Qué cambió está en el
[registro de cambios](CHANGELOG.es.md).

## El centro de control

El corazón de morgan. `Super+N` lo abre arriba a la derecha. Crece con lo que tiene, nunca
más allá del borde de la pantalla, y si no entra se desplaza por dentro.

- **Tarjetas**, en dos columnas, cada una con su estado en palabras («Cable», «2
  conectados»):
  - **Red**: cable y VPN, con las conexiones guardadas, y la radio Wi-Fi; con la radio
    prendida, debajo, las Wi-Fi guardadas y las que están a la vista: una abierta conecta
    al click y una con clave la pide ahí mismo; si la clave no sirve, lo dice y no queda
    guardada. Una guardada se olvida deslizándola a la derecha, como una notificación, y a la
    izquierda copia su clave (sin que quede en el historial del portapapeles).
  - **Bluetooth**: el adaptador y los dispositivos emparejados, cada uno se conecta o se
    desconecta por separado; deslizarlo a la derecha lo olvida. Debajo, los que están
    cerca (se buscan mientras el centro está abierto): elegir uno lo empareja y lo conecta,
    y si pide confirmar o escribir un código, la caja aparece ahí mismo.
  - **No molestar**, **Caffeine** (la pantalla no se apaga) y **Luz nocturna**.
  - **Energía**: ahorro, equilibrado o rendimiento.
  - **Cuotas de IA**: lo que queda de los límites de Claude Code, Codex y Gemini (Antigravity).
  - **Sesión**: cuánto lleva encendida la máquina, y bloquear, suspender, cerrar sesión,
    reiniciar y apagar. Las tres últimas preguntan antes, y un doble clic no confirma sin
    querer.
- **Lo marcado es lo que dice el sistema**, nunca lo que se tocó. Si algo cambia por otro
  lado, la tarjeta lo sigue.
- **Niveles**: la salida (un clic en el nombre cambia de salida), **cada aplicación que
  suena con su propio volumen**, silencio y salida, el micrófono, y el brillo (la pantalla
  de la notebook o monitores externos por DDC/CI). Cambiar el volumen con el panel abierto
  no muestra el OSD: el slider ya lo muestra. Audio, brillo y batería van cada uno en su caja.
- **Batería** (notebooks): el nivel, si está cargando y cuánto queda, según UPower. Se pone
  roja cuando UPower la da por baja. En una PC de escritorio no aparece.
- **El reproductor**: el título (que se desplaza si no entra), los controles, aleatorio y
  repetir si el reproductor los tiene, y un ecualizador dibujado detrás mientras suena.
- **Notificaciones**: agrupadas por aplicación, las críticas primero, cada grupo apilado
  hasta que se abre. Un toque muestra sus acciones, deslizar a la derecha la descarta, a la
  izquierda copia su texto. Con el centro abierto no aparece nada encima.
- **Todo con el teclado**: Tab y las flechas recorren, las flechas mueven un slider, Enter
  abre una lista o hace una acción, Supr cierra una notificación, Escape cierra el centro.
- **No gasta cerrado**: escucha el audio, la red, el Bluetooth, la energía y el reproductor
  solo mientras está abierto.

## Requisitos

- **Arch Linux** o una derivada (en otras distros, compilar desde el código con
  `install.sh`).
- **[Umbriel](https://github.com/noctalia-dev/umbriel)**, el compositor con el que se desarrolla y se prueba morgan.
- O **Hyprland 0.56 o más nuevo, con la config en Lua** (`~/.config/hypr/hyprland.lua`; morgan no funciona con un `hyprland.conf`). El soporte de Hyprland sigue en el código y lo cubren sus tests, pero no se usa a diario: puede haber faltantes, y se aceptan parches.
- glib 2.84 o más nuevo.
- Una GPU con un driver de Vulkan que funcione (`vulkan-radeon` o `vulkan-intel` de Mesa, o el
  de NVIDIA): morgan dibuja todo en la GPU.
- La **JetBrainsMono Nerd Font** (`ttf-jetbrains-mono-nerd` en Arch): los íconos de la interfaz son glifos de ella y sin la fuente salen como cuadros vacíos. Los paquetes dependen de ella; con `install.sh`, `morgan setup` la ofrece.

## Sobre qué está hecho

morgan no reinventa lo que otros programas ya hacen bien: los maneja y les da una sola cara.
Todo lo que sigue es opcional: morgan funciona sin eso, y la parte que lo necesita falta.
**Son los programas con los que se construyó y se probó.** Con una alternativa lo básico
suele andar, pero ahí puede haber faltantes o errores. Para quien recién llega a Wayland,
la lista es además un buen punto de partida.

**Servicios del sistema**, que la mayoría de las instalaciones de Arch ya tienen:

| Servicio | Para qué lo usa morgan |
|---|---|
| PipeWire con `pipewire-pulse` y WirePlumber | Volumen, audio por app, micrófono, el indicador de privacidad |
| NetworkManager | La tarjeta de red (iwd o systemd-networkd solos no aparecen) |
| BlueZ | La tarjeta de Bluetooth (sin `bluez` y su `bluetooth.service` activo el interruptor no hace nada; `morgan setup` los instala y los activa) |
| power-profiles-daemon | La tarjeta de energía |
| UPower | El nivel de batería en notebooks |
| systemd-logind | Bloquear, suspender, apagar |

**Herramientas**:

| Programa | Qué hace en morgan |
|---|---|
| `matugen` | Los temas: todos, los incluidos y los del fondo, pasan por él |
| `awww` | Los fondos (morgan no maneja hyprpaper ni swaybg) |
| `libvips` | Las miniaturas del selector de fondos |
| `hyprsunset` | La luz nocturna |
| `ddcutil` | El brillo de monitores externos (DDC/CI) |
| `grim` y `slurp` (con `jq`) | Las capturas (`Print`), configuradas desde el menú de sistema; iguales en Hyprland y en Umbriel |
| `wayfreeze` (AUR) | Congela la pantalla mientras se elige la región de una captura |
| GPU Screen Recorder (`gpu-screen-recorder-ui`) | La grabación de pantalla: la barra muestra el tiempo y la corta con un clic. Otros grabadores no tienen ese contador |
| `cliphist` (con `wl-clipboard`) | El historial del portapapeles en el launcher |
| `libqalculate` | La calculadora |
| `cava` | El ecualizador detrás del reproductor del centro de control |
| `wtype` | Escribir emoji desde el launcher |
| `libcanberra` y un tema de sonidos | Los sonidos del sistema |
| Íconos Papirus y `papirus-folders` | El color de las carpetas, que sigue al tema |
| `uwsm` | Lanzar las apps como unidades de systemd (sin él, morgan usa un scope propio) |
| `xdg-desktop-portal-gtk` | Que los navegadores y las apps de Electron sigan el modo claro u oscuro del tema |

**Apps que siguen al tema**: morgan trae plantillas para kitty, GTK, Qt, btop, yazi,
starship, Vesktop (Discord) y Obsidian. Cuáles aplica se elige en Apariencia. Los temas
propios van en `~/.config/morgan/themes/<nombre>/palette.toml`, las plantillas propias en
`~/.config/morgan/templates/` y otras apps en `~/.config/morgan/themes.toml`. Los juegos
lanzados desde Steam prenden el modo juego solos.

Para reglas de capas propias, las capas de morgan son `morgan-bar`, `morgan-center`,
`morgan-calendar`, `morgan-tray`, `morgan-notifications`, `morgan-osd`, `morgan-launcher`,
`morgan-calculator`, `morgan-menu`, `morgan-wallpapers`, `morgan-windows` y `morgan-corner`
(un píxel invisible, el de la esquina activa).

## Antes de instalar: parar lo que morgan reemplaza

morgan es un shell completo. **Cualquier otro programa que dibuje una barra, muestre
notificaciones o bloquee la pantalla va a chocar con él**: dos barras una encima de la otra,
el otro programa quedándose con las notificaciones, dos pantallas de bloqueo o la pantalla
que se bloquea dos veces.

**No hace falta desinstalar** nada. Hace falta **pararlo y que no arranque con la sesión**:

| Si se usa… | Qué hacer |
|---|---|
| Otro shell: **Noctalia (v4 o v5), DankMaterialShell, Caelestia, HyprPanel**, o cualquier armado con Quickshell, AGS o eww | Sacar la línea que lo arranca de la config de Umbriel o de Hyprland, o deshabilitar su unidad de systemd (`systemctl --user disable --now <unidad>`). |
| Una barra: **Waybar** | Lo mismo. |
| Un servidor de notificaciones: **swaync, mako, dunst** | Lo mismo. Las notificaciones solo pueden ser de un programa. |
| Un OSD: **SwayOSD** | Lo mismo. |
| Un bloqueo o un idle: **hyprlock, hypridle, swaylock, swayidle** | Lo mismo. morgan bloquea y maneja el idle, incluidos los inhibidores de navegadores, reproductores de video y juegos. |
| Un agente de polkit: **hyprpolkitagent, polkit-gnome, polkit-kde-agent** | Lo mismo. La clave de administrador solo la puede pedir un programa. |
| Luz nocturna: **wlsunset, gammastep** | Lo mismo, si se quiere la luz nocturna de morgan (usa hyprsunset). |
| Un programa de fondos: **hyprpaper, swaybg** | Lo mismo, si se quiere el selector de fondos de morgan (usa awww). |

El **gestor de inicio de sesión** (SDDM, GDM, greetd, ly…) no molesta: corre antes de la
sesión, y la pantalla de bloqueo de morgan es otra cosa. Si se quiere, morgan trae la suya
(ver [Pantalla de inicio de sesión](#pantalla-de-inicio-de-sesión)). uwsm tampoco molesta, y
es opcional.

`morgan setup` (más abajo) busca estos programas, corriendo o configurados para arrancar, y ofrece pararlos. Deshabilita su unidad, comenta la línea de la config de Hyprland que los lanza (con una copia del archivo al lado) o los saca de las apps de inicio. Una línea que lanza varias cosas a la vez queda como está, y `setup` dice cuál cambiar a mano. `morgan setup --deshacer` devuelve todo.

## Instalación

La forma más rápida es `morgan-bin`, del AUR. Trae la última versión ya compilada y no necesita Rust:

```sh
yay -S morgan-bin
```

`morgan-git` compila en tu máquina el último commit de `main`. Necesita además `cargo`, `clang` y `hyprland-protocols`, y es la opción para probar lo que todavía no salió en una versión o para instalar en `aarch64`, porque `morgan-bin` existe solo para `x86_64`:

```sh
yay -S morgan-git
```

El [registro de cambios](CHANGELOG.es.md) dice qué trae cada versión.

O desde el código, en `~/.local` (revisa las dependencias y dice qué falta):

```sh
git clone https://github.com/ImJustDoingMyPart/morgan
cd morgan
./install.sh          # --help para ver las opciones
```

Después, **una vez por usuario y desde Umbriel o Hyprland**:

```sh
morgan setup
```

En Umbriel convierte `~/.config/umbriel/config.toml` en un cargador que incluye primero tu `user.toml` y después el archivo de morgan (una config que ya tenías pasa a `user.toml`). En Hyprland agrega una línea al final de `~/.config/hypr/hyprland.lua`. En los dos habilita el servicio del usuario, ofrece parar lo que compite con morgan, instalar lo recomendado y escribir los [atajos de ventanas de morgan](#atajos-de-ventanas), y lo arranca. Antes de tocar nada muestra la lista y pregunta, y `morgan setup --seco` muestra lo que haría sin hacer nada.

Lo recomendado son los programas de [Sobre qué está hecho](#sobre-qué-está-hecho) que falten, más bluez y power-profiles-daemon cuando corresponde. Se instalan con pacman, salvo `papirus-folders`, que está en el AUR y va con yay o paru. Cambiar quién maneja la red, el audio o la energía no lo hace solo. Si encuentra iwd, PulseAudio o TLP, por ejemplo, escribe los pasos para pasar a NetworkManager, PipeWire o power-profiles-daemon.

### Atajos de ventanas

`morgan setup` también ofrece los atajos de ventanas con los que se armó morgan, para Umbriel (`~/.config/umbriel/morgan-atajos.toml`) y para Hyprland (`~/.config/hypr/morgan-atajos.lua`). Los dos salen de una misma tabla, así que los compositores reciben las mismas teclas. Son archivos aparte que se pueden editar, se escriben una vez y no se reescriben, y `morgan setup --seco` los muestra antes de que existan. Las teclas que ya usás siguen siendo tuyas: Umbriel carga tu `user.toml` después, y Hyprland deja afuera las que tu config ya tiene. En Hyprland dejan el layout en scrolling, que es el que suponen.

| Teclas | |
|---|---|
| `Super` + flechas o `H` `J` `K` `L` | Foco a la izquierda, abajo, arriba, derecha |
| `Super+Shift` + `Left` `Right` | Mover la columna |
| `Super+Shift` + `Up` `Down` | Mover la ventana al workspace de arriba o de abajo |
| `Super+Ctrl` + flechas, sumando `Shift` | Foco en otro monitor, mover la ventana a él |
| `Super+1` a `9`, `Super+0` | Workspaces (el `0` es el 10, el de los juegos); con `Ctrl` o `Shift`, mover la ventana ahí |
| `Super+U` `Super+I`, `Super` + rueda | Workspace siguiente y anterior |
| `Super+Q` | Cerrar la ventana |
| `Super+F` `Super+Shift+F` `Super+T` `Super+W` `Super+C` | Maximizar la columna, pantalla completa, flotante, pestañas, centrar |
| `Super+minus` `Super+plus` | Columna más angosta y más ancha |
| `Super+Return` `B` `E` `Z` `S` `O` | Kitty, Brave, Yazi, Vesktop, Steam, Obsidian: enfoca la siguiente ventana de la app, o la abre si no tiene |
| `Super+Shift+Return` `Super+Shift+B` | Una ventana nueva de Kitty o de Brave |
| `Super+Shift+M` | Silenciar el micrófono |
| `Super+G` `R` `Alt+R` `Alt+Shift+G` | Grabar, guardar el replay, búfer de replay, overlay (con `gpu-screen-recorder-ui`) |

En Umbriel las teclas que ciclan llaman a `umbriel-ciclar`, que necesita `jq`. Las apps se cambian editando el archivo.

## Uso

| Teclas | |
|---|---|
| `Super+Espacio` | Launcher |
| `Super+,` | Menú de sistema (todos los ajustes) |
| `Super+N` | Centro de control |
| `Super+Tab` | Vista de ventanas |
| `Super+V` | Historial del portapapeles |
| `Super+Alt+U` | Símbolos y emoji |
| `Super+Alt+C` | Calculadora |
| `Super+Y` | Selector de fondos |
| `Super+Shift+N` | No molestar |
| `Super+X` | Apagar, reiniciar, cerrar sesión |
| `Super+Alt+L` | Bloquear |

Todos los atajos se cambian desde el menú de sistema o en `~/.config/morgan/config.toml`.
`morganctl` maneja morgan desde scripts y atajos propios (`morganctl` sin argumentos lista
todo).

## Pantalla de inicio de sesión

`morgan-greet` es la pantalla de bloqueo de morgan hecha pantalla de inicio de sesión: elige
usuario y sesión, y la clave también abre el llavero. Corre sobre
[greetd](https://sr.ht/~kennylevinsen/greetd/), que tiene que estar instalado y habilitado.

```sh
sudo morgan-greet install            # muestra qué va a cambiar, sin tocar nada
sudo morgan-greet install --apply    # lo hace, con respaldo de la config de greetd
sudo morgan-greet restore --apply    # vuelve a la config de antes
```

Vale desde el próximo arranque. Si el greeter no arrancara, Ctrl+Alt+F2 da un login de texto
desde donde correr el `restore`.

La pantalla corre dentro de un compositor propio, aparte de la sesión a la que se entra: Hyprland o Umbriel. `install` usa el que esté instalado y, si están los dos, pregunta cuál.

## Desinstalar

Antes de quitar el paquete, `morgan setup --deshacer` saca la línea de `hyprland.lua`, deshabilita el servicio y devuelve lo que paró `morgan setup`, que vuelve a arrancar la próxima vez que se entra. Después se quita el paquete (`pacman -R morgan-bin` o `morgan-git`). Si se instaló desde el código, `./install.sh --desinstalar` hace las dos cosas. Quedan la config de `~/.config/morgan` y los programas que instaló `setup`.

## Licencia

GPL-3.0-or-later. Los temas y las plantillas incluidos son MIT, con sus créditos en
[`dist/share/morgan/CREDITOS.md`](dist/share/morgan/CREDITOS.md).
