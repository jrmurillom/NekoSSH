# Paso 4 — Verificación de tests unitarios y estado de datos

**Fecha:** 2026-12-16
**Change:** `fix-pty-tap-utf8-panic`
**Rama:** `feature/fix-pty-tap-utf8-panic`

## Evidencia TDD

1. **Rojo (pre-fix):** `cargo test --lib -- strip_echo_soporta_utf8` falló con `panicked at src\ai\pty_tap.rs:832:33: start byte index 18 is not a char boundary; it is inside 'ñ' (bytes 17..19 of string)`.
2. **Verde (post-fix):** `cargo test --lib` → **173 passed, 0 failed, 1 ignored** (`smoke_real_agy_probe_models_y_stream_json` preexistente).

## Estado de datos

N/A — sin persistencia en este change.
