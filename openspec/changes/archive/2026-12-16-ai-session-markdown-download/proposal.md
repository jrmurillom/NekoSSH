## Why

Toda la conversación de NekoAI, las salidas de consola y las tarjetas de estado (`AiUiFeedRegistry`, `AgentHarnessFsm`) viven únicamente en memoria RAM durante la sesión. Si la conexión SSH cae, el proveedor `agy` falla o se agota, o el operador necesita migrar o respaldar la sesión en curso para alimentar otra herramienta o reanudar diagnóstico, no existe forma de bajar el registro completo en Markdown sin depender del modelo de IA.

## What Changes

- **Botón rápido de descarga en cabecera de `neko-ai`:** Incorporar un botón de descarga (`.copilot-window-actions`, junto a *Limpiar conversación*) usando icono Lucide `AppIcons.download` para exportar en 1 clic la sesión activa hacia un archivo `.md` local mediante diálogo nativo *"Guardar como..."*.
- **Disponibilidad incluso desconectado ("por si algo se rompe"):** Habilitar la descarga siempre que exista un shell seleccionado con contenido exportable (entradas en el feed, líneas capturadas en `PtyTap` o tarjeta/error/rollback pendiente), sin requerir conexión SSH viva ni disponibilidad de `agy`.
- **Serializador determinista y sanitizado en Rust (`export_ai_session_markdown_cmd`):** Construir el documento Markdown directamente desde `AiUiFeedRegistry`, `AiUiSessionStateDto`, `HarnessRegistry`, `ActiveShellsCatalog` y captura `PtyTapRegistry` (cuando aplica), aplicando obligatoriamente `SecretRedactor::redact` antes de abrir el selector nativo `rfd::FileDialog` (con nombre sugerido `<perfil>-sesion-YYYY-MM-DD.md` y filtro `.md`) y escribir en disco local.

## Capabilities

### New Capabilities

<!-- Sin nuevas capacidades aisladas; extiende las capacidades de la ventana copiloto y del núcleo del arnés. -->

### Modified Capabilities

- `ai-copilot-window`: Agregar el botón de descarga rápida de sesión `.md` en `.copilot-window-actions` de `"neko-ai"`, habilitado incluso con el shell desconectado mientras haya actividad o estado que respaldar.
- `ai-harness-core`: Exponer el comando IPC determinista `export_ai_session_markdown_cmd` y el formateador puro en Rust que serializa la sesión completa sanitizada con `SecretRedactor` hacia una ruta elegida con diálogo nativo `rfd`.

## Impact

- **Backend Rust (`app/src-tauri/src/ai/commands.rs`, `app/src-tauri/src/lib.rs`):** Nuevo formateador puro de sesión Markdown + `SecretRedactor::redact`, selector nativo `rfd::FileDialog` con filtro `Markdown (*.md)` y registro del comando `export_ai_session_markdown_cmd` en `tauri::generate_handler!`.
- **Frontend (`app/ai-copilot.html`, `app/src/ai-copilot/copilot-main.ts`, `app/src/ai-copilot/copilot-state.ts`):** Nuevo botón `#btn-download-session` en `.copilot-window-actions`, helper puro de elegibilidad `canExportSessionMarkdown` en `copilot-state.ts` con pruebas Vitest, e invocación IPC con manejo limpio de cancelación o error.
- **Documentación SSOT (`docs/design/ui-layout-contract.md`):** Documentar el botón de descarga de sesión en la cabecera de `"neko-ai"`.
