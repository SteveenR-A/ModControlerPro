use super::profiles::GameProfile;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::mpsc::{channel, Sender},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};

enum Message {
    Paths(Vec<PathBuf>),
    Event(notify::Result<Event>),
}
pub struct ModWatcher {
    sender: Sender<Message>,
}

impl ModWatcher {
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

    pub fn spawn_watcher(app: AppHandle, paths: Vec<PathBuf>) -> Self {
        let (sender, receiver) = channel();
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
                        for old in watched.difference(&paths) {
                            let _ = watcher.unwatch(old);
                        }
                        let mut active = HashSet::new();
                        for path in paths {
                            if watched.contains(&path)
                                || watcher.watch(&path, RecursiveMode::Recursive).is_ok()
                            {
                                active.insert(path);
                            }
                        }
                        watched = active;
                    }
                    Ok(Message::Event(Ok(event)))
                        if !matches!(event.kind, EventKind::Access(_)) =>
                    {
                        pending = Some(Instant::now() + debounce);
                    }
                    Ok(Message::Event(Err(e))) => eprintln!("Error del watcher: {e}"),
                    Ok(_) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        pending = None;
                        let _ = app.emit("game-state-changed", ());
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });
        Self { sender }
    }
}
