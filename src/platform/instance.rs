use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

type WakeFn = Box<dyn Fn() + Send + Sync>;

pub struct SingleInstance {
    port: u16,
    lock_path: PathBuf,
    on_show: Arc<Mutex<Option<WakeFn>>>,
}

fn instance_lock_path() -> Option<PathBuf> {
    crate::config::app_cache_dir()
        .ok()
        .map(|d| d.join("instance.port"))
}

fn try_signal_existing(lock_path: &Path) -> bool {
    let Ok(raw) = std::fs::read_to_string(lock_path) else {
        return false;
    };
    let Ok(port) = raw.trim().parse::<u16>() else {
        return false;
    };
    let addr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(150)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
    if stream.write_all(b"SHOW\n").is_err() {
        return false;
    }
    let mut reply = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut reply).is_ok() && reply.trim() == "OK"
}

impl SingleInstance {
    pub fn acquire(skip_existing_check: bool) -> Option<Self> {
        let lock_path = instance_lock_path()?;
        if !skip_existing_check && try_signal_existing(&lock_path) {
            return None;
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
        let port = listener.local_addr().ok()?.port();
        if let Some(parent) = lock_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = lock_path.with_extension("port.tmp");
        if std::fs::write(&tmp, port.to_string()).is_ok() {
            let _ = std::fs::rename(&tmp, &lock_path);
        } else {
            let _ = std::fs::write(&lock_path, port.to_string());
        }

        let on_show: Arc<Mutex<Option<WakeFn>>> = Arc::new(Mutex::new(None));
        let cb_ref = Arc::clone(&on_show);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
                let mut line = String::new();
                let mut reader = BufReader::new(&stream);
                if reader.read_line(&mut line).is_ok() && line.trim() == "SHOW" {
                    let _ = stream.write_all(b"OK\n");
                    if let Ok(guard) = cb_ref.lock()
                        && let Some(ref cb) = *guard
                    {
                        cb();
                    }
                }
            }
        });

        Some(Self {
            port,
            lock_path,
            on_show,
        })
    }

    pub fn set_on_show(&self, cb: impl Fn() + Send + Sync + 'static) {
        if let Ok(mut guard) = self.on_show.lock() {
            *guard = Some(Box::new(cb));
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        if let Ok(raw) = std::fs::read_to_string(&self.lock_path)
            && raw.trim() == self.port.to_string()
        {
            let _ = std::fs::remove_file(&self.lock_path);
        }
    }
}
