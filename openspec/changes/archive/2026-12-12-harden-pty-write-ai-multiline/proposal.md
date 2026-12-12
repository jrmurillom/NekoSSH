## Why

Al pedir a NekoAI que creara un `CHANGELOG.md` (~2.8 KB, heredoc de ~58 líneas), la app se congeló por completo dos veces: el SSH dejó de responder, el botón **Interrumpir (Ctrl+C)** no hizo nada y hubo que forzar el cierre. El archivo nunca se escribió. La causa es doble: (1) el motor de escritura al PTY (`write_ssh_raw`) puede entrar en un bucle infinito cuando `libssh2` devuelve `Ok(0)` y varios comandos IPC ejecutan I/O SSH bloqueante sobre los hilos de Tokio, agotando el runtime e inmovilizando toda la app; (2) inyectar un bloque multilínea grande directo en el PTY interactivo satura el buffer TTY/Readline y trunca el `EOF`, dejando a Bash atrapado en `PS2` (`> `). Pedirle al modelo que "escriba menos" no es determinista; el sistema debe aguantar payloads grandes por diseño.

## What Changes

- **Motor de escritura PTY anti-deadlock** (afecta a toda escritura: tecleo, pegado, historial, `cd` del explorador e IA):
  - `write_ssh_raw` trata `Ok(0)` igual que `WouldBlock` (backoff + timeout acotado), escribe en chunks acotados y unifica `ssh_cd` sobre la misma ruta.
  - Los comandos IPC que hacen I/O SSH (`write_ssh_input`, `resize_ssh_pty`, `ssh_cd`, `get_remote_sys_info`, `sftp_read_remote_history_paged`, `execute_ai_*`, `insert_ai_command_to_pty_cmd`, `interrupt_ai_pty_step_cmd`) se ejecutan vía `spawn_blocking`, nunca sobre los workers async.
  - El cierre de pestaña/app no puede quedar bloqueado indefinidamente por un mutex de Session colgado.
- **Interrupción Ctrl+C infalible**: el desarme del centinela y la transición de FSM ocurren siempre, incluso si la escritura de `\x03` falla o expira; se envía la secuencia que también libera un `PS2` pendiente.
- **Transporte determinista de bloques de NekoAI** (nueva capacidad): Rust decide con una regla pura (no la IA):
  - Comando de 1 línea y < 512 bytes → vía plana actual (se ve literal en la terminal).
  - Comando multilínea o ≥ 512 bytes → se sube el script por SFTP (misma Session) a `/tmp/.neko_step_<nonce>.sh` con permisos `0600` y se ejecuta con una sola línea en el PTY vivo, borrándolo al terminar; fallback automático a Base64 dosificado si SFTP no está disponible.
  - Si el script contiene `exit`, `exec` o `set -e` de nivel superior, se ejecuta en subshell en lugar de *source* para no cerrar el shell del operador.
  - La terminal muestra una traza limpia `# [NekoAI] Ejecutando bloque multilínea (N líneas)` + salida real; la tarjeta HITL de NekoAI muestra el comando completo legible con el badge `Bloque multilínea seguro · N líneas`.

## Capabilities

### New Capabilities
- `ai-multiline-transport`: regla determinista de clasificación plano/multilínea, staging SFTP efímero, fallback Base64, selección source/subshell, traza en terminal y badge en la tarjeta HITL.

### Modified Capabilities
- `ssh-terminal`: el motor de escritura PTY MUST ser libre de spinlock (`Ok(0)`), dosificar por chunks y no ejecutar I/O SSH bloqueante en hilos async; el cierre de pestaña/app MUST completarse sin congelar la UI aunque una Session esté degradada.
- `ai-guided-execution`: la interrupción Ctrl+C MUST desarmar el centinela y actualizar la FSM aunque la escritura al PTY falle o expire, y MUST liberar un prompt secundario (`PS2`) pendiente.

## Impact

- **Rust**: `app/src-tauri/src/lib.rs` (`write_ssh_raw`, `ssh_cd`, `write_ssh_input`, `resize_ssh_pty`, `get_remote_sys_info`, `remove_and_shutdown_ssh`, `ExitRequested`), `src/ai/commands.rs` (comandos `execute_ai_*`, `interrupt_ai_pty_step_cmd`), `src/ai/pty_tap.rs` (envoltorio y ocultación de eco), nuevo módulo `src/ai/multiline_transport.rs`, `src/external_edit.rs` (`sftp_read_remote_history_paged`, reutilización de `open_sftp`).
- **Frontend**: `app/src/ai-copilot/copilot-main.ts` y `copilot-state.ts` (badge espejo, interrupción no bloqueante).
- **Sin** nuevas dependencias, migraciones ni cambios de esquema SQLite.
- **Remoto**: escribe y borra un archivo efímero en `/tmp` del servidor con `0600`; requiere subsistema SFTP (fallback Base64 si no existe).
