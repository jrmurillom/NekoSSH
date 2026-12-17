**Surface types:** desktop-ui, desktop-commands

## 0. Setup: Create Feature Branch (MANDATORY)

- [x] 0.1 Crear y posicionarse en la rama `feature/ai-session-changelog-shortcut` mediante `git checkout -b feature/ai-session-changelog-shortcut`
- [x] 0.2 Verificar que la rama activa corresponde a `feature/ai-session-changelog-shortcut` antes de editar código

## 1. Estándar de CHANGELOG en Constitución del Arnés (Backend TDD)

- [x] 1.1 Escribir prueba unitaria en `app/src-tauri/src/ai/prompt.rs` verificando que `PromptAssembler::assemble_system_prompt` incluya el estándar de `CHANGELOG.md` de sesión (`## [YYYY-MM-DD]`, estructura Bugfix vs. Instalación, `"$HOME/CHANGELOG.md"` idempotente, cero secretos y prioridad ante solicitud de cierre)
- [x] 1.2 Incorporar la sección `ESTÁNDAR DE CHANGELOG DE SESIÓN` en `HARNESS_CONSTITUTION` dentro de `app/src-tauri/src/ai/prompt.rs` manteniendo intactas las reglas existentes de las 4 fases
- [x] 1.3 Verificar con `cargo test` en `app/src-tauri` que todas las pruebas del módulo `ai::prompt` y `ai::orchestrator` pasan

## 2. Lógica Pura de Atajo de CHANGELOG en Frontend (TDD)

- [x] 2.1 Escribir pruebas unitarias en `app/src/ai-copilot/copilot-state.test.ts` para `canTriggerSessionChangelog` (conectado/desconectado, turno/centinela activo, feed o líneas PTY vacías) y `buildSessionChangelogPrompt` (formato fecha `YYYY-MM-DD`, ruta `"$HOME/CHANGELOG.md"`, sin marcas horarias minuto a minuto)
- [x] 2.2 Implementar `canTriggerSessionChangelog` y `buildSessionChangelogPrompt` en `app/src/ai-copilot/copilot-state.ts` con tipado estricto e identificadores en inglés
- [x] 2.3 Ejecutar `npm test` en `app/` verificando que los tests unitarios de `copilot-state.test.ts` pasan

## 3. UI del Botón Rápido y Contención de Bloques en `neko-ai`

- [x] 3.1 Agregar el botón chip `btn-changelog-shortcut` en `.copilot-dock-controls` dentro de `app/ai-copilot.html` con atributos accesibles en español latino y respetando la estética plana sin *neon glow*
- [x] 3.2 Inicializar icono Lucide (`AppIcons.fileText`), actualizar estado `disabled` en `renderToolbar()` y conectar el evento `click` hacia `runAgentTurn(buildSessionChangelogPrompt(...))` en `app/src/ai-copilot/copilot-main.ts`
- [x] 3.3 Acotar `.copilot-code-block` con `max-height: 240px` y `overflow-y: auto` en `app/src/ai-copilot/copilot.css` para contener scripts multilínea en tarjetas HITL sin ocultar botones de acción

## 4. Review and Update Existing Unit Tests (MANDATORY)

- [x] 4.1 Revisar y ajustar pruebas existentes en `app/src-tauri/src/ai/prompt.rs`, `app/src-tauri/src/ai/risk_guard.rs` y `app/src/ai-copilot/copilot-state.test.ts` confirmando que no haya regresiones ni aserciones rotas

## 5. Run Unit Tests and Verify Local DB (MANDATORY)

- [x] 5.1 Ejecutar la suite completa de tests de frontend (`npm test` y `npm run build` en `app/`) y backend (`cargo test` en `app/src-tauri`)
- [x] 5.2 Registrar reporte en `openspec/changes/ai-session-changelog-shortcut/reports/2026-12-16-step-5-unit-test-and-db-verification.md` (documentando `N/A — sin persistencia SQLite modificada en este change` para verificación de DB)

## 6. Desktop Commands Verification (MANDATORY - AGENT MUST EXECUTE)

- [x] 6.1 Verificar mediante harness/tests en Rust que `run_ai_harness_turn_cmd` / `PromptAssembler` + `CommandRiskGuard` clasifican una propuesta `cat << 'EOF' >> "$HOME/CHANGELOG.md"` como `config_change` requiriendo autorización HITL (sin auto-ejecución en modo Flexible) y que `multiline_transport::classify_transport` la enruta por transporte multilínea
- [x] 6.2 Guardar evidencia de ejecución en `openspec/changes/ai-session-changelog-shortcut/reports/2026-12-16-step-desktop-commands-verification.md`

## 7. Desktop UI Verification (MANDATORY - AGENT MUST EXECUTE)

- [x] 7.1 Levantar la aplicación en el runtime de escritorio (`npm run tauri dev` o binario de desarrollo) y validar en la ventana `"neko-ai"` el estado deshabilitado/habilitado del botón **Registrar CHANGELOG**, el disparo del turno, la tarjeta HITL resultante y el scroll interno en `.copilot-code-block`
- [x] 7.2 Documentar pasos, resultados y observaciones en `openspec/changes/ai-session-changelog-shortcut/reports/2026-12-16-step-desktop-ui-verification.md`

## 8. Update Technical Documentation (MANDATORY)

- [x] 8.1 Actualizar `docs/design/ui-layout-contract.md` (§ `Disparador y Ventana Secundaria NekoAI`) documentando el chip rápido de `CHANGELOG.md` en el dock de `"neko-ai"` en español latino
