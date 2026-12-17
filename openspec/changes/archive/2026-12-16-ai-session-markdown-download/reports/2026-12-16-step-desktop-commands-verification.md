# Verificación Paso 6 — Desktop Commands & Exportador Rust

- **Fecha:** 2026-12-16
- **Change:** `ai-session-markdown-download`
- **Rama:** `feature/ai-session-markdown-download`
- **Surface type:** `desktop-commands`

## Escenarios verificados mediante tests en `ai::commands`

1. **Sanitización de nombres de archivo (`build_session_export_filename`):**
   - `"Prod / App 01"` + `Some("2026-12-16")` → `"Prod-App-01-sesion-2026-12-16.md"`.
   - `"   "` + `None` → `"nekossh-sesion.md"`.
   - Fecha inválida `"2026-12-16;rm"` ignorada de forma segura (`"db-main-22-sesion.md"`).

2. **Serialización completa y redacción de secretos (`format_session_export_markdown`):**
   - Incluye perfil, estado `Desconectado`, `cwd`, fecha, fase `HarnessPhase`, comandos/salidas con `exit_code`, estado HITL (`pending_action`, `last_failed`) y captura `PtyTap`.
   - Verifica reemplazo por `SecretRedactor::redact` de `DB_PASSWORD=...`, `Bearer ...` y bloques PEM (`[REDACTED_PRIVATE_KEY]`).
   - Rechaza con error controlado una sesión completamente vacía sin producir *panic*.

3. **Escritura UTF-8 en disco (`write_session_export_to_path`) y registro Tauri:**
   - Verifica escritura y lectura íntegra en archivo temporal `.md`.
   - `export_ai_session_markdown_cmd` registrado en `tauri::generate_handler!` (`app/src-tauri/src/lib.rs`).

## Resultado

- Todos los contratos de exportación y sanitización verificados en verde (`exit=0`).
