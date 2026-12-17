## ADDED Requirements

### Requirement: Exportación Determinista y Sanitizada de Sesión IA en Markdown
El backend del arnés SHALL proveer un comando IPC (`export_ai_session_markdown_cmd`) y un formateador puro que serialicen de forma determinista y sin invocar al proveedor IA los metadatos de sesión, el estado pendiente/error/rollback (`AiUiSessionStateDto`), el historial completo de `AiUiFeedRegistry` y la captura vigente de `PtyTapRegistry`, sanitizando todo el contenido mediante `SecretRedactor::redact` antes de abrir el selector nativo `rfd::FileDialog` y escribir el archivo `.md`.

#### Scenario: Serialización completa sin llamar al proveedor IA y con redacción de secretos
- **WHEN** se formatea la exportación de una sesión que contiene mensajes, salidas de consola con `exit_code`, un fallo/rollback pendiente, captura `PtyTap` y credenciales o tokens sensibles (`PASSWORD=...`, `Bearer ...`, llaves PEM)
- **THEN** el Markdown resultante SHALL incluir todas las secciones en orden legible sin invocar ningún driver LLM y SHALL reemplazar todo secreto detectado mediante `SecretRedactor::redact`

#### Scenario: Nombre sugerido seguro y escritura atómica tras confirmación en diálogo nativo
- **WHEN** se invoca `export_ai_session_markdown_cmd` para un perfil cuyo nombre contiene espacios o caracteres especiales (`Prod / App 01`) junto con fecha local `YYYY-MM-DD`
- **THEN** el diálogo nativo SHALL sugerir un nombre sanitizado (`Prod-App-01-sesion-YYYY-MM-DD.md`) con filtro `.md`, retornar `Ok(None)` si se cancela, y escribir el archivo UTF-8 retornando `Ok(Some(ruta))` si el usuario confirma
