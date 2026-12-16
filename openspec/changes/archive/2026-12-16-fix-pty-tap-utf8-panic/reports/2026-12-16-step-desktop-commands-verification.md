# Paso 5 — Verificación de comandos en vivo (UTF-8 en lector PTY)

**Fecha:** 2026-12-16
**Change:** `fix-pty-tap-utf8-panic`
**Rama:** `feature/fix-pty-tap-utf8-panic`
**Servidor de pruebas:** `root@161.97.142.252:22` (perfil `Test`)

## Evidencia ejecutada

Se ejecutó un harness temporal sobre `app_lib` (`PtyWriter`, `LiveSshSink`, `PtyTapRegistry`) conectado por SSH real a `root@161.97.142.252:22`:

| Caso | Resultado observado |
|---|---|
| Comando plano con tildes (`... \|\| echo "DNS: sin resolución aún"`) | `exit=0`, salida capturada íntegra (`certbot 5.12.0` + `161.97.142.252 excalidraw.zenit.rocks`), marcador oculto, hilo lector vivo. |
| Comando posterior con `ñ`, tilde y emoji (`echo ñandú 🚀`) | `exit=0`, salida capturada `"echo ñandú 🚀\nñandú 🚀"`, sin `panic!` ni congelamiento. |

El harness temporal fue eliminado tras la prueba.
