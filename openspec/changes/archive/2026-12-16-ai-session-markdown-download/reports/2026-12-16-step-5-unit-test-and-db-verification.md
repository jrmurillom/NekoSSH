# Verificación Paso 5 — Tests Unitarios, Build y DB Local

- **Fecha:** 2026-12-16
- **Change:** `ai-session-markdown-download`
- **Rama:** `feature/ai-session-markdown-download`
- **Surface types:** `desktop-ui`, `desktop-commands`

## 1. Suite Frontend (`npm test` + `npm run build` en `app/`)

- Comando: `npm --prefix app test` (Vitest v3.2.7)
- Resultado: **18 archivos / 141 tests pasados, 0 fallidos**.
  - Incluye `src/ai-copilot/copilot-state.test.ts` (**21 tests verdes**), cubriendo `canExportSessionMarkdown` y `formatLocalIsoDate`.
- Comando: `npm --prefix app run build` (`tsc && vite build`)
- Resultado: **Compilación TypeScript y bundle Vite exitosos** (`dist/ai-copilot.html` + `dist/assets/aiCopilot-*.js`).

## 2. Suite Backend Rust (`cargo test` en `app/src-tauri`)

- Comando: `cargo test --manifest-path app/src-tauri/Cargo.toml`
- Resultado: **178 tests pasados, 0 fallidos, 1 ignorado** (`smoke_real_agy_probe_models_y_stream_json`, requiere CLI `agy` local autenticado).
  - Incluye `ai::commands::tests::build_session_export_filename_sanea_caracteres_y_anexa_fecha ... ok`
  - Incluye `ai::commands::tests::format_session_export_markdown_serializa_todo_y_redacta_secretos ... ok`
  - Incluye `ai::commands::tests::write_session_export_to_path_escribe_utf8_en_disco ... ok`

## 3. Verificación de Base de Datos Local (SQLite)

- **N/A — sin persistencia SQLite modificada en este change.** No se agregaron migraciones ni tablas/preferencias en `nekossh.db`.
