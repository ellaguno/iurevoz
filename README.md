# iurevoz

Dictado y control del escritorio por voz para Linux, Windows y macOS, local y solo CPU. Nuevo miembro del suite Iurefficient (todavía en exploración).

## Windows y macOS (en pruebas)

La misma app compila para Windows 10/11 x64 y para macOS 11 o posterior (app universal: Apple Silicon e Intel). Los instaladores salen del flujo de GitHub Actions junto con el `.deb`: en Windows un `.exe` por usuario, un `.msi` para todo el equipo y un `.zip` portátil; en macOS un `.dmg` (se arrastra a Aplicaciones) y un `.app.tar.gz`, el que instala **iureapps**. *Actions → Release → Run workflow* los compila de cualquier rama sin publicar nada. Lo que cambia respecto a Linux:

| | Linux (GNOME) | Windows | macOS |
|---|---|---|---|
| Teclear en la ventana activa | portal RemoteDesktop (pide permiso una vez) | `SendInput` con caracteres Unicode: acentos y «ñ» sin teclas muertas, sin permiso | `CGEventPost` con caracteres Unicode; pide el permiso de **Accesibilidad** una vez |
| Atajos globales | atajos de GNOME o portal GlobalShortcuts | `RegisterHotKey` al arrancar: Ctrl+Alt+Espacio, Ctrl+Alt+C, Ctrl+Alt+L | atajos de Carbon al arrancar: ⌃⌥Espacio, ⌃⌥C, ⌃⌥L |
| Combinaciones del modo comando | tal cual | tal cual | Ctrl se pulsa como ⌘ (Ctrl+T es ⌘T), Alt como ⌥ y Super como ⌃ |
| Ícono | extensión AppIndicator | área de notificación, junto al reloj | barra de menús |
| Cerrar la ventana | la destruye; el ícono la vuelve a crear | la esconde | esconde la app (como ⌘H); el Dock o el ícono la traen |
| Inicio con la sesión | `~/.config/autostart` | `HKCU\…\CurrentVersion\Run` (desde la Store, la StartupTask del paquete) | LaunchAgent en `~/Library/LaunchAgents` |
| Leer la selección | selección primaria (`wl-paste`) | Ctrl+C y se devuelve el portapapeles como estaba | ⌘C y se devuelve el portapapeles (`pbpaste`/`pbcopy`) |
| Abrir apps | archivos `.desktop` | accesos del menú Inicio y las apps del sistema (Calculadora, Configuración…) | paquetes `.app` de Aplicaciones, con su nombre en español (Calculadora, Notas…) |
| Volumen | `wpctl` | Core Audio del dispositivo predeterminado | AppleScript (`osascript`) |
| Avisos | `notify-send` | Centro de notificaciones | AppleScript (`display notification`) |
| Llavero de la suite | Secret Service (`secret-tool`) | Administrador de credenciales (`keyring`) | Llavero de macOS (`keyring`) |
| LLM local | `llama-server` con Vulkan | `llama-server` con Vulkan | `llama-server` con Metal |
| Auxiliares (`llama-server`, MCP) | mueren con la app por `PR_SET_PDEATHSIG` | Job Object que los termina al cerrar la app | un vigilante (`sh`) los mata cuando la app termina |
| Socket de control | `$XDG_RUNTIME_DIR/iurevoz.sock` | socket Unix de Windows en `%TEMP%` | `~/Library/Caches/iurevoz.sock` |
| Datos y registro | `~/.local/share/iurevoz`, `~/.local/state/iurevoz` | ajustes en `%APPDATA%\iurevoz`; modelos y registro en `%LOCALAPPDATA%\iurevoz` | `~/Library/Application Support/iurevoz` |

Pendiente en Windows y macOS: el dictado directo a IureEditor por `iureditor://insert` (no hay paquete del que leer su versión; `IUREVOZ_EDITOR_INSERTA=1` lo fuerza) y probarlo en equipos reales.

Desde Linux, `cargo check --target x86_64-pc-windows-msvc` (o `aarch64-apple-darwin`) revisa que compile. Algunas dependencias compilan C (`ring`), así que hace falta un compilador para ese sistema; para solo revisar basta uno falso que cree los archivos vacíos (`CC_aarch64_apple_darwin=… AR_aarch64_apple_darwin=…`). Para enlazar hace falta el MSVC de Windows, una Mac o el flujo de Actions.

### Firma en macOS

Con los secrets de Apple en el repositorio (los mismos que usa iureapps; se cargan con su `scripts/apple-secrets.sh` y `REPO=ellaguno/iurevoz`), el flujo firma la app con Developer ID y «hardened runtime» (el micrófono va en `packaging/macos/iurevoz.entitlements`), notariza el `.dmg` y engrapa el ticket en el `.dmg` y en la app. Sin los secrets la firma es «ad hoc»: abre con clic derecho → Abrir (iureapps le quita la cuarentena), pero macOS vuelve a pedir los permisos de micrófono y Accesibilidad en cada versión.

### Microsoft Store (MSIX)

El job de Windows de `release.yml` genera dos artefactos (no van a la release):

- `msix-store`: `IureVoz-<ver>-windows-x64.msix`, sin firmar, para subir a Partner Center (la
  Store lo firma).
- `msix-prueba`: el mismo paquete firmado con un certificado de prueba y su `.cer`. Para
  instalarlo a mano: importar el `.cer` en *Equipo local → Personas de confianza* y abrir el
  `.msix`.

Lleva lo mismo que instala el `.exe` de Inno Setup (`iurevoz.exe`, `README.md`, `LICENSE.md`)
y, en `llama\`, el `llama-server.exe` de llama.cpp con sus DLL y licencias: la misma versión
que la app descarga en las demás instalaciones (`VERSION` en `src/llm_local.rs` y
`LLAMA_VERSION` en `release.yml`, que hay que cambiar juntas; el flujo verifica el SHA256 del
`.zip` de llama.cpp y falla si no coinciden). Antes de subirlo, el flujo instala la copia de
prueba y, dentro del paquete, comprueba `iurevoz --version` (que además dice si ve el
llama-server del paquete), `iurevoz llama-server --version` (lo lanza desde la carpeta
instalada como lo hace la app; desde fuera del paquete Windows no deja ejecutarlo), que
la StartupTask empiece apagada y se encienda y apague con `iurevoz inicio si|no`, y que la
ventana abra; luego la desinstala.

La identidad del paquete sale de Partner Center (*Identidad del producto*) y va en tres
variables del repo (*Settings → Secrets and variables → Actions → Variables*):
`MSIX_IDENTITY_NAME` (`Package/Identity/Name`), `MSIX_PUBLISHER` (`Package/Identity/Publisher`,
`CN=…`) y `MSIX_PUBLISHER_DISPLAY_NAME` (`Package/Properties/PublisherDisplayName`). Sin ellas
el paquete lleva una identidad de prueba que Partner Center rechaza. El `DisplayName` del
manifiesto (`packaging/msix/AppxManifest.xml`) es «IureVoz», el nombre reservado.

Diferencias con la versión del instalador:

- **Capacidades:** `runFullTrust` (app de escritorio Win32: teclea con `SendInput` en otras
  ventanas, registra atajos globales con `RegisterHotKey` y lanza `llama-server`, Claude Code y
  las demás apps de la suite), `microphone` e `internetClient`. Sin `unvirtualizedResources`:
  lo que escribe en `%APPDATA%\iurevoz` y `%LOCALAPPDATA%\iurevoz` (ajustes, modelos, registro)
  queda dentro del paquete y se borra al desinstalar.
- **Inicio con la sesión:** en un paquete la clave Run no sirve. El manifiesto declara la
  StartupTask `IureVozInicio`, apagada por omisión; *Ajustes → Inicio* (o `iurevoz inicio si`)
  la enciende con `Windows.ApplicationModel.StartupTask` y Windows la muestra en
  *Configuración → Aplicaciones → Inicio*. Abierta así, arranca sin ventana, como con
  `--autoarranque`.
- **Línea de comandos:** el alias `iurevoz` (en `%LOCALAPPDATA%\Microsoft\WindowsApps`) da los
  subcomandos y es la ruta que se registra en Claude Code como servidor MCP, porque la carpeta
  del paquete cambia con cada versión.
- **Actualizaciones:** las hace la Store. IureVoz no se actualiza solo en ninguna versión.
  Empaquetada nunca descarga ejecutables: usa el `llama-server` del paquete y sólo descarga
  modelos de voz y de lenguaje (datos), que la política de la Store permite.
- **Avisos:** usan la identidad del paquete en lugar del acceso directo del instalador.

La versión del paquete es la de `Cargo.toml` con el primer número más 1 y un `.0` al final
(`0.4.0` → `1.4.0.0`), porque la Store no acepta un primer número 0 y exige el cuarto en 0;
es el mismo esquema que iureapps e IureProject. Cada envío necesita una versión mayor que la
anterior.

La política de privacidad de la ficha de la Store es [`PRIVACY.md`](PRIVACY.md).

## Uso

```bash
cargo build --release
target/release/iurevoz                 # abre la ventana (la primera vez ofrece bajar los modelos)
target/release/iurevoz alternar        # empieza/detiene el dictado en la ventana abierta
target/release/iurevoz transcribir a.wav [--corregir]   # prueba sin interfaz
target/release/iurevoz comando "abre la calculadora" [--mudo]   # modo comando sin interfaz
target/release/iurevoz decir "hola" --voz piper-claude  # voz local
```

- **Dictar**: botón, F9 con la ventana enfocada, o atajo global. El portal GlobalShortcuts de GNOME 50 en Ubuntu no responde, así que *Ajustes → Instalar atajos de GNOME* (o `iurevoz instalar-atajos`) crea atajos personalizados que ejecutan `iurevoz alternar|comando|leer`: Ctrl+Alt+Espacio, Ctrl+Alt+C y Ctrl+Alt+L.
- **Texto en la ventana activa**: se teclea vía el portal RemoteDesktop de GNOME. La primera vez GNOME pide permiso y se recuerda. En *Ajustes → Probar escritura* se verifica que lleguen acentos, «ñ», «¿?» y comillas.
- **Puntuación dictada**: «coma», «punto», «punto y coma», «dos puntos», «punto y aparte», «dos puntos y aparte», «nueva línea» (o «nuevo/otro renglón», «cambio de renglón», «salto de línea»), «nuevo párrafo», «abre/cierra interrogación», «abre/cierra exclamación», «abre/cierra paréntesis», «abre/cierra comillas», «puntos suspensivos», «viñeta» (salto de línea + «- », que Docs y Word convierten en lista), «viñeta numerada» (salto + «1. », «2. »…; el contador vuelve a 1 en cada párrafo). También se aceptan variantes que el ASR produce, como «punto y seguida» o «punto ya parte». «Punto» y «coma» después de un artículo, preposición u ordinal («el punto de vista», «en coma», «segundo punto») se dejan como palabra.
- **LLM local integrado** (servicio «Local», por omisión): la app descarga una sola vez el `llama-server` oficial de llama.cpp con Vulkan (35 MB) y un modelo GGUF de Hugging Face (Gemma 4 E2B 3.1 GB, Qwen 3.5 4B 2.7 GB o Qwen 3.5 2B 1.3 GB), lo arranca al primer uso en la GPU dedicada (evita la integrada; sin GPU dedicada, CPU) y le habla por la API OpenAI-compatible. Tras 10 min sin uso el servidor duerme el modelo y libera RAM/VRAM; muere junto con la app. No hace falta Ollama, que queda como alternativa junto a OpenRouter. En una Quadro P1000: Gemma 4 E2B genera 30 tokens/s (2–3 s por instrucción) pero razona menos; Qwen 3.5 4B genera 14.6 tokens/s (5–8 s) y sigue bien el contexto («el diez por ciento de eso»). Por omisión: Qwen 3.5 4B para el modo comando y Gemma 4 E2B para corregir frases. `iurevoz preparar-llm [modelo]` descarga y prueba desde la terminal.
- **Corrección con LLM** (Ajustes, apagada por omisión): local integrado, Ollama, OpenRouter u otro servidor OpenAI-compatible. La API key se toma de `OPENROUTER_API_KEY` o se guarda en `~/.config/iurevoz/config.toml` (permisos 600).
- **Modo comando** (lista cerrada de herramientas, sin shell): botón «Comando», atajo global (se sugiere Ctrl+Alt+C), `iurevoz comando`, o empezar la frase con el prefijo hablado («computadora, abre la calculadora»; decir solo «computadora» deja escuchando la siguiente frase). Un LLM (Gemma 4 E2B local por omisión) elige entre: abrir aplicación, abrir URL, buscar en la web, abrir carpeta de la carpeta personal, calcular, atajos de teclado en la ventana activa, escribir texto, volumen, fecha y hora, leer la selección y leer una página web. Responde en voz alta. Una instrucción puede llevar pausas: termina tras ~1 s de silencio después de la última frase, y lo que quede al cerrar el micrófono nunca se teclea. El agente recuerda los últimos 6 turnos (se olvida tras 3 min sin actividad), y si responde con una pregunta se queda escuchando la respuesta.
- **Claude Code (etapa 2)**: «computadora, Claude, revisa mis descargas…» (o «Claude, …» en modo comando) pasa la tarea a `claude -p` con la cuenta del usuario; el modelo local también puede delegar con la herramienta `pedir_a_claude`, previa confirmación. Claude puede leer y buscar sin preguntar; **cada acción que modifica algo** (comandos, escribir o editar archivos) pasa por `iurevoz mcp-permisos` (servidor MCP de `--permission-prompt-tool`), que la pregunta en voz (solo la descripción, sin el comando) y en la ventana (con el comando completo): se responde hablando —«sí», «permite», «permitir», «adelante», «dale», «claro», «hazlo», «ok» / «no», «cancela», «alto», «espera»— o con los botones. Sin respuesta en 100 s se niega. Mientras Claude trabaja, la ventana muestra la tarea con un indicador, el tiempo transcurrido y su última acción, y un botón «Detener» que termina a Claude y todo lo que haya lanzado (corre en su propio grupo de procesos). Desde fuera solo se puede negar (`iurevoz rechazar`).
- **OpenRouter para comandos**: en Ajustes → Modo comando. Probados DeepSeek v4.1 Flash y Gemini 3.1 Flash Lite: 1–3 s por instrucción.
- **Siempre escuchando** (botón 👂 o Ajustes): di la palabra clave («oye compu» por omisión, configurable) y luego la instrucción, de corrido o tras el pitido. Un VAD Silero siempre activo (~0.5 % de un núcleo) deja pasar solo los tramos con voz; ahí actúa el **detector dedicado** de la palabra (red convolucional pequeña sobre log-mel, evaluada cada 100 ms solo mientras hay voz). Sin detector entrenado se verifica cada frase con Moonshine, que cuesta bastante más CPU. Si tras despertar no llega instrucción en 8 s, vuelve a esperar.
- **Entrenar el detector** (*Ajustes → Entrenar detector* o `iurevoz entrenar-palabra "oye compu"`), todo local y en unos minutos: positivos sintetizados con las voces locales (Piper de México, España y Argentina, Supertonic, Kokoro) a varias velocidades y entonaciones, aumentados con el ruido de tu cuarto, volumen, eco y tono; negativos con frases parecidas, cada palabra suelta, la palabra cortada a la mitad, frases comunes y tus propias grabaciones de `depuracion/`. El umbral se calibra con voces y grabaciones que no se usaron para entrenar. Al cambiar la palabra clave hay que volver a entrenar.
- **Apps de la suite** (fase F6a del [plan](docs/plan-iurefficient.md)): las instrucciones sobre archivos, expedientes, PDF, grabaciones o el editor van directo a un sub-agente con herramientas de IureDav (listar y buscar en la unidad con un índice de nombres que se renueva cada 20 min, abrir, leer y resumir), IureOCR por MCP (OCR, texto, páginas; editar páginas pide confirmación y crea una copia), IureTranscribe (grabar y detener en su ventana con `iuretranscribe://record/start|stop`, que requiere la versión con esos enlaces; transcribir y leer por MCP) e IureEditor (abrir o crear documentos). Mientras se graba una junta, «siempre escuchando» se pausa. **Leer archivos en voz alta**: «léeme el contrato de Zepeda» busca en IureDav, Documentos, Descargas y Escritorio (también por cómo suena el nombre: «Cepeda» encuentra «Zepeda»; si hay varios pregunta cuál) o toma el archivo copiado con Ctrl+C en el explorador (Linux). Lee PDF (con IureOCR, o con pdf-extract si no está instalada; admite rango de páginas), Word .docx, .odt y texto; anuncia páginas y duración, y une las líneas cortadas del PDF para leer de corrido. «Léeme mi escrito» o «lo que tengo en IureEditor» lee el último escrito que se abrió o guardó en IureEditor (o el que quedó activo al cerrarlo), con sus cambios sin guardar (los toma de los borradores del editor); el Markdown se lee sin sus marcas. «Cállate» o «pausa» detiene la lectura y «sigue leyendo» la retoma desde la oración en que iba. **Dictado Markdown** (Ajustes): «título uno», «abre/cierra negritas», «abre/cierra cursivas», «bloque de cita», «casilla», «línea horizontal», que IureEditor convierte en formato. Buscar en internet o leer páginas solo ocurre si la instrucción lo pide explícitamente.
- **Instancia de Iurefficient** (fases F0–F1): IureVoz usa la cuenta activa de la suite (`~/.config/iurefficient/cuenta-activa.json`) y el llavero compartido. En *Ajustes → Iurefficient* se conecta: con la sesión de otra app de la suite, o entrando con contraseña (y código de dos pasos) si venció; la contraseña no se guarda. Crea un token MCP de solo lectura «IureVoz» (un año, revocable en Iurefficient). Las preguntas sobre proyectos, tareas, vencimientos o expedientes van a un sub-agente con las herramientas que el servidor MCP de la instancia anuncia (`tools/list`), así que las nuevas aparecen solas. `iurevoz conectar-iurefficient` hace lo mismo desde la terminal con la sesión guardada.
- **CRM de Iurefficient**: «¿cuáles son las oportunidades abiertas?», «busca el prospecto de Pérez» van al sub-agente de Iurefficient, que consulta el plugin iur-crm por REST (`consultar_crm`: oportunidades abiertas con etapa, monto, probabilidad y cierre esperado, o prospectos). Los nombres de la suite mal oídos («Euroficient», «Yureditor», «iuredab») se corrigen antes de enrutar.
- **Tu día y avisos** (F5): «¿qué tengo hoy?», «mi día» o «resumen del día» responden sin pasar por el LLM (consultas fijas al MCP y una frase hecha en código; menos de un segundo). El resumen trae citas de la agenda, tareas que vencen hoy, atrasadas y notificaciones sin leer. En *Ajustes → Iurefficient* se puede pedir al abrir IureVoz. Los avisos sondean la instancia cada 15 min (configurable). Avisan una sola vez cada tarea que vence hoy o se venció y cada notificación nueva, con notificación de escritorio y, si se pide, en voz alta; no hablan encima de un dictado. La primera vez no anuncian lo acumulado. Necesitan las herramientas `mis_tareas`, `agenda` y `notificaciones` del servidor; con una instancia anterior el resumen usa los vencimientos de todos los proyectos visibles y lo dice. `iurevoz mi-dia` lo imprime en la terminal.
- **Escribir en Iurefficient** (F4), siempre con permiso: «registra hora y media en Juárez por revisión de pruebas», «crea una tarea para mañana a las 10: llamar a Pérez», «agéndame una reunión el jueves a las 5 con Pérez», «marca mis notificaciones como leídas». El resumen que se confirma (por voz o en la tarjeta) se arma en código con lo que de verdad se va a mandar: el proyecto ya resuelto, la fecha en palabras («mañana», «el jueves 22») y la hora. El proyecto se busca con el MCP, así que solo se puede escribir en los que ves; sin nombre, se usa el último del que se habló. Escribe con la sesión REST de la suite (el token MCP es de solo lectura); si venció, hay que entrar de nuevo en Ajustes. Las tareas nuevas quedan asignadas a ti; sin hora vencen a las 23:59. Desde la terminal (`iurevoz comando …`) nunca se escribe: muestra lo que pediría y lo niega.
- **IureDesk** (correo, contactos y notas de este equipo): «¿tengo correos de Pérez?», «resume el último correo de Ana», «¿cuál es el teléfono de Juan Ramón?», «crea una nota con la lista del súper» van a un sub-agente con las herramientas que anuncia `iuredesk --mcp` (buscar y leer correo, contactos, agenda, notas, tareas, borradores y eventos). «Léeme el último correo de Ana» lo lee completo en voz alta (de quién, cuándo, asunto y texto, sin lo citado de correos anteriores, la firma ni el relleno invisible de los boletines; solo el último mensaje del hilo salvo que se pida la conversación), con la misma pausa y «sigue leyendo» que los archivos; «¿de qué trata?» lo resume. «Dicta un correo para Ana López» busca su correo en los contactos, pide el texto por voz (termina tras 3 s de silencio; admite «coma», «punto y aparte»…) y abre el redactor de IureDesk con `iuredesk://compose`, listo para revisarlo y enviarlo. IureVoz nunca envía correo. Crear borradores, eventos o notas pide permiso con un resumen armado en código. Con IureDesk abierto cada consulta corre dentro de la app; cerrado, el servidor abre el almacén solo durante la llamada. IureDesk se busca en el PATH, `~/.local/bin`, `/usr/bin`, la AppImage que instala iureapps y las rutas de sus paquetes; `IUREVOZ_IUREDESK=<ruta>` la fuerza. A la inversa, IureDesk ya usa a IureVoz para dictar en su redactor.
- **IureVoz como servidor MCP** (F6b): `iurevoz --mcp` deja que Claude Code (o cualquier cliente MCP) te hable y te escuche a través de la app abierta, con cuatro herramientas. `decir` habla en voz alta y espera a que termine. `preguntar_si_no` pregunta en voz y en la tarjeta de la ventana, y devuelve si, no o sin_respuesta. `preguntar_por_voz` devuelve lo que contestes hasta una pausa. `dictar` toma un texto largo hasta una pausa de 3 s. El proceso no carga modelos: cada pedido pasa por el socket de la app, así que usa la misma voz y el mismo micrófono, y la app tiene que estar abierta. Se registra con el botón *Ajustes → Voz para Claude* o con `iurevoz registrar-mcp`; los dos ejecutan `claude mcp add --scope user iurevoz -- <ruta> --mcp`.
- **Voz (TTS) local**: Piper (México y Argentina), Kokoro y Supertonic 3 vía sherpa-onnx; se elige en Ajustes. Botón «Leer» o atajo (Ctrl+Alt+L) lee el texto seleccionado; pulsarlo de nuevo calla. Mientras la app habla, el micrófono oye silencio para no transcribirse a sí misma. Antes de hablar se quitan bloques de código, símbolos y marcas de formato; de las rutas solo se lee el nombre final y de los enlaces el dominio.
- **Instalación**: el `.deb` de cada versión está en Releases de GitHub (`sudo apt install ./iurevoz_X.Y.Z-1_amd64.deb`). Los modelos se descargan al primer uso. Para publicar una versión: subir `version` en `Cargo.toml`, agregar su sección al `CHANGELOG.md` y subir la etiqueta `vX.Y.Z`; el flujo de GitHub Actions compila y publica el .deb.
- Modelos en `~/.local/share/iurevoz/modelos`; también reutiliza los que bajó el benchmark en `~/.cache/stt-bench/models`.
- **Dictar en IureEditor sin depender del foco**: con «abre el editor y vamos a escribir», si el IureEditor instalado acepta `iureditor://insert` (versiones posteriores a la 1.11.2; `IUREVOZ_EDITOR_INSERTA=1` lo fuerza), cada frase dictada entra por ese enlace en el cursor del documento recién creado, aunque su ventana esté detrás. Al terminar el dictado se vuelve a teclear en la ventana activa. Al dictar, «borra la palabra», «borra la línea» y «deshaz» (frases cortas, solas) editan en vez de escribirse: en IureEditor 1.13.0+ por `iureditor://edit`, en otras ventanas con Ctrl+Retroceso, Mayús+Inicio y Retroceso, y Ctrl+Z. «Viñeta(s)» al inicio de la frase tolera errores del reconocedor («Viñtas», «Piñeta»).
- **Ícono en la barra superior** (extensión AppIndicator de Ubuntu): gris inactivo, verde esperando «oye compu», rojo dictando y azul escuchando una instrucción. Su menú muestra la ventana, empieza o detiene el dictado, enciende o apaga «oye compu» y sale. Con el ícono, cerrar la ventana la quita y IureVoz sigue en la barra, como IureDav; «Mostrar IureVoz» (o abrirlo otra vez desde el menú) crea la ventana de nuevo con todo lo dictado. En Wayland una ventana no se puede esconder, por eso se destruye y se vuelve a crear.
- *Ajustes → Inicio* abre IureVoz al iniciar la sesión solo con su ícono, sin ventana (`~/.config/autostart`, con `--autoarranque`; si ya hay uno abierto no hace nada). Sin la extensión de indicadores la ventana se abre a los 5 s.
- *Ajustes → Registro* guarda un log de diagnóstico en `~/.local/state/iurevoz/iurevoz.log` (permisos 0600; pasa a `.log.1` al llegar a 5 MB). Incluye lo dictado y no sale del equipo; vale desde el siguiente arranque. Sirve aunque la app se abra desde el menú.
- **Apps** (pie de la ventana): la versión de IureVoz y las demás apps de Iurefficient, con «Abrir» o «Instalar» (por iureapps).
- `IUREVOZ_CAPTURA=/ruta.png` guarda una captura de la ventana y la cierra (`IUREVOZ_PANEL=apps|ajustes` abre ese panel antes); sirve para revisar la interfaz sin herramientas del sistema, que en Wayland no capturan.
- `IUREVOZ_LOG=1` imprime lo que entrega el ASR, las frases, correcciones y estados en la terminal. `IUREVOZ_GRABAR=1` guarda el audio de cada dictado en `~/.local/share/iurevoz/depuracion/` (solo local).

## Arquitectura (Rust)

```
cpal (16 kHz mono) ─▶ hilo control ─▶ hilo ASR ──────────▶ hilo salida ──▶ portal (teclear)
  botón/F9/atajo/socket ┘      sherpa-onnx + puntuación      corrección LLM      └▶ ventana egui
```

| módulo | qué hace |
|---|---|
| `audio` | captura con cpal; pide 16 kHz mono para que PipeWire remuestree |
| `asr` | Nemotron 560 ms en streaming o Moonshine + VAD Silero. Con Nemotron, un VAD aparte detecta tramos cortos sin tokens de Nemotron («uno», «coma» dichos solos) y los rescata con Moonshine |
| `puntuacion` | comandos de puntuación dictada, mayúsculas y espacios entre frases |
| `correccion` | LLM por frase con contexto, texto delimitado (no se obedece) y salvaguarda de cambios |
| `teclas` | lee la distribución de GNOME con xkbcommon; acentos sin tecla propia → tecla muerta + letra |
| `portal` | RemoteDesktop (teclear y combinaciones de teclas) y GlobalShortcuts (dictar, comando, leer) con ashpd |
| `agente` | modo comando: LLM con *tool calling* (Ollama u OpenAI-compatible), hasta 5 pasos |
| `escritorio` | herramientas permitidas: apps (.desktop + gettext + sinónimos), URLs, carpetas, calculadora, teclas, volumen, lectura |
| `claude` | etapa 2: lanza `claude -p` (stream-json) y sirve el MCP de permisos que pregunta a la app |
| `vigilia` | modo siempre escuchando: VAD + detector dedicado (o verificación con Moonshine) |
| `rasgos`, `detector`, `entrenamiento` | log-mel, red del detector (candle) y su entrenamiento en la app |
| `llm_local` | descarga y administra `llama-server` (Vulkan) y los modelos GGUF |
| `iure` | cuenta de la suite, token MCP (llavero vía `secret-tool`) y cliente del MCP de la instancia |
| `suite` | apps de escritorio de la suite: cliente MCP por stdio (IureOCR, IureTranscribe), unidad de IureDav con índice, enlaces a ventanas abiertas |
| `voz` | TTS local con sherpa-onnx y reproducción con cpal, oración por oración e interrumpible |
| `control` | micrófono y órdenes en un hilo propio: en Wayland la ventana no corre si está oculta |
| `motor` | hilos de ASR (latencia crítica) y de salida (corrige e inyecta en orden) |

sherpa-onnx se enlaza estático: el binario (~70 MB) solo depende de libasound, libstdc++ y libxkbcommon. Con Nemotron y el rescate ocupa ~1.5 GB de RAM y transcribe a RTF ≈ 0.29 en un i7-8850H.

## Idea

```
Mic → VAD (Silero) → ASR streaming (sherpa-onnx)
                        │ parciales            │ frase final
                        ▼                      ▼
                   overlay HUD          Router de intención
                                         ├─ Dictado → inyectar texto (X11 / Wayland)
                                         └─ Comando → LLM + herramientas (MCP) → acciones
```

- **ASR**: Nemotron 3.5 ASR Streaming 560 ms (parciales en vivo y texto final). Moonshine base es como opción ligera (menos RAM, pero ~6 s de espera por frase). Todo en CPU.
- **Puntuación**: etapa 1, dictada («coma», «punto», «punto y aparte»…) y convertida con reglas. Etapa 2, corrección con LLM (ver abajo).
- **Activación**: pulsar para hablar (tecla global), conmutar escucha continua, palabra clave opcional (KWS de sherpa-onnx).
- **Inyección de texto**: X11 `xdotool`; Wayland portal RemoteDesktop/libei, `ydotool` o portapapeles + Ctrl+V.
- **Comandos**: LLM con *tool calling* (Gemma/Qwen pequeños vía llama.cpp, o OpenRouter), herramientas tipadas en lista blanca, cliente MCP de las apps del suite (`--mcp`). Confirmación para acciones destructivas; nunca shell libre.
- **Dictado vs. comando**: teclas distintas o prefijo hablado («Comando: …»).

## Resultados del benchmark (2026-10-19)

Un dictado leído de 54 s (texto jurídico y técnico), 4 hilos de CPU, 0.5 s de silencio de cierre:

| modelo | RAM MB | RTF | parcial ms | final ms | WER | CER |
|---|---|---|---|---|---|---|
| nemotron-160ms | 950 | 0.77 | 315 | 779 | 14.5% | 12.0% |
| **nemotron-560ms** | 940 | 0.32 | 748 | 1198 | 2.7% | 1.1% |
| parakeet-v3 | 1287 | 0.12 | — | 1929 | 3.6% | 2.0% |
| moonshine-base-es | 659 | 0.41 | — | 5862 | 1.8% | 1.1% |

Decisión: **Nemotron 560 ms** por omisión y **Moonshine** como alternativa ligera. Nemotron casi no pone puntos en frases largas, de ahí la puntuación dictada.

## Etapa 2: corrección con LLM

Es opcional: sin LLM, la app funciona solo con la etapa 1. La app es autocontenida: trae su propio `llama-server` (llama.cpp) y descarga el modelo GGUF la primera vez, igual que los modelos de ASR. Como el cliente es OpenAI-compatible, también puede apuntar a un servidor externo (Ollama, LM Studio) o a OpenRouter con solo configurarlo. Ollama se usó solo para el benchmark.

- **Cuándo**: por frase, en segundo plano mientras se sigue dictando, con la frase anterior como contexto. El LLM reescribe todo el texto que recibe, así que corregir un bloque largo de una vez tarda demasiado.
- **Qué corrige**: puntuación, mayúsculas y palabras mal oídas, usando un glosario del dominio (jurídico, técnico). No cambia el estilo.
- **Salvaguarda**: comparar contra el original. Aceptar sin más los cambios de puntuación y mayúsculas, y resaltar en el HUD cualquier palabra cambiada. Si cambia demasiado, conservar el original.
- **Privacidad**: con OpenRouter el dictado (posiblemente expedientes) sale de la máquina. Local por omisión; OpenRouter solo si se elige.

Primer benchmark local ([`bench/correccion.py`](bench/correccion.py), 2026-10-19), con Ollama 0.20.3 en un i7-8850H y una Quadro P1000 de 4 GB. Son 11 casos: las salidas de los 4 ASR, el texto sin formato completo y 6 frases sueltas.

| modelo | frase s | párrafo s | tok/s | formato antes→después | arregladas | rotas |
|---|---|---|---|---|---|---|
| qwen3:1.7b | 1.2 | 6.7 | 29 | 12.9% → 13.0% | 0 | 0 |
| qwen3:4b-instruct | 2.3 | 13.2 | 15 | 12.9% → 8.9% | 3 | 4 |
| gemma4 E4B (8B Q4) | 3.1 | 18.1 | 9 | 12.9% → 4.0% | 7 | 5 |

- **Qwen 3 1.7B** no sirve: devuelve el texto casi intacto.
- **Qwen 3 4B** puntúa a medias y mete errores de gramática («agenda» → «agendar»).
- **Gemma 4 E4B** es el único útil. Puntúa bien y arregla «coordenada» → «ordenada» por contexto. Pero inventa: cambió «zinc» por «once» (debía ser «cinco»), borró «el navegador» en un caso y cambió «medio del» por «mediante el». La salvaguarda que resalta las palabras cambiadas es obligatoria.
- **Latencia**: ~3 s por frase con Gemma 4 E4B. Para que no se note, conviene corregir **por frase mientras se sigue dictando**, pasando la frase anterior como contexto. Así solo se espera la última frase, en vez de corregir todo el bloque al soltar la tecla.
- **Pendiente**: con Ollama más nuevo hay modelos que podrían ser mejores y caber completos en la GPU (`qwen3.5:2b`/`4b`, `gemma4:e2b`). Hoy fallan con error 412. Falta probar OpenRouter.

Segunda ronda (Ollama 0.40, mismos 11 casos), ahora con modelos que caben en la GPU y con OpenRouter:

| modelo | frase s | formato antes→después | arregladas | rotas | nota |
|---|---|---|---|---|---|
| ollama gemma4:e2b | 1.0 | 12.9% → 6.5% | 5 | 3 | **mejor local**: rápido y conservador; «zinc» → «cinco» |
| ollama qwen3.5:4b | 3.8 | 12.9% → 4.3% | 4 | 2 | buen formato pero lento; «zinc» → «once» |
| ollama qwen3.5:2b | 1.7 | 12.9% → 9.4% | 0 | 5 | no sirve |
| openrouter deepseek-v4.1-flash | 1.3 | 12.9% → 2.2% | 7 | 2 | **mejor en general** |
| openrouter gemini-3.1-flash-lite | 1.2 | 12.9% → 3.0% | 6 | 3 | |
| openrouter gemma-4-26b-a4b | 1.5 | 12.9% → 3.9% | 4 | 4 | «zinc» → «once» |
| openrouter mistral-small-2603 | 1.1 | 12.9% → 4.8% | 5 | 3 | 2 fallos por tiempo |
| openrouter claude-haiku-5.5 | 1.3 | 12.9% → 30.3% | 4 | 12 | obedeció «abre el navegador…» como orden |

Lección: el texto dictado va delimitado y con la instrucción explícita de no obedecerlo, y la salvaguarda descarta respuestas que no se parecen a la entrada.

## Estado

- [x] Benchmark de modelos ASR → [`bench/`](bench/)
- [x] Benchmark con dictado real y decisión de modelo (provisional; falta más audio y dictado espontáneo)
- [ ] Prueba de inyección de texto en Wayland
- [x] Benchmark de corrección local → [`bench/correccion.py`](bench/correccion.py)
- [x] Corrección: modelos locales nuevos y OpenRouter
- [x] App en Rust con GUI: dictado → puntuación → corrección → teclear en la ventana activa
- [x] Modo comando local con herramientas en lista blanca (sin shell)
- [x] Voz local: respuestas habladas y lectura de selección o páginas
- [x] Etapa 2: OpenRouter para comandos y Claude Code (cuenta del usuario) con permiso por acción
- [ ] Cliente MCP de las apps del suite

## Licencia

[Apache-2.0](LICENSE.md), © Eduardo Llaguno Velasco.
