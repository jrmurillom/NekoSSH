## ADDED Requirements

### Requirement: Atajo Rápido de Registro en CHANGELOG.md de Sesión y Contención de Bloques
La ventana `"neko-ai"` SHALL incluir un botón de acción rápida en `.copilot-dock-controls` para solicitar el registro acumulativo de la sesión en `"$HOME/CHANGELOG.md"` del servidor objetivo, respetando el estado de conectividad y contexto disponible, y SHALL acotar la altura visual de los bloques de código en `.copilot-code-block` mediante desplazamiento interno.

#### Scenario: Habilitación y disparo del atajo con sesión conectada y contexto disponible
- **WHEN** existe un shell objetivo conectado en `"neko-ai"`, no hay un turno ni centinela activo, y la sesión cuenta con al menos una entrada en el feed o líneas capturadas en `PtyTap`
- **THEN** el botón rápido de changelog SHALL mostrarse habilitado y, al pulsarlo, SHALL enviar al arnés el prompt estandarizado con la fecha local (`YYYY-MM-DD`) para generar la propuesta `ProposeStep` de *append* hacia `"$HOME/CHANGELOG.md"`

#### Scenario: Deshabilitación preventiva sin conexión o sin actividad que documentar
- **WHEN** no hay shell conectado, existe un turno o centinela en curso, o la sesión carece por completo de mensajes en el feed y de líneas capturadas en `PtyTap`
- **THEN** el botón rápido de changelog SHALL permanecer deshabilitado evitando turnos vacíos o incoherentes

#### Scenario: Contención visual de comandos multilínea extensos en tarjetas HITL
- **WHEN** la propuesta devuelta por el modelo contiene un bloque de código o script multilínea extenso dentro de `.copilot-code-block`
- **THEN** el contenedor `.copilot-code-block` SHALL limitar su altura máxima mediante `max-height` con `overflow-y: auto` preservando visibles las acciones de la tarjeta (`Autorizar y Ejecutar`, `Editar`, `Insertar en terminal`, `Copiar`, `Omitir`) sin desbordar la vista lateral
