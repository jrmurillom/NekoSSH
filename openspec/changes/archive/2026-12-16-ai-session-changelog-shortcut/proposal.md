## Why

Al concluir una intervención técnica en un servidor remoto con NekoAI (resolución de un incidente, configuración de servicios o instalación de paquetes), el operador necesita dejar trazabilidad histórica directamente en el servidor mediante un `CHANGELOG.md` acumulativo. Hoy este cierre requiere redactar manualmente el mismo prompt repetitivo en cada sesión, produciendo formatos inconsistentes y exponiendo comandos multilínea sin un estándar compartido ni acotamiento visual en las tarjetas de autorización.

## What Changes

- **Atajo de acción rápida en `neko-ai`:** Incorporar un botón rápido de cierre de sesión (**Registrar CHANGELOG**) en el dock compositor de la ventana `"neko-ai"` que delega al proveedor activo (`agy`) la redacción y propuesta de *append* sobre `"$HOME/CHANGELOG.md"` usando el historial de la conversación y el contexto PTY capturado, habilitado únicamente cuando existe un shell conectado con contexto trabajable.
- **Estándar operativo de `CHANGELOG.md` de sesión:** Incorporar en la constitución/directivas del arnés (`PromptAssembler`) la convención estructurada para bitácoras acumulativas de sesión (`## [YYYY-MM-DD] <Título>`), con estructura adaptativa según el tipo de intervención (incidente/bug vs. instalación/configuración), creación idempotente de cabecera `# CHANGELOG` si no existe, prohibición de marcas horarias minuto a minuto o invención de datos, y sanitización estricta libre de secretos.
- **Directiva segura de cierre en cualquier fase del arnés:** Permitir que la solicitud de registro de changelog sea interpretada limpiamente por el orquestador sin ser desviada por directivas residuales de fases previas (`PlanAndDebate` o `HaltedOnError`), pasando obligatoriamente por la auditoría de `CommandRiskGuard`, la tarjeta HITL editable y el transporte multilínea seguro (`multiline_transport`).
- **Contención visual de bloques largos en tarjetas HITL:** Limitar la altura visual de `.copilot-code-block` con desplazamiento interno (`max-height` + `overflow-y: auto`) en `neko-ai` para evitar que scripts multilínea extensos (como entradas de `CHANGELOG.md`) estiren desproporcionadamente la interfaz en modo ventana lateral.

## Capabilities

### New Capabilities

<!-- Sin nuevas capacidades independientes; el cambio extiende capacidades existentes del arnés y la ventana copiloto. -->

### Modified Capabilities

- `ai-copilot-window`: Agregar el botón de acción rápida **Registrar CHANGELOG** en el dock compositor de `"neko-ai"` (con estado habilitado/deshabilitado según conectividad y contexto disponible) y acotar la altura visual con scroll interno en `.copilot-code-block`.
- `ai-harness-core`: Definir el estándar de formato acumulativo de `CHANGELOG.md` de sesión en el ensamblador de prompts y asegurar una directiva de cierre coherente en `HarnessOrchestrator` cuando el operador solicita el changelog tras una intervención.

## Impact

- **Frontend (`app/ai-copilot.html`, `app/src/ai-copilot/copilot-main.ts`, `app/src/ai-copilot/copilot-state.ts`, `app/src/ai-copilot/copilot.css`):** Nuevo botón en el dock de `"neko-ai"`, helper puro de construcción del prompt con fecha local `YYYY-MM-DD` y elegibilidad del botón, y acotamiento CSS de `.copilot-code-block`.
- **Backend Rust (`app/src-tauri/src/ai/prompt.rs`, `app/src-tauri/src/ai/orchestrator.rs`):** Regla estándar de `CHANGELOG.md` en `PromptAssembler` y manejo limpio de cierre en `build_phase_directive` / turno de changelog sin alterar `CommandRiskGuard`, `SecretRedactor` ni `multiline_transport`.
- **Documentación SSOT (`docs/design/ui-layout-contract.md`):** Actualizar la descripción del dock de `"neko-ai"` reflejando el atajo rápido de `CHANGELOG.md`.
