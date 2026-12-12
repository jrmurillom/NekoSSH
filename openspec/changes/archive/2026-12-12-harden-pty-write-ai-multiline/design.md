## Context

NekoSSH mantiene **una** Session `ssh2` no bloqueante por `terminal_id` (`LiveSsh` = Session + canal PTY) protegida por `Arc<Mutex<LiveSsh>>`. Un hilo lector por sesión hace `channel.read` en bucle (sleep 10 ms en `WouldBlock`) y emite `ssh-stdout` pasando por `PtyTapRegistry::process_chunk`, que además detecta el centinela `__NEKO_END_<nonce>:<rc>__` y oculta el eco del envoltorio.

Hallazgos que provocaron el congelamiento al crear `/root/CHANGELOG.md` (~2.8 KB, 58 líneas):

1. `write_ssh_raw` (`lib.rs`) hace `written += n; attempts = 0` en `Ok(n)`; si `n == 0` el bucle gira para siempre sin dormir, martillando el mutex. `ssh_cd` repite el patrón.
2. `write_ssh_input`, `resize_ssh_pty`, `ssh_cd`, `execute_ai_*`, `insert_ai_command_to_pty_cmd`, `interrupt_ai_pty_step_cmd`, `get_remote_sys_info` y `sftp_read_remote_history_paged` son `async fn` que ejecutan I/O bloqueante y `thread::sleep` sobre los workers de Tokio. Con un writer atascado, cada nuevo `invoke` (tecleo, Ctrl+C, monitor) ocupa otro worker esperando el mutex hasta agotar el runtime → muere todo el IPC.
3. `remove_and_shutdown_ssh` termina con `live_arc.lock()` bloqueante y se invoca en `RunEvent::ExitRequested` (hilo de eventos) → ventana "No responde".
4. `interrupt_ai_pty_step_cmd` escribe `\x03` **antes** de `take_sentinel`; si la escritura se cuelga, el centinela nunca se desarma.
5. `wrap_command_with_sentinel` envía bloques multilínea como `{\n…\n};…` de un solo golpe. Bash interactivo entra en `PS2` línea por línea vía Readline; con ~2.8 KB de entrada + eco el buffer TTY se satura, se pierden `EOF`/`}`/centinela y el shell queda en `> ` sin haber abierto el archivo destino.

## Goals / Non-Goals

**Goals:**
- Ninguna condición del transporte SSH puede congelar la UI, el IPC ni el cierre de la app.
- Ctrl+C desde `"neko-ai"` siempre libera al agente.
- NekoAI puede crear archivos/scripts de cualquier tamaño razonable (1 KB–200 KB) de forma confiable, con decisión 100% determinista en Rust.
- Tecleo, pegado, historial y `cd` del explorador conservan su comportamiento visible.

**Non-Goals:**
- Cambiar el prompt/constitución de la IA para limitar el tamaño de sus comandos.
- Migrar de `ssh2` a `russh` o rediseñar el lector PTY.
- Bracketed paste en el pegado manual (fuera de alcance; el chunking ya resuelve la saturación).
- Transporte multilínea para el pegado manual del operador (solo NekoAI).

## Decisions

### D1. Escritor PTY serializado por sesión (`PtyWriter`)
Se crea un escritor dedicado por `terminal_id` (hilo + cola FIFO `mpsc`) creado al conectar y destruido al cerrar. Todas las escrituras (IPC de tecleo, IA, `cd`, historial) encolan un trabajo y esperan su resultado desde `spawn_blocking`.
- **Por qué**: pasar cada `write_ssh_input` a `spawn_blocking` sin cola podría **reordenar teclas** (el frontend no espera cada invoke). La cola FIFO garantiza orden y aísla el bloqueo del runtime async.
- **Alternativa descartada**: `Mutex<()>` de orden por sesión; los mutex de `std` no son justos (FIFO) y no garantizan orden.
- Una ranura **urgente** (`\x03`) se atiende entre fragmentos, para que Ctrl+C no espere detrás de un pegado grande. Implementación: la escritura urgente no entra a la cola; como cada fragmento adquiere el mutex de la Session por separado, `\x03` se intercala entre fragmentos del trabajo en curso.

### D2. Algoritmo de escritura acotado
- Fragmentos de 1024 bytes para payloads > 1024 bytes; el mutex de `LiveSsh` se suelta entre fragmentos (el lector drena eco/ventana).
- `Ok(0)` y `WouldBlock` comparten contador: espera de 5 ms, error `"Timeout escribiendo al PTY"` tras ~2 s sin progreso (el contador se reinicia solo con progreso real `n > 0`).
- Se conserva la regla vigente de `flush` (no por tecla).
- La función pura de planificación de fragmentos y la política de reintentos se extraen para test unitario sin red (`pty_write_policy`).

### D3. I/O SSH fuera de workers async
`resize_ssh_pty`, `get_remote_sys_info` y `sftp_read_remote_history_paged` se envuelven en `tauri::async_runtime::spawn_blocking`. Los comandos de escritura usan D1.

### D4. Cierre acotado
`remove_and_shutdown_ssh` elimina el `lock()` bloqueante final: tras los reintentos `try_lock` (~500 ms) descarta la Session (drop del `Arc`; el lector sale al no encontrarla en el mapa). En `ExitRequested` el apagado del `PtyWriter` es no bloqueante.

### D5. Ctrl+C infalible
Orden nuevo en `interrupt_ai_pty_step_cmd`: (1) `take_sentinel` + transición FSM; (2) escritura urgente de `\x03` con timeout corto; (3) si el centinela correspondía a un transporte multilínea, intento best-effort de `rm -f` del efímero vía SFTP. El frontend limpia `awaitingSentinel` sin esperar al backend (optimista) y solo pinta el error si la escritura falla. `\x03` basta para que Bash abandone `PS2`.

### D6. Regla determinista de transporte (`classify_transport`)
Función pura en `ai/multiline_transport.rs`: tras recortar espacios y `;` finales, **plano** si no hay `\n` y `len < 512`; si no, **multilínea**. Se invoca dentro de los comandos `execute_ai_*` sobre el texto final. Espejo TS de 3 líneas en `copilot-state.ts` solo para el badge (la autoridad es Rust).

### D7. Staging SFTP + ejecución en una línea
1. Nonce de 12 hex (reutiliza `generate_sentinel_nonce`). Ruta: `/tmp/.neko_step_<nonce>.sh`.
2. `sftp.open_mode(path, WRITE|CREATE|EXCLUSIVE, 0o600)` (EXCLUSIVE evita seguir symlinks preexistentes) usando `open_sftp` con bombeo de PTY existente.
3. Contenido = `rm -f -- '/tmp/.neko_step_<nonce>.sh'` (autoeliminación: en Linux el archivo abierto sigue legible tras `unlink`, así que también se limpia ante Ctrl+C) + `printf '%s\n' '# [NekoAI] Ejecutando bloque multilínea (N líneas)'` + script del operador.
4. Línea inyectada al PTY (plana, < 200 bytes): ` . '/tmp/.neko_step_<nonce>.sh';__neko_rc=$?;printf … '<nonce>' "$__neko_rc"` (o `sh '/tmp/…'` en modo subshell). Reutiliza el ancla `;__neko_rc=$?;printf` que `strip_echo_plumbing` ya oculta; se amplía la ocultación para recortar desde el inicio de esa línea de eco, de modo que solo se vean la traza y la salida.

### D8. Source vs subshell (`requires_subshell`)
Escáner léxico propio (reutiliza la tokenización con comillas de `risk_guard`) que **ignora cuerpos de heredoc** y detecta en posición de comando: `exit`, `exec`, `set -e`, `set -o errexit`, `set -eu*`. Si aparece → `sh <ruta>`; si no → `. <ruta>` (preserva `cwd`/variables). Conservador: ante duda de parseo, subshell.

### D9. Fallback Base64
Si `open_sftp` o la subida fallan: se codifica el contenido (D7.3) en Base64 estándar sin saltos y se inyecta **una sola línea** ` (umask 077; printf '%s' '<b64>' | base64 -d > <ruta>) && <lanzador D7.4>` + centinela. La línea viaja dosificada en fragmentos de 1024 B por el `PtyWriter` (D2), no contiene `\n` ni `\t` (inmune a `PS2` y autocompletado) y su eco completo se retiene y oculta desde el prefijo `(umask 077; printf` hasta el ancla del centinela (tope 1 MiB). Sin dependencias nuevas: Base64 se implementa con una función pura interna (≈30 líneas, tests con vectores RFC 4648).

## Risks / Trade-offs

- **[Riesgo] Hilo extra por sesión** → coste mínimo (bloqueado en `recv`); se termina al cerrar la sesión y en `ExitRequested`.
- **[Riesgo] Reordenamiento de teclas** → mitigado por la cola FIFO de D1; test unitario de orden.
- **[Trade-off] Traza en terminal en lugar del heredoc literal** → el texto completo queda visible y auditado en la tarjeta HITL y en el feed `Salida capturada`.
- **[Riesgo] `/tmp` con `noexec`** → irrelevante: `.`/`sh <ruta>` leen el archivo, no lo ejecutan.
- **[Riesgo] Falso negativo en `requires_subshell`** (p. ej. `exit` generado vía `eval`) → podría cerrar el shell; mitigado por política conservadora y documentado. El rollback y la reconexión `Ctrl+R` siguen disponibles.
- **[Riesgo] Servidor sin `base64` en el fallback** → error claro `exit≠0` sin congelar; la vía principal SFTP es la norma.
- **[Trade-off] Pegados grandes ~ms más lentos** por chunking → imperceptible.

## Migration Plan

Sin migraciones de datos ni esquema. Despliegue en un solo release. **Rollback**: revertir la rama `feature/harden-pty-write-ai-multiline`; los efímeros remotos se autoeliminan, no queda estado persistente.

## Open Questions

- Ninguna bloqueante. Umbrales (512 B, 1024 B de fragmento, ~2 s de timeout) quedan como constantes con nombre para ajuste posterior.
