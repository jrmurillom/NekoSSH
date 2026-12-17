# Verificación Paso 6 — Desktop Commands & Arnés Rust

- **Fecha:** 2026-12-16
- **Change:** `ai-session-changelog-shortcut`
- **Rama:** `feature/ai-session-changelog-shortcut`
- **Surface type:** `desktop-commands`

## Escenarios verificados mediante harness Rust

1. **`PromptAssembler::assemble_system_prompt` (`ai::prompt::tests::incluye_estandar_changelog_de_sesion`):**
   - Verifica que `HARNESS_CONSTITUTION` incluya la sección `ESTÁNDAR DE CHANGELOG DE SESIÓN`.
   - Verifica presencia de formato `## [YYYY-MM-DD]`, ruta `"$HOME/CHANGELOG.md"` idempotente, secciones `Problema` / `Prevención` (incidentes) y `Paquetes` / `Comandos útiles` (instalaciones).

2. **`HarnessOrchestrator::execute_turn` + `CommandRiskGuard` + `multiline_transport::classify_transport` (`ai::orchestrator::tests::propuesta_changelog_exige_hitl_y_usa_transporte_multilinea`):**
   - Ejecutado en `ExecutionMode::Flexible` con `FakeAiDriver` proponiendo:
     `[ -f "$HOME/CHANGELOG.md" ] || printf '# CHANGELOG\n\n' > "$HOME/CHANGELOG.md"` + `cat << 'EOF' >> "$HOME/CHANGELOG.md"`.
   - Resultado observado:
     - `auto_approved_read_only == false` (no se auto-ejecuta ni siquiera en modo Flexible).
     - `CommandRiskGuard` eleva el riesgo propuesto de `ReadOnly` a `RiskLevel::ConfigChange`.
     - `multiline_transport::classify_transport` clasifica el bloque como `TransportKind::Multiline`.
     - El `system_prompt` enviado al driver incluye `ESTÁNDAR DE CHANGELOG DE SESIÓN`.

## Resultado

- Todos los contratos IPC y de seguridad del arnés verificados en verde (`exit=0`).
