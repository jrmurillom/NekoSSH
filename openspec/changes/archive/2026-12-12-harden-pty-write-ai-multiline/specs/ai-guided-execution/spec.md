## MODIFIED Requirements

### Requirement: Interrupción en Vivo (Ctrl+C) y Desarme Determinista de Centinela
Mientras exista un comando del arnés en ejecución esperando su centinela en el PTY, el sistema SHALL proveer un control directo de interrupción (`Ctrl+C`) desde `"neko-ai"` que aborte el comando sin dejar la interfaz ni la FSM bloqueadas esperando un marcador cancelado por `SIGINT`. El desarme del centinela y la transición de FSM MUST ocurrir antes y con independencia del resultado de la escritura al PTY; si la escritura falla o expira, el sistema MUST reportar el error al operador sin dejar `"neko-ai"` en estado de ejecución. La secuencia enviada MUST liberar también un prompt secundario (`PS2`) pendiente de un bloque incompleto, y la limpieza del archivo efímero de transporte multilínea MUST intentarse best-effort.

#### Scenario: Envío de SIGINT y freno inmediato a HaltedOnError
- **WHEN** el operador pulsa **Interrumpir (Ctrl+C)** mientras corre un paso de Fase 3
- **THEN** el backend SHALL limpiar inmediatamente `active_sentinel` en `PtyTapRegistry`, transicionar la FSM a `HaltedOnError` con `exit_code = 130` conservando el índice y el resto del plan, y escribir `\x03` en el PTY correspondiente

#### Scenario: Interrupción con PTY degradado
- **WHEN** el operador pulsa **Interrumpir (Ctrl+C)** y la escritura al PTY falla o expira
- **THEN** el centinela queda desarmado, `"neko-ai"` sale del estado "Ejecutando comando en terminal…" y se muestra el error de escritura

#### Scenario: Interrupción con Bash atrapado en PS2
- **WHEN** el operador pulsa **Interrumpir (Ctrl+C)** mientras el shell remoto espera la continuación de un bloque (`> `)
- **THEN** el shell vuelve a su prompt principal y la terminal acepta nuevos comandos
