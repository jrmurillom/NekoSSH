## ADDED Requirements

### Requirement: Estándar de CHANGELOG.md Acumulativo de Sesión en PromptAssembler
La constitución operativa del arnés (`PromptAssembler` / `HARNESS_CONSTITUTION`) SHALL definir el formato estándar de bitácora histórica de sesión para solicitudes de `CHANGELOG.md`, asegurando trazabilidad de alto nivel acumulativa en `"$HOME/CHANGELOG.md"` sin marcas horarias minuto a minuto ni exposición de secretos, con prioridad limpia sobre fases pendientes de plan o error.

#### Scenario: Estructura adaptativa según tipo de intervención y creación idempotente
- **WHEN** el operador solicita registrar el changelog de la sesión (mediante el atajo rápido o por instrucción directa) tras resolver un incidente/bug o realizar una instalación/configuración
- **THEN** el arnés SHALL instruir al proveedor a responder mediante `ProposeStep` con un comando que cree `# CHANGELOG` si `"$HOME/CHANGELOG.md"` no existe y agregue al final (`>> "$HOME/CHANGELOG.md"`) una entrada encabezada por `## [YYYY-MM-DD] <Título>` con secciones útiles verificadas en la sesión (Problema, Solución, Pasos clave, Prevención y Backups para bugs; o Paquetes, Ubicaciones, Procesos, Comandos útiles `start`/`stop`/validaciones y Backups para instalaciones), sin inventar datos ni incluir credenciales

#### Scenario: Cierre limpio incluso desde fases PlanAndDebate o HaltedOnError
- **WHEN** la sesión se encuentra en `PlanAndDebate` o `HaltedOnError` y el operador solicita generar el `CHANGELOG.md` de lo trabajado
- **THEN** el modelo SHALL priorizar la redacción de la propuesta `ProposeStep` hacia `"$HOME/CHANGELOG.md"` sometiéndola obligatoriamente a auditoría de riesgo (`ConfigChange`) y autorización HITL humana antes de ejecutar en el servidor
