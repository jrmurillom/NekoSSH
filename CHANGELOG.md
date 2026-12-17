# Changelog

Todos los cambios notables de este proyecto se documentan en este archivo.

El formato se basa en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/).

## [Unreleased]

## [0.1.16] - 2026-12-16

### Added

- **Atajo rápido de `CHANGELOG.md` de sesión en `NekoAI` (`ai-session-changelog-shortcut`):**
  - Nuevo botón chip **CHANGELOG** en `.copilot-dock-controls` de `"neko-ai"` (`ai-copilot.html`, `copilot-main.ts`, `copilot-state.ts`) habilitado cuando hay shell conectado y actividad en el feed o `PtyTap`, enviando el prompt estándar con la fecha local (`YYYY-MM-DD`).
  - Estándar operativo en `HARNESS_CONSTITUTION` (`ai/prompt.rs`) para anexar entradas acumulativas `## [YYYY-MM-DD] <Título>` en `"$HOME/CHANGELOG.md"` (estructura adaptativa para incidentes/bugs o instalaciones/configuraciones, creación idempotente de `# CHANGELOG`, prioridad sobre fases pendientes y cero secretos), pasando siempre por `CommandRiskGuard`, tarjeta HITL editable y transporte multilínea seguro.
  - Contención visual de `.copilot-code-block` (`max-height: 240px`, `overflow-y: auto` en `copilot.css`) para scripts multilínea extensos en tarjetas HITL.
- **Descarga directa de sesión completa en Markdown (`ai-session-markdown-download`):**
  - Nuevo botón `#btn-download-session` en `.copilot-window-actions` de `"neko-ai"` habilitado incluso con el shell desconectado si existe actividad en el feed, captura `PtyTap` o estado pendiente/error/rollback.
  - Comando determinista `export_ai_session_markdown_cmd` (`ai/commands.rs`) sin llamadas al modelo IA, serializando metadatos, historial, estado HITL y captura `PtyTap` sanitizados con `SecretRedactor::redact` hacia un `.md` elegido mediante diálogo nativo `rfd::FileDialog::save_file()`.

### Changed

- **Sincronización SSOT y OpenSpec:**
  - Archivados `ai-session-changelog-shortcut` y `ai-session-markdown-download`, actualizadas las especificaciones en `openspec/specs/` (`23/23` válidas) y documentación en `docs/design/ui-layout-contract.md` y `docs/project_scope.md`.

## [0.1.15] - 2026-12-16

### Fixed

- **Resiliencia UTF-8 y protección del hilo lector PTY (`fix-pty-tap-utf8-panic`):**
  - Corregido el mapeo de offsets byte/char en `strip_echo_plumbing` (`ai/pty_tap.rs`) mediante `compact_byte_to_orig_byte` y validación `is_char_boundary`, evitando panics (`index out of bounds` / corte fuera de frontera UTF-8) al ejecutar comandos con tildes, `ñ` o emojis antes del marcador del centinela.
  - Protegido `pty_taps.process_chunk` en `emit_filtered_ssh_stdout` (`lib.rs`) con `std::panic::catch_unwind` y fallback a emitir la salida cruda intacta, evitando que un fallo en el filtro mate silenciosamente el hilo lector SSH.

## [0.1.14] - 2026-12-12

### Added

- **Transporte determinista de bloques multilínea en `NekoAI` (`ai-multiline-transport`):**
  - Clasificación pura en Rust (`ai/multiline_transport.rs`): comandos de una línea `< 512 B` viajan planos por el PTY; bloques multilínea o `>= 512 B` se suben por SFTP en la misma sesión a `/tmp/.neko_step_<nonce>.sh` (`0600`, creación exclusiva y autoeliminación inmediata) y se ejecutan en una sola línea en el shell vivo.
  - Selección léxica segura entre *source* (`.`, conservando `cwd` y variables) y subshell (`"${BASH:-sh}"`) cuando el script contiene `exit`, `exec` o `set -e` fuera de comillas y heredocs.
  - Fallback automático a Base64 de una sola línea dosificada si el servidor no dispone de subsistema SFTP.
  - Traza limpia en terminal (`# [NekoAI] Ejecutando bloque multilínea (N líneas)`) ocultando el eco interno, y badge espejo `Bloque multilínea seguro · N líneas` en la tarjeta HITL de `neko-ai`.

### Fixed

- **Motor de escritura PTY anti-deadlock (`ssh-terminal`):**
  - Nuevo escritor serializado por sesión (`PtyWriter` + `PtyWriterRegistry`) con cola FIFO, fragmentación en bloques de `1024 B` liberando el mutex entre fragmentos y presupuesto acotado (`Ok(0)` y `WouldBlock` tratados por igual con timeout de ~2 s), eliminando el spinlock infinito que agotaba el runtime y congelaba la app.
  - Aislamiento de I/O SSH bloqueante (`write_ssh_input`, `resize_ssh_pty`, `ssh_cd`, `get_remote_sys_info`, `sftp_read_remote_history_paged`, comandos `execute_ai_*` e `interrupt_ai_pty_step_cmd`) fuera de los workers async de Tokio.
  - Liberación de sesiones con espera acotada (~500 ms) en `remove_and_shutdown_ssh` y cierre no bloqueante en `RunEvent::ExitRequested` para evitar congelamientos al cerrar pestañas o la aplicación.
- **Interrupción `Ctrl+C` infalible (`ai-guided-execution`):**
  - `interrupt_ai_pty_step_cmd` desarma el centinela y transiciona la FSM a `HaltedOnError(130)` antes de enviar `\x03` por carril urgente; la UI de `neko-ai` libera el estado de espera de forma optimista y limpia best-effort el script efímero.

### Changed

- **Sincronización SSOT y OpenSpec:**
  - Archivado `harden-pty-write-ai-multiline`, actualizadas las especificaciones en `openspec/specs/` (`23/23` válidas) y documentación en `docs/project_scope.md`.

## [0.1.13] - 2026-11-25

### Added

- **Copiloto Agéntico Determinista `NekoAI` (`ai-copilot-window`, `ai-harness-core`, `ai-provider-driver-agy`, `ai-guided-execution`, `ai-conversational-copilot-v2`):**
  - Nueva ventana nativa independiente `"neko-ai"` (`app/ai-copilot.html`) multi-monitor con `Always on Top`, sincronización reactiva de los 8 temas conceptuales, catálogo multi-shell con **Pin Shell** y arquitectura limpia sin *neon glow* (dock inferior unificado, respuestas sin borde redundante y hero único inicial).
  - Ciclo operativo adaptativo de 4 fases (Diagnóstico, Propuesta, Ejecución progresiva y Verificación post-cambio) con modos `Estricto` y `Flexible`, persistencia de preferencias y directivas Capa 2 en SQLite, y puerto agnóstico `AiProviderDriver` con adaptador aislado `AgyCliDriver` en `{appData}/ai-sandbox/`.
  - Colector opt-in `PtyContextTap` (`Escucha OFF` = `0 bytes` de `ssh-stdout` retenidos), sembrado instantáneo de pantalla visible, centinela POSIX silencioso inmune al eco TTY coloreado (`zsh`) y detección en vivo de espera interactiva (`sudo`, `[y/N]`, `fish`).
  - Auditor estático léxico en 4 etapas (`CommandRiskGuard`) con semáforo (`Solo lectura`, `Modifica archivos / config`, `Impacto en servicio`, `Crítico · Destructivo`), alertas explicativas no bloqueantes, desenvolvimiento de wrappers (`xargs`, `timeout`, `nice`, `ionice`, `stdbuf`, `setsid`, `sudo`, `command`), purgas `journalctl` auditadas y `SecretRedactor` ampliado (PEM, `*_KEY`/`*_SECRET`/`*_TOKEN`/`*_PASSWORD`, JSON/YAML y prefijos `sk-`/`ghp_`/`gho_`/`github_pat_`/`glpat-`/`AKIA`).
  - Aceleradores comerciales (`ai-copilot-power-ux`): atajo `Ctrl+Shift+E` para enviar selección de consola a `"neko-ai"` aun con `Escucha OFF`, botón **Insertar en terminal** sin `Enter`, streaming limpio sin JSON crudo, auto-ajuste de compositor (`<= 140px`), historial `↑`/`↓` y telemetría no invasiva `OSC 7` + chip `Escucha ON · N líneas`.

### Fixed

- **Higiene de procesos, sesión y UI (`ai-critical-hardening`, `ai-core-hygiene-and-redaction`):**
  - Terminación recursiva del árbol de procesos en Windows (`taskkill /F /T /PID`) al cancelar o expirar `agy`, preservación por `terminal_id` de tarjetas HITL/rollback pendientes entre cambios de pestaña o reapertura, liberación de `HarnessRegistry::remove` al cerrar sesión SSH, límite dinámico `context_max_lines` (`50..1000`) y puente accionable ante respuestas `ProposePlan`.

### Changed

- **Sincronización SSOT y OpenSpec:**
  - Consolidadas y archivadas todas las especificaciones NekoAI en `openspec/specs/` (`22/22` specs válidas) junto con `docs/project_scope.md`, `docs/design/ui-layout-contract.md` y `docs/design/DESIGN.md`.

## [0.1.12] - 2026-10-21

### Added

- **Soporte nativo de Curvas Elípticas ECDH en Windows (`openssl-crypto-backend`):**
  - Inyección del flag de compilación `LIBSSH2_ECDSA_WINCNG` en `.cargo/config.toml` (raíz y `app/src-tauri`) mediante las variables `CL = "/DLIBSSH2_ECDSA_WINCNG"` y `CFLAGS = "-DLIBSSH2_ECDSA_WINCNG"`.
  - Habilitación de Curvas Elípticas estándar NIST (`ecdh-sha2-nistp256`, `ecdh-sha2-nistp384`, `ecdh-sha2-nistp521`) mediante la API criptográfica nativa de Windows (WinCNG) acelerada por hardware.
  - Resolución definitiva del error `[Session(-5)] Unable to exchange encryption keys` al conectar a servidores Linux ultra-modernos (como OpenSSH 10.0 en Debian 13 y Ubuntu 24.04) que deshabilitaron métodos Diffie-Hellman tradicionales.
  - Certificación de cero regresiones manteniendo total retrocompatibilidad con servidores legacy (Diffie-Hellman Group 14/16/GEX y cifrados CBC).

## [0.1.11] - 2026-09-29

### Added

- **Subida recursiva de carpetas y lotes mixtos por arrastrar y soltar en SFTP (`sftp-recursive-folder-upload`):**
  - Soporte completo para arrastrar y soltar directorios completos y selecciones mixtas de archivos y carpetas hacia el explorador SFTP sin errores de permisos (`Access is denied / os error 5`).
  - Módulo de escaneo local en Rust (`app/src-tauri/src/upload_scan.rs`) con recolección determinista previa (`LocalUploadPlan`), normalización de rutas POSIX (`/`), protección contra ciclos de symlinks y límite seguro de profundidad (`MAX_RECURSION_DEPTH = 32`).
  - Creación idempotente de directorios remotos intermedios (`sftp_ensure_remote_dir` y `ensure_remote_dir_recursive`) que garantiza la existencia de toda la jerarquía padre antes de iniciar la escritura de cada archivo.
  - Transferencia secuencial streaming de 64 KiB ($O(1)$ de memoria) hacia archivos temporales `.nekossh.part` con bombeo continuo de PTY (`pump_pty`), vaciado explícito (`flush`) y renombrado atómico.
  - Telemetría en tiempo real por lote con progreso `(i/N)` y conteo de bytes/porcentaje unificado en `#files-status`.
  - Diálogo de confirmación transparente con desglose exacto de carpetas, archivos y peso total (`formatUploadPlanImpact`).
  - Manejo de colisiones con exclusión en cascada (`filterPlanByExcludedRoots`) y soporte de cancelación cooperativa inmediata (`sftp_cancel_operation`).
  - Matriz de certificación exhaustiva con 112 pruebas frontend (Vitest) y 82 pruebas backend (Cargo), incluyendo pruebas de estrés reales con la estructura exacta de `techpeople` (131 archivos y 14 subdirectorios).

## [0.1.10] - 2026-09-29

### Added

- **Aumento del límite de scrollback del terminal a 10,000 líneas (`increase-terminal-scrollback`):**
  - Configuración explícita de `scrollback: 10000` en todas las instancias de `Terminal` (xterm.js) de shells principales y shells divididos.
  - Helper modular exportable `DEFAULT_TERMINAL_SCROLLBACK = 10000` en `terminal-options-helper.ts` con cobertura de pruebas unitarias.

## [0.1.9] - 2026-09-28

### Added

- **Negociación criptográfica modular SSH (`ssh-negotiation-compat`):**
  - Creado módulo dedicado `app/src-tauri/src/ssh_negotiation.rs` desacoplando la configuración criptográfica de `lib.rs`.
  - Ampliada la matriz de algoritmos KEX incorporando `diffie-hellman-group-exchange-sha256`, `diffie-hellman-group-exchange-sha1` y fallback a `diffie-hellman-group14-sha1`.
  - Añadido soporte de cifrados CBC (`aes256-cbc`, `aes192-cbc`, `aes128-cbc`, `3des-cbc`) como fallback al final de la lista, resolviendo el error `[Session(-5)] Unable to exchange encryption keys` en servidores legacy, CentOS y paneles cPanel.
  - Configuración explícita de algoritmos MAC priorizando variantes HMAC con SHA-2 y fallback ordenado.
  - Jerarquía estricta de seguridad: algoritmos elípticos y AEAD/CTR (`Curve25519`, `ChaCha20-Poly1305`, `AES-GCM`, `AES-CTR`) siempre mantienen prioridad absoluta al frente de cada lista.
  - Suite de 5 pruebas unitarias deterministas en Rust que certifican la precedencia, ausencia de duplicados y compatibilidad en Windows sin errores de API.

## [0.1.8] - 2026-09-24

### Added

- **Descarga directa de archivos SFTP en streaming (`sftp-file-download-streaming`):**
  - Añadida la opción **"Descargar"** (con icono Lucide `Download`) en el menú contextual de archivos remotos del explorador SFTP.
  - Integrado selector nativo del sistema operativo **"Guardar como…"** (`rfd::FileDialog::save_file` vía `sftp_pick_download_path`) prellenado con el nombre del archivo remoto.
  - Motor de descarga en streaming por bloques de `32 KiB` en memoria constante $O(1)$ hacia un archivo temporal oculto local (`.<nombre>.nekossh.part`), con validación de integridad de tamaño en bytes y renombrado atómico al destino final, **sin la restricción de `10 MiB`** exclusiva del flujo de edición externa.
- **Telemetría de progreso SFTP en tiempo real (`sftp-transfer-progress-streaming`):**
  - Refactorizada la subida de archivos (`sftp_upload_file`) a streaming desde disco en bloques de `64 KiB` hacia archivo temporal remoto `.nekossh.part` con vaciado de buffers (`flush`), bombeo continuo de PTY (`pump_pty`), verificación `sftp.stat()` y renombrado atómico.
  - Canal IPC `tauri::ipc::Channel<TransferProgressEvent>` con *throttling* de `100ms` (porcentaje, bytes transferidos, bytes totales y velocidad en tiempo real) y barra de progreso unificada (`.files-status-progress-bar`) para **Descarga**, **Subida** y **Copiar/Pegar SCP**.
- **Cancelación cooperativa de transferencias SFTP (`sftp-transfer-cancellation`):**
  - Implementado `ActiveTransferRegistry` global con guardias RAII (`ActiveTransferGuard` en `Drop`) y banderas atómicas `Arc<AtomicBool>` por sesión y transferencia.
  - Añadido botón compacto `[ ✕ ]` (`.files-status-progress-cancel`) en el banner de progreso con confirmación `confirmDialog` A1 (`"Cancelar transferencia"`, `"Sí, cancelar"` / `"Seguir transfiriendo"`) sin interrumpir la transferencia mientras el diálogo permanece abierto.
  - Aborto cooperativo inmediato y eliminación automática de archivos parciales `.nekossh.part` (locales o remotos) al confirmar la cancelación, al cerrar la pestaña de sesión (`close_ssh_session`) o al salir de la aplicación (`RunEvent::Exit`).
- **Menú contextual en pestañas de terminal (`terminal-tab-context-menu`):**
  - Clic derecho sobre `.term-tab` con las 5 acciones estilo VS Code: *Cerrar pestaña*, *Cerrar otras pestañas*, *Cerrar pestañas a la izquierda*, *Cerrar pestañas a la derecha* y *Cerrar todas las pestañas* (`.is-danger`).
  - Soporte de ítems deshabilitados (`disabled?: boolean` / `.chrome-context-item.is-disabled` con `aria-disabled="true"`) en `showContextMenu`, confirmación única `confirmDialog` cuando el cierre afecta a $\ge 2$ pestañas y transferencia automática de foco (`switchActiveTerminal`) a la pestaña clicada cuando la pestaña activa previa forma parte del conjunto cerrado.

### Changed

- **Sincronización de Single Source of Truth (SSOT):**
  - Actualizados `docs/design/DESIGN.md`, `docs/design/ui-layout-contract.md`, `docs/project_scope.md` y las especificaciones maestras en `openspec/specs/` (`ui-overlays`, `sftp-explorer`, `terminal-layout`, `sftp-file-download`, `sftp-transfer-cancellation` y `terminal-tab-context-menu`).

## [0.1.7] - 2026-08-31

### Fixed

- **Integridad de subida de archivos binarios (`.zip`, imágenes, etc.):**
  - Implementado vaciado explícito de buffers (`remote.flush()`) con reintentos no bloqueantes y bombeo continuo de PTY (`pump_pty`) en `sftp_upload_file_blocking` antes de destruir el descriptor de archivo remoto.
  - Añadida verificación de integridad post-subida mediante `sftp.stat()` comparando byte a byte el tamaño remoto con el archivo local para evitar corrupción por terminación prematura del socket.
- **Descarga fresca mandatoria en edición externa:**
  - Corregido el problema de reapertura de versiones desactualizadas al presionar "Editar" en el explorador de archivos.
  - Al iniciar una edición sobre un archivo ya abierto previamente, el sistema detiene limpiamente el watcher anterior, fuerza una nueva descarga completa desde el servidor SFTP y establece un nuevo watcher activo sobre la versión fresca.

## [0.1.6] - 2026-08-13

### Added

- **Arrastrar y soltar para subir al explorador SFTP (Archivos):**
  - Overlay de dropzone derivado de tokens del tema (sin color fijo) e icono Lucide `upload`.
  - Destino por fila: carpeta bajo el cursor → esa ruta; archivo → carpeta contenedora; fondo → cwd actual.
  - Confirmación A1 siempre antes de subir (nombre o cantidad + destino) y confirmación aparte por sobreescritura.
  - Subida secuencial con `sftp_upload_file`, progreso en el estado del explorador, tolerancia a fallos parciales y refresco al terminar.
- Helper puro `explorer-drop-helper` con unit tests (resolución de destino, colisiones, texto de confirmación).
- Spec `sftp-explorer` sincronizado (drag & drop, sobreescritura y progreso) y change archivado `sftp-drag-drop-upload`.

## [0.1.5] - 2026-08-13

### Added

- **Filtro por nombre en el explorador SFTP (Archivos):**
  - Campo de filtro sobre las entradas ya pintadas del árbol (cwd + hijos de carpetas expandidas).
  - Coincidencia por substring sin distinguir mayúsculas/minúsculas; padres ancla cuando un hijo coincide.
  - Botón **×** para limpiar el filtro y volver a mostrar todo; estado “(sin coincidencias)” si no hay match.
  - Filtro 100 % cliente (sin listados SFTP adicionales ni búsqueda recursiva remota).
- Spec `sftp-explorer`: requisito de filtro por nombre sincronizado a main specs.
- Archivo OpenSpec de `sftp-explorer-name-search` y `notas`.

## [0.1.4] - 2026-08-06

### Added

- **Pestaña "Notas" (CRUD SQLite):**
  - Integrado soporte de base de datos local SQLite mediante la migración `007_notes.sql`.
  - Desarrollada la interfaz lateral de "Notas" con creación rápida (`+`), listado y ordenamiento.
  - Diseñado el modal de edición de notas flotante (glassmorphism) con título editable inline, editor de texto plano y borrado permanente con confirmación.
  - Auto-guardado inteligente (debounced a 1s o inmediato al perder el foco/cerrar el modal).
- **QoL & Mejoras Visuales:**
  - Rediseñado el botón de "Snippets" para usar el estilo **Outline Holográfico** con opacidades del color de acento mediante `color-mix`.
  - Agregado el botón de ayuda `?` con popover acrílico listando los atajos de teclado principales del sistema.
  - Añadido el atajo de teclado global `Ctrl + Shift + S` para abrir el modal flotante de Snippets.
  - Cargado dinámico de la versión real de la release de la app de Tauri en la barra lateral.
  - Mejoras en la barra de estado de File Explorer con estados coloreados (verde para éxito `✅` y rojo para error `❌`).

### Removed

- Removido el cuadro de bienvenida (welcome-card) de la vista home principal para lograr un aspecto minimalista y limpio.

### Fixed

- Corregidas caídas repentinas de conexión `PTY: transport read` en Windows al navegar de forma muy rápida con las flechas de dirección (history) o al presionar repetidamente la tecla Enter en logs, optimizando el comportamiento de vaciado del canal de SSH (`.flush()`).


### Added

- Buscador flotante en la terminal activa (`Ctrl + Shift + F`) para buscar texto en el buffer.
- Mapeado atajo `Esc` para cerrar el buscador y devolver el foco a la terminal de forma nativa.
- Configurada propiedad `selectionInactiveBackground` en todos los temas del emulador para conservar el resaltado visual brillante de la coincidencia activa (opacidad `0.45` coincidiendo con la fuerza de color de cada tema) cuando la terminal pierde el foco al enfocar el input de búsqueda.
- Integrado el complemento oficial `@xterm/addon-search` de forma dinámica para cada celda de terminal.

## [0.1.2] - 2026-08-06

### Added

- Pestaña "Monitor" en la barra lateral con visualización de recursos en tiempo real.
- Gráficos Canvas dinámicos con efecto de brillo neón Cyber-Sakura para CPU y RAM.
- Visualización de almacenamiento de Disco Duro con barra de progreso clásica.
- Monitoreo en tiempo real de velocidad de red (descarga/subida) y deltas por segundo.
- Módulo de "Top Procesos" ordenados por consumo de CPU con distintivos de memoria y carga.
- Visualización de Uptime y Sistema Operativo del servidor remoto.
- Integración nativa de la iconografía de Lucide (`Cpu`, `Database`, `HardDrive`, `Network`, `Clock`, `Server`, `Activity`, `Crown`, `Play`, `Pause`).
- Controles de refresco (2s, 5s, 10s) y botón de pausa/reanudar interactivo.

## [0.1.1] - 2026-08-05

### Added

- Persistencia de wallpaper por tema en SQLite (`theme_wallpapers`) con copia de imagen en el data dir de la app (`wallpapers/`).
- Commands IPC para get/set/clear de wallpaper (archivo, URL http(s), bytes/data URL de migración, opacidad).
- Migración one-shot desde `localStorage` (`nekossh-bg-by-theme` y claves legacy) hacia BD + disco.
- Protocolo `asset` de Tauri para renderizar wallpapers locales con `convertFileSrc`.
- Smoke `smoke_theme_wallpapers` y tests del módulo Rust/helper frontend.

### Changed

- El fondo de terminal ya no se guarda como data URL en `localStorage` (evita el techo ~5 MB).
- Specs `app-branding` y `conceptual-themes`: fuente de verdad SQLite + disco.
- `docs/design/DESIGN.md`: documenta la nueva persistencia.

### Fixed

- Imágenes grandes de fondo se pueden persistir entre reinicios (ya no “aplicado pero no guardado” por cupo de storage).

## [0.1.0] - 2026-08-05

- Release inicial publicado en GitHub.
