# Paso 12 — Verificación de comandos Desktop / SSH en vivo

**Fecha:** 2026-12-12
**Change:** `harden-pty-write-ai-multiline`
**Rama:** `feature/harden-pty-write-ai-multiline`
**Servidor de pruebas:** `root@161.97.142.252:22` (perfil `Test`, autorizado explícitamente para esta verificación)

## Evidencia ejecutada

Se ejecutó un harness temporal sobre `app_lib` (`PtyWriter`, `LiveSshSink`, `PtyTapRegistry`, `multiline_transport`, `disarm_sentinel_and_halt`) conectado por SSH real a `root@161.97.142.252:22`:

| Caso | Resultado observado |
|---|---|
| **[1] Comando plano** (`uname -s && whoami`) | `exit=0`, salida capturada `"uname -s && whoami\nLinux\nroot"`, visible en terminal. |
| **[2] Heredoc ~3 KB / 58 líneas** (`cat <<'EOF' > /tmp/nekossh_test_changelog.md ...`) | `exit=0`, archivo creado con 55 líneas, `NO_LEFTOVER` (sin `/tmp/.neko_step_*`), terminal mostró `# [NekoAI] Ejecutando bloque multilínea (58 líneas)` y ocultó la ruta efímera. |
| **[3] Heredoc ~50 KB** (51,731 bytes, 603 líneas) | `exit=0`, `51600 /tmp/nekossh_test_50k.txt`, `NO_LEFTOVER`. |
| **[4] Script con `exit 1`** (modo Subshell) | `exit=1`, `ANTES_EXIT`. Comando posterior `echo STILL_ALIVE` devolvió `exit=0` (sesión SSH siguió viva). |
| **[5] Fallback Base64 sin SFTP** (con `\t` tabulador dentro del heredoc) | `exit=0`, contenido con `con_tab` escrito sin activar autocompletado, `NO_LEFTOVER`, Base64 oculto en terminal. |
| **[6] `Ctrl+C` durante `sleep 30`** | `disarm_sentinel_and_halt` + `write_urgent_blocking("\x03")`: centinela desarmado (`false`), FSM en `HaltedOnError { exit_code: 130 }`, `echo RECOVERED` devolvió `exit=0`. |
| **[7] Limpieza remota** | `rm -f /tmp/nekossh_test_*` → `exit=0`. |

Además, `npm run build` (`tsc && vite build`) compiló ambos entrypoints (`index.html` y `ai-copilot.html`) sin errores en 2.21 s.

## Nota sobre simulación de PTY degradado

La condición de `Ok(0)` sostenido y mutex retenido por otro hilo fue verificada en los tests unitarios deterministas de `pty_writer` y `lib.rs` (sin red), ya que el servidor remoto aceptó los paquetes normalmente.
