//! Escritor PTY serializado por sesión (`PtyWriter`).
//!
//! Cada `terminal_id` tiene un hilo dedicado con cola FIFO: las escrituras (tecleo, pegado,
//! historial, `cd` del explorador y NekoAI) llegan al shell en orden y nunca ocupan los
//! workers async de Tauri. Las escrituras urgentes (`Ctrl+C`) no pasan por la cola y se
//! intercalan entre fragmentos porque cada fragmento adquiere el mutex de la Session por separado.

use std::collections::HashMap;
use std::io::{ErrorKind, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use crate::pty_write_policy::{plan_write_chunks, should_flush_after_write, PtyWritePolicy, StallBudget};
use crate::LiveSsh;

pub const PTY_WRITE_TIMEOUT_ERROR: &str = "Timeout escribiendo al PTY: el canal SSH no acepta datos";
pub const PTY_WRITER_CLOSED_ERROR: &str = "La sesión SSH de esta terminal ya fue cerrada";

/// Destino de bytes del PTY. Cada llamada adquiere y libera el mutex de la Session.
pub trait ChannelSink: Send + Sync + 'static {
    fn write_chunk(&self, buf: &[u8]) -> std::io::Result<usize>;
    fn flush(&self);
}

/// Implementación productiva sobre el canal PTY de `LiveSsh`.
pub struct LiveSshSink {
    live: Arc<Mutex<LiveSsh>>,
}

impl LiveSshSink {
    pub fn new(live: Arc<Mutex<LiveSsh>>) -> Self {
        Self { live }
    }
}

impl ChannelSink for LiveSshSink {
    fn write_chunk(&self, buf: &[u8]) -> std::io::Result<usize> {
        let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        live.channel.write(buf)
    }

    fn flush(&self) {
        let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        let _ = live.channel.flush();
    }
}

/// Escribe `data` completo aplicando fragmentación y presupuesto de reintentos acotado.
pub fn write_all_with_policy(
    sink: &dyn ChannelSink,
    data: &str,
    policy: &PtyWritePolicy,
    closed: &AtomicBool,
) -> Result<(), String> {
    for chunk in plan_write_chunks(data, policy.chunk_bytes) {
        let bytes = chunk.as_bytes();
        let mut written = 0usize;
        let mut budget = StallBudget::new(policy.max_stall_attempts);
        while written < bytes.len() {
            if closed.load(Ordering::SeqCst) {
                return Err(PTY_WRITER_CLOSED_ERROR.to_string());
            }
            match sink.write_chunk(&bytes[written..]) {
                Ok(n) if n > 0 => {
                    written += n;
                    budget.on_progress();
                }
                Ok(_) => {
                    if !budget.on_stall() {
                        return Err(PTY_WRITE_TIMEOUT_ERROR.to_string());
                    }
                    std::thread::sleep(policy.retry_sleep);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if !budget.on_stall() {
                        return Err(PTY_WRITE_TIMEOUT_ERROR.to_string());
                    }
                    std::thread::sleep(policy.retry_sleep);
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    }
    if should_flush_after_write(data.as_bytes()) {
        sink.flush();
    }
    Ok(())
}

struct WriteJob {
    data: String,
    reply: mpsc::Sender<Result<(), String>>,
}

/// Escritor dedicado de una sesión PTY.
pub struct PtyWriter {
    sender: mpsc::Sender<WriteJob>,
    sink: Arc<dyn ChannelSink>,
    closed: Arc<AtomicBool>,
    policy: PtyWritePolicy,
}

impl PtyWriter {
    pub fn spawn(sink: Arc<dyn ChannelSink>, policy: PtyWritePolicy) -> Self {
        let (sender, receiver) = mpsc::channel::<WriteJob>();
        let closed = Arc::new(AtomicBool::new(false));
        let thread_sink = sink.clone();
        let thread_closed = closed.clone();
        std::thread::spawn(move || {
            while let Ok(job) = receiver.recv() {
                let result = if thread_closed.load(Ordering::SeqCst) {
                    Err(PTY_WRITER_CLOSED_ERROR.to_string())
                } else {
                    write_all_with_policy(thread_sink.as_ref(), &job.data, &policy, &thread_closed)
                };
                let _ = job.reply.send(result);
            }
        });
        Self {
            sender,
            sink,
            closed,
            policy,
        }
    }

    /// Encola una escritura y devuelve el receptor de su resultado (orden FIFO garantizado).
    pub fn enqueue(&self, data: String) -> mpsc::Receiver<Result<(), String>> {
        let (reply, rx) = mpsc::channel();
        if self.closed.load(Ordering::SeqCst) {
            let _ = reply.send(Err(PTY_WRITER_CLOSED_ERROR.to_string()));
            return rx;
        }
        if let Err(mpsc::SendError(job)) = self.sender.send(WriteJob { data, reply }) {
            let _ = job.reply.send(Err(PTY_WRITER_CLOSED_ERROR.to_string()));
        }
        rx
    }

    /// Escritura urgente fuera de la cola (bloqueante, presupuesto corto). Llamar desde hilo bloqueante.
    pub fn write_urgent_blocking(&self, data: &str) -> Result<(), String> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(PTY_WRITER_CLOSED_ERROR.to_string());
        }
        let urgent = PtyWritePolicy {
            chunk_bytes: self.policy.chunk_bytes,
            retry_sleep: self.policy.retry_sleep,
            max_stall_attempts: PtyWritePolicy::urgent().max_stall_attempts,
        };
        write_all_with_policy(self.sink.as_ref(), data, &urgent, &self.closed)
    }

    /// Marca el escritor como cerrado: trabajos pendientes y en curso terminan con error sin bloquear.
    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }
}

impl Drop for PtyWriter {
    fn drop(&mut self) {
        self.close();
    }
}

/// Registro de escritores por `terminal_id`.
#[derive(Clone, Default)]
pub struct PtyWriterRegistry(Arc<Mutex<HashMap<String, Arc<PtyWriter>>>>);

impl PtyWriterRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&self, terminal_id: &str, writer: PtyWriter) {
        let previous = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(terminal_id.to_string(), Arc::new(writer));
        if let Some(prev) = previous {
            prev.close();
        }
    }

    pub fn get(&self, terminal_id: &str) -> Option<Arc<PtyWriter>> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(terminal_id)
            .cloned()
    }

    pub fn remove(&self, terminal_id: &str) {
        let removed = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(terminal_id);
        if let Some(writer) = removed {
            writer.close();
        }
    }

    pub fn close_all(&self) {
        let drained: Vec<Arc<PtyWriter>> = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain()
            .map(|(_, w)| w)
            .collect();
        for writer in drained {
            writer.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::time::{Duration, Instant};

    /// Sink falso: responde según un guion y registra los bytes aceptados.
    struct FakeSink {
        script: Mutex<VecDeque<std::io::Result<usize>>>,
        fallback: fn(usize) -> std::io::Result<usize>,
        accepted: Mutex<Vec<u8>>,
        delay: Duration,
    }

    impl FakeSink {
        fn new(fallback: fn(usize) -> std::io::Result<usize>) -> Self {
            Self {
                script: Mutex::new(VecDeque::new()),
                fallback,
                accepted: Mutex::new(Vec::new()),
                delay: Duration::ZERO,
            }
        }

        fn accepted_string(&self) -> String {
            String::from_utf8(self.accepted.lock().unwrap().clone()).unwrap()
        }
    }

    impl ChannelSink for FakeSink {
        fn write_chunk(&self, buf: &[u8]) -> std::io::Result<usize> {
            if !self.delay.is_zero() {
                std::thread::sleep(self.delay);
            }
            let res = self
                .script
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| (self.fallback)(buf.len()));
            if let Ok(n) = res {
                let n = n.min(buf.len());
                self.accepted.lock().unwrap().extend_from_slice(&buf[..n]);
                return Ok(n);
            }
            res
        }
        fn flush(&self) {}
    }

    fn test_policy() -> PtyWritePolicy {
        PtyWritePolicy {
            chunk_bytes: 8,
            retry_sleep: Duration::ZERO,
            max_stall_attempts: 50,
        }
    }

    #[test]
    fn ok_cero_sostenido_termina_en_timeout_sin_bucle_infinito() {
        let sink = FakeSink::new(|_| Ok(0));
        let started = Instant::now();
        let res = write_all_with_policy(&sink, "echo hola", &test_policy(), &AtomicBool::new(false));
        assert_eq!(res.unwrap_err(), PTY_WRITE_TIMEOUT_ERROR);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn recupera_tras_ceros_y_wouldblock_intermitentes() {
        let sink = FakeSink::new(|n| Ok(n));
        {
            let mut s = sink.script.lock().unwrap();
            s.push_back(Ok(0));
            s.push_back(Err(std::io::Error::from(ErrorKind::WouldBlock)));
            s.push_back(Ok(3));
            s.push_back(Ok(0));
        }
        write_all_with_policy(&sink, "cat archivo.txt", &test_policy(), &AtomicBool::new(false)).unwrap();
        assert_eq!(sink.accepted_string(), "cat archivo.txt");
    }

    #[test]
    fn cola_fifo_conserva_orden_de_trabajos_concurrentes() {
        let sink = Arc::new(FakeSink::new(|n| Ok(n.min(3))));
        let writer = PtyWriter::spawn(sink.clone(), test_policy());
        let receivers: Vec<_> = (0..20).map(|i| writer.enqueue(format!("[{i}]"))).collect();
        for rx in receivers {
            rx.recv().unwrap().unwrap();
        }
        let expected: String = (0..20).map(|i| format!("[{i}]")).collect();
        assert_eq!(sink.accepted_string(), expected);
    }

    #[test]
    fn escritura_urgente_se_intercala_entre_fragmentos_de_un_pegado_grande() {
        let mut fake = FakeSink::new(|n| Ok(n));
        fake.delay = Duration::from_millis(2);
        let sink = Arc::new(fake);
        let writer = PtyWriter::spawn(sink.clone(), test_policy());
        let big = "x".repeat(400);
        let rx = writer.enqueue(big);
        std::thread::sleep(Duration::from_millis(10));
        writer.write_urgent_blocking("\u{3}").unwrap();
        rx.recv().unwrap().unwrap();
        let accepted = sink.accepted_string();
        let pos = accepted.find('\u{3}').expect("Ctrl+C debe llegar");
        assert!(pos > 0 && pos < accepted.len() - 1, "Ctrl+C no debe esperar al final del pegado");
    }

    #[test]
    fn cerrar_el_escritor_libera_trabajos_pendientes_con_error() {
        let sink = Arc::new(FakeSink::new(|_| Ok(0)));
        let policy = PtyWritePolicy {
            retry_sleep: Duration::from_millis(1),
            max_stall_attempts: 100_000,
            ..test_policy()
        };
        let writer = PtyWriter::spawn(sink, policy);
        let first = writer.enqueue("bloqueado".to_string());
        let second = writer.enqueue("pendiente".to_string());
        std::thread::sleep(Duration::from_millis(20));
        writer.close();
        assert_eq!(
            first.recv_timeout(Duration::from_secs(2)).unwrap().unwrap_err(),
            PTY_WRITER_CLOSED_ERROR
        );
        assert_eq!(
            second.recv_timeout(Duration::from_secs(2)).unwrap().unwrap_err(),
            PTY_WRITER_CLOSED_ERROR
        );
        assert!(writer.enqueue("tarde".into()).recv().unwrap().is_err());
    }
}
