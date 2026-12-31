# Registro de cambios

[English](CHANGELOG.md) · **Español**

## 0.5.1 · 2026-12-31

Corregido: en la 0.5.0, los emoji de las fuentes COLRv1 salían en blanco. Vuelven a verse en color.

## 0.5.0 · 2026-12-31

El bloqueo muestra los próximos dos eventos de la agenda con su título. Si preferís que solo diga cuándo son, se desmarca «Títulos de la agenda» en los ajustes. El reproductor suma la carátula y los botones de anterior y siguiente, y cuando algo frena la suspensión la tarjeta de estado dice qué es.

En el launcher, Enter va a la ventana de una app que ya está abierta y Shift+Enter abre otra. Las apps abiertas llevan un punto.

morgan usa menos memoria. En reposo pasa de 198 a 22 MB de memoria de video y de 95 a 79 MB de RAM (medido con una salida de 2560×1440 y una RX 6700 XT). El dibujo pasó de vello a vello_gpu, del mismo proyecto.

Clickear una notificación ahora te lleva a la ventana de la que vino. Si la app no llega sola, morgan enfoca la ventana del programa que la mandó (la terminal, en el caso de un script), y abre la app si no tiene ninguna. Las apps que atienden el click ya pueden traer su ventana al frente, porque morgan les pasa el permiso de activación. Desde el centro de control, el click además lo cierra.

Corregido: en las pantallas de bloqueo y de inicio de sesión, una fecha larga se salía de la tarjeta del reloj. Ahora va un tamaño más chica.

Corregido: en las mismas pantallas, algunos íconos quedaban corridos unos píxeles del centro de su caja, sobre todo el de la sesión.

Corregido: en la pantalla de inicio de sesión, el nombre largo de una sesión se encimaba con la flecha de la derecha. Ahora se corta con «…».

El campo de la clave se puede corregir en cualquier lugar, no solo al final, en las pantallas de bloqueo y de inicio de sesión: las flechas, Inicio y Fin mueven el cursor, un click lo ubica y Suprimir borra el carácter siguiente. Funciona con la clave oculta o a la vista.

## 0.4.0 · 2026-12-22

Umbriel pasa a ser el compositor principal de morgan. Hyprland sigue funcionando, pero ya no tiene mantenimiento activo, y ni los paquetes ni `install.sh` lo exigen.

La pantalla de bloqueo y la de inicio de sesión son nuevas. Unas tarjetas en tres columnas (reloj, calendario, clima, la cuenta con su campo de clave, estado, energía, reproductor y avisos) reemplazan a la caja con la onda. El puntero se ve, un botón con un ojo muestra la clave con los caracteres coloreados por clase, el reproductor se pausa y se reanuda, y reiniciar o apagar piden un segundo clic. Se retiran las ruedas del greeter y la sección `[lock]` de la config (una sección vieja se acepta y se borra al guardar).

Corregido: morgan suspendía la PC aunque la pantalla de bloqueo no hubiera arrancado. Por inactividad ahora bloquea primero, y si no lo logra en 10 s deja la PC prendida y avisa. Una suspensión pedida a mano no se puede frenar: si el bloqueo no llega a tiempo, se vuelve a pedir al despertar y también se avisa.

Si el sistema rechaza la suspensión (por ejemplo, porque falla el controlador de la placa de video), morgan avisa. Cuando la había pedido la inactividad, prueba hasta tres veces, cada dos minutos, con la pantalla apagada; tocar una tecla corta los intentos.

La pantalla de bloqueo vuelve sola si se cae o se congela. Antes podía quedar a la vista sin responder, y systemd dejaba de relanzarla después de cinco caídas en diez segundos. La sesión sigue bloqueada mientras vuelve. Hay que actualizar también `morgan-lock.service` (`install.sh` lo hace).

El bloqueo arranca sin esperar los datos de las tarjetas (red, teclado, reproductor), que aparecen cuando llegan.

La pantalla de bloqueo y la de inicio de sesión no dejan volcados de memoria si se caen, porque tendrían la clave adentro, y otro programa del mismo usuario no puede leerles la memoria. morgan hace lo mismo mientras hay un pedido de clave o el QR de una red en pantalla.

La señal SIGUSR1 ya no desbloquea la sesión. `loginctl unlock-session` sigue funcionando.

`morgan-greet` en Umbriel ya no arranca el autoarranque de las aplicaciones (KDE Connect, portales, audio) antes de entrar, guarda la caché de shaders y deja sus registros con la hora en `/var/lib/morgan-greet` (`pantalla.log` y `compositor.log`). `install` escribe además `/etc/pam.d/greetd-greeter`, para que la sesión del greeter no intente abrir un llavero que no tiene. Para sumarlo a un greeter ya instalado: `sudo morgan-greet install --apply`.

Corregido: si se caía la parte de morgan que dibuja la barra, el dock, los avisos en pantalla o el launcher y el centro de control, morgan seguía andando sin ella y `morganctl` contestaba que todo bien. Ahora se cierra y systemd lo reinicia. Tras cinco caídas en un minuto queda como fallado.

Corregido: Matugen ignoraba el Tipo, el Modo y el Contraste elegidos en Apariencia, así que siempre salía oscuro y tonal. Ahora lee `type`, `mode` y `contrast` de `config.toml`, y Matugen en modo claro funciona.

Temas claros. Ocho paletas claras oficiales se suman a los presets: Flexoki Light, Gruvbox Material Light, Everforest Light, Solarized Light, Kanagawa Lotus, Rosé Pine Dawn, Catppuccin Latte y Tokyo Night Day, más un morgan claro. Sus colores son los de sus autores, oscurecidos solo donde no llegaban a la legibilidad de los temas oscuros (texto 7:1, texto secundario 5:1, acentos 5,5:1 contra el fondo). Con un tema claro, las superficies además son menos translúcidas, así que el papel ya no se vuelve gris sobre un fondo de pantalla oscuro.

Con Matugen en modo claro, el blanco del tema deja de ser el blanco liso de Material: es un papel apenas teñido con el color del fondo de pantalla, así que cambia de un fondo a otro tanto como el oscuro. Los acentos que Matugen deja casi negros (con el tipo Contenido y un fondo de pantalla oscuro) se aclaran hasta leerse como acento y no como texto. Los íconos de Papirus y Tela-circle pasan a su variante clara con un tema claro.

Con un tema claro, los colores de la terminal (rojo, verde, amarillo, azul, magenta y cian) se oscurecen, con el mismo matiz, hasta leerse sobre el papel como un acento (5,5:1). Con Matugen, el magenta y el cian salían casi del color del fondo, y varios temas claros oficiales traían colores de terminal pensados para fondos oscuros. El prompt de Starship, el resaltado de bat y yazi y los colores de los tipos de archivo de yazi usan esos mismos colores; los de yazi eran fijos, de Catppuccin Mocha, y no cambiaban con el tema.

Con Matugen en modo claro, los acentos (primario, secundario, terciario y error) tienen el mismo piso de contraste que los de los presets claros: uno pálido se oscurece, con el mismo matiz, hasta leerse sobre el papel. El resaltado de bat y yazi dejó de tener colores fijos de Catppuccin Mocha (comentarios, parámetros, títulos de markdown) y sigue al tema. Con un tema claro, `morganctl theme` avisa si una plantilla propia de `~/.config/morgan/templates` escribe con un color sin piso: un rol "fixed" de Material, un fondo usado como color de texto o un color con matiz escrito a mano.

Brave y las demás apps que usan el tema GTK pasan a claro con un tema claro: si el tema GTK es un par `-a`/`-b` que importa un tema base con variante clara y oscura (como `adw-gtk3` y `adw-gtk3-dark`), morgan cambia la base según el modo.

Cambiar de tema o de fondo de pantalla ya no cambia los colores de golpe. La barra, el dock, el centro y los menús pasan de un tema al otro en 0,8 s, y las demás apps cambian a mitad de la transición del fondo de pantalla, todas juntas. El fundido y la transición del fondo de pantalla avanzan a la frecuencia del monitor (antes, la transición iba siempre a 60 cuadros por segundo y en un monitor rápido se veía a los saltos).

Apariencia › Tema y colores empieza con una fila Modo, oscuro o claro. La galería de presets muestra solo los temas del modo vigente (Matugen siempre está), y cambiar de modo pasa al tema par del otro modo, o a Matugen si el actual no tiene. La fila Variante de la sección de Matugen ya no está: su trabajo lo hace la fila Modo.

La Opacidad pasa de Shell a Apariencia › Tema y colores, debajo de Modo, y con un tema claro dice cuánto se ve de verdad (el shell vela un tercio de lo elegido). En Umbriel mueve también la opacidad de todas las ventanas, escrita en `~/.config/umbriel/morgan-base.toml`. Ese archivo se carga antes que `user.toml`, así una regla propia para una app la sigue pisando; los juegos quedan opacos. En kitty mueve la transparencia del fondo, que deja el texto nítido: morgan la escribe en `~/.config/kitty/morgan-opacity.conf`, que se agrega al final de `kitty.conf` con `include morgan-opacity.conf`. `morgan` agrega el archivo a un cargador existente, y una regla general de `user.toml` que fije `opacity` le gana al control hasta que se la quite.

Con un tema claro, el campo de la clave de la pantalla de bloqueo y del greeter es de papel, y lo que flota sobre el fondo de pantalla va en tinta clara.

En Umbriel, una estela en degradé sigue al cursor cuando el mouse se mueve rápido. Se apaga en modo juego.

Ajustes se maneja más con el teclado: las galerías se recorren en grilla, las flechas andan en los desplegables, Inicio y Fin van a los extremos, Ctrl+flechas cambian de categoría, Escape cierra la lista, Shift+Tab vuelve atrás y Re Pág/Av Pág mueven lo elegido.

La plantilla de Vesktop (Discord) pinta interruptores, casillas, controles deslizantes, menciones y reacciones con el acento del tema, y oculta los botones de ventana y los de cerrar en Ajustes (se cierran con Esc).

Corregido: con varias sesiones de Claude Code abiertas, la cuota guardada ya no salta entre lo que vio cada una.

Las notificaciones críticas que llegan sin ícono muestran un triángulo de advertencia.

Las miniaturas de fondos borrados, movidos o renombrados salen de la caché al abrir el selector de fondos.

Agregar un calendario ya no obliga a buscar dónde está su dirección. En Shell › Clima y calendario › Calendario, Google Calendar, Outlook e iCloud abren la página de su configuración en el navegador y muestran los pasos que quedan ahí. Al volver, si lo copiado es la dirección de un calendario, la primera fila ofrece agregarla con un Enter. Si se pega el vínculo HTML de Outlook, el de insertar de Google o la dirección pública de Google en lugar de la secreta, el aviso dice cuál hay que copiar.

## 0.3.7 · 2026-11-30

### Cuotas de IA en el dock

Las cuotas de Claude Code, Codex y Antigravity dejan el centro de control. Con el dock abajo, son una sección al final del dock: el logo de cada servicio con el color de su marca, un globito con lo que falta para que se renueve la ventana de 5 horas y una raya debajo que se llena con lo que queda. Con el dock en la barra, o sin dock, van a la izquierda de la bandeja, con el tiempo en la letra de la fecha. Al apuntar una, un globo muestra la semana, los otros modelos y de cuándo es el dato. Se actualizan en cuanto el programa escribe su cuota y el tiempo avanza cada minuto. Bajo el 20 % se ponen rojas, y un dato de más de una hora sale atenuado. En el centro, Sesión ocupa el lugar que quedó.

Arreglado: una ventana de Gemini sin usar salía como renovada en lugar de al 100 %.

### Globos más chicos

El nombre de una app en el dock, la ayuda de la barra, el menú del clic derecho y el de la bandeja usan la letra de la fecha, menos relleno y filas más bajas.

### Pantalla y bloqueo

- mpv y las reglas `idle_inhibit` del compositor vuelven a impedir que la pantalla se apague.
- Antes de apagar la pantalla o bloquear, un fundido a negro de 2 s que cualquier tecla o movimiento cancela («Fundido», en Pantalla y energía).
- La taza de caffeine aparece entre los íconos de estado de la barra cuando algo frena el apagado, y su globo dice qué: caffeine, una app, logind o una ventana.
- morgan-greet usa la disposición de monitores de la cuenta, en Hyprland y en Umbriel.

### Red, polkit y configuración

- Un `config.toml` con un error ya no tumba morgan. Arranca con los valores de fábrica, un aviso dice archivo, línea y columna, y «Reintentar» lo vuelve a leer. Mientras tanto no se escribe nada a partir de él.
- Las claves de Wi-Fi (WPA, WEP y 802.1x) que pide NetworkManager salen en el diálogo de morgan.
- Si polkit o NetworkManager se reinician, morgan se vuelve a registrar.
- Una Wi-Fi guardada se comparte por QR deslizándola a la izquierda en el centro.
- Luz nocturna tiene tres modos (Apagada, Encendida, Automática), y la automática sigue la salida y la puesta del sol de la ciudad del clima o unas horas fijas. Arreglado: en Umbriel, apagarla dejaba la tarjeta en «Encendida».

### Otros arreglos

- La bandeja plegada ya no deja su raya asomando bajo la flecha.
- En el centro, el QR y copiar una notificación se hacen al soltar la fila pasado el umbral.

## 0.3.6 · 2026-11-28

### El dock, integrado a la barra

El menú del dock ofrece tres modos: independiente (el dock de abajo), integrado a la barra o sin dock. Integrado, cada barra muestra a la izquierda las apps con ventanas en su monitor, en el orden en que se abrieron, y la enfocada lleva una raya chica debajo. Con «Agrupar por workspace», cada app va junto al número de su workspace. Lo que no entra antes del reloj se junta en un «+N». Los clicks son los del dock. El izquierdo va a la siguiente ventana, el medio la cierra y el derecho abre el menú de la app. A la derecha, junto a la campana, van los íconos de estado y la bandeja con íconos en color, fija o detrás de una flecha que la abre al pasar el mouse.

En todos los modos, los íconos de estado se apartan de la campana con una raya en lugar del `‹`, y la flecha queda solo para la bandeja.

### Dock

- Las apps se ordenan arrastrándolas, cada tramo por su lado (las apps y la bandeja). El orden se guarda, y «Restaurar el orden del dock» (menú, Shell) vuelve al de siempre.
- Un 85 % del tamaño anterior: íconos de 38 px y una isla de 73 px de alto.
- Muestra las 12 apps más usadas (antes 6), y la cantidad se elige en el menú, en Shell, «Apps fijas del dock» (de 6 a 18). Si falta historial, un lugar libre lo ocupa la app que se abre.
- El uso cuenta lo que se abre con el lanzador, el dock o un atajo, no lo que abre otra app (una imagen desde el gestor de archivos, algo lanzado desde la terminal).
- Los programas auxiliares, como el selector de archivos del portal o los pedidos de contraseña, no aparecen ni cuentan uso.
- La bandeja se muestra entera aunque no haya lugar.

### Capturas sin hyprshot

`morgan-capturar` (grim, slurp y wayfreeze) reemplaza a hyprshot en Hyprland y en Umbriel, y la región se elige sobre la pantalla congelada. Ctrl+Print captura el monitor activo también en Hyprland. Si falta grim, slurp, jq o wl-clipboard, la tecla avisa qué instalar. `morgan setup` instala wayfreeze y ofrece desinstalar hyprshot y hyprpicker.

### Menú, centro y tema

- Vuelven las secciones Shell y Compositor; el desenfoque pasa a Apariencia, y Sistema suma Idioma y región (para morgan y las apps) y Fecha y hora.
- En Energía, todos los perfiles van en una lista con la casilla en el elegido, como las redes Wi-Fi.
- En el centro, cerrar un grupo de notificaciones lo hace salir como «limpiar», y lo que sale al cerrar el centro se cierra igual.
- En Umbriel, la barra de pestañas toma los colores del tema.

## 0.3.5 · 2026-11-25

### Fondo desde el primer momento

Si al iniciar la sesión no hay ningún daemon de awww corriendo, morgan lo lanza y pinta el último fondo, sin transición. Antes la pantalla quedaba sin fondo hasta el primer cambio o la próxima rotación. Si awww ya arranca por su cuenta (con una unidad de systemd propia, por ejemplo), morgan no lanza otro. La rotación sigue contando desde el último cambio de fondo.

### Temas

Al arrancar, morgan vuelve a renderizar el tema activo si lo había renderizado otra versión, así un cambio en las plantillas del paquete llega sin tener que cambiar de fondo o de tema. En Umbriel, las teclas del overview toman el color `primary` del tema en vez del azul propio de Umbriel.

## 0.3.4 · 2026-11-23

### El nivel de batería en el centro de control

En una notebook, el centro de control muestra la batería como un nivel más, en su propia caja: el nivel, si está cargando o llena y lo que falta para vaciarse o para llenarse. El glifo y el número se ponen en rojo cuando UPower la da por baja o crítica. Lee el dispositivo de resumen de UPower, así que en una PC de escritorio, o con solo la batería de un mouse o de un UPS, no aparece nada. Necesita `upower` corriendo.

Los niveles ahora van en tres cajas: audio (salida, aplicaciones y micrófono), brillo y batería. Cada una aparece solo si tiene algo que mostrar.

### Barra

Los íconos de estado (micrófono, pantalla compartida, grabación, TV) van aparte de la campana, después de un `‹`, a 11 px uno de otro. En el contador de la grabación, el tiempo queda siempre a la misma distancia de su glifo.

## 0.3.3 · 2026-11-23

### El inglés llega a todo, y el borde de Umbriel con la sombra de los paneles

Con el idioma en inglés, todo lo que morgan muestra sale en inglés, incluidos textos que antes quedaban en español.

En Umbriel, la sombra alrededor de la ventana con foco es la misma de los paneles de morgan: la negra es una línea fina con un difuminado suave, y el glow lleva los dos colores del tema corridos un píxel. Antes copiaba la de Hyprland y la negra pesaba el doble junto al borde.

En el centro, la barra de las cuotas usa el canal del slider, y el nombre de una cuota se achica al apretarlo, como el de un nivel.

### Las notificaciones se limpian solas

Una notificación nueva reemplaza a la anterior de la misma app cuando dice lo mismo con otro número, como «63 actualizaciones disponibles» y «6 actualizaciones disponibles», o «Batería al 20 %». No reemplaza nada si trae una vista previa (una captura), si es un mensaje, un correo o un archivo recibido, o si la app está en `[notifications] accumulate`.

El historial guarda como mucho 5 notificaciones por app (`per_app`). Lo que ya se vio al abrir el centro se va a las 24 horas (`seen_hours`), y lo que nunca se miró sigue durando `retention_days`. Las críticas se quedan hasta que se cierran, salvo las que piden reiniciar («Reboot recommended»), que se van solas después de reiniciar. Las apps de `close_on_focus` (por ejemplo `["kitty"]`, donde avisan los agentes de terminal) cierran su notificación al volver a la ventana que la mandó.

### La bandeja pasa al dock

Los íconos de la bandeja ahora están en el dock. El de una app que ya tiene lugar ahí (Steam, Vesktop) se junta a ese ícono, y su menú sale con el click derecho. Lo que está en el dock solo por la bandeja (OpenRGB, Cachy-Update) va al final, después de una raya. Una app que corre de fondo sin ventanas lleva un punto hueco. La raya que separaba las apps más usadas de las otras abiertas ya no está.

El click derecho en cualquier ícono del dock abre un menú con sus ventanas, «Ventana nueva», las acciones de la app (como «Ventana privada nueva» en Brave), «Cerrar todas» y las opciones de su bandeja. Sale al apretar el botón, y mientras está abierto el dock no se esconde. El click medio cierra la ventana si hay una sola. Si hay varias, abre la lista, y el click medio sobre una fila cierra esa. «Ventana nueva» pasó del click medio al menú.

En la barra, sin la flecha de la bandeja, los avisos de grabación, micrófono y pantalla compartida quedan junto a la campana. Con el dock apagado (`[dock] show = false`), la bandeja vuelve a la barra como antes. `[dock] tray_icons` cambia el ícono de algo de la bandeja en el dock, por su `Id` (por ejemplo `"Cachy-Update" = "octopi"`).

En Umbriel, si `UMBRIEL_SOCKET` apunta a un socket que ya no existe (lo deja así un Umbriel de prueba en el entorno de `systemctl --user`), morgan usa el de la sesión y lo corrige para los comandos `umbriel` que lanza. Antes la barra mostraba todos los workspaces apagados y el menú no podía hablar con Umbriel.

## 0.3.2 · 2026-11-22

### morgan-greet en Umbriel, y pantallas que ya no se apagan solas

morgan-greet ahora también corre sobre Umbriel, sin depender de Hyprland, y cada monitor arranca en su frecuencia más alta. `morgan-greet install` usa el compositor que esté instalado y, si están los dos, pregunta cuál. Para fijarlo sin que pregunte, `sudo morgan-greet install --compositor umbriel --apply`.

La pantalla de inicio anota lo que pasa al arrancar en `/var/lib/morgan-greet/pantalla.log`, que se vacía en cada arranque. Ahí queda, por ejemplo, si el teclado entró.

Si `morgan-lock` terminaba sin desbloquear (por un cierre inesperado, por ejemplo), la sesión seguía marcada como bloqueada y las pantallas se apagaban a los 30 segundos sin uso. Ahora morgan ve que el bloqueo ya no corre y saca la marca.

### Umbriel sin restos de Hyprland, y las apps en el modo del tema

En Umbriel, la página Atajos del menú, el modo Atajos del launcher y la grabación de una tecla nueva leen los atajos de Umbriel. Antes le preguntaban a Hyprland y quedaban vacíos. Las reglas por app de Escritorio se escriben para Umbriel, salvo «Sin animación», que Umbriel no tiene. El cursor elegido en Apariencia cambia en el momento, y Información del sistema muestra la versión de Umbriel.

Las apps siguen el modo del tema. morgan pone `color-scheme` de GNOME y `gtk-application-prefer-dark-theme` en oscuro con los temas oscuros y en claro con los claros, incluida la variante clara de Matugen. Los navegadores y las apps de Electron lo leen por `xdg-desktop-portal-gtk`, que `morgan setup` ahora ofrece. Se apaga con `disabled = ["color-scheme"]` en `themes.toml`.

Si el Bluetooth está bloqueado por software (rfkill), prenderlo desde el centro lo desbloquea. Si lo bloquea un interruptor del equipo, la tarjeta lo dice en vez de rebotar. `morgan-greet install` avisa si falta greetd o si el inicio de sesión lo maneja otro gestor, con el comando para cambiarlo.

### Atajos de ventanas, y menos primeros arranques rotos

`morgan setup` ahora ofrece los atajos de ventanas con los que se armó morgan: foco y movimiento de columnas, workspaces, monitores, layout scrolling, apps que ciclan y grabación de pantalla. Los escribe para Hyprland (`morgan-atajos.lua`) y para Umbriel (`morgan-atajos.toml`) desde una sola tabla, como archivos aparte que se pueden editar. Las teclas que ya usás no se tocan. `morgan setup --deshacer` los aparta como `.bak`. En Umbriel, las teclas que ciclan usan el script nuevo `umbriel-ciclar`, que necesita `jq`.

Los íconos son glifos de JetBrainsMono Nerd Font y sin ella salían como cuadros vacíos. `morgan-bin` y `morgan-git` ahora dependen de `ttf-jetbrains-mono-nerd`, `install.sh` avisa si falta y `morgan setup` la ofrece. El README también dice que el interruptor de Bluetooth necesita `bluez` y su servicio, que `morgan setup` instala y activa.

## 0.3.1 · 2026-11-20

### `morgan setup` prepara el equipo

`morgan setup` ya no solo avisa qué compite con morgan. Busca 21 programas (barras, servidores de notificaciones, idle, bloqueos, shells completos, agentes de polkit, fondos y luz nocturna), corriendo o configurados para arrancar, y ofrece pararlos. Deshabilita su unidad de systemd, comenta la línea de la config de Hyprland que los lanza (con una copia del archivo al lado) o los saca de las apps de inicio.

También ofrece instalar lo que falte de los programas recomendados, con pacman, y `papirus-folders` con yay o paru. Si hay Bluetooth o no hay perfiles de energía, los agrega a la lista. Cambiar quién maneja la red, el audio o la energía no lo hace solo: con iwd, PulseAudio o TLP, por ejemplo, escribe los pasos para pasar a NetworkManager, PipeWire o power-profiles-daemon.

Todo se muestra en una lista antes de hacerse. `morgan setup --seco` muestra lo que haría sin hacer nada, y `morgan setup --deshacer` devuelve lo que se paró y saca morgan del arranque.

## 0.3.0 · 2026-11-20

### Una pantalla para entrar: morgan-greet

morgan ahora tiene su propia pantalla de inicio de sesión. Es la del bloqueo, con el mismo
reloj, el mismo fondo y el mismo tema, pero para entrar: corre en
[greetd](https://sr.ht/~kennylevinsen/greetd/) y deja elegir el usuario y la sesión de a una
cosa, con la clave al final. Cada monitor arranca en su frecuencia más alta, y la clave abre
también el llavero de GNOME si está instalado.

Es **opcional** y no se instala sola. `sudo morgan-greet install` muestra qué va a cambiar sin
tocar nada; con `--apply` lo hace, respaldando antes la config de greetd y su PAM. Vale desde
el próximo arranque. Para volver atrás: `sudo morgan-greet restore --apply`, también desde un
login de texto (Ctrl+Alt+F2) si el greeter no arrancara. El tema y el fondo de cada cuenta se
copian a `/var/lib/morgan-greet` cada vez que cambian; nada más de la cuenta sale de ella.

### Más allá de Hyprland: Umbriel (experimental)

Lo que morgan le pedía a Hyprland pasa por una capa común con un driver por compositor. El
primero además de Hyprland es [Umbriel](https://github.com/noctalia-dev/umbriel): workspaces,
ventanas, el idle y las pantallas, la luz nocturna (ahora sin hyprsunset fuera de Hyprland),
las miniaturas, la pantalla compartida y los colores, bordes, sombras y animaciones del tema.
`morgan setup` le arma la config. En el menú de sistema, lo que es solo de Hyprland aparece
deshabilitado y dice por qué. Con un compositor que trae su propia vista de ventanas, la tecla
y la esquina abren esa.

Hyprland sigue siendo el compositor principal; en Umbriel, morgan anda pero todavía puede
tener huecos.

### Nuevo

- **Dock**: abajo, con las apps más usadas y las abiertas, un punto por ventana y un globo con
  los títulos al pasar el mouse. Puede ocultarse solo y nunca aparece sobre un juego.
- **Vista de ventanas desde la esquina**: llevar el mouse a la esquina superior izquierda la
  abre, con una animación que se despliega desde el medio. Se elige con un click. Se apaga en
  General › Preferencias.
- **Escucharme**: en la lista de micrófonos del centro de control, oír tu propio micrófono,
  con el nivel de la voz en el slider.
- **Bloqueo**: con varios monitores, el campo sigue al puntero y los demás muestran solo el
  fondo. El campo ya no tiene letras: un intento fallido se ve en la sacudida, el rojo y una
  muesca por intento.
- **Menús**: el de la bandeja y los globos de la barra y el dock comparten un mismo aspecto,
  se ajustan a su contenido y tienen el blur de la barra.

### Arreglado

- Un monitor que se reconecta con las pantallas apagadas por el idle se vuelve a apagar.
- Elegir una ventana desde la vista de ventanas (o con Mod+Tab) lleva a esa ventana, no solo a
  su workspace.
- Miniaturas grises y sin ícono en la vista de ventanas (un error de vello que afectaba a toda
  superficie).
- El dock ya no mueve el puntero al saltar a una ventana.

## 0.2.0 · 2026-10-25

### Adiós a GTK4

morgan ya no usa GTK4 ni gtk4-layer-shell. Entre el 22 y el 24 de octubre, de a una
superficie, todo pasó a un motor propio: [vello](https://github.com/linebender/vello) sobre
wgpu para dibujar, [parley](https://github.com/linebender/parley) para el texto y
smithay-client-toolkit para Wayland. El orden fue la pantalla de bloqueo, el OSD, la barra con
el calendario, el centro de control con el menú de la bandeja, las notificaciones, el
launcher, el menú de sistema, la calculadora, el selector de fondos, la vista de ventanas y,
al final, el arranque mismo, que ahora corre sobre el bucle de glib.

Por qué: GTK dibuja en el mismo hilo que hace el trabajo, así que cualquier cosa lenta (leer
una config, hablar por D-Bus) congelaba la animación. Ahora cada grupo de superficies tiene su
hilo y su conexión de Wayland, y dibuja sin esperar al resto de morgan. Con el hilo principal
trabado a propósito durante un segundo y medio, el centro de control sigue animando sin perder
un cuadro. La pantalla de bloqueo, medida contra su versión con GTK, bloquea más rápido (70 ms
en vez de unos 100), usa alrededor de un 40 % menos de memoria y sigue animando mientras el
resto trabaja, en vez de congelarse.

De paso se reemplazó: los íconos se buscan según la especificación de freedesktop (los SVG con
resvg), la carpeta de fondos se elige con el portal del escritorio, el mismo selector de
archivos que usa cualquier app, y el tema ya no carga una hoja CSS.

Qué significa para quien lo usa:

- **Ya no hacen falta gtk4 ni gtk4-layer-shell.** Si nada más los usa, se pueden desinstalar.
- **morgan necesita una GPU con un driver de Vulkan que funcione** (Mesa o NVIDIA).
- Cada cambio redibuja solo la capa que lo muestra: un reloj que avanza no repinta el panel
  entero.

### Nuevo

- **Pedidos de clave (polkit)**: morgan pide la clave de administrador él mismo, en una caja
  como la del launcher, y reemplaza a hyprpolkitagent. Cancelar no cuenta como un intento
  fallido.
- **Centro de control**: conectarse a Wi-Fi nuevas, con la clave escrita ahí mismo (una mala
  tiembla y se pone roja); olvidar una red guardada deslizándola a la derecha y copiar su
  clave deslizándola a la izquierda; emparejar dispositivos Bluetooth, con la confirmación del
  código en el lugar.
- **Menú de sistema**: monitores (resolución, frecuencia, escala, rotación, posición, encendido,
  un nombre propio, ubicados arrastrándolos); fecha y hora; atajos propios y reglas por app;
  modos propios (submaps de Hyprland); el modo juego como sección de Notificaciones.
- **Launcher**: los emoji de Unicode y CLDR incluidos, con nombres en castellano, en una
  carpeta por grupo. Ya no hace falta rofimoji.
- **Sonidos**: los temas se leen como dice la especificación (`Directories`, `Inherits`,
  alias), y Escuchar dice en cada sonido si el tema trae uno propio o usa el de fábrica.
- **Aspecto**: el brillo tenue del calendario en todos los paneles, toasts, OSD, bloqueo y
  ventanas; los workspaces se funden con un leve viaje vertical.
- **`morgan setup`** avisa también por Quickshell, AGS, eww, swayidle, swaylock y Noctalia v5.

### Arreglado

- El `replaces_id` de una notificación solo reemplaza una de la misma app.
- Los tiempos del idle cuentan solo el teclado y el mouse, y solo eso prende las pantallas.
- El selector de fondos devuelve la memoria al cerrarse (antes se quedaba con cientos de MB de
  miniaturas).
- Olvidar una red ya no deja un hueco en la lista.
- La pantalla de bloqueo aparece fundiéndose con el escritorio, y un `morgan-lock` relanzado
  retoma el bloqueo que dejó.

### Quitado

- Las notas por app.

## 0.1.1 y anteriores

Ver los [releases](https://github.com/ImJustDoingMyPart/morgan/releases).
