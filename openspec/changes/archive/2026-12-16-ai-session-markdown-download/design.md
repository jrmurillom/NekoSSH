## Context

En `"neko-ai"`, el historial visual (`AiUiFeedRegistry`), el estado pendiente HITL (`AiUiSessionStateDto`), la fase de la máquina de estados (`HarnessRegistry`) y la captura limpia de terminal (`PtyTapRegistry`) existen únicamente en memoria RAM durante la sesión. Si la conexión SSH se interrumpe, el proveedor `agy` falla o el operador necesita rescatar el contexto íntegro para alimentar otra herramienta o reanudar trabajo en otra sesión, actualmente no existe exportación directa en disco.

## Goals / Non-Goals

**Goals:**
- Permitir descargar en 1 clic todo el contenido de la sesión de `"neko-ai"` a un archivo `.md` local elegido mediante diálogo nativo del sistema operativo (`rfd::FileDialog::save_file`).
- Ejecutar el volcado de forma 100 % determinista en Rust sin invocar al proveedor IA (`0` tokens, `0` latencia externa), funcionando incluso cuando el shell SSH está desconectado o `agy` no responde.
- Sanitizar todo el contenido exportado con `SecretRedactor::redact` antes de escribir en disco.
- Ubicar el botón de descarga (`#btn-download-session`) en `.copilot-window-actions` (cabecera superior junto a *Limpiar conversación*).

**Non-Goals:**
- Botón separado de "Copiar todo" al portapapeles.
- Importación o recarga de archivos `.md` hacia `AgentHarnessFsm`.
- Síntesis o resumen mediante llamadas al LLM.
- Persistencia automática en SQLite o escritura en el servidor remoto.

## Decisions

1. **Formateo y escritura en Rust (`export_ai_session_markdown_cmd`) + `rfd::FileDialog` (en lugar de Blob URL en WebView):**
   - *Justificación:* `rfd = "0.15"` ya forma parte de `Cargo.toml` (patrón usado por `sftp_pick_download_path`). Generar y sanitizar el Markdown en Rust garantiza que `SecretRedactor::redact` proteja llaves PEM, tokens y credenciales antes de tocar disco y permite usar el diálogo nativo *"Guardar como..."* con filtro `.md`.
   - *Retorno IPC:* `Result<Option<String>, String>`: `Ok(None)` cuando el usuario cancela el diálogo sin error; `Ok(Some(path))` tras escribir el archivo; `Err(msg)` si falla el sistema de archivos o no hay datos exportables.

2. **Nombre sugerido sin dependencias nuevas (`build_session_export_filename`):**
   - *Justificación:* `Cargo.toml` no incluye `chrono`. El frontend ya dispone de `formatLocalIsoDate` (`YYYY-MM-DD`) en `copilot-state.ts` y envía `local_date: Option<String>` al comando IPC; Rust sanea `profile_name` a slug seguro (`[a-zA-Z0-9_-]`) construyendo `<perfil>-sesion-<YYYY-MM-DD>.md` (o `<perfil>-sesion.md` si falta fecha).

3. **Contenido completo "a secas" en `format_session_export_markdown`:**
   - Metadatos: perfil SSH, etiqueta, `cwd` actual (si existe), estado de conexión y fase actual de `HarnessPhase`.
   - Estado pendiente / error / rollback si existe (`pending_action`, `last_failed`, `last_rollback`), crítico cuando la sesión se rompe a mitad de una operación.
   - Entradas cronológicas del feed (`AiUiFeedRegistry`: `Operador`, `NekoAI`, `Consola` con comando + `exit_code` + bloque de salida, `Error`).
   - Captura reciente de `PtyTapRegistry` (cuando `captured_lines > 0`), útil para rescatar salida manual si `Escucha` estuvo activa.
   - Todo el documento pasa por `SecretRedactor::redact` previo a escribir.

4. **Elegibilidad independiente de conectividad (`canExportSessionMarkdown` en `copilot-state.ts`):**
   - A diferencia de `CHANGELOG` (que exige shell conectado), la descarga se habilita incluso con `isConnected === false` siempre que exista shell seleccionado y al menos una entrada en feed, captura `PtyTap` o estado pendiente/fallido/rollback (`!isBusyTurn && !hasAwaitingSentinel` o permitir incluso fuera de escritura en disco: bloquear solo si no hay shell o no hay nada exportable; se bloquea también durante mutación de turno para consistencia con `clear_ai_conversation_cmd`? Mejor: permitir descarga incluso si `isBusyTurn` o desconectado siempre que haya shell seleccionado y contenido, deshabilitando solo cuando no hay shell o está totalmente vacío).

## Risks / Trade-offs

- **[El usuario cierra o desconecta el shell con `close_ssh_session`] →** `close_ssh_session` libera `AiUiFeedRegistry` y `HarnessRegistry`; mientras la pestaña siga abierta (aunque esté desconectada tras caída de red), los datos siguen en memoria y pueden descargarse.
- **[Salida PTY o bloques de feed con secretos] →** Todo el texto final atraviesa `SecretRedactor::redact` antes de escribirse en disco.
- **[Nombre de perfil con caracteres inválidos en rutas Windows] →** `build_session_export_filename` normaliza caracteres fuera de `[a-zA-Z0-9_-]` a `-` evitando errores en el diálogo nativo.

## Migration Plan

Sin migraciones SQLite ni cambios de configuración persistente. Rollback directo revirtiendo el comando en `ai/commands.rs` / `lib.rs` y el botón en `ai-copilot.html` / `copilot-main.ts` / `copilot-state.ts`.
