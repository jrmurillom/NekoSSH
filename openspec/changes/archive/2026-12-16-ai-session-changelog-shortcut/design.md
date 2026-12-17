## Context

La ventana nativa independiente `"neko-ai"` (`app/ai-copilot.html`, `app/src/ai-copilot/copilot-main.ts`) ya integra un arnés conversacional de 4 fases (`HarnessOrchestrator` en `app/src-tauri/src/ai/orchestrator.rs`), un auditor léxico determinista (`CommandRiskGuard` en `ai/risk_guard.rs`), sanitización preventiva (`SecretRedactor` en `ai/redactor.rs`) y transporte seguro de comandos multilínea (`ai/multiline_transport.rs`) que sube scripts vía SFTP a `/tmp/.neko_step_<nonce>.sh` sin saturar el buffer PTY de `@xterm/xterm`.

Actualmente, cuando el operador termina una intervención (resolución de incidente o instalación/configuración) y desea documentarla en el servidor, debe redactar manualmente un prompt solicitando el changelog, sin una estructura unificada y con bloques de código multilínea que expanden verticalmente sin límite la tarjeta HITL en `.copilot-code-block`.

## Goals / Non-Goals

**Goals:**
- Proveer un botón de atajo rápido en el dock compositor de `"neko-ai"` para generar y proponer en 1 clic la entrada de `CHANGELOG.md` de la sesión actual hacia `"$HOME/CHANGELOG.md"`.
- Estandarizar el formato de `CHANGELOG.md` acumulativo de sesión en `PromptAssembler` (`HARNESS_CONSTITUTION` en `app/src-tauri/src/ai/prompt.rs`): encabezado `## [YYYY-MM-DD] <Título>` y estructura adaptativa según el trabajo realizado (Incidente/Bug vs. Instalación/Configuración), libre de marcas horarias minuto a minuto y libre de secretos.
- Garantizar que toda escritura en `"$HOME/CHANGELOG.md"` pase por la auditoría de `CommandRiskGuard` (`ConfigChange`), tarjeta HITL editable y transporte multilínea SFTP seguro.
- Acotar la altura de `.copilot-code-block` con scroll interno para que scripts multilínea largos mantengan cómoda la lectura en ventana lateral (`~500px`).

**Non-Goals:**
- Exportación o importación local de archivos `.md` de contexto conversacional.
- Flujo SFTP separado que omita al modelo o a la tarjeta de confirmación HITL.
- Bitácoras cronológicas con timestamps minuto a minuto por cada comando ejecutado.
- Configuración por perfil SSH de rutas personalizadas en SQLite (se estandariza `"$HOME/CHANGELOG.md"` en esta iteración).

## Decisions

1. **Delegar la generación al flujo nativo `agy` + HITL + `multiline_transport` (en lugar de un comando SFTP directo):**
   - *Justificación:* La IA ya posee la memoria conversacional (`turns` / `provider_conversation_id`) y la telemetría `PtyTap` para redactar síntesis de alto nivel (*Problema / Solución / Prevención* o *Paquetes / Ubicaciones / Comandos útiles*). `CommandRiskGuard` detecta `>>` como `ConfigChange` y exige autorización humana en tarjeta HITL (que sirve además de vista previa editable), y `multiline_transport` evita ensuciar el buffer PTY.
   - *Alternativa descartada:* Crear un nuevo comando Rust SFTP dedicado con modal propio; duplicaría UI, requeriría expansión manual de `~` en `ssh2::Sftp` y rompería la consistencia HITL de NekoAI.

2. **Ubicación del botón en `.copilot-dock-controls` (chip de acción rápida) en lugar de `.copilot-window-actions`:**
   - *Justificación:* La cabecera superior (`.copilot-header`, `44px`) ya concentra marca, selector de shell, pin y 3 acciones de ventana. Integrar el botón como chip compacto en `.copilot-dock-controls` (usando icono Lucide `AppIcons.fileText` de `app/src/icons.ts`, sin *neon glow*) mantiene la cabecera despejada en anchos de `~500px`.
   - *Regla de habilitación:* Helper puro `canTriggerSessionChangelog` en `copilot-state.ts`: requiere shell objetivo conectado, ausencia de turno/centinela en vuelo y al menos una entrada en el feed de sesión o líneas capturadas en `PtyTap`.

3. **Estandarización en `PromptAssembler` (Capa 1) sin cambiar la firma IPC de `run_ai_harness_turn_cmd`:**
   - *Justificación:* Fijar el contrato de `CHANGELOG.md` en `HARNESS_CONSTITUTION` (`ai/prompt.rs`) asegura formato uniforme tanto al pulsar el atajo rápido como cuando el operador lo pide por texto libre, especificando además prioridad sobre fases pendientes (`PlanAndDebate` / `HaltedOnError`), creación idempotente de `# CHANGELOG` si no existe, uso de `"$HOME/CHANGELOG.md"` (evitando `~` entre comillas dobles que bash no expande) y prohibición de inventar comandos o incluir credenciales.
   - *Alternativa descartada:* Colocar el estándar solo en `DEFAULT_OPERATOR_INFRA_RULES` (Capa 2 editable), pues usuarios con reglas personalizadas en SQLite no recibirían el estándar automáticamente.

4. **Contención visual en `.copilot-code-block` (`copilot.css`):**
   - *Justificación:* Añadir `max-height: 240px` y `overflow-y: auto` permite inspeccionar bloques `cat << 'EOF'` de 30–50 líneas dentro de la tarjeta HITL sin empujar los botones `Autorizar y Ejecutar` / `Editar` fuera del viewport.

## Risks / Trade-offs

- **[El shell remoto no es POSIX o `SFTP` no está disponible] →** `multiline_transport` cae al fallback Base64 en el PTY o el usuario puede usar `Editar` / `Insertar en terminal` desde la propia tarjeta HITL antes de ejecutar.
- **[`Escucha` estuvo en `OFF` y el operador trabajó comandos manualmente fuera de tarjetas IA] →** La síntesis solo cubrirá lo visible en el historial de chat; se mitiga documentando en el prompt del atajo que documente estrictamente la evidencia conocida sin inventar pasos no observados.
- **[`agy` entrecomilla `~/` como `"~/CHANGELOG.md"`] →** La regla en `HARNESS_CONSTITUTION` y el prompt del atajo instruyen explícitamente usar `"$HOME/CHANGELOG.md"` y `cat << 'EOF' >> "$HOME/CHANGELOG.md"`.

## Migration Plan

Sin migraciones de esquema SQLite ni cambios en datos persistidos. El rollback completo consiste en revertir los cambios en `ai-copilot.html`, `copilot-main.ts`, `copilot-state.ts`, `copilot.css` y `ai/prompt.rs`.
