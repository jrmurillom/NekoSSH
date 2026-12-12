# Paso 11 — Verificación de tests unitarios y estado de datos

**Fecha:** 2026-12-12
**Change:** `harden-pty-write-ai-multiline`
**Rama:** `feature/harden-pty-write-ai-multiline`

## Comandos ejecutados

| Comando | Directorio | Resultado |
|---|---|---|
| `cargo test` | `app/src-tauri` | ✅ 172 passed, 0 failed, 1 ignored (smoke real de `agy`, preexistente) |
| `cargo check` | `app/src-tauri` | ✅ Sin warnings nuevos en la librería |
| `npm test` (Vitest) | `app` | ✅ 18 archivos, 137 tests passed |
| `npx tsc --noEmit` | `app` | ✅ Sin errores de tipos |

Warning preexistente no relacionado: `field sess is never read` en el ejemplo `smoke_isolate_burst` (no modificado por este change).

## Tests nuevos

**Rust**
- `pty_write_policy`: fragmentación de 1024 B sin partir UTF-8, presupuesto de reintentos (`Ok(0)` = `WouldBlock`, se reinicia con progreso), tope de ~2 s y regla de `flush`.
- `pty_writer`: `Ok(0)` sostenido termina en timeout (< 1 s en test), recuperación tras ceros/`WouldBlock` intermitentes, orden FIFO con 20 trabajos, `Ctrl+C` urgente intercalado a mitad de un pegado grande, cierre que libera trabajos pendientes con error.
- `lib.rs`: `with_bounded_lock` retorna en < 600 ms con mutex retenido por otro hilo (antes: `lock()` bloqueante indefinido).
- `ai::commands`: `disarm_sentinel_and_halt` desarma el centinela y deja la FSM en `HaltedOnError(130)` sin sesión SSH ni escritor (no depende del PTY); idempotente.
- `ai::multiline_transport`: `classify_transport` (plano/multilínea, umbral 512 B), `requires_subshell` (`exit`, `exec`, `set -e`, `set -o errexit`, `set -euo`, `if…then exit`, heredoc sin cierre, comillas sin cerrar → subshell; `exit` dentro de heredoc citado, comillas o comentarios → source), script efímero autoeliminable con traza, línea de ejecución < 200 B con ancla y sin marcador contiguo, Base64 con vectores RFC 4648, fallback sin `\n`/`\t`.
- `ai::pty_tap`: ocultación del eco del lanzador SFTP partido entre paquetes y del eco largo del fallback Base64 en fragmentos de 300 B, con resolución correcta del centinela.

**TypeScript**
- `classifyTransportForBadge`: espejo de la regla (una línea, heredoc, umbral de 512 bytes, medición en bytes UTF-8).

## Tests existentes ajustados

Ninguno tuvo que modificarse: todos los tests previos siguen pasando sin cambios.

## Estado de datos

N/A — sin persistencia en este change (no toca SQLite ni migraciones).

## Nota de proceso

Los tests se escribieron junto con cada implementación en lugar de verse fallar primero; todos cubren los escenarios de las specs del change.
