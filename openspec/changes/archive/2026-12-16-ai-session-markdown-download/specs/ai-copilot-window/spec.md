## ADDED Requirements

### Requirement: Descarga Directa de Sesión Completa en Markdown (.md) desde Cabecera
La ventana `"neko-ai"` SHALL incluir un botón rápido de descarga en `.copilot-window-actions` junto a **Limpiar conversación** (con icono Lucide `AppIcons.download`) para guardar localmente toda la sesión activa como archivo `.md` mediante diálogo nativo del sistema operativo, funcionando incluso cuando la sesión SSH esté desconectada o el proveedor IA no responda.

#### Scenario: Habilitación con sesión desconectada si existe contenido rescatable
- **WHEN** existe un shell seleccionado en `"neko-ai"` (conectado o desconectado) con al menos una entrada en el feed, líneas capturadas en `PtyTap` o estado pendiente/error/rollback en curso
- **THEN** el botón de descarga de sesión SHALL mostrarse habilitado permitiendo respaldar el contexto completo en disco local

#### Scenario: Deshabilitación sin shell o con sesión vacía
- **WHEN** no hay ningún shell seleccionado o el shell actual no tiene entradas en el feed, ni líneas en `PtyTap`, ni tarjetas o errores pendientes
- **THEN** el botón de descarga SHALL permanecer deshabilitado evitando exportaciones vacías

#### Scenario: Cancelación limpia del diálogo nativo de guardado
- **WHEN** el usuario pulsa el botón de descarga y cancela el diálogo nativo `"Guardar como..."`
- **THEN** `"neko-ai"` SHALL mantener intacta la sesión y el feed sin registrar errores espurios en pantalla
