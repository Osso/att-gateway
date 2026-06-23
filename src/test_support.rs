use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

static ENV_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

pub struct MockGateway {
    host: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl MockGateway {
    pub fn start(handler: fn(&str) -> (&'static str, String)) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let thread_requests = Arc::clone(&requests);

        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                handle_connection(stream, &thread_requests, handler);
            }
        });

        Self {
            host: display_addr(address),
            requests,
        }
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

fn handle_connection(
    mut stream: std::net::TcpStream,
    requests: &Arc<Mutex<Vec<String>>>,
    handler: fn(&str) -> (&'static str, String),
) {
    let mut buffer = [0_u8; 8192];
    let bytes = stream.read(&mut buffer).unwrap();
    let request = String::from_utf8_lossy(&buffer[..bytes]).to_string();
    let request_line = request.lines().next().unwrap_or_default().to_string();
    requests
        .lock()
        .unwrap()
        .push(format!("{request_line}\n{request}"));

    let (status, body) = handler(&request_line);
    let response = format!(
        "HTTP/1.1 {status}\r\ncontent-type: text/html\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream.write_all(response.as_bytes()).unwrap();
}

fn display_addr(addr: SocketAddr) -> String {
    format!("{}:{}", addr.ip(), addr.port())
}

struct XdgGuard {
    previous: Option<String>,
}

impl Drop for XdgGuard {
    fn drop(&mut self) {
        unsafe {
            if let Some(previous) = &self.previous {
                std::env::set_var("XDG_CONFIG_HOME", previous);
            } else {
                std::env::remove_var("XDG_CONFIG_HOME");
            }
        }
    }
}

pub fn with_config_home(test: impl FnOnce(&Path)) {
    let _lock = ENV_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let path = std::env::temp_dir().join(format!(
        "att-gateway-config-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&path).unwrap();
    let guard = XdgGuard {
        previous: std::env::var("XDG_CONFIG_HOME").ok(),
    };
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", &path);
    }

    test(&path);

    drop(guard);
    std::fs::remove_dir_all(path).ok();
}
