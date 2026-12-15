use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn parse_initial_nxm(args: impl IntoIterator<Item = String>) -> Option<String> {
    let mut iter = args.into_iter().skip(1);
    while let Some(arg) = iter.next() {
        if arg == "--nxm" {
            if let Some(url) = iter.next() {
                if url.to_ascii_lowercase().starts_with("nxm://") {
                    return Some(url);
                }
            }
        } else if let Some(url) = arg.strip_prefix("--nxm=") {
            if url.to_ascii_lowercase().starts_with("nxm://") {
                return Some(url.to_string());
            }
        } else if arg.to_ascii_lowercase().starts_with("nxm://") {
            return Some(arg);
        }
    }
    None
}

fn try_forward_nxm_to_running_instance(base_dir: &Path, nxm_url: &str) -> bool {
    let lock_path = base_dir.join("instance.lock");
    let Ok(content) = fs::read_to_string(&lock_path) else {
        return false;
    };
    let Some((port_str, token)) = content.trim().split_once(':') else {
        return false;
    };
    let Ok(port) = port_str.parse::<u16>() else {
        return false;
    };
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(350)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(350)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(350)));
    if writeln!(stream, "{token}\t{nxm_url}").is_err() || stream.flush().is_err() {
        return false;
    }
    let mut ack = [0u8; 8];
    matches!(stream.read(&mut ack), Ok(n) if ack[..n].starts_with(b"OK"))
}

fn start_single_instance_nxm_listener(base_dir: &Path) -> Option<std::path::PathBuf> {
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    let port = listener.local_addr().ok()?.port();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let token = format!("{}_{}", std::process::id(), nanos);
    let lock_path = base_dir.join("instance.lock");
    let _ = fs::create_dir_all(base_dir);
    if fs::write(&lock_path, format!("{port}:{token}")).is_err() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&lock_path, fs::Permissions::from_mode(0o600));
    }

    let pending_path = base_dir.join("nxm_pending");
    let write_lock = Arc::new(Mutex::new(()));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok() {
                if let Some((tok, url)) = line.trim_end_matches(['\r', '\n']).split_once('\t') {
                    if tok == token && url.to_ascii_lowercase().starts_with("nxm://") {
                        let _guard = write_lock.lock();
                        if let Ok(mut file) = OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(&pending_path)
                        {
                            let _ = writeln!(file, "{url}");
                            let _ = file.flush();
                        }
                        let _ = stream.write_all(b"OK\n");
                        let _ = stream.flush();
                    }
                }
            }
        }
    });

    Some(lock_path)
}

fn main() {
    let initial_nxm = parse_initial_nxm(std::env::args());

    let core = mcp_core::AppCore::initialize_default()
        .expect("No se pudo inicializar el motor de Mod Controler Pro");

    if let Some(ref url) = initial_nxm {
        if try_forward_nxm_to_running_instance(core.base_dir(), url) {
            return;
        }
    }

    let lock_path = start_single_instance_nxm_listener(core.base_dir());

    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(4)
            .thread_name("mcp-tokio")
            .enable_all()
            .build()
            .expect("No se pudo iniciar el runtime Tokio"),
    );

    mcp_gpui::views::app::run_app(Arc::clone(&core), Arc::clone(&runtime), initial_nxm);

    if let Some(path) = lock_path {
        let _ = fs::remove_file(path);
    }

    // Release AppCore (and ModWatcher) promptly and shut down Tokio with a bounded
    // timeout so in-flight HTTP/blocking tasks never stall application exit.
    drop(core);
    if let Ok(rt) = Arc::try_unwrap(runtime) {
        rt.shutdown_timeout(Duration::from_millis(50));
    }
}
