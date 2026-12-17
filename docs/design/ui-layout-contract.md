---
description: SSOT estructural — shell de layout, zonas y patrones de página
alwaysApply: false
---

# UI Layout Contract (SSOT estructural)

Fuente de verdad de **estructura**: shell, zonas, patrones de página y navegación entre regiones.  
El **look** (tokens, tipografía, acentos planos) vive en `DESIGN.md` — no duplicar colores aquí.

Usar términos portables: *layout shell*, *zonas*, *patrones de página*, *paneles*, *áreas de trabajo*.

---

## 1. Layout shell (ventana principal)

Composición por defecto:

```
┌──────────────────────────────────────────────────────────┐
│                     APP CHROME (opcional)                │
├────────────────┬─────────────────────────────────────────┤
│                │                                         │
│  SIDEBAR       │           MAIN WORKSPACE                │
│  (conexiones / │   (pestañas: terminales / editor)       │
│   archivos)    │                                         │
│                │                                         │
└────────────────┴─────────────────────────────────────────┘
```

| Zona | Rol | Contenido típico |
|------|-----|------------------|
| **Sidebar** | Navegación y listados | Perfiles/grupos de conexión; más adelante árbol de archivos remoto |
| **Main workspace** | Trabajo primario | Sesiones de terminal y, en fases posteriores, editor |
| **App chrome** | Controles de ventana/app | Solo si el runtime lo exige; no meter marketing ni clutter |

Reglas:

- Una composición primaria: sidebar + workspace — no dashboard de widgets en el primer viewport de trabajo.
- El sidebar no compite visualmente con el stream de la terminal: densidad de lista, no tarjetas decorativas.
- El workspace es el ancla funcional; paneles secundarios no deben tapar la zona de entrada de la terminal sin acción explícita del usuario.
- **Encabezado del Sidebar (Marca y Logo):** El encabezado del sidebar (`.sidebar-header`) se compone de un contenedor horizontal `.brand-container` que alinea el logo de la aplicación (`.brand-logo` de `32x32px` físicos reescalados) a la izquierda y el bloque vertical de texto `.brand-text` (que agrupa a `.brand-title` y `.brand-subtitle`) a la derecha, manteniendo una separación de `14px` mediante Flexbox.

---

## 2. Patrones de página / vista

| Patrón | Cuándo | Comportamiento |
|--------|--------|----------------|
| **Connection list** | CRUD de carpetas + conexiones | Árbol en sidebar (carpeta → conexiones); modal de conexión; rename inline (carpeta/conexión) desde menú contextual |
| **Active session** | Conexión establecida | Pestaña (o equivalente) en workspace con viewport de terminal a pantalla útil |
| **Empty workspace** | Sin sesión | Estado vacío claro + CTA hacia conectar/crear perfil — sin relleno decorativo |
| **Settings / appearance** | Preferencias visuales | Fondo, opacidad, estilo de cursor — modal o vista dedicada; no ensuciar el shell |

---

## 3. Zonas reservadas por fase (contrato evolutivo)

| Fase | Sidebar | Main workspace |
|------|---------|----------------|
| Fase 1 | Carpetas (un nivel) + conexiones SSH anidadas; rename inline de carpeta; add-folder | Terminal(es) |
| Fase 2 | Perfiles + **explorador remoto** (árbol SFTP lazy; path editable + Ir + Actualizar; Subir/Arrastrar, **Descargar** en streaming sin límite de `10 MiB`, **Copiar/Pegar scp** y barra de progreso en tiempo real con botón de cancelación `[ ✕ ]`) | Terminal + sync cwd vía **OSC 7**; “Abrir en Terminal”; menú contextual en `.term-tab` |
| Fase 3 | + menú/doble clic **Editar** en archivos; settings de editor externo | Edición **fuera** del proceso (editor OS); A1 “¿Subir al servidor?”; tras fallo de permisos A1 opcional “Subir con sudo” (sin password UI); sin pestaña Monaco |
| Fase 3b (futuro) | (igual) | + editor Monaco en pestaña/área (diferido) |
| Fase 4a | Botón **Snippets** con fill primario sakura (mismo gradiente que `.btn-primary`) + engrane en `sidebar-footer` (prefs editor/fondo/opacidad en popover) → modal | Modal glass: chips + lista plana + búsqueda + CRUD; copy clipboard; sin tercera columna |
| Fase 4b (futuro) | (definir Petdex) | Mascotas diferidas; sin romper shell |

No inventar una tercera columna permanente sin actualizar este contrato.

---

## 4. Interacción entre zonas

- Cerrar una pestaña de sesión debe liberar la sesión asociada (PTY + SFTP en la misma Session SSH), **las de sus shells hijos**, y señalar cooperativamente la cancelación de cualquier transferencia SFTP en curso (`ActiveTransferRegistry::cancel_session`) eliminando los archivos parciales `.nekossh.part`. Cerrar la ventana / salir de la app (`RunEvent::Exit`) debe cancelar todas las transferencias activas (`ActiveTransferRegistry::cancel_all`), limpiar cualquier `.nekossh.part` residual y cerrar **todas** las Sessions SSH activas (contrato de ciclo de vida).
- **Pestaña = contexto multi-shell:** cada pestaña es un contexto con un **shell padre** (ancla del SFTP y del `cd` desde el explorador) y hasta **3 shells hijos** del mismo perfil, cada uno con su propio login independiente. El padre es estático: no tiene botón de cierre de celda y solo desaparece al cerrar la pestaña; si el padre cae, el contexto queda desconectado y sus hijos se cierran (sin shells huérfanos). Los hijos sí tienen `×` por celda y su cierre no afecta al SFTP.
- **Cuadrícula interna del panel (`.term-grid`):** dentro del `.terminal-panel` unificado, los shells se distribuyen en 1 celda; 2 columnas; 3 en forma **T** (padre e hijo1 arriba, hijo2 a ancho completo abajo); 4 en 2×2 con el padre arriba a la izquierda. El fondo configurable, la opacidad (`--terminal-overlay-opacity`) y el glow sakura viven **solo** en `.terminal-panel`: las celdas (`.term-cell`) son transparentes y solo marcan foco con borde sakura. El botón `+` de “nuevo shell” vive en el header del panel y se deshabilita al llegar al máximo. Con una sola celda se conserva el padding de seguridad de `24px`; en modo cuadrícula el padding se reparte por celda sin recortar texto.
- Acciones de sidebar que abren sesión actualizan el workspace (nueva pestaña o foco), no navegan a una “página” fuera del shell.
- **Sesión SSH caída:** el viewport de la pestaña muestra aviso de desconexión + **Ctrl+R para reconectar** (manual, sin auto-reconnect). El indicador bajo la pestaña (dot + texto) refleja `connecting` / `connected` / `disconnected` / `error`. Ctrl+R solo aplica con pestaña desconectada.
- **Árbol de conexiones:** encima del árbol, header de zona **Conexiones** (label en español latino + icon-buttons crear conexión / crear carpeta; sin CTA texto “Nueva conexión” en toolbar split). Carpetas con chevron Lucide + icono carpeta + nombre + `+` (nueva conexión en esa carpeta); sin basurero en la fila. Filas de carpeta **planas** (densidad de lista, sin borde/caja/tarjeta; hover/activo solo tint). Conexiones indentadas con guía vertical (`border-left`). Rename de carpeta: menú contextual → input inline (Enter/Escape/blur); no doble clic. Eliminar carpeta: menú contextual → dialog glass A1 con conteo (cascade). **Click primario en toda la fila** de carpeta alterna expand/collapse; el botón `+` usa `stopPropagation` para no disparar el toggle.
- **Cajita de conexión:** item con chrome de tarjeta (fondo sutil, borde sakura, `border-radius`, padding) bajo `.connection-tree .profile-item` — **único** chrome de caja del árbol; nombre + `user@host:port` en cyan; sin label de auth/túnel. Carpetas padre sin caja; indent + guía vertical (`border-left`) en hijos. Sin lápiz ni basurero inline. Icono Copy copia `user@host`. **Doble clic** abre la sesión SSH; click simple solo resalta. Editar (modal), renombrar (inline) y eliminar (confirm A1) viven en el menú contextual B3.
- **Visualización de Terminal y Pestañas Unificadas:** La pestaña activa del terminal (`.term-tab.active`) tiene un redondeo superior de `12px` y se fusiona físicamente con el cuerpo superior del panel de la terminal (`.terminal-panel` con `border-radius` de `24px`), superponiéndose a la línea divisoria para dar la sensación de una pieza sólida continua con un glow neón sakura de contorno. El contenedor del canvas (`.terminal-canvas-container`) cuenta con un padding de seguridad de `24px` a todos los lados para evitar que la curvatura de las esquinas recorte texto de la terminal de xterm.js. Las pestañas inactivas se muestran en segundo plano con opacidad apagada y sin glow.
- **Menú contextual en pestañas de terminal (`.term-tab`):** Clic derecho sobre cualquier `.term-tab` despliega el menú contextual B3 con las 5 acciones estilo VS Code (*Cerrar pestaña*, *Cerrar otras pestañas*, *Cerrar pestañas a la izquierda*, *Cerrar pestañas a la derecha*, y *Cerrar todas las pestañas* con estilo `.is-danger`). Las acciones de borde (*a la izquierda*, *a la derecha*, *otras*) permanecen visibles con estado `.is-disabled` cuando no existen pestañas aplicables en esa dirección. Cuando el conjunto objetivo abarca $\ge 2$ pestañas se solicita un único `confirmDialog` A1; si la pestaña activa previa forma parte del conjunto cerrado (al cerrar *a la izquierda*, *a la derecha* u *otras* desde una pestaña inactiva), el foco y el explorador SFTP se transfieren automáticamente a la pestaña clicada (`switchActiveTerminal`).
- Menús contextuales anclan a la zona de origen (lista vs explorador vs barra de pestañas); no flotar badges sueltos sobre el viewport de terminal. **Viewport xterm:** seleccionar texto = copiar al clipboard; clic derecho = pegar (sin menú contextual); antes de pegar se quita solo Enter/whitespace **al final** del texto. Clipboard vía plugin Tauri (`clipboard-manager`), no `navigator.clipboard` (sin prompt de permiso del WebView). Ctrl+C sigue siendo interrupt al remoto, no “copiar”. Capacidad del buffer configurada en 10,000 líneas de scrollback.
- **Confirmaciones de producto:** dialog glass **centrado** (ver `DESIGN.md` § Confirmaciones). Usar para eliminar carpeta/conexión, cancelar transferencias SFTP en progreso, cerrar múltiples pestañas de terminal y cualquier acción destructiva con impacto. Cierre de pestañas de terminal con conexión activa (`isConnected === true`) exige confirmación glass antes de desconectar. Escape / Cancelar descarta; no usar `window.confirm` del OS en flujos nuevos.
- **Árbol de conexiones y comportamiento UX:** El árbol de conexiones en el sidebar inicia completamente colapsado por defecto al abrir la app. Las filas de carpeta no conservan tintero o fondo de selección rosa tras un clic (`background: transparent`). El menú contextual nativo del navegador (browser contextmenu) está bloqueado en áreas neutras de la aplicación. En el modal de perfil de conexión, la sección de llave privada ofrece un selector de archivos nativo ("Examinar...") que lee el contenido de la llave y lo persiste en el perfil; la UI solo indica si la llave está configurada y no muestra el PEM. De forma análoga, la acción **Descargar** del explorador SFTP emplea el diálogo nativo `"Guardar como..."` (`sftp_pick_download_path`) exclusivamente para seleccionar la ruta de destino local antes de iniciar la descarga en streaming.
- **Menú contextual:** patrón de ítems con icono Lucide + label; hover con `--color-sakura-neon` (mismo rosa que “Nueva conexión” / `.btn-primary`), no pastel ni cian; soporte de ítems deshabilitados (`.is-disabled`). Anclado al punto de invocación (clic derecho); clic fuera o Escape cierra. Look en `DESIGN.md` § Menús contextuales.
- **Sync Fase 2:** el explorador **no** sigue el `cd` tipado automáticamente. Navegación = **SFTP** (chevron Lucide expand/collapse, click = abrir, iconos Subir/Ir/Actualizar). “Abrir en Terminal” = `cd` al PTY.
- **Subida recursiva de carpetas (Arrastrar y Soltar SFTP):** Soltar carpetas o colecciones mixtas sobre `#files-panel` activa un pre-escaneo local (`sftp_scan_local_upload_items`) que calcula de forma determinista el total de carpetas, archivos y bytes. La UI presenta un diálogo modal glass A1 con el desglose exacto (ej. `Carpeta 'techpeople' (3 carpetas, 125 archivos · 4.2 MB) → /var/www`). En colisiones, el usuario puede confirmar el reemplazo o excluir el elemento y sus hijos (`filterPlanByExcludedRoots`). La transferencia se realiza en streaming secuencial de bloques de 64 KiB ($O(1)$ en memoria), creando las jerarquías de directorios remotos de forma idempotente (`ensure_remote_dir_recursive` / `sftp_ensure_remote_dir`), emitiendo progreso unificado `[i/N]` en `#files-status` y permitiendo la cancelación cooperativa inmediata (`[ ✕ ]`) con limpieza de archivos temporales `.nekossh.part`.
- **Transferencia directa P2P inter-servidor (Copiar y Pegar SCP):** La acción inter-sesión "Copiar scp" y "Pegar scp" ejecuta una transferencia directa punto a punto (servidor origen → servidor destino) a velocidad de datacenter (100 MB/s - 1 GB/s). El orquestador backend sondea conectividad TCP no bloqueante (2s timeout); si hay conectividad directa, inyecta la credencial de autenticación destino de forma efímera en memoria (`/dev/shm` o `tmpfs`, permisos `0600`) protegida por guardia RAII `P2PCredentialGuard` que garantiza la purga atómica (`shred -u` o `rm -f`) y la señalización `SIGTERM` ante cualquier cancelación o pánico. Se ejecuta `rsync -avP --inplace` o `scp` nativo transmitiendo telemetría en tiempo real (MB/s, ETA) a la barra de estado `#files-status`. Si los servidores no tienen visibilidad de red directa, el backend conmuta de forma transparente al fallback de tubería socket streaming en bloques de 256 KiB ($O(1)$ de memoria), preservando la integridad del archivo y el botón de cancelación cooperativa `[ ✕ ]`.
- Iconografía de chrome: Lucide outline + color por tema (`currentColor`); ver `DESIGN.md` § Iconografía.
---

## 5. Qué actualizar aquí

Cambios de shell, columnas, zonas, patrones de página, o reglas de navegación entre regiones → este archivo.  
Cambios de tokens o look de un control → `DESIGN.md`.

### Disparador y Ventana Secundaria NekoAI (`neko-ai`)
- **Entrada en ventana `"main"`:** El botón `#btn-footer-ai` vive en `.sidebar-footer .footer-actions` junto a Snippets, Ayuda y Preferencias; los atajos `Ctrl+Shift+A` (abrir/enfocar `"neko-ai"`) y `Ctrl+Shift+E` (enviar selección activa de `xterm.js` como bloque citado al compositor incluso con `Escucha OFF`) se documentan en `#shortcuts-popover`.
- **Ventana independiente `"neko-ai"` (`ai-copilot.html`):** Arquitectura visual limpia estilo Copilot Pro centrada en `max-width: 820px`: una única barra superior (`44px`) con `NekoAI`, selector de `Shell + Pin`, **Descargar sesión `.md`** (`#btn-download-session`, habilitado incluso desconectado si existe actividad/estado rescatable, pasando por `SecretRedactor` y diálogo nativo `rfd`), `Limpiar conversación`, `Always on Top` y `Ajustes`; lienzo conversacional con estado vacío único (`.copilot-empty-hero`), respuestas del asistente sin caja envolvente (con etiqueta sutil de fase) incluyendo planes interactivos (`ProposePlan` con lista de pasos + tarjeta pendiente para el primer paso), salidas colapsables de consola y tarjetas con borde únicamente para autorización de un comando por turno (con edición, **Insertar en terminal** sin `Enter`, copia, `Ctrl+C`, aviso en vivo de espera interactiva `[sudo]`/`[y/N]`/`fish`, bloques de comando acotados a `max-height: 240px` con scroll interno y rollback a 1 clic); dock inferior unificado (`.copilot-composer-dock`) con `<textarea>` multilínea autoajustable hasta `140px` (`autocomplete="off"`, navegación `↑`/`↓` de historial), micro-etiqueta `Escucha ON · N líneas`, `Modo Estricto/Flexible`, atajo rápido `CHANGELOG` (habilitado solo con shell conectado y contexto activo para anexar resumen en `"$HOME/CHANGELOG.md"`) y selector de modelo; más vista interna de `Ajustes del Agente`.
- **Ciclo de vida acoplado, estado por sesión y cierre aislado seguro (Opción A):** Al cerrar o destruir `"main"`, el backend cancela turnos pendientes y cierra `"neko-ai"` en cascada. Al cerrar únicamente `"neko-ai"`, `"main"` y las sesiones SSH siguen intactas, el backend cancela cualquier turno `agy` activo (con terminación recursiva de árbol de procesos), apaga `Escucha` en `PtyTapRegistry` emitiendo `ai-shells-updated`, y preserva el arnés, el historial visual y las tarjetas HITL/rollback pendientes por `terminal_id` (`AiUiFeedRegistry`) en memoria RAM para recargarlos al cambiar de pestaña o reabrir `"neko-ai"`. Cuando la propia sesión SSH se cierra (`close_ssh_session`), el backend libera también su entrada en `HarnessRegistry`, `PtyTapRegistry` y `AiUiFeedRegistry` evitando estados huérfanos en memoria; mientras esté conectada, `PtyTapRegistry` rastrea `current_cwd` mediante `OSC 7` como telemetría ambiental no sensible incluso con `Escucha OFF`.
