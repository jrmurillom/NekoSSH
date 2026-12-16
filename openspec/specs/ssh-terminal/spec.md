# ssh-terminal

## Purpose

Emulación de terminal interactiva con xterm.js, estilo Cyber-Sakura (acentos planos) y sesión SSH bidireccional vía backend Rust.
## Requirements
### Requirement: Emulación de Terminal Visual Cyber-Sakura
El sistema SHALL inicializar una terminal interactiva utilizando `xterm.js` y `xterm-addon-fit` con el estilo visual Cyber-Sakura (fondo oscuro opaco en el viewport de terminal, cursor block sakura parpadeante con acento de color plano, sin neon glow).

#### Scenario: Visualizar y autoajustar la terminal al redimensionar
- **WHEN** el usuario redimensiona la ventana principal del cliente NekoSSH
- **THEN** el sistema calcula las nuevas dimensiones y ajusta dinámicamente las filas y columnas de xterm.js de forma proporcional

### Requirement: Motor SSH en Rust y Flujo de Entrada/Salida
El sistema SHALL establecer una conexión SSH interactiva en el backend de Rust (usando el crate `ssh2` compilado con soporte nativo de Curvas Elípticas WinCNG `LIBSSH2_ECDSA_WINCNG` en Windows) a partir del perfil seleccionado y mantener un canal bidireccional asíncrono para enviar las pulsaciones de teclado del usuario y recibir la salida del shell remoto. Esa Session del PTY SHALL usarse para la terminal interactiva (y, si aplica, canales auxiliares como SFTP en la misma Session, sin un segundo login TCP). El sistema SHALL aplicar un cambio de directorio solicitado por el explorador (`cd` al PTY). El producto NO requiere sync automático del explorador tras `cd` tipado en la terminal. Cuando el perfil use autenticación por llave, el backend MUST autenticar usando el contenido de `private_key` del perfil (y passphrase si aplica): MUST materializar ese contenido solo en un archivo temporal efímero para la llamada a libssh2 y MUST eliminarlo tras el intento, sin depender de una ruta de llave gestionada por el usuario. Durante la fase de inicialización y handshake SSH, el motor MUST configurar una negociación criptográfica modular que soporte nativamente Curvas Elípticas (`ecdh-sha2-*`), Diffie-Hellman Group 14/16/GEX, Ciphers modernos (AES-GCM, ChaCha20, AES-CTR) y fallback CBC, garantizando compatibilidad universal con servidores ultra-modernos (OpenSSH 10 / Debian 13) y legacy sin fallos prematuros de intercambio de claves (`Session(-5)`).

#### Scenario: Conectar y emitir comandos con éxito
- **WHEN** el usuario selecciona un perfil en la barra lateral y hace clic en Conectar
- **THEN** el backend de Rust valida las credenciales, inicia la sesión interactiva, abre un canal PTY y transmite la respuesta del shell a xterm.js en el frontend

#### Scenario: Aplicar cd desde el explorador
- **WHEN** el frontend solicita cambiar al path remoto P en la terminal activa
- **THEN** el sistema envía al PTY un `cd` válido hacia P (con escaping adecuado)

#### Scenario: Escribir en la terminal no cierra la sesión
- **WHEN** el usuario escribe caracteres en el PTY con sesión activa
- **THEN** la conexión permanece abierta y los caracteres llegan al shell remoto

#### Scenario: Autenticar con llave desde material persistido
- **WHEN** el usuario conecta un perfil con auth por llave y `private_key` poblado
- **THEN** el backend autentica la sesión usando ese contenido (vía archivo temporal efímero) y propaga un error descriptivo si la autenticación falla

#### Scenario: Rechazar conexión sin material de llave
- **WHEN** el perfil indica auth por llave pero `private_key` está vacío o ausente
- **THEN** la conexión MUST abortarse con un error claro indicando que falta la llave privada configurada

#### Scenario: Negociación exitosa con servidor moderno
- **WHEN** el cliente conecta a un servidor SSH moderno con soporte de algoritmos elípticos
- **THEN** el motor negocia prioritariamente Curve25519 y AES-GCM/CTR sin degradar la seguridad

#### Scenario: Negociación exitosa con servidor empresarial o cPanel
- **WHEN** el cliente conecta a un servidor con configuración restringida a Diffie-Hellman Group Exchange o cifrados CBC
- **THEN** el handshake SSH completa con éxito utilizando los algoritmos de compatibilidad ordenados al final de la lista, sin arrojar error `Session(-5)`

#### Scenario: Negociación exitosa con servidor OpenSSH 10 con Curvas Elípticas obligatorias
- **WHEN** el cliente conecta a un servidor moderno (ej. OpenSSH 10 en Debian 13 en `54.177.128.80`) que deshabilitó Diffie-Hellman finito
- **THEN** el backend de libssh2 negocia exitosamente ECDH (`ecdh-sha2-nistp256`) sin arrojar `Session(-5)` y completa la autenticación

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

### Requirement: Aviso de sesión SSH desconectada
Cuando la Session SSH asociada a una pestaña de terminal termina de forma no solicitada por el usuario (EOF, error de transporte, cierre remoto), el sistema SHALL mostrar en el viewport de esa terminal un mensaje claro de desconexión e indicar que puede reconectar con **Ctrl+R**. El indicador de estado de la pestaña (dot + texto) SHALL pasar a un estado de desconectado (o error, si el cierre fue por fallo de conexión).

#### Scenario: Sesión muerta por el servidor
- **WHEN** el backend emite el evento de cierre/error para un `terminal_id` que estaba conectado
- **THEN** la terminal muestra un aviso de desconexión que incluye la pista de Ctrl+R, marca `isConnected` en falso y actualiza el indicador a desconectado (o error)

#### Scenario: Cierre voluntario de pestaña
- **WHEN** el usuario cierra la pestaña de terminal
- **THEN** el sistema no presenta el flujo de “Ctrl+R para reconectar” como acción disponible (la pestaña deja de existir)

### Requirement: Reconexión manual con Ctrl+R
El sistema SHALL permitir reconectar la misma pestaña de terminal con el mismo perfil de conexión cuando el usuario pulsa **Ctrl+R** y esa pestaña está desconectada. Mientras la sesión esté activa, Ctrl+R NO MUST interceptarse como reconexión (debe poder llegar al shell remoto). La reconexión SHALL reutilizar el `terminal_id` de la pestaña y el perfil asociado a ella. El sistema SHALL evitar lanzar dos reconexiones concurrentes sobre la misma pestaña.

#### Scenario: Reconectar tras desconexión
- **WHEN** la pestaña está desconectada y el usuario pulsa Ctrl+R
- **THEN** el sistema inicia de nuevo la sesión SSH con el perfil de esa pestaña, actualiza el indicador a conectando y, si tiene éxito, a conectado

#### Scenario: Ctrl+R con sesión viva
- **WHEN** la pestaña está conectada y el usuario pulsa Ctrl+R
- **THEN** el cliente no dispara el flujo de reconexión NekoSSH (la pulsación no se consume como reconnect)

#### Scenario: Indicador durante reconexión
- **WHEN** el usuario inicia reconexión con Ctrl+R
- **THEN** el indicador bajo la pestaña refleja estado de conectando hasta el resultado (conectado o error)

### Requirement: Auto-copiar selección en la terminal
Cuando el usuario selecciona texto en el viewport xterm de una sesión, el sistema SHALL copiar automáticamente ese texto al clipboard del sistema vía la API nativa de clipboard de Tauri (plugin clipboard-manager). Una selección vacía NO MUST escribir al clipboard. Ctrl+C NO MUST redefinirse como copiar: MUST seguir disponible para el shell remoto (interrupt). El producto NO MUST depender del prompt de permiso de `navigator.clipboard` del WebView para este gesto.

#### Scenario: Copiar al soltar selección
- **WHEN** el usuario selecciona uno o más caracteres visibles en el emulador xterm
- **THEN** el texto seleccionado queda en el clipboard del sistema

#### Scenario: Selección vacía
- **WHEN** no hay texto seleccionado en el emulador
- **THEN** el sistema no sobrescribe el clipboard por este gesto

#### Scenario: Ctrl+C no es copy de producto
- **WHEN** el usuario pulsa Ctrl+C con sesión SSH activa
- **THEN** el cliente no consume la pulsación como “copiar selección”; el comportamiento hacia el remoto permanece el de interrupt/input normal

#### Scenario: Sin prompt de permiso WebView al copiar
- **WHEN** el usuario selecciona texto en la terminal dentro de la app Tauri
- **THEN** la copia al clipboard del SO ocurre sin diálogo de permiso del WebView por `navigator.clipboard`

### Requirement: Pegar con clic derecho y strip del final
El clic derecho sobre el viewport xterm de una terminal SHALL pegar el contenido del clipboard hacia el PTY (mismo canal de entrada que el teclado), leyendo el clipboard con la API nativa de Tauri (plugin clipboard-manager). Antes de enviar, el sistema MUST eliminar únicamente saltos de línea y/o whitespace **al final** del texto pegado (p. ej. `\n`, `\r`, `\r\n`, espacios/tabs finales). Los saltos de línea en medio del texto MUST conservarse. Este gesto NO MUST abrir un menú contextual en la terminal. El producto NO MUST depender del prompt de permiso de `navigator.clipboard` del WebView para este gesto.

#### Scenario: Pegar con clic derecho
- **WHEN** el usuario hace clic derecho en el canvas de la terminal con texto en el clipboard
- **THEN** ese texto (tras el strip del final) se envía al PTY como input

#### Scenario: Quitar Enter solo al final
- **WHEN** el clipboard contiene `ls -la` seguido de un salto de línea final
- **THEN** al pegar con clic derecho se envía `ls -la` sin el salto final

#### Scenario: Multilínea interna intacta
- **WHEN** el clipboard contiene varias líneas con Enter entre ellas y opcionalmente Enter al final
- **THEN** los Enter entre líneas se conservan y solo se elimina el trailing del final del texto completo

#### Scenario: Sin menú contextual en terminal
- **WHEN** el usuario hace clic derecho en el viewport xterm
- **THEN** no aparece un menú contextual de chrome; se realiza el paste (o nada si el clipboard no se puede leer)

#### Scenario: Sin prompt de permiso WebView al pegar
- **WHEN** el usuario hace clic derecho para pegar en la terminal dentro de la app Tauri
- **THEN** la lectura del clipboard del SO ocurre sin diálogo de permiso del WebView por `navigator.clipboard`

### Requirement: Cierre y reconexión a nivel de contexto
Al cerrar una pestaña de terminal, el sistema SHALL liberar la Session del shell padre y las de todos los shells hijos del contexto. La reconexión con Ctrl+R en un contexto desconectado SHALL reestablecer el shell padre (mismo perfil y `terminal_id` de padre); los hijos previos MUST NOT restaurarse automáticamente tras la reconexión del padre.

#### Scenario: Cerrar pestaña libera todas las Sessions del contexto
- **WHEN** el usuario confirma el cierre de una pestaña con padre e hijos conectados
- **THEN** el backend cierra todos los `terminal_id` del contexto antes de remover la pestaña

#### Scenario: Reconectar contexto sin revivir hijos
- **WHEN** el contexto está desconectado tras caída del padre y el usuario pulsa Ctrl+R
- **THEN** el sistema reconecta solo el padre y el layout vuelve a una celda (sin recrear hijos automáticamente)

#### Scenario: Confirmación al cerrar pestaña con cualquier Session viva
- **WHEN** el usuario intenta cerrar la pestaña y el padre o algún hijo tiene `isConnected === true`
- **THEN** el sistema MUST mostrar el diálogo de confirmación glass antes de desconectar el contexto

### Requirement: Capacidad y Retención de Buffer de Scrollback
El sistema SHALL configurar cada instancia del emulador `Terminal` con una capacidad de retención de scrollback de al menos 10,000 líneas (`scrollback: 10000`). Todas las terminales creadas en el frontend (tanto el shell principal como cualquier shell secundario o hijo en el contexto de pestaña) MUST preservar hasta 10,000 líneas de historial acumulado en el buffer para permitir la inspección de salidas extensas de comandos y logs remotos sin truncamiento prematuro.

#### Scenario: Retención de salida extensa superior a 1,000 líneas
- **WHEN** un comando en el shell remoto emite una salida continua que excede las 1,000 líneas (por ejemplo `tail -n2000`)
- **THEN** el buffer del emulador retiene la totalidad de las 2,000 líneas y el usuario puede desplazarse hacia arriba hasta el inicio de dicha salida sin pérdida de datos

#### Scenario: Límite máximo de buffer fijado en 10,000 líneas
- **WHEN** la salida continua del shell remoto excede las 10,000 líneas en el buffer
- **THEN** el emulador xterm.js descarta de forma circular únicamente las líneas que exceden las 10,000 líneas retenidas en el historial previo, garantizando estabilidad y consumo de memoria controlado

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

### Requirement: Resiliencia UTF-8 y Protección de Hilo en el Lector PTY
El filtro de salida `PtyTapRegistry::process_chunk` y la ocultación de eco (`strip_echo_plumbing`) SHALL manejar de forma segura cualquier cadena UTF-8 válida (incluidos caracteres multibyte como tildes, `ñ` o emojis) antes, durante y al final de los marcadores de eco sin provocar `panic!` por desalineación entre índices de bytes y de caracteres. Adicionalmente, `emit_filtered_ssh_stdout` en el hilo lector PTY SHALL proteger la llamada al filtro mediante `catch_unwind` de modo que, ante un fallo inesperado de parseo, emita la salida cruda intacta hacia `xterm.js` y mantenga vivo el canal de lectura SSH.

#### Scenario: Comando plano con tildes y eñes no congela el lector PTY
- **WHEN** NekoAI ejecuta un comando de una línea con caracteres UTF-8 multibyte (ej. `echo "DNS: sin resolución aún"`) y el servidor devuelve el eco junto al marcador `;__neko_rc=$?;printf`
- **THEN** `strip_echo_plumbing` oculta el sufijo interno sin `panic!`, la salida visible llega íntegra a `xterm.js` y el centinela resuelve con el `exit_code` real

#### Scenario: Paquete partido justo en el eco con prefijo parcial multibyte
- **WHEN** un paquete TCP termina con caracteres UTF-8 multibyte seguidos de un prefijo parcial de `;__neko_rc=$?;printf`
- **THEN** el escaneo de prefijo parcial respeta las fronteras de carácter UTF-8 sin `panic!` y retiene únicamente el prefijo parcial

