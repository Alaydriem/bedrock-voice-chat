use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use parking_lot::Mutex;

use crate::reporting::Report;

use super::ReportHandler;

// Keeps what it is given, so what the hub delivers can be observed. Clones share one record.
#[derive(Clone, Default)]
pub struct MemoryHandler {
    reports: Arc<Mutex<Vec<Report>>>,
    flushes: Arc<AtomicUsize>,
    panics: bool,
    gate: Option<flume::Receiver<()>>,
}

impl MemoryHandler {
    pub fn new() -> Self {
        Self::default()
    }

    // Fails on every report, as a broken destination would.
    pub fn panicking() -> Self {
        Self {
            panics: true,
            ..Self::default()
        }
    }

    // Holds every report until the gate is sent to or dropped, as a hung destination would.
    pub fn blocking(gate: flume::Receiver<()>) -> Self {
        Self {
            gate: Some(gate),
            ..Self::default()
        }
    }

    pub fn reports(&self) -> Vec<Report> {
        self.reports.lock().clone()
    }

    pub fn flushes(&self) -> usize {
        self.flushes.load(Ordering::SeqCst)
    }
}

impl ReportHandler for MemoryHandler {
    fn name(&self) -> &'static str {
        "memory"
    }

    fn accepts(&self, _report: &Report) -> bool {
        true
    }

    fn handle(&self, report: &Report) {
        if let Some(gate) = &self.gate {
            let _ = gate.recv();
        }
        if self.panics {
            panic!("memory handler told to fail");
        }
        self.reports.lock().push(report.clone());
    }

    fn flush(&self) {
        self.flushes.fetch_add(1, Ordering::SeqCst);
    }
}
