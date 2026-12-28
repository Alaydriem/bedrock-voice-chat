use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, Ordering};

use bvc_client_lib::logging::Telemetry;
use parking_lot::Mutex;
use serde_json::Value;

/// A loopback stand-in for PostHog that keeps each request and answers with a set status.
pub struct PostHogServer {
    pub host: String,
    status: Arc<AtomicU16>,
    requests: Arc<Mutex<Vec<(String, String, Value)>>>,
    // A request whose body holds this text gets this status.
    refusal: Arc<Mutex<Option<(String, u16)>>>,
    // Switched off as the next request arrives.
    switch: Arc<Mutex<Option<Arc<Telemetry>>>>,
}

impl PostHogServer {
    pub fn new() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let host = format!("http://{}", listener.local_addr().unwrap());
        let status = Arc::new(AtomicU16::new(200));
        let requests = Arc::new(Mutex::new(Vec::new()));

        let refusal = Arc::new(Mutex::new(None::<(String, u16)>));
        let switch = Arc::new(Mutex::new(None::<Arc<Telemetry>>));

        let answer = status.clone();
        let refuse = refusal.clone();
        let flip = switch.clone();
        let record = requests.clone();
        std::thread::spawn(move || {
            for mut tcp in listener.incoming().flatten() {
                let mut data = Vec::new();
                let mut code = answer.load(Ordering::SeqCst);
                let mut chunk = [0u8; 4096];
                loop {
                    let read = tcp.read(&mut chunk).unwrap_or(0);
                    if read == 0 {
                        break;
                    }
                    data.extend_from_slice(&chunk[..read]);

                    let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") else {
                        continue;
                    };
                    let head = String::from_utf8_lossy(&data[..end]).to_string();
                    let length = head
                        .lines()
                        .filter_map(|line| line.split_once(':'))
                        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if data.len() < end + 4 + length {
                        continue;
                    }

                    let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
                    let body = serde_json::from_slice(&data[end + 4..]).unwrap_or(Value::Null);
                    if let Some((text, refused)) = refuse.lock().as_ref()
                        && body.to_string().contains(text.as_str())
                    {
                        code = *refused;
                    }
                    if let Some(telemetry) = flip.lock().take() {
                        telemetry.set(false);
                    }
                    record.lock().push((path, head, body));
                    break;
                }

                let response = format!(
                    "HTTP/1.1 {} X\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}",
                    code
                );
                let _ = tcp.write_all(response.as_bytes());
                let _ = tcp.flush();
            }
        });

        Self {
            host,
            status,
            requests,
            refusal,
            switch,
        }
    }

    pub fn answer_with(&self, status: u16) {
        self.status.store(status, Ordering::SeqCst);
    }

    pub fn refuse(&self, text: &str, status: u16) {
        *self.refusal.lock() = Some((text.to_string(), status));
    }

    pub fn switch_off_on_next_request(&self, telemetry: Arc<Telemetry>) {
        *self.switch.lock() = Some(telemetry);
    }

    // The resource attributes of the first OTLP request.
    pub fn resource(&self) -> Value {
        let requests = self.requests.lock();
        let request = requests.iter().find(|r| r.0 == "/i/v1/logs");
        request
            .map(|r| r.2["resourceLogs"][0]["resource"].clone())
            .unwrap_or_default()
    }

    pub fn clear(&self) {
        self.requests.lock().clear();
    }

    pub fn paths(&self) -> Vec<String> {
        self.requests.lock().iter().map(|r| r.0.clone()).collect()
    }

    pub fn head(&self, path: &str) -> String {
        let requests = self.requests.lock();
        let request = requests.iter().find(|r| r.0 == path);
        request.map(|r| r.1.to_lowercase()).unwrap_or_default()
    }

    // The events of every batch request, in the order they arrived.
    pub fn events(&self) -> Vec<Value> {
        self.requests
            .lock()
            .iter()
            .filter(|r| r.0 == "/batch/")
            .flat_map(|r| r.2["batch"].as_array().cloned().unwrap_or_default())
            .collect()
    }

    // The log records of every OTLP request, in the order they arrived.
    pub fn logs(&self) -> Vec<Value> {
        self.requests
            .lock()
            .iter()
            .filter(|r| r.0 == "/i/v1/logs")
            .flat_map(|r| {
                r.2["resourceLogs"][0]["scopeLogs"][0]["logRecords"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            })
            .collect()
    }
}
