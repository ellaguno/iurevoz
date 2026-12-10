# Changelog

Versiones de IureVoz. El flujo `.github/workflows/release.yml` toma las notas de la
sección `## vX.Y.Z` al subir la etiqueta.

## v0.8.1 — 2026-12-10

### Corregido
- **Arranque con la sesión que dejaba de funcionar** (Linux): la entrada de autoarranque guarda
  la ruta del ejecutable que la creó; si ese ejecutable ya no existía (por ejemplo, una
  compilación de desarrollo borrada), IureVoz no arrancaba al iniciar el equipo aunque el
  ajuste siguiera marcado. Ahora, al abrir, la entrada se reapunta al ejecutable actual.
- **Registro en Claude Code con ruta vieja**: si el ejecutable registrado como servidor MCP ya
  no existe, Ajustes lo muestra como no registrado y «Registrar en Claude Code» reemplaza el
  registro anterior en vez de fallar porque ya existía.

## v0.8.0 — 2026-12-09

### Agregado
- **Leer correos de IureDesk en voz alta**: «léeme el último correo de Ana» lo lee completo
  (de quién, cuándo, asunto y texto), sin lo citado de correos anteriores, la firma ni el
  relleno invisible de los boletines. Solo el último mensaje del hilo, salvo que se pida la
  conversación. Busca y lee en una sola llamada; «¿de qué trata?» lo sigue resumiendo.
- **Leer el escrito de IureEditor**: «léeme mi escrito» o «lo que tengo en IureEditor» toma
  el último escrito que se abrió o guardó (o el activo al cerrar el editor), con sus cambios
  sin guardar, que salen de los borradores del editor. Los escritos recientes de IureEditor
  también entran en la búsqueda de archivos.

### Cambiado
- El Markdown se lee sin marcas de título, énfasis, enlaces, citas ni tablas; antes una
  palabra en negritas se descartaba como si fuera código.
- La duración se anuncia como «un minuto» o «unos 7 minutos».

## v0.7.0 — 2026-12-04

### Agregado
- **Leer archivos en voz alta**: «léeme el contrato de Zepeda» busca el archivo en IureDav,
  Documentos, Descargas y Escritorio, también por cómo suena el nombre («Cepeda» encuentra
  «Zepeda»); si hay varios pregunta cuál. «Léeme el que copié» toma el archivo copiado en el
  explorador (Linux). Anuncia páginas y duración antes de empezar.
- PDF sin IureOCR (con pdf-extract), Word `.docx` y `.odt`, además de texto plano. En PDF se
  puede pedir un rango de páginas.
- **Pausar y retomar**: «cállate» (o «pausa») detiene la lectura en la oración en curso y
  «sigue leyendo» o «continúa» la retoma desde ahí, sin pasar por el modelo.

### Cambiado
- La lectura de archivos ya no se corta a los 6000 caracteres (hasta ~300 páginas) y une las
  líneas cortadas y las palabras partidas con guion de los PDF para leer de corrido.
- La lectura empieza después de la respuesta del asistente; antes, «Listo, te lo leo» se oía
  al terminar el documento. Vale también para leer la selección y las páginas web.

## v0.6.0 — 2026-11-30

### Agregado
- **Panel «Apps»** (pie de la ventana): la versión de IureVoz con enlaces a sus novedades y
  al código, y las demás apps de Iurefficient (IureDesk, IureEditor, IureTranscribe,
  IureOCR, IureDav, IureProject) con lo que IureVoz hace con cada una: «Abrir» si está
  instalada o «Instalar» con iureapps (o su descarga, si no está). La versión también se
  ve siempre en la esquina del pie.
- `IUREVOZ_CAPTURA=<archivo.png>` guarda una captura de la ventana y la cierra
  (`IUREVOZ_PANEL=apps|ajustes` abre ese panel antes), para revisar la interfaz.

### Cambiado
- **Íconos monocromos dibujados con trazos**: el botón de dictar lleva un micrófono con
  renglones en vez del punto de grabar, y «siempre escuchando» unas ondas en vez de la
  oreja, que en Linux salía a color. Se ven igual en todos los sistemas.

## v0.5.1 — 2026-11-30

### Corregido
- **Contactos mal oídos**: si el reconocedor cambia letras de un nombre («Juan Ramón
  Cepeda» por «Zepeda»), la búsqueda de contactos de IureDesk prueba cada palabra y sus
  variantes que suenan igual (c/z/s, v/b, h muda, ll/y) y se queda con los contactos cuyo
  nombre suena como lo dicho. Al dictar un correo se usa la primera ficha que tenga correo.

## v0.5.0 — 2026-11-26

### Agregado
- **IureDesk por voz**: las instrucciones sobre correo, contactos y notas van a un
  sub-agente con las herramientas del servidor MCP de IureDesk (`iuredesk --mcp`):
  «¿tengo correos de Pérez?», «resume el último correo de Ana», «¿cuál es el teléfono de
  Juan Ramón?», «crea una nota con…», «agenda en IureDesk…». «Dicta un correo para Ana
  López» busca su correo en los contactos, pide el texto por voz (termina tras 3 s de
  silencio, con la puntuación dictada) y abre el redactor de IureDesk con todo listo para
  revisarlo y enviarlo. Nada se envía nunca. Los borradores, eventos y notas se confirman
  antes, con un resumen armado en código. IureDesk se busca en el PATH y donde lo dejan
  sus paquetes (incluida la AppImage de iureapps); `IUREVOZ_IUREDESK` fuerza la ruta.
- **Paquete MSIX para Microsoft Store** (Windows): el flujo de Actions lo arma, lo
  instala firmado con un certificado de prueba y lo prueba (alias `iurevoz`, inicio con
  Windows, ventana). Sale como artefactos `msix-store` (sin firmar, para Partner Center) y
  `msix-prueba`; no va en la release. Trae `llama-server` incluido y, empaquetada, nunca
  descarga ejecutables (los modelos sí). Desde la Store, *Ajustes → Inicio* usa la
  StartupTask del paquete.
- Subcomandos `iurevoz --version` (dice también qué `llama-server` usa) e
  `iurevoz inicio [si|no]`.
- `PRIVACY.md` en español e inglés.

## v0.4.0 — 2026-11-13

### Agregado
- **Versión para macOS** (alfa), universal para Apple Silicon e Intel, macOS 11 o
  posterior. Teclea con eventos de Quartz (pide el permiso de Accesibilidad una vez),
  registra los atajos ⌃⌥Espacio, ⌃⌥C y ⌃⌥L, pone su ícono en la barra de menús, guarda
  las credenciales de la suite en el Llavero, abre las apps por su nombre en español y
  descarga el `llama-server` de Mac, que usa la GPU con Metal. Cerrar la ventana esconde
  la app y IureVoz sigue escuchando. En el modo comando, Ctrl se pulsa como ⌘.
- **Instaladores de macOS:** `IureVoz-<versión>-macos-universal.dmg` (se arrastra a
  Aplicaciones) y `-macos-universal.app.tar.gz`, el que usa **iureapps** para
  instalarla, abrirla y desinstalarla en la Mac.

## v0.3.0 — 2026-11-03

### Agregado
- **Versión para Windows** (alfa). Teclea con `SendInput`, registra los atajos
  Ctrl+Alt+Espacio, Ctrl+Alt+C y Ctrl+Alt+L, pone su ícono junto al reloj, guarda las
  credenciales de la suite en el Administrador de credenciales y descarga el
  `llama-server` de Windows con Vulkan. Con el ícono junto al reloj, cerrar la ventana
  la esconde y IureVoz sigue escuchando.
- **Instaladores nuevos:** `.rpm` para Fedora y openSUSE, y en Windows un `.exe` que
  instala para el usuario y un `.msi` para todo el equipo (políticas, Intune), además
  del `.zip`. La versión publica un `SHA256SUMS`.
- **Ícono propio**, el que le dibuja iureapps, en la ventana, el menú, las
  notificaciones, los paquetes y el `.exe`.
- Se instala y actualiza desde **iureapps** en Linux y en Windows.
- La voz lee de las rutas de Windows solo el nombre final, como con las de Linux.

### Cambiado
- **Código abierto** con licencia Apache-2.0.
- Los paquetes se llaman `IureVoz-<versión>-linux-x64.deb`, `-linux-x64.rpm`,
  `-windows-x64.exe`, etc.

## v0.2.2 — 2026-10-23

### Corregido
- **Al iniciar la sesión ya no se abre la ventana ni falta el ícono.** Si la extensión
  de indicadores llegaba después que IureVoz, el ícono no se ponía, la ventana se abría
  sola y al cerrarla volvía a abrirse. Ahora el ícono aparece en cuanto la barra está
  lista; solo si no aparece en 30 s se abre la ventana, una vez, y cerrarla sin ícono
  sale de IureVoz.

### Cambiado
- **Enrutamiento con el modelo.** Antes de actuar, una consulta corta con el catálogo
  de lo que IureVoz sabe hacer decide a quién le toca: Iurefficient, las apps de
  escritorio, Claude (sistema), el escritorio o la charla. Las palabras clave quedan de
  respaldo. «Transcribe la siguiente junta» ya va a IureTranscribe (graba y transcribe
  al detener) y no a la agenda de Iurefficient.
- «¿Qué puedes hacer?» responde con el catálogo.

## v0.2.1 — 2026-10-22

### Cambiado
- **La ventana solo se ve cuando se pide**, como en IureDav: cerrarla la quita y
  IureVoz sigue con su ícono; «Mostrar IureVoz» o abrirlo otra vez desde el menú la
  vuelve a crear con todo lo dictado. Al iniciar la sesión arranca solo con el ícono.
- Ajustes se desplaza con scroll cuando no cabe en la ventana.

## v0.2.0 — 2026-10-21

### Añadido
- **Ícono en la barra superior** con el estado: gris inactivo, verde esperando «oye
  compu», rojo dictando y azul escuchando una instrucción. Su menú muestra la ventana,
  empieza o detiene el dictado, enciende o apaga «oye compu» y sale.
- **Abrir al iniciar la sesión** (*Ajustes → Inicio*), minimizado y con su ícono.

### Cambiado
- Con el ícono en la barra, cerrar la ventana la minimiza: IureVoz sigue escuchando.
  «Salir» del menú del ícono lo termina.

## v0.1.0 — 2026-10-21

Primera versión publicada, para Linux con GNOME en Wayland (paquete .deb).

### Dictado
- Reconocimiento local con Nemotron (o Moonshine sin GPU) vía sherpa-onnx; teclea en
  cualquier ventana por el portal RemoteDesktop, con acentos en cualquier distribución.
- Puntuación dictada («coma», «punto y aparte»…), viñetas y listas numeradas, Markdown
  opcional y corrección con un LLM.
- Edición por voz: «borra la palabra», «borra la línea», «deshaz».
- En IureEditor 1.13.0+ el dictado entra directo al documento aunque la ventana esté detrás.

### Órdenes
- «Oye compu» siempre escuchando; «silencio» o «cállate» callan la voz mientras habla.
- Agente con herramientas básicas del escritorio y LLM local (llama-server) u OpenRouter.
- Tareas de sistema (scripts, comandos, instalar, mover archivos) a Claude Code, con permiso.
- Voz local (Piper, Kokoro, Supertonic).

### Suite Iurefficient
- Proyectos, tareas, vencimientos, documentos, CRM (oportunidades y prospectos) y «¿qué
  tengo hoy?» de la instancia; registrar horas, crear tareas y eventos con confirmación.
- IureDav, IureOCR, IureTranscribe e IureEditor desde la voz.
- `iurevoz --mcp`: Claude Code puede hablar, preguntar y tomar dictado a través de IureVoz.
