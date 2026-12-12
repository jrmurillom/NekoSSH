**Surface types:** desktop-ui, desktop-commands

## 0. Setup: Create Feature Branch (MANDATORY)

- [x] 0.1 Crear y posicionarse en la rama `feature/harden-pty-write-ai-multiline` (`git checkout -b feature/harden-pty-write-ai-multiline`)
- [x] 0.2 Verificar rama actual (`git branch --show-current`) y árbol limpio antes de tocar código

## 1. Política de escritura PTY pura (TDD)

- [x] 1.1 Escribir tests que fallen en nuevo módulo `app/src-tauri/src/pty_write_policy.rs`: planificación de fragmentos de 1024 B (payload vacío, < 1024, exacto, múltiple, UTF-8 multibyte sin partir caracteres) y política de reintentos (`Ok(0)` y `WouldBlock` cuentan igual, progreso real reinicia contador, timeout acotado ~2 s)
- [x] 1.2 Implementar `pty_write_policy` (constantes con nombre: `PTY_WRITE_CHUNK_BYTES`, `PTY_WRITE_RETRY_SLEEP_MS`, `PTY_WRITE_MAX_STALL_MS`) hasta pasar los tests

## 2. Escritor PTY serializado por sesión (TDD)

- [x] 2.1 Tests que fallen para `PtyWriter` con un `ChannelSink` falso (trait de escritura inyectable): orden FIFO de trabajos concurrentes, `Ok(0)` sostenido termina en error de timeout sin bucle infinito, ranura urgente `\x03` atendida entre fragmentos, cierre del writer libera trabajos pendientes con error
- [x] 2.2 Implementar `PtyWriter` (hilo + cola `mpsc` + ranura urgente) usando `pty_write_policy`, soltando el mutex de `LiveSsh` entre fragmentos y conservando la regla vigente de `flush`
- [x] 2.3 Registrar `PtyWriterRegistry` en `lib.rs`: crear writer en `start_ssh_session`, destruirlo en `close_ssh_session`, en salida del lector PTY y en `remove_and_shutdown_ssh`
- [x] 2.4 Reemplazar `write_ssh_raw` para que encole en el `PtyWriter` y espere el resultado vía `spawn_blocking`; migrar `ssh_cd` a esta misma ruta (eliminar su bucle propio)

## 3. Comandos IPC fuera de workers async

- [x] 3.1 Envolver en `spawn_blocking` `resize_ssh_pty`, `get_remote_sys_info` y `sftp_read_remote_history_paged`
- [x] 3.2 Verificar que `write_ssh_input`, `insert_ai_command_to_pty_cmd` y `execute_ai_*` usan solo la ruta de 2.4 (sin `thread::sleep` en contexto async); `cargo check` sin warnings nuevos

## 4. Cierre acotado de Sessions

- [x] 4.1 Test de `remove_and_shutdown_ssh` con mutex retenido por otro hilo: debe retornar dentro del límite (~500 ms) sin bloquear
- [x] 4.2 Eliminar el `lock()` bloqueante final en `remove_and_shutdown_ssh` y hacer no bloqueante el apagado de writers en `RunEvent::ExitRequested`

## 5. Ctrl+C infalible

- [x] 5.1 Test de `interrupt_ai_pty_step_cmd` (lógica pura extraída): el centinela se desarma y la FSM pasa a `HaltedOnError(130)` aun cuando la escritura falla
- [x] 5.2 Reordenar `interrupt_ai_pty_step_cmd`: `take_sentinel` + FSM primero, luego escritura urgente `\x03` con timeout corto, luego limpieza best-effort del efímero multilínea
- [x] 5.3 En `copilot-main.ts`, `interruptPtyStep` limpia `awaitingSentinel` de forma optimista y solo agrega entrada de error si el invoke falla

## 6. Clasificación determinista y selección source/subshell (TDD)

- [x] 6.1 Tests que fallen en `app/src-tauri/src/ai/multiline_transport.rs` para `classify_transport` (una línea corta → plano; `\n` → multilínea; ≥ 512 B → multilínea; `;` y espacios finales ignorados)
- [x] 6.2 Tests que fallen para `requires_subshell`: `exit 1`, `exec`, `set -e`, `set -o errexit`, `set -euo pipefail` → subshell; `exit` dentro de heredoc citado o de comillas → source; parseo dudoso → subshell
- [x] 6.3 Implementar ambas funciones reutilizando la tokenización con comillas de `risk_guard` (expuesta como `pub(crate)` sin cambiar su comportamiento)
- [x] 6.4 Espejo TS `classifyTransportForBadge` en `copilot-state.ts` con tests Vitest equivalentes a 6.1

## 7. Construcción de staging y fallback (TDD)

- [x] 7.1 Tests para `build_staged_script` (autoeliminación + traza `# [NekoAI] Ejecutando bloque multilínea (N líneas)` + script) y `build_exec_line` (source/subshell, ancla `;__neko_rc=$?;printf` y nonce presentes, sin `__NEKO_END_<nonce>:` contiguo, < 200 B)
- [x] 7.2 Tests para codificador Base64 interno (vectores RFC 4648) y `build_base64_fallback_line` (una sola línea dosificada por el `PtyWriter`, sin `\n` ni `\t` en el contenido inyectado)
- [x] 7.3 Implementar las funciones puras de 7.1 y 7.2

## 8. Ejecución multilínea integrada

- [x] 8.1 Implementar `stage_script_via_sftp` (reutiliza `open_sftp` + bombeo PTY; `open_mode` con `WRITE|CREATE|EXCLUSIVE` y `0o600`) en `spawn_blocking`
- [x] 8.2 Integrar en `execute_ai_command_cmd`, `execute_ai_readonly_step_cmd`, `execute_ai_plan_step_cmd` y `execute_ai_rollback_step_cmd`: `classify_transport` → plano (ruta actual) o multilínea (staging SFTP con fallback Base64 automático) antes de armar el centinela
- [x] 8.3 Ampliar `strip_echo_plumbing` en `pty_tap.rs` para ocultar el eco completo de la línea de ejecución y de las líneas del fallback; tests de `process_chunk` con eco fragmentado de ambas variantes

## 9. Badge en la tarjeta HITL

- [x] 9.1 Mostrar en `renderActionCard` el badge `Bloque multilínea seguro · N líneas` (tokens de diseño existentes, sin colores nuevos) y recalcularlo al editar inline

## 10. Review and Update Existing Unit Tests (MANDATORY)

- [x] 10.1 Revisar y ajustar tests existentes afectados en `lib.rs`, `ai/pty_tap.rs`, `ai/commands.rs`, `ai/risk_guard.rs` y `copilot-state` tests

## 11. Run Unit Tests and Verify Local DB (MANDATORY)

- [x] 11.1 Ejecutar `cargo test` en `app/src-tauri` y `npm test` en `app`; todo en verde
- [x] 11.2 Report `openspec/changes/harden-pty-write-ai-multiline/reports/YYYY-MM-DD-step-11-unit-test-and-db-verification.md` (DB: N/A — sin persistencia en este change)

## 12. Desktop Commands Verification (MANDATORY - AGENT MUST EXECUTE)

- [x] 12.1 Con la app en `npm run tauri dev` y un servidor SSH de pruebas, invocar `execute_ai_command_cmd` con: comando plano, heredoc de ~3 KB/58 líneas, heredoc de ~50 KB, script con `exit 1`, y servidor/forzado sin SFTP (fallback Base64); verificar archivo creado, `exit_code` y ausencia de `/tmp/.neko_step_*`
- [x] 12.2 Invocar `interrupt_ai_pty_step_cmd` durante un paso en curso y con PTY degradado simulado; verificar desarme y FSM
- [x] 12.3 Report `reports/YYYY-MM-DD-step-desktop-commands-verification.md`

## 13. Desktop UI Verification (MANDATORY - AGENT MUST EXECUTE)

- [x] 13.1 Reproducir el caso original (pedir a NekoAI el `CHANGELOG.md` + runbook): la app no se congela, el archivo se crea, la terminal muestra la traza y la salida, la tarjeta muestra el badge
- [x] 13.2 Regresión: tecleo, pegado grande con clic derecho, historial `Ctrl+Shift+H`, `Abrir en Terminal`, monitor, SFTP y cerrar app con sesiones activas
- [x] 13.3 Report `reports/YYYY-MM-DD-step-desktop-ui-verification.md`

## 14. Update Technical Documentation (MANDATORY)

- [x] 14.1 Actualizar `docs/project_scope.md` (Fase 1 motor SSH y Fase 5 NekoAI) con el escritor PTY serializado y el transporte multilínea determinista, según `docs/documentation-standards.md`
