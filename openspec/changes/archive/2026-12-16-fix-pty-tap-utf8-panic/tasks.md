**Surface types:** desktop-commands

## 0. Setup: Create Feature Branch (MANDATORY)

- [x] 0.1 Crear y posicionarse en la rama `feature/fix-pty-tap-utf8-panic` (`git checkout -b feature/fix-pty-tap-utf8-panic`)
- [x] 0.2 Verificar rama actual (`git branch --show-current`) y árbol limpio antes de tocar código

## 1. Fix UTF-8 en `strip_echo_plumbing` (TDD)

- [x] 1.1 Escribir tests que fallen en `app/src-tauri/src/ai/pty_tap.rs`: eco con tildes (`ó`, `ú`, `ñ`) y emojis (`🚀`) antes de `;__neko_rc=$?;printf`, eco partido en sufijo parcial tras multibyte, y caso exacto `echo "DNS: sin resolución aún"`
- [x] 1.2 Implementar `compact_byte_to_orig_byte` y corregir los 3 puntos en `strip_echo_plumbing` hasta pasar los tests

## 2. Blindaje del hilo lector PTY

- [x] 2.1 Proteger `pty_taps.process_chunk` en `emit_filtered_ssh_stdout` (`app/src-tauri/src/lib.rs`) con `std::panic::catch_unwind` y fallback a emitir `raw_output` intacto

## 3. Review and Update Existing Unit Tests (MANDATORY)

- [x] 3.1 Verificar que todos los tests existentes en `ai::pty_tap` y `lib.rs` siguen pasando sin regresiones

## 4. Run Unit Tests and Verify Local DB (MANDATORY)

- [x] 4.1 Ejecutar `cargo test` en `app/src-tauri` (todo en verde)
- [x] 4.2 Report `openspec/changes/fix-pty-tap-utf8-panic/reports/2026-12-16-step-4-unit-test-and-db-verification.md` (DB: N/A — sin persistencia en este change)

## 5. Desktop Commands Verification (MANDATORY - AGENT MUST EXECUTE)

- [x] 5.1 Verificar contra servidor SSH de pruebas (`root@161.97.142.252:22` si autorizado o harness PTY) que el comando exacto con `echo "DNS: sin resolución aún"` completa con `exit=0` sin congelar el lector PTY
- [x] 5.2 Report `openspec/changes/fix-pty-tap-utf8-panic/reports/2026-12-16-step-desktop-commands-verification.md`

## 6. Update Technical Documentation (MANDATORY)

- [x] 6.1 Verificar si `docs/project_scope.md` requiere nota sobre resiliencia UTF-8 en `PtyContextTap` y actualizar si aplica según `docs/documentation-standards.md`
