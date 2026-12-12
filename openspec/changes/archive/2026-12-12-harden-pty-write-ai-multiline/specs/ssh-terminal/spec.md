## ADDED Requirements

### Requirement: Motor de Escritura PTY Libre de Bloqueos
Toda escritura hacia el canal PTY (tecleo, pegado, inyección de historial, `cd` del explorador y comandos de NekoAI) SHALL pasar por una única ruta de escritura en Rust que: (a) trate una escritura que devuelve 0 bytes igual que `WouldBlock`, con espera y límite de reintentos acotado que termine en error descriptivo; (b) envíe payloads mayores a un umbral en fragmentos acotados, soltando el mutex de la Session entre fragmentos para que el lector PTY drene la salida; y (c) nunca se ejecute sobre los hilos async del runtime de Tauri, sino en hilos bloqueantes dedicados. Lo mismo SHALL aplicar a los comandos IPC que hacen I/O SSH bloqueante (`resize_ssh_pty`, `get_remote_sys_info`, `sftp_read_remote_history_paged`).

#### Scenario: Escritura devuelve cero bytes de forma sostenida
- **WHEN** el canal SSH devuelve 0 bytes escritos repetidamente
- **THEN** la escritura termina con un error de timeout acotado, sin bucle infinito, y la UI y demás pestañas siguen respondiendo

#### Scenario: Pegado grande no satura el transporte
- **WHEN** el operador pega con clic derecho un texto de varios KB en la terminal
- **THEN** el texto llega completo al shell remoto en fragmentos y la terminal sigue mostrando salida durante el envío

#### Scenario: Una Session degradada no congela la app
- **WHEN** una escritura a una Session queda esperando por un transporte degradado
- **THEN** otras pestañas, la ventana `"neko-ai"` y los comandos IPC siguen respondiendo

#### Scenario: Tecleo normal sin regresiones
- **WHEN** el operador escribe caracteres individuales en una sesión activa
- **THEN** los caracteres llegan al shell remoto con la misma latencia percibida y la sesión permanece abierta

## MODIFIED Requirements

### Requirement: Cierre de conexiones con pestaña y aplicación
El sistema SHALL liberar de forma ordenada la Session SSH asociada a un `terminal_id` cuando el usuario cierra esa pestaña de terminal, y SHALL liberar todas las Sessions SSH activas cuando se cierra la ventana o se sale de la aplicación. Al intentar cerrar una pestaña con sesión viva (`isConnected === true`), el sistema MUST solicitar confirmación mediante un diálogo de confirmación antes de proceder a la desconexión. Al ejecutar "Cerrar Todo", si existen conexiones vivas, el sistema MUST solicitar confirmación global una sola vez antes de cerrar todas las sesiones. La liberación de Sessions MUST completarse con espera acotada: si el mutex de una Session no puede adquirirse dentro del límite, el sistema MUST descartar esa Session sin bloquear el hilo de eventos de ventana ni impedir la salida del proceso.

#### Scenario: Confirmación al cerrar pestaña individual con sesión viva
- **WHEN** el usuario hace clic en el botón de cerrar (`x`) en una pestaña de terminal que tiene una conexión SSH activa (`isConnected === true`)
- **THEN** el sistema despliega el diálogo de confirmación glass. Si el usuario confirma, la sesión se libera y la pestaña se remueve; si cancela, la terminal permanece abierta

#### Scenario: Cerrar pestaña desconectada sin confirmación
- **WHEN** el usuario hace clic en el botón de cerrar (`x`) en una pestaña que ya está desconectada (`isConnected === false`)
- **THEN** la pestaña se cierra de inmediato sin solicitar confirmación

#### Scenario: Cerrar la aplicación con sesiones activas
- **WHEN** el usuario cierra la ventana de NekoSSH con una o más terminales conectadas
- **THEN** el sistema cierra todas las Sessions SSH activas antes de terminar el proceso

#### Scenario: Confirmación al cerrar todas las terminales
- **WHEN** el usuario activa la acción "Cerrar Todo" teniendo una o más terminales activas conectadas
- **THEN** el sistema presenta un único diálogo de confirmación global antes de cerrar todas las pestañas

#### Scenario: Cerrar la app con una Session colgada
- **WHEN** el usuario cierra NekoSSH mientras el mutex de una Session está retenido por una operación degradada
- **THEN** la ventana se cierra dentro del límite de espera acotado sin entrar en estado "No responde"
