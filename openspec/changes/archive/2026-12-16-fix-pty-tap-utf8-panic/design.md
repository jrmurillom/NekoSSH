## Context

En `app/src-tauri/src/ai/pty_tap.rs`, `strip_echo_plumbing` construye `compact: String` junto con `byte_map: Vec<usize>` (1 entrada por `char` de `compact`). Tres puntos heredados indexaban `byte_map` con offsets en **bytes** de `compact` (`c_start`, `last_compact_idx` y `compact.len() - k` sin `is_char_boundary`). Al recibir eco de cualquier comando con tildes o emojis antes del marcador `;__neko_rc=$?;printf`, el hilo lector PTY (`lib.rs`) entraba en `panic!` y moría sin emitir `ssh-closed`.

## Goals / Non-Goals

**Goals:**
- Eliminar al 100% los panics por desalineación byte/char UTF-8 en `strip_echo_plumbing`.
- Impedir que cualquier futuro panic en `pty_taps.process_chunk` mate el hilo lector PTY.

**Non-Goals:**
- Modificar `PtyWriter`, `multiline_transport` ni la UI de frontend.

## Decisions

### D1. Helper único `compact_byte_to_orig_byte`
Extraer un helper puro `compact_byte_to_orig_byte(compact: &str, byte_map: &[usize], byte_idx: usize) -> Option<usize>` que valide `compact.is_char_boundary(byte_idx)` y use `compact[..byte_idx].chars().count()` para consultar `byte_map`. Reemplazar los 4 puntos en `strip_echo_plumbing` con este helper y verificar `is_char_boundary` en la búsqueda inversa del prefijo parcial de `ECHO_ANCHOR`.

### D2. `catch_unwind` en `emit_filtered_ssh_stdout`
Envolver `pty_taps.process_chunk(terminal_id, &raw_output)` con `std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ...))`. Si devuelve `Err(_)`, registrar en `eprintln!` y hacer fallback emitiendo `ssh-stdout` con `raw_output` intacto, preservando la vida del hilo lector PTY.

## Risks / Trade-offs

- **[Riesgo] `catch_unwind` podría ocultar un bug en tests** → En los tests unitarios llamamos directo a `process_chunk` (sin `catch_unwind`), por lo que cualquier panic en tests sigue fallando ruidosamente como debe ser.
