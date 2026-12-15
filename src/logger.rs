use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc::UnboundedSender;

use crate::models::{EngineEvent, LogEntry, LogLevel};

pub const DEFAULT_LOG_CAPACITY: usize = 2000;

/// Thread-safe ring buffer for storing recent log entries.
#[derive(Debug, Clone)]
pub struct LogBuffer {
    entries: Arc<Mutex<VecDeque<LogEntry>>>,
    capacity: usize,
}

impl Default for LogBuffer {
    fn default() -> Self {
        Self::with_capacity(DEFAULT_LOG_CAPACITY)
    }
}

impl LogBuffer {
    pub fn with_capacity(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            entries: Arc::new(Mutex::new(VecDeque::with_capacity(cap))),
            capacity: cap,
        }
    }

    pub fn push(&self, entry: LogEntry) {
        if let Ok(mut guard) = self.entries.lock() {
            if guard.len() >= self.capacity {
                guard.pop_front();
            }
            guard.push_back(entry);
        }
    }

    pub fn entries(&self) -> Vec<LogEntry> {
        self.entries
            .lock()
            .map(|guard| guard.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear(&self) {
        if let Ok(mut guard) = self.entries.lock() {
            guard.clear();
        }
    }

    pub fn len(&self) -> usize {
        self.entries.lock().map(|g| g.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Cloneable logger that records formatted `LogEntry` messages into a `LogBuffer`
/// and/or forwards them as `EngineEvent::Log` over an unbounded channel.
#[derive(Debug, Clone)]
pub struct AppLogger {
    buffer: LogBuffer,
    event_tx: Option<UnboundedSender<EngineEvent>>,
}

impl Default for AppLogger {
    fn default() -> Self {
        Self::new(LogBuffer::default(), None)
    }
}

impl AppLogger {
    pub fn new(buffer: LogBuffer, event_tx: Option<UnboundedSender<EngineEvent>>) -> Self {
        Self { buffer, event_tx }
    }

    pub fn with_channel(event_tx: UnboundedSender<EngineEvent>) -> Self {
        Self {
            buffer: LogBuffer::default(),
            event_tx: Some(event_tx),
        }
    }

    pub fn buffer(&self) -> &LogBuffer {
        &self.buffer
    }

    pub fn log(&self, level: LogLevel, stage: impl Into<String>, message: impl Into<String>) {
        let entry = LogEntry::new(level, stage, message);
        self.buffer.push(entry.clone());
        if let Some(tx) = &self.event_tx {
            let _ = tx.send(EngineEvent::Log(entry));
        }
    }

    pub fn info(&self, stage: impl Into<String>, message: impl Into<String>) {
        self.log(LogLevel::Info, stage, message);
    }

    pub fn step(&self, stage: impl Into<String>, message: impl Into<String>) {
        self.log(LogLevel::Step, stage, message);
    }

    pub fn success(&self, stage: impl Into<String>, message: impl Into<String>) {
        self.log(LogLevel::Success, stage, message);
    }

    pub fn warn(&self, stage: impl Into<String>, message: impl Into<String>) {
        self.log(LogLevel::Warning, stage, message);
    }

    pub fn error(&self, stage: impl Into<String>, message: impl Into<String>) {
        self.log(LogLevel::Error, stage, message);
    }
}
