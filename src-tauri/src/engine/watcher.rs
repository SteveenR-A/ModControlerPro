use notify::{Config, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub struct ModWatcher;

impl ModWatcher {
    pub fn spawn_watcher(app_handle: AppHandle, watch_paths: Vec<PathBuf>) {
        std::thread::spawn(move || {
            let (tx, rx) = channel();
            let mut watcher = match RecommendedWatcher::new(tx, Config::default()) {
                Ok(w) => w,
                Err(e) => {
                    eprintln!("Error inicializando watcher: {}", e);
                    return;
                }
            };

            for p in &watch_paths {
                if p.exists() {
                    let _ = watcher.watch(p, RecursiveMode::Recursive);
                }
            }

            let mut last_emit = std::time::Instant::now();
            let debounce = Duration::from_millis(350);

            while let Ok(event_res) = rx.recv() {
                if let Ok(_event) = event_res {
                    if last_emit.elapsed() >= debounce {
                        last_emit = std::time::Instant::now();
                        let _ = app_handle.emit("game-state-changed", ());
                    }
                }
            }
        });
    }
}
