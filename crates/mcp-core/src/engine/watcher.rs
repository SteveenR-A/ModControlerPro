use super::profiles::GameProfile;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::mpsc::{channel, Sender},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Default, Serialize)]
pub struct WatcherStatus {
    pub active_paths: usize,
    pub requested_paths: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum WatcherEvent {
    Status(WatcherStatus),
    GameStateChanged,
}

enum Message {
    Paths(Vec<PathBuf>),
    Event(notify::Result<Event>),
    Shutdown,
}
pub struct ModWatcher {
    sender: Sender<Message>,
    status: Arc<Mutex<WatcherStatus>>,
}

impl Drop for ModWatcher {
    fn drop(&mut self) {
        let _ = self.sender.send(Message::Shutdown);
    }
}

impl ModWatcher {
    pub fn status(&self) -> WatcherStatus {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| WatcherStatus {
                error: Some("No se pudo consultar la vigilancia de carpetas".into()),
                ..Default::default()
            })
    }
    pub fn paths(profiles: &[GameProfile]) -> Vec<PathBuf> {
        profiles
            .iter()
            .filter_map(|p| p.get_active_game_dir().canonicalize().ok())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect()
    }

    pub fn update_paths(&self, profiles: &[GameProfile]) {
        let _ = self.sender.send(Message::Paths(Self::paths(profiles)));
    }

    pub fn spawn_watcher(
        paths: Vec<PathBuf>,
        on_event: Arc<dyn Fn(WatcherEvent) + Send + Sync>,
    ) -> Self {
        let (sender, receiver) = channel();
        let status = Arc::new(Mutex::new(WatcherStatus {
            requested_paths: paths.len(),
            ..Default::default()
        }));
        let thread_status = status.clone();
        let events = sender.clone();
        std::thread::spawn(move || {
            let mut watcher = match RecommendedWatcher::new(
                move |event| {
                    let _ = events.send(Message::Event(event));
                },
                Config::default(),
            ) {
                Ok(w) => w,
                Err(e) => {
                    eprintln!("Error inicializando watcher: {e}");
                    if let Ok(mut status) = thread_status.lock() {
                        status.error = Some(format!("No se pudo iniciar la vigilancia: {e}"));
                        on_event(WatcherEvent::Status(status.clone()));
                    }
                    return;
                }
            };
            let mut watched = HashSet::new();
            let mut pending: Option<Instant> = None;
            let debounce = Duration::from_millis(350);
            let mut next = Some(Message::Paths(paths));
            loop {
                let message = if let Some(message) = next.take() {
                    Ok(message)
                } else if let Some(deadline) = pending {
                    receiver.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                } else {
                    receiver
                        .recv()
                        .map_err(|_| std::sync::mpsc::RecvTimeoutError::Disconnected)
                };
                match message {
                    Ok(Message::Paths(paths)) => {
                        let paths: HashSet<_> = paths.into_iter().collect();
                        let requested_paths = paths.len();
                        let mut errors = Vec::new();
                        for old in watched.difference(&paths) {
                            let _ = watcher.unwatch(old);
                        }
                        let mut active = HashSet::new();
                        for path in paths {
                            let result = if watched.contains(&path) {
                                Ok(())
                            } else {
                                watcher.watch(&path, RecursiveMode::Recursive)
                            };
                            if let Err(error) = result {
                                errors.push(format!("{}: {error}", path.display()));
                            } else {
                                active.insert(path);
                            }
                        }
                        watched = active;
                        if let Ok(mut status) = thread_status.lock() {
                            status.active_paths = watched.len();
                            status.requested_paths = requested_paths;
                            status.error = if errors.is_empty() {
                                None
                            } else {
                                Some(errors.join("\n"))
                            };
                            on_event(WatcherEvent::Status(status.clone()));
                        }
                    }
                    Ok(Message::Event(Ok(event)))
                        if !matches!(event.kind, EventKind::Access(_)) =>
                    {
                        pending = Some(Instant::now() + debounce);
                    }
                    Ok(Message::Event(Err(e))) => {
                        if let Ok(mut status) = thread_status.lock() {
                            status.error = Some(format!("Falló la actualización automática: {e}. Usa Actualizar para leer el estado actual."));
                            on_event(WatcherEvent::Status(status.clone()));
                        }
                    }
                    Ok(Message::Shutdown) => break,
                    Ok(_) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        pending = None;
                        on_event(WatcherEvent::GameStateChanged);
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });
        Self { sender, status }
    }
}
