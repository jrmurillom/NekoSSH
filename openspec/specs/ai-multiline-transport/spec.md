# ai-multiline-transport

## Purpose

Transporte determinista de comandos autorizados de NekoAI hacia el PTY: clasificación plano/multilínea en Rust, staging SFTP efímero, fallback Base64, selección segura source/subshell, traza limpia en terminal y badge en la tarjeta HITL.

## Requirements

### Requirement: Clasificación Determinista de Transporte de Comandos de NekoAI
El backend SHALL decidir el transporte de todo comando autorizado de NekoAI (paso directo, lectura auto-aprobada, paso de plan o rollback) con una función pura en Rust, sin intervención del modelo de IA. Un comando SHALL clasificarse como **plano** si, tras recortar espacios y `;` finales, no contiene `\n` y mide menos de 512 bytes; en cualquier otro caso SHALL clasificarse como **multilínea**. La clasificación SHALL evaluarse sobre el texto final que realmente se ejecuta (incluida la edición inline del operador).

#### Scenario: Comando de una línea corto viaja plano
- **WHEN** el operador autoriza `docker compose -f /opt/langflow/docker-compose.yml ps`
- **THEN** el comando se inyecta literal en el PTY con el centinela actual y se ve completo en la terminal

#### Scenario: Heredoc multilínea viaja por transporte multilínea
- **WHEN** el operador autoriza un `cat <<'EOF' > /root/CHANGELOG.md ... EOF` de 58 líneas
- **THEN** el backend lo clasifica como multilínea y no lo inyecta línea por línea en el PTY

#### Scenario: Una línea de 512 bytes o más viaja por transporte multilínea
- **WHEN** el comando no contiene saltos de línea pero mide 512 bytes o más
- **THEN** el backend lo clasifica como multilínea

#### Scenario: La edición inline reclasifica
- **WHEN** el operador edita un comando plano y le agrega varias líneas antes de autorizar
- **THEN** la clasificación se recalcula sobre el texto editado y se usa el transporte multilínea

### Requirement: Staging SFTP Efímero para Bloques Multilínea
Para un comando multilínea, el backend SHALL subir el script por SFTP sobre la misma Session del PTY a `/tmp/.neko_step_<nonce>.sh` con permisos `0600`, y SHALL inyectar en el PTY una única línea que lo ejecute en el shell vivo del operador, elimine el archivo (`rm -f`) independientemente del resultado y emita el centinela con el `exit_code` real del script. El archivo efímero MUST NOT permanecer en el servidor tras completarse, fallar o interrumpirse el paso.

#### Scenario: Escritura exitosa de archivo largo
- **WHEN** se ejecuta por transporte multilínea un heredoc que crea `/root/CHANGELOG.md`
- **THEN** el archivo destino se crea completo con el contenido exacto, el centinela reporta `exit=0` y `/tmp/.neko_step_<nonce>.sh` ya no existe

#### Scenario: El script falla
- **WHEN** el script multilínea termina con código distinto de cero
- **THEN** el centinela reporta ese código, el flujo de fallo/rescate existente se activa y el archivo efímero se elimina

#### Scenario: Conserva el contexto del shell
- **WHEN** un script multilínea sin `exit`, `exec` ni `set -e` de nivel superior ejecuta `cd /opt/langflow`
- **THEN** el shell interactivo del operador queda en `/opt/langflow` al terminar (ejecución por *source*)

### Requirement: Selección Segura entre Source y Subshell
El backend SHALL ejecutar el script efímero en un subshell (`sh`/`bash` del PATH) en lugar de *source* cuando el script contenga, fuera de comillas y de cuerpos de heredoc, alguno de: una palabra `exit` en posición de comando, `exec`, `set -e`, `set -o errexit` o `set -euo`. En los demás casos SHALL usar *source* (`.`).

#### Scenario: Script con exit no cierra la sesión
- **WHEN** el script multilínea contiene `exit 1` en posición de comando
- **THEN** se ejecuta en subshell, el centinela reporta `exit=1` y la sesión SSH del operador permanece abierta

#### Scenario: La palabra exit dentro del contenido de un heredoc no fuerza subshell
- **WHEN** la palabra `exit` aparece solo dentro del cuerpo de un heredoc citado (`<<'EOF'`)
- **THEN** el script se ejecuta por *source*

### Requirement: Fallback Base64 Dosificado sin SFTP
Si la apertura de SFTP o la subida del script efímero fallan, el backend SHALL caer automáticamente a un transporte de una sola línea POSIX que reconstruya el script en `/tmp/.neko_step_<nonce>.sh` desde Base64 (sin saltos de línea ni tabuladores en lo inyectado), enviado en fragmentos acotados, y luego aplique la misma ejecución, limpieza y centinela del staging SFTP.

#### Scenario: Servidor sin subsistema SFTP
- **WHEN** el servidor rechaza el subsistema SFTP y el operador autoriza un bloque multilínea
- **THEN** el backend usa el fallback Base64, el archivo destino se crea correctamente y el centinela reporta el código real

### Requirement: Traza Limpia en Terminal y Badge en la Tarjeta HITL
Durante un transporte multilínea, la terminal SHALL mostrar una línea `# [NekoAI] Ejecutando bloque multilínea (N líneas)` seguida de la salida real del script, y SHALL ocultar el eco interno del transporte (ruta efímera, Base64, limpieza y centinela). La tarjeta HITL de `"neko-ai"` SHALL mostrar el comando completo legible y un badge `Bloque multilínea seguro · N líneas` calculado con una función espejo de la regla del backend, recalculada al editar.

#### Scenario: Terminal sin eco de PS2
- **WHEN** se ejecuta un heredoc de 58 líneas por transporte multilínea
- **THEN** la terminal no muestra prompts `> ` repetidos ni el contenido Base64, sino la línea de traza y la salida del script

#### Scenario: Badge visible antes de autorizar
- **WHEN** la tarjeta HITL presenta un comando multilínea
- **THEN** muestra el badge con el número de líneas y el comando completo; con un comando plano el badge no aparece
