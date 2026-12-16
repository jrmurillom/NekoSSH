## ADDED Requirements

### Requirement: Resiliencia UTF-8 y Protección de Hilo en el Lector PTY
El filtro de salida `PtyTapRegistry::process_chunk` y la ocultación de eco (`strip_echo_plumbing`) SHALL manejar de forma segura cualquier cadena UTF-8 válida (incluidos caracteres multibyte como tildes, `ñ` o emojis) antes, durante y al final de los marcadores de eco sin provocar `panic!` por desalineación entre índices de bytes y de caracteres. Adicionalmente, `emit_filtered_ssh_stdout` en el hilo lector PTY SHALL proteger la llamada al filtro mediante `catch_unwind` de modo que, ante un fallo inesperado de parseo, emita la salida cruda intacta hacia `xterm.js` y mantenga vivo el canal de lectura SSH.

#### Scenario: Comando plano con tildes y eñes no congela el lector PTY
- **WHEN** NekoAI ejecuta un comando de una línea con caracteres UTF-8 multibyte (ej. `echo "DNS: sin resolución aún"`) y el servidor devuelve el eco junto al marcador `;__neko_rc=$?;printf`
- **THEN** `strip_echo_plumbing` oculta el sufijo interno sin `panic!`, la salida visible llega íntegra a `xterm.js` y el centinela resuelve con el `exit_code` real

#### Scenario: Paquete partido justo en el eco con prefijo parcial multibyte
- **WHEN** un paquete TCP termina con caracteres UTF-8 multibyte seguidos de un prefijo parcial de `;__neko_rc=$?;printf`
- **THEN** el escaneo de prefijo parcial respeta las fronteras de carácter UTF-8 sin `panic!` y retiene únicamente el prefijo parcial
