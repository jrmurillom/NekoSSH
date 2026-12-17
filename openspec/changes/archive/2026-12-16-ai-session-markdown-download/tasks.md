**Surface types:** desktop-ui, desktop-commands

## 0. Setup: Create Feature Branch (MANDATORY)

- [x] 0.1 Crear y posicionarse en la rama `feature/ai-session-markdown-download` mediante `git checkout -b feature/ai-session-markdown-download`
- [x] 0.2 Verificar que la rama activa corresponde a `feature/ai-session-markdown-download` antes de editar código

## 1. Formateador Puro y Comando IPC de Exportación en Rust (TDD)

- [x] 1.1 Escribir pruebas unitarias en `app/src-tauri/src/ai/commands.rs` para `build_session_export_filename` (sanitización de nombre de perfil con espacios/símbolos + fecha `YYYY-MM-DD`) y `format_session_export_markdown` (metadatos, estado HITL/fallo/rollback, feed cronológico, captura `PtyTap`, redacción con `SecretRedactor` y rechazo si está vacío)
- [x] 1.2 Implementar `build_session_export_filename`, `format_session_export_markdown`, `write_session_export_to_path` y el comando IPC `export_ai_session_markdown_cmd` (con `rfd::FileDialog::save_file` y filtro `.md`) en `app/src-tauri/src/ai/commands.rs`
- [x] 1.3 Registrar `ai::commands::export_ai_session_markdown_cmd` en `tauri::generate_handler!` dentro de `app/src-tauri/src/lib.rs`
- [x] 1.4 Ejecutar `cargo test` en `app/src-tauri` verificando que los tests del módulo `ai::commands` pasan

## 2. Lógica Pura de Elegibilidad y Fecha Local en Frontend (TDD)

- [x] 2.1 Escribir pruebas unitarias en `app/src/ai-copilot/copilot-state.test.ts` para `canExportSessionMarkdown` (habilitado incluso con `isConnected: false` si hay feed, `capturedLines` o estado HITL pendiente; deshabilitado sin shell o totalmente vacío) y `formatLocalIsoDate`
- [x] 2.2 Exportar `formatLocalIsoDate` e implementar `canExportSessionMarkdown` en `app/src/ai-copilot/copilot-state.ts` con tipado estricto
- [x] 2.3 Ejecutar `npm test` en `app/` verificando que `copilot-state.test.ts` pasa

## 3. Botón Rápido de Descarga en Cabecera de `neko-ai`

- [x] 3.1 Agregar el botón `#btn-download-session` en `.copilot-window-actions` dentro de `app/ai-copilot.html` (junto a `#btn-clear-chat`) con `title` y `aria-label` en español latino
- [x] 3.2 Inicializar icono `AppIcons.download` en `initStaticIcons()`, sincronizar estado `disabled` desde `syncHeaderActionStates()` (en `renderToolbar()` y `pushFeed()`) y conectar el evento `click` hacia `export_ai_session_markdown_cmd` (manejando `null` al cancelar diálogo sin mostrar error) en `app/src/ai-copilot/copilot-main.ts`

## 4. Review and Update Existing Unit Tests (MANDATORY)

- [x] 4.1 Revisar y confirmar que todas las pruebas unitarias existentes en `app/src-tauri/src/ai/commands.rs` y `app/src/ai-copilot/copilot-state.test.ts` corren sin regresiones

## 5. Run Unit Tests and Verify Local DB (MANDATORY)

- [x] 5.1 Ejecutar la suite completa de tests de frontend (`npm test` y `npm run build` en `app/`) y backend (`cargo test` en `app/src-tauri`)
- [x] 5.2 Registrar reporte en `openspec/changes/ai-session-markdown-download/reports/2026-12-16-step-5-unit-test-and-db-verification.md` (documentando `N/A — sin persistencia SQLite modificada en este change` para verificación de DB)

## 6. Desktop Commands Verification (MANDATORY - AGENT MUST EXECUTE)

- [x] 6.1 Verificar mediante tests/harness Rust en `ai::commands` que el pipeline de exportación redacta secretos (`PASSWORD=`, `Bearer`, llaves PEM), maneja sesión vacía sin crash, genera nombres de archivo seguros y escribe archivo UTF-8 válido en disco temporal
- [x] 6.2 Guardar evidencia de ejecución en `openspec/changes/ai-session-markdown-download/reports/2026-12-16-step-desktop-commands-verification.md`

## 7. Desktop UI Verification (MANDATORY - AGENT MUST EXECUTE)

- [x] 7.1 Verificar la compilación de escritorio (`cargo check`) y la vista renderizada de `app/dist/ai-copilot.html` en Edge headless (`500×760`) validando la presencia de `#btn-download-session` en `.copilot-window-actions` con su icono SVG Lucide y estado inicial `disabled`
- [x] 7.2 Documentar pasos y resultados en `openspec/changes/ai-session-markdown-download/reports/2026-12-16-step-desktop-ui-verification.md`

## 8. Update Technical Documentation (MANDATORY)

- [x] 8.1 Actualizar `docs/design/ui-layout-contract.md` (§ `Disparador y Ventana Secundaria NekoAI`) documentando el botón de descarga rápida de sesión `.md` en la cabecera de `"neko-ai"` en español latino
