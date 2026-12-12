//! Transporte determinista de comandos autorizados de NekoAI hacia el PTY.
//!
//! La decisión plano/multilínea la toma Rust con una regla pura (nunca el modelo):
//! - Plano: una línea y < 512 bytes → se inyecta literal con el centinela.
//! - Multilínea: se sube el script por SFTP a `/tmp/.neko_step_<nonce>.sh` (0600) y se ejecuta
//!   con una sola línea en el shell vivo; fallback Base64 si SFTP no está disponible.

use std::collections::{HashMap, VecDeque};
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use ssh2::{OpenFlags, OpenType};
use tauri::{AppHandle, Manager};

use super::pty_tap::wrap_command_with_sentinel;
use super::risk_guard::{split_command_segments, tokenize_shell_segment};
use crate::pty_write_policy::{PtyWritePolicy, StallBudget};
use crate::LiveSsh;

/// Umbral de bytes a partir del cual una sola línea se trata como multilínea.
pub const MULTILINE_BYTES_THRESHOLD: usize = 512;
const STAGING_DIR: &str = "/tmp";
const STAGING_PREFIX: &str = ".neko_step_";
const FALLBACK_ECHO_HEAD: &str = "(umask 077; printf";
const SUBSHELL_LAUNCHER: &str = "\"${BASH:-sh}\"";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportKind {
    Plain,
    Multiline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecMode {
    /// `. script` — conserva `cwd` y variables del shell del operador.
    Source,
    /// `"${BASH:-sh}" script` — aísla `exit`/`exec`/`set -e` del shell del operador.
    Subshell,
}

/// Recorta espacios y `;` finales igual que el envoltorio de centinela.
pub fn normalize_command(command: &str) -> &str {
    command.trim().trim_end_matches(';').trim()
}

/// Regla pura de clasificación de transporte.
pub fn classify_transport(command: &str) -> TransportKind {
    let cmd = normalize_command(command);
    if !cmd.contains('\n') && cmd.len() < MULTILINE_BYTES_THRESHOLD {
        TransportKind::Plain
    } else {
        TransportKind::Multiline
    }
}

pub fn count_script_lines(command: &str) -> usize {
    normalize_command(command).lines().count().max(1)
}

pub fn staged_script_path(nonce: &str) -> String {
    format!("{}/{}{}.sh", STAGING_DIR, STAGING_PREFIX, nonce)
}

/// Contenido del script efímero: autoeliminación + traza visible + script del operador.
/// En Linux el archivo abierto sigue legible tras `rm`, así que también se limpia ante `Ctrl+C`.
pub fn build_staged_script(command: &str, nonce: &str) -> String {
    let cmd = normalize_command(command);
    format!(
        "rm -f -- '{path}'\nprintf '%s\\n' '# [NekoAI] Ejecutando bloque multilínea ({lines} líneas)'\n{cmd}\n",
        path = staged_script_path(nonce),
        lines = count_script_lines(cmd),
        cmd = cmd,
    )
}

fn launcher_for(mode: ExecMode, path: &str) -> String {
    match mode {
        ExecMode::Source => format!(". '{}'", path),
        ExecMode::Subshell => format!("{} '{}'", SUBSHELL_LAUNCHER, path),
    }
}

/// Línea única que ejecuta el script ya subido y emite el centinela con su código real.
pub fn build_exec_line(nonce: &str, mode: ExecMode) -> String {
    wrap_command_with_sentinel(&launcher_for(mode, &staged_script_path(nonce)), nonce)
}

/// Línea única de fallback: reconstruye el script desde Base64 (sin `\n` ni `\t`) y lo ejecuta.
pub fn build_base64_fallback_line(staged_content: &str, nonce: &str, mode: ExecMode) -> String {
    let path = staged_script_path(nonce);
    let encoded = base64_encode(staged_content.as_bytes());
    let cmd = format!(
        "{head} '%s' '{b64}' | base64 -d > '{path}') && {launch}",
        head = FALLBACK_ECHO_HEAD,
        b64 = encoded,
        path = path,
        launch = launcher_for(mode, &path),
    );
    wrap_command_with_sentinel(&cmd, nonce)
}

/// Prefijos de eco del transporte multilínea que `pty_tap` debe ocultar en la terminal.
pub fn multiline_echo_heads(nonce: &str) -> [String; 3] {
    let path = staged_script_path(nonce);
    [
        launcher_for(ExecMode::Source, &path),
        launcher_for(ExecMode::Subshell, &path),
        FALLBACK_ECHO_HEAD.to_string(),
    ]
}

/// Base64 estándar (RFC 4648) con relleno `=`.
pub fn base64_encode(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[((triple >> 18) & 0x3F) as usize] as char);
        out.push(ALPHABET[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

// --- Selección source/subshell ---

/// Devuelve `true` si el script debe correr en subshell para no cerrar el shell del operador.
/// Política conservadora: ante cualquier duda de parseo, subshell.
pub fn requires_subshell(script: &str) -> bool {
    let Some(code) = strip_heredoc_bodies(normalize_command(script)) else {
        return true;
    };
    let Some(code) = strip_comments_checking_quotes(&code) else {
        return true;
    };
    for seg in split_command_segments(&code) {
        let tokens = tokenize_shell_segment(&seg.text);
        let mut words = tokens
            .iter()
            .map(|t| t.value.trim_start_matches(['(', '{']).to_string())
            .filter(|w| !w.is_empty())
            .skip_while(|w| {
                is_shell_keyword(w) || (w.contains('=') && !w.starts_with('-'))
            });
        let Some(verb) = words.next() else {
            continue;
        };
        match verb.as_str() {
            "exit" | "exec" | "logout" => return true,
            "set" => {
                let rest: Vec<String> = words.collect();
                let errexit_flag = rest
                    .iter()
                    .any(|w| w.starts_with('-') && !w.starts_with("--") && w[1..].contains('e'));
                let errexit_long = rest.windows(2).any(|p| p[0] == "-o" && p[1] == "errexit");
                if errexit_flag || errexit_long {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn is_shell_keyword(word: &str) -> bool {
    matches!(
        word,
        "{" | "}" | "(" | ")" | "then" | "do" | "else" | "elif" | "if" | "while" | "until" | "!" | "time"
    )
}

/// Elimina los cuerpos de heredocs. Devuelve `None` si algún heredoc queda sin terminador.
fn strip_heredoc_bodies(script: &str) -> Option<String> {
    let mut out: Vec<&str> = Vec::new();
    let mut pending: VecDeque<(String, bool)> = VecDeque::new();
    for line in script.lines() {
        if let Some((terminator, strip_tabs)) = pending.front() {
            let candidate = if *strip_tabs {
                line.trim_start_matches('\t')
            } else {
                line
            };
            if candidate.trim_end() == terminator {
                pending.pop_front();
            }
            continue;
        }
        out.push(line);
        pending.extend(find_heredoc_terminators(line));
    }
    if pending.is_empty() {
        Some(out.join("\n"))
    } else {
        None
    }
}

/// Extrae terminadores `<<WORD`, `<<-WORD`, `<<'WORD'` de una línea (fuera de comillas).
fn find_heredoc_terminators(line: &str) -> Vec<(String, bool)> {
    let chars: Vec<char> = line.chars().collect();
    let mut found = Vec::new();
    let mut i = 0usize;
    let mut in_single = false;
    let mut in_double = false;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\\' && !in_single {
            i += 2;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '"' && !in_single {
            in_double = !in_double;
        } else if !in_single && !in_double && ch == '<' && chars.get(i + 1) == Some(&'<') {
            if chars.get(i + 2) == Some(&'<') {
                i += 3; // here-string `<<<`
                continue;
            }
            let mut j = i + 2;
            let strip_tabs = chars.get(j) == Some(&'-');
            if strip_tabs {
                j += 1;
            }
            while j < chars.len() && chars[j] == ' ' {
                j += 1;
            }
            let mut word = String::new();
            if let Some(&q) = chars.get(j).filter(|c| **c == '\'' || **c == '"') {
                j += 1;
                while j < chars.len() && chars[j] != q {
                    word.push(chars[j]);
                    j += 1;
                }
                j += 1;
            } else {
                while j < chars.len()
                    && !chars[j].is_whitespace()
                    && !matches!(chars[j], ';' | '|' | '&' | ')' | '<' | '>')
                {
                    if chars[j] != '\\' {
                        word.push(chars[j]);
                    }
                    j += 1;
                }
            }
            if !word.is_empty() {
                found.push((word, strip_tabs));
            }
            i = j;
            continue;
        }
        i += 1;
    }
    found
}

/// Quita comentarios `#` al inicio de palabra (fuera de comillas). `None` si hay comillas sin cerrar.
fn strip_comments_checking_quotes(code: &str) -> Option<String> {
    let mut out = String::with_capacity(code.len());
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut in_comment = false;
    let mut prev = '\n';
    for ch in code.chars() {
        if in_comment {
            if ch == '\n' {
                in_comment = false;
                out.push(ch);
            }
            prev = ch;
            continue;
        }
        if escaped {
            escaped = false;
        } else if ch == '\\' && !in_single {
            escaped = true;
        } else if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '"' && !in_single {
            in_double = !in_double;
        } else if ch == '#' && !in_single && !in_double && (prev.is_whitespace() || prev == ';') {
            in_comment = true;
            prev = ch;
            continue;
        }
        out.push(ch);
        prev = ch;
    }
    if in_single || in_double {
        None
    } else {
        Some(out)
    }
}

// --- Staging remoto ---

/// Ruta efímera en vuelo por terminal, para limpieza best-effort ante `Ctrl+C`.
#[derive(Clone, Default)]
pub struct StagedScriptRegistry(Arc<Mutex<HashMap<String, String>>>);

impl StagedScriptRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&self, terminal_id: &str, path: String) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(terminal_id.to_string(), path);
    }

    pub fn take(&self, terminal_id: &str) -> Option<String> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(terminal_id)
    }
}

/// Sube el script por SFTP (misma Session) con `0600` y creación exclusiva (no sigue symlinks previos).
pub fn stage_script_via_sftp(
    app: &AppHandle,
    terminal_id: &str,
    live_arc: &Arc<Mutex<LiveSsh>>,
    remote_path: &str,
    content: &str,
) -> Result<(), String> {
    use crate::external_edit::{emit_pump, open_sftp, pump_pty};

    let sftp = open_sftp(app, terminal_id, live_arc)?;
    let policy = PtyWritePolicy::default();
    let mut pump_buf = [0u8; 4096];
    let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUSIVE;

    let mut file = {
        let mut budget = StallBudget::new(policy.max_stall_attempts);
        loop {
            let res = {
                let mut live = live_arc.lock().unwrap_or_else(|e| e.into_inner());
                let pumped = pump_pty(&mut live, &mut pump_buf);
                (sftp.open_mode(Path::new(remote_path), flags, 0o600, OpenType::File), pumped)
            };
            emit_pump(app, terminal_id, &res.1);
            match res.0 {
                Ok(f) => break f,
                Err(e) if crate::is_would_block_ssh(&e) && budget.on_stall() => {
                    std::thread::sleep(policy.retry_sleep);
                }
                Err(e) => return Err(format!("No se pudo crear {}: {}", remote_path, e)),
            }
        }
    };

    let bytes = content.as_bytes();
    let mut written = 0usize;
    let mut budget = StallBudget::new(policy.max_stall_attempts);
    while written < bytes.len() {
        let res = {
            let mut live = live_arc.lock().unwrap_or_else(|e| e.into_inner());
            let pumped = pump_pty(&mut live, &mut pump_buf);
            (file.write(&bytes[written..]), pumped)
        };
        emit_pump(app, terminal_id, &res.1);
        match res.0 {
            Ok(n) if n > 0 => {
                written += n;
                budget.on_progress();
            }
            Ok(_) => {
                if !budget.on_stall() {
                    return Err("Timeout subiendo script efímero (0 bytes)".to_string());
                }
                std::thread::sleep(policy.retry_sleep);
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                if !budget.on_stall() {
                    return Err("Timeout subiendo script efímero (WouldBlock)".to_string());
                }
                std::thread::sleep(policy.retry_sleep);
            }
            Err(e) => return Err(format!("Error escribiendo script efímero: {}", e)),
        }
    }

    let mut budget = StallBudget::new(policy.max_stall_attempts);
    loop {
        let res = {
            let mut live = live_arc.lock().unwrap_or_else(|e| e.into_inner());
            let pumped = pump_pty(&mut live, &mut pump_buf);
            (file.flush(), pumped)
        };
        emit_pump(app, terminal_id, &res.1);
        match res.0 {
            Ok(()) => break,
            Err(e) if e.kind() == ErrorKind::WouldBlock && budget.on_stall() => {
                std::thread::sleep(policy.retry_sleep);
            }
            Err(e) => return Err(format!("Error sincronizando script efímero: {}", e)),
        }
    }
    drop(file);
    Ok(())
}

/// Construye la línea a inyectar en el PTY según la regla determinista de transporte.
pub async fn prepare_dispatch_line(
    app: &AppHandle,
    ssh_state: &crate::SshConnections,
    terminal_id: &str,
    command: &str,
    nonce: &str,
) -> Result<String, String> {
    let cmd = normalize_command(command);
    let registry = app.try_state::<StagedScriptRegistry>();
    if classify_transport(cmd) == TransportKind::Plain {
        if let Some(reg) = &registry {
            let _ = reg.take(terminal_id);
        }
        return Ok(wrap_command_with_sentinel(cmd, nonce));
    }

    let mode = if requires_subshell(cmd) {
        ExecMode::Subshell
    } else {
        ExecMode::Source
    };
    let path = staged_script_path(nonce);
    let content = build_staged_script(cmd, nonce);
    if let Some(reg) = &registry {
        reg.set(terminal_id, path.clone());
    }

    let live_arc = ssh_state
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(terminal_id)
        .cloned()
        .ok_or_else(|| "No hay sesión SSH activa para esta terminal".to_string())?;

    let app_bg = app.clone();
    let tid = terminal_id.to_string();
    let path_bg = path.clone();
    let content_bg = content.clone();
    let staged = tauri::async_runtime::spawn_blocking(move || {
        stage_script_via_sftp(&app_bg, &tid, &live_arc, &path_bg, &content_bg)
    })
    .await;

    match staged {
        Ok(Ok(())) => Ok(build_exec_line(nonce, mode)),
        _ => Ok(build_base64_fallback_line(&content, nonce, mode)),
    }
}

/// Limpieza best-effort del script efímero en vuelo (hilo aparte, nunca bloquea al llamador).
pub fn cleanup_staged_script_best_effort(
    app: &AppHandle,
    ssh_state: &crate::SshConnections,
    terminal_id: &str,
) {
    let Some(path) = app
        .try_state::<StagedScriptRegistry>()
        .and_then(|reg| reg.take(terminal_id))
    else {
        return;
    };
    let Some(live_arc) = ssh_state
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(terminal_id)
        .cloned()
    else {
        return;
    };
    let app_bg = app.clone();
    let tid = terminal_id.to_string();
    std::thread::spawn(move || {
        crate::external_edit::sftp_unlink_best_effort(&app_bg, &tid, &live_arc, &path);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clasifica_plano_y_multilinea_de_forma_determinista() {
        assert_eq!(
            classify_transport("docker compose -f /opt/langflow/docker-compose.yml ps"),
            TransportKind::Plain
        );
        assert_eq!(classify_transport("  ls -la ;;  "), TransportKind::Plain);
        assert_eq!(
            classify_transport("cat <<'EOF' > /root/CHANGELOG.md\nhola\nEOF"),
            TransportKind::Multiline
        );
        let long_line = format!("echo {}", "x".repeat(MULTILINE_BYTES_THRESHOLD));
        assert_eq!(classify_transport(&long_line), TransportKind::Multiline);
        let just_below = "y".repeat(MULTILINE_BYTES_THRESHOLD - 1);
        assert_eq!(classify_transport(&format!("{just_below} ;")), TransportKind::Plain);
    }

    #[test]
    fn detecta_cuando_requiere_subshell() {
        assert!(requires_subshell("cd /opt\nexit 1"));
        assert!(requires_subshell("echo a\nexec bash"));
        assert!(requires_subshell("set -e\ncp a b"));
        assert!(requires_subshell("set -o errexit\nls"));
        assert!(requires_subshell("set -euo pipefail\nls"));
        assert!(requires_subshell("if [ -f x ]; then exit 2; fi\necho ok"));
        // Heredoc sin terminador o comillas sin cerrar: conservador
        assert!(requires_subshell("cat <<EOF > f\nsin cierre"));
        assert!(requires_subshell("echo 'abierta\nls"));
    }

    #[test]
    fn exit_en_heredoc_comillas_o_comentarios_no_fuerza_subshell() {
        let script = "cat <<'EOF' > /root/CHANGELOG.md\n## Runbook\nexit\nset -e\nEOF\nchmod 600 /root/CHANGELOG.md";
        assert!(!requires_subshell(script));
        assert!(!requires_subshell("echo 'no hagas exit'\nls -la"));
        assert!(!requires_subshell("ls # luego exit\npwd"));
        assert!(!requires_subshell("cat <<-END\n\texit\n\tEND\necho fin"));
        assert!(!requires_subshell("cd /opt/langflow\ndocker compose ps"));
    }

    #[test]
    fn script_efimero_se_autoelimina_e_incluye_traza() {
        let content = build_staged_script("cd /opt\nls\n", "abc123def456");
        let mut lines = content.lines();
        assert_eq!(lines.next(), Some("rm -f -- '/tmp/.neko_step_abc123def456.sh'"));
        assert_eq!(
            lines.next(),
            Some("printf '%s\\n' '# [NekoAI] Ejecutando bloque multilínea (2 líneas)'")
        );
        assert!(content.ends_with("cd /opt\nls\n"));
    }

    #[test]
    fn linea_de_ejecucion_es_corta_y_lleva_ancla_sin_marcador_contiguo() {
        for mode in [ExecMode::Source, ExecMode::Subshell] {
            let line = build_exec_line("abc123def456", mode);
            assert!(line.len() < 200, "línea demasiado larga: {}", line.len());
            assert!(line.contains(";__neko_rc=$?;printf"));
            assert!(line.contains("abc123def456"));
            assert!(!line.contains("__NEKO_END_abc123def456:"));
            assert_eq!(line.matches('\n').count(), 1, "solo el Enter final");
        }
        assert!(build_exec_line("n1", ExecMode::Source).contains(". '/tmp/.neko_step_n1.sh'"));
        assert!(build_exec_line("n1", ExecMode::Subshell).contains("\"${BASH:-sh}\" '/tmp/.neko_step_n1.sh'"));
    }

    #[test]
    fn base64_cumple_vectores_rfc4648() {
        let cases = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (input, expected) in cases {
            assert_eq!(base64_encode(input.as_bytes()), expected);
        }
    }

    #[test]
    fn fallback_base64_no_inyecta_saltos_ni_tabuladores() {
        let content = build_staged_script("printf 'a\\tb'\n\tls\ncat <<'EOF'\nx\nEOF", "n9");
        let line = build_base64_fallback_line(&content, "n9", ExecMode::Source);
        let body = line.trim_end_matches('\n');
        assert!(!body.contains('\n'));
        assert!(!body.contains('\t'));
        assert!(body.starts_with(" (umask 077; printf '%s' '"));
        assert!(body.contains("| base64 -d > '/tmp/.neko_step_n9.sh') && . '/tmp/.neko_step_n9.sh'"));
        assert!(body.contains(";__neko_rc=$?;printf"));
    }
}
