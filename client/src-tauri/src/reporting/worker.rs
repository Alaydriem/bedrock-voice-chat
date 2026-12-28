use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::{Report, ReportHandler, ReportHandlerType};

const FLUSH_INTERVAL: Duration = Duration::from_secs(10);

// One slot in this many, and never less than one, is kept for errors.
const ERROR_RESERVE_DIVISOR: usize = 16;

// One handler, its queue and its thread, so a slow destination cannot delay another.
pub struct ReportWorker {
    handler: Arc<ReportHandlerType>,
    tx: flume::Sender<Arc<Report>>,
    stop: Arc<AtomicBool>,
    // Requests to deliver and flush what is queued, each answered on its own sender.
    flush_tx: flume::Sender<flume::Sender<()>>,
    paused: Arc<AtomicBool>,
    dropped: AtomicU64,
    panics: Arc<AtomicU64>,
    // Log reports waiting, and how many of the queue's slots they may hold.
    logs_queued: Arc<AtomicUsize>,
    log_limit: usize,
    done: Mutex<Option<flume::Receiver<()>>>,
}

impl ReportWorker {
    // The start of every worker thread's name.
    pub const THREAD_PREFIX: &'static str = "report-";

    // start_paused removes a race in tests: pausing after spawn lets the worker drain the
    // queue before it observes the flag.
    pub fn new(handler: ReportHandlerType, capacity: usize, start_paused: bool) -> Self {
        let handler = Arc::new(handler);
        let (tx, rx) = flume::bounded::<Arc<Report>>(capacity);
        let stop = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(start_paused));
        let panics = Arc::new(AtomicU64::new(0));
        let logs_queued = Arc::new(AtomicUsize::new(0));
        let log_limit = capacity.saturating_sub((capacity / ERROR_RESERVE_DIVISOR).max(1));
        let (done_tx, done_rx) = flume::bounded::<()>(1);
        let (flush_tx, flush_rx) = flume::unbounded::<flume::Sender<()>>();

        let worker_handler = handler.clone();
        let worker_stop = stop.clone();
        let worker_paused = paused.clone();
        let worker_panics = panics.clone();
        let worker_logs_queued = logs_queued.clone();

        // The thread is never joined: a handler may hang, so the end of its work is
        // signalled instead, and waited for with a limit.
        let _ = std::thread::Builder::new()
            .name(format!("{}{}", Self::THREAD_PREFIX, handler.name()))
            .spawn(move || {
                let mut last_flush = Instant::now();
                let deliver = |report: &Report| {
                    // Taken off the queue, so its slot is free for another log
                    if matches!(report, Report::Log(_)) {
                        worker_logs_queued.fetch_sub(1, Ordering::SeqCst);
                    }
                    Self::guarded(&worker_panics, || worker_handler.handle(report));
                };

                while !worker_stop.load(Ordering::SeqCst) {
                    if worker_paused.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(10));
                        continue;
                    }

                    if let Ok(flushed) = flush_rx.try_recv() {
                        // Only what is waiting now, so that a steady stream cannot hold the
                        // answer back.
                        rx.try_iter()
                            .take(rx.len())
                            .for_each(|report| deliver(&report));
                        Self::guarded(&worker_panics, || worker_handler.flush());
                        last_flush = Instant::now();
                        let _ = flushed.send(());
                    }

                    match rx.recv_timeout(Duration::from_millis(100)) {
                        Ok(report) => deliver(&report),
                        Err(flume::RecvTimeoutError::Timeout) => {}
                        Err(flume::RecvTimeoutError::Disconnected) => break,
                    }

                    if last_flush.elapsed() >= FLUSH_INTERVAL {
                        Self::guarded(&worker_panics, || worker_handler.flush());
                        last_flush = Instant::now();
                    }
                }

                // Drain before exiting, or the last reports of a session are lost and those
                // are the interesting ones.
                while let Ok(report) = rx.try_recv() {
                    deliver(&report);
                }
                Self::guarded(&worker_panics, || worker_handler.flush());
                let _ = done_tx.send(());
            });

        Self {
            handler,
            tx,
            stop,
            flush_tx,
            paused,
            dropped: AtomicU64::new(0),
            panics,
            logs_queued,
            log_limit,
            done: Mutex::new(Some(done_rx)),
        }
    }

    // The worker must outlive any single bad report. A panic inside a handler costs only that
    // call, and is counted. The app does not show the count.
    fn guarded(panics: &AtomicU64, call: impl FnOnce()) {
        if catch_unwind(AssertUnwindSafe(call)).is_err() {
            panics.fetch_add(1, Ordering::Relaxed);
        }
    }

    // try_send, never send. A blocked producer may be an audio thread.
    pub fn offer(&self, report: &Arc<Report>) {
        if !self.handler.accepts(report) {
            return;
        }

        // A log takes its place in the count before it is sent, so that callers racing each
        // other cannot fill the room kept for errors.
        let is_log = matches!(**report, Report::Log(_));
        if is_log && self.logs_queued.fetch_add(1, Ordering::SeqCst) >= self.log_limit {
            self.logs_queued.fetch_sub(1, Ordering::SeqCst);
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        }

        if self.tx.try_send(report.clone()).is_err() {
            if is_log {
                self.logs_queued.fetch_sub(1, Ordering::SeqCst);
            }
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    pub fn queued(&self) -> usize {
        self.tx.len()
    }

    pub fn panics(&self) -> u64 {
        self.panics.load(Ordering::Relaxed)
    }

    // Asks the thread to deliver and flush what is queued and carry on, without waiting for
    // it. A thread that has ended never answers, so the receiver must wait with a limit.
    pub fn request_flush(&self) -> flume::Receiver<()> {
        let (flushed_tx, flushed_rx) = flume::bounded(1);
        let _ = self.flush_tx.send(flushed_tx);
        flushed_rx
    }

    // Asks the thread to drain and end, without waiting for it.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.paused.store(false, Ordering::Relaxed);
    }

    // Signalled once the thread has drained and flushed. Given out once.
    pub fn take_done(&self) -> Option<flume::Receiver<()>> {
        self.done.lock().ok().and_then(|mut done| done.take())
    }
}
