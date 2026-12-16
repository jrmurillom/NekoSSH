## Why

Al ejecutar comandos de una línea que contienen caracteres UTF-8 multibyte (tildes `áéíóú`, `ñ`, emojis) antes del marcador interno `;__neko_rc=$?;printf ...`, `strip_echo_plumbing` en `app/src-tauri/src/ai/pty_tap.rs` indexa `byte_map` (vector indexado por *char*) usando offsets en *bytes* de `compact`. Eso dispara un `panic!` (`index out of bounds` o corte fuera de frontera UTF-8) dentro del hilo lector del PTY, matando el hilo en silencio y dejando la terminal congelada para siempre sin emitir `ssh-closed`.

## What Changes

- **Corrección UTF-8 en `strip_echo_plumbing` (`ai/pty_tap.rs`):**
  - Unificar la conversión `compact_byte_to_orig_byte(&compact, &byte_map, byte_idx)` para todos los puntos donde se mapea un offset de `compact` a `text` (`c_start`, `last_compact_idx` y búsqueda de prefijo parcial al final del paquete con `is_char_boundary`).
- **Defensa en profundidad en el hilo lector PTY (`lib.rs`):**
  - Envolver el filtrado `pty_taps.process_chunk` en `emit_filtered_ssh_stdout` con `std::panic::catch_unwind`: ante cualquier pánico inesperado en un filtro de texto, registra el error y emite `raw_output` intacto a `xterm.js` en lugar de matar el hilo lector SSH.

## Capabilities

### New Capabilities
<!-- Ninguna -->

### Modified Capabilities
- `ssh-terminal`: el hilo lector PTY y su filtro de salida MUST ser inmunes a caracteres UTF-8 multibyte en el eco del comando y MUST NOT terminar silenciosamente ante un pánico en el filtrado de texto.

## Impact

- **Rust:** `app/src-tauri/src/ai/pty_tap.rs` (`strip_echo_plumbing` + tests UTF-8), `app/src-tauri/src/lib.rs` (`emit_filtered_ssh_stdout`).
- **Sin** cambios en frontend, dependencias, SQLite ni contratos IPC.
