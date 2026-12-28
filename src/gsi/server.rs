use super::types::{GsiPayload, NormalizedGameState};
use eframe::egui;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tiny_http::{Response, Server};

pub const DEFAULT_GSI_PORT: u16 = 47520;
pub const GSI_AUTH_TOKEN: &str = "dotabuster_local_v1";

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum ServerStatus {
    Starting,
    Listening(u16),
    BindError(String),
}

/// Shared state updated by the background HTTP listener and read by UI & coach threads.
pub struct SharedGsiState {
    pub status: Mutex<ServerStatus>,
    pub latest: Mutex<Option<NormalizedGameState>>,
    pub packet_count: Mutex<u64>,
    pub last_error: Mutex<Option<String>>,
    pub repaint_ctx: Mutex<Option<egui::Context>>,
    pub shutdown: AtomicBool,
    pub packet_seq: AtomicU64,
    pub packet_notify: Condvar,
    pub notify_lock: Mutex<()>,
}

impl Default for SharedGsiState {
    fn default() -> Self {
        Self {
            status: Mutex::new(ServerStatus::Starting),
            latest: Mutex::new(None),
            packet_count: Mutex::new(0),
            last_error: Mutex::new(None),
            repaint_ctx: Mutex::new(None),
            shutdown: AtomicBool::new(false),
            packet_seq: AtomicU64::new(0),
            packet_notify: Condvar::new(),
            notify_lock: Mutex::new(()),
        }
    }
}

impl SharedGsiState {
    pub fn wait_for_packet_or_timeout(&self, timeout: std::time::Duration) {
        if let Ok(guard) = self.notify_lock.lock() {
            let _ = self.packet_notify.wait_timeout(guard, timeout);
        } else {
            std::thread::sleep(timeout);
        }
    }
}

/// Starts the local HTTP POST listener for Dota 2 Game State Integration.
pub fn spawn_gsi_server(port: u16, shared: Arc<SharedGsiState>) {
    std::thread::spawn(move || {
        let addr = format!("127.0.0.1:{port}");
        let server = match Server::http(&addr) {
            Ok(srv) => {
                if let Ok(mut s) = shared.status.lock() {
                    *s = ServerStatus::Listening(port);
                }
                srv
            }
            Err(err) => {
                if let Ok(mut s) = shared.status.lock() {
                    *s = ServerStatus::BindError(format!("Порт {port} занят: {err}"));
                }
                return;
            }
        };

        for mut request in server.incoming_requests() {
            if shared.shutdown.load(Ordering::Relaxed) {
                break;
            }

            // Cap single payload at 2 MiB to protect memory against malformed traffic.
            let mut body = String::new();
            let mut reader = request.as_reader().take(2 * 1024 * 1024);
            if let Err(err) = reader.read_to_string(&mut body) {
                let _ = request.respond(Response::empty(400));
                if let Ok(mut e) = shared.last_error.lock() {
                    *e = Some(format!("Ошибка чтения запроса: {err}"));
                }
                continue;
            }

            match serde_json::from_str::<GsiPayload>(&body) {
                Ok(raw) => {
                    // Reject requests with a foreign auth token if a token is explicitly supplied.
                    if let Some(token) = raw.auth.as_ref().and_then(|a| a.token.as_deref()) {
                        if token != GSI_AUTH_TOKEN {
                            let _ = request.respond(Response::empty(403));
                            continue;
                        }
                    }

                    let count = {
                        let mut c = shared.packet_count.lock().unwrap();
                        *c += 1;
                        *c
                    };
                    let now_unix = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);

                    let normalized = NormalizedGameState::from_raw(&raw, count, now_unix);
                    if let Ok(mut latest) = shared.latest.lock() {
                        *latest = Some(normalized);
                    }
                    if let Ok(mut e) = shared.last_error.lock() {
                        *e = None;
                    }
                    shared.packet_seq.fetch_add(1, Ordering::Release);
                    shared.packet_notify.notify_all();

                    if let Ok(guard) = shared.repaint_ctx.lock() {
                        if let Some(ctx) = guard.as_ref() {
                            ctx.request_repaint();
                        }
                    }

                    let _ = request.respond(Response::empty(200));
                }
                Err(err) => {
                    if let Ok(mut e) = shared.last_error.lock() {
                        *e = Some(format!("Некорректный JSON от клиента: {err}"));
                    }
                    let _ = request.respond(Response::empty(400));
                }
            }
        }
    });
}
