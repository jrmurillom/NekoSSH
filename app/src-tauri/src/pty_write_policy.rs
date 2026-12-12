//! Política pura de escritura hacia el canal PTY: fragmentación y presupuesto de reintentos.
//! Sin I/O ni red para poder probarse de forma determinista.

use std::time::Duration;

/// Tamaño máximo de cada fragmento enviado al canal PTY.
pub const PTY_WRITE_CHUNK_BYTES: usize = 1024;
/// Espera entre reintentos cuando el canal no acepta bytes (`Ok(0)` o `WouldBlock`).
pub const PTY_WRITE_RETRY_SLEEP_MS: u64 = 5;
/// Tiempo máximo sin progreso antes de abortar la escritura con error.
pub const PTY_WRITE_MAX_STALL_MS: u64 = 2_000;

/// Parámetros configurables de la política (los tests usan esperas nulas).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PtyWritePolicy {
    pub chunk_bytes: usize,
    pub retry_sleep: Duration,
    pub max_stall_attempts: u32,
}

impl Default for PtyWritePolicy {
    fn default() -> Self {
        Self {
            chunk_bytes: PTY_WRITE_CHUNK_BYTES,
            retry_sleep: Duration::from_millis(PTY_WRITE_RETRY_SLEEP_MS),
            max_stall_attempts: (PTY_WRITE_MAX_STALL_MS / PTY_WRITE_RETRY_SLEEP_MS) as u32,
        }
    }
}

impl PtyWritePolicy {
    /// Variante con presupuesto corto para escrituras urgentes (`Ctrl+C`).
    pub fn urgent() -> Self {
        Self {
            max_stall_attempts: 100,
            ..Self::default()
        }
    }
}

/// Divide `data` en fragmentos de como máximo `max_bytes` sin partir caracteres UTF-8.
pub fn plan_write_chunks(data: &str, max_bytes: usize) -> Vec<&str> {
    let max_bytes = max_bytes.max(4);
    let mut chunks = Vec::new();
    let mut start = 0usize;
    while start < data.len() {
        let mut end = (start + max_bytes).min(data.len());
        while end > start && !data.is_char_boundary(end) {
            end -= 1;
        }
        chunks.push(&data[start..end]);
        start = end;
    }
    chunks
}

/// Contador de intentos sin progreso. `Ok(0)` y `WouldBlock` consumen el mismo presupuesto;
/// solo un progreso real (`n > 0`) lo reinicia.
#[derive(Debug, Clone)]
pub struct StallBudget {
    attempts: u32,
    max_attempts: u32,
}

impl StallBudget {
    pub fn new(max_attempts: u32) -> Self {
        Self {
            attempts: 0,
            max_attempts,
        }
    }

    pub fn on_progress(&mut self) {
        self.attempts = 0;
    }

    /// Registra un intento sin progreso. Devuelve `true` si aún se permite reintentar.
    pub fn on_stall(&mut self) -> bool {
        self.attempts += 1;
        self.attempts <= self.max_attempts
    }
}

/// Indica si tras escribir el payload completo debe hacerse `flush` del canal.
/// Evidencia previa: `flush` por cada tecla con lector concurrente provoca "transport read" en libssh2/WinCNG.
pub fn should_flush_after_write(bytes: &[u8]) -> bool {
    let is_escape_seq = bytes.first() == Some(&27);
    bytes.len() > 1 && !is_escape_seq
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fragmenta_payloads_respetando_limite_y_utf8() {
        assert!(plan_write_chunks("", 1024).is_empty());
        assert_eq!(plan_write_chunks("ls -la", 1024), vec!["ls -la"]);

        let exact = "a".repeat(1024);
        assert_eq!(plan_write_chunks(&exact, 1024).len(), 1);

        let big = "b".repeat(2500);
        let chunks = plan_write_chunks(&big, 1024);
        assert_eq!(chunks.iter().map(|c| c.len()).collect::<Vec<_>>(), vec![1024, 1024, 452]);
        assert_eq!(chunks.concat(), big);

        // 'ñ' ocupa 2 bytes: ningún fragmento debe partirla
        let multibyte = "ñ".repeat(700);
        let chunks = plan_write_chunks(&multibyte, 1023);
        assert!(chunks.iter().all(|c| c.len() <= 1023));
        assert_eq!(chunks.concat(), multibyte);
    }

    #[test]
    fn presupuesto_cuenta_ceros_y_wouldblock_y_se_reinicia_con_progreso() {
        let mut budget = StallBudget::new(3);
        assert!(budget.on_stall());
        assert!(budget.on_stall());
        budget.on_progress();
        assert!(budget.on_stall());
        assert!(budget.on_stall());
        assert!(budget.on_stall());
        assert!(!budget.on_stall(), "el cuarto intento sin progreso debe abortar");
    }

    #[test]
    fn politica_por_defecto_acota_el_estancamiento_a_dos_segundos() {
        let p = PtyWritePolicy::default();
        let total_ms = p.retry_sleep.as_millis() as u64 * p.max_stall_attempts as u64;
        assert_eq!(total_ms, PTY_WRITE_MAX_STALL_MS);
        assert!(PtyWritePolicy::urgent().max_stall_attempts < p.max_stall_attempts);
    }

    #[test]
    fn flush_solo_en_pegados_y_no_en_teclas_ni_escapes() {
        assert!(!should_flush_after_write(b"a"));
        assert!(!should_flush_after_write(b"\x1b[A"));
        assert!(should_flush_after_write(b"ls -la\r"));
    }
}
