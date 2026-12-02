use std::collections::HashMap;
use std::process::Stdio;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;

use crate::support::error::{AppError, AppResult};

const BRIDGE_SCRIPT: &str = "curl_cffi_bridge.py";

#[derive(Debug, Clone)]
pub struct UpstreamResponse {
    pub status: u16,
    #[allow(dead_code)]
    pub headers: HashMap<String, String>,
    pub body: String,
}

#[derive(Clone)]
pub struct Transport {
    python: String,
    script: String,
    proxy: Option<String>,
}

impl Transport {
    pub fn with_proxy(&self, proxy: Option<String>) -> Transport {
        Transport {
            python: self.python.clone(),
            script: self.script.clone(),
            proxy,
        }
    }

    pub fn discover(proxy: Option<String>) -> AppResult<Transport> {
        let base = pick_python().ok_or_else(|| {
            AppError::config(String::from(
                "no python interpreter was found for the transport helper, install python3 with python3-venv (sudo apt install python3 python3-venv python3-pip) or add python to PATH on Windows",
            ))
        })?;
        if !std::path::Path::new(BRIDGE_SCRIPT).exists() {
            return Err(AppError::config(format!(
                "the transport helper {} is missing",
                BRIDGE_SCRIPT
            )));
        }
        let python = ensure_venv(&base, proxy.as_deref())?;
        Ok(Transport {
            python,
            script: String::from(BRIDGE_SCRIPT),
            proxy,
        })
    }

    pub fn python(&self) -> &str {
        &self.python
    }

    fn payload(
        &self,
        mode: &str,
        method: &str,
        url: &str,
        headers: &[(&str, String)],
        body: Option<&str>,
        timeout: u64,
    ) -> String {
        let mut map = serde_json::Map::new();
        map.insert(String::from("mode"), serde_json::json!(mode));
        map.insert(String::from("method"), serde_json::json!(method));
        map.insert(String::from("url"), serde_json::json!(url));
        map.insert(String::from("timeout"), serde_json::json!(timeout));
        let mut header_map = serde_json::Map::new();
        for (name, value) in headers {
            if value.is_empty() {
                continue;
            }
            header_map.insert(name.to_string(), serde_json::json!(value));
        }
        map.insert(String::from("headers"), serde_json::Value::Object(header_map));
        if let Some(body) = body {
            map.insert(String::from("body"), serde_json::json!(body));
        }
        if let Some(proxy) = &self.proxy {
            map.insert(String::from("proxy"), serde_json::json!(proxy));
        }
        serde_json::Value::Object(map).to_string()
    }

    async fn launch(
        &self,
        payload: &str,
    ) -> AppResult<(Child, BufReader<tokio::process::ChildStdout>)> {
        let mut child = Command::new(&self.python)
            .arg(&self.script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .map_err(|err| {
                AppError::http(format!("the transport helper could not start: {}", err))
            })?;

        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| AppError::http(String::from("the transport helper has no stdin")))?;
        let payload = payload.to_string();
        tokio::spawn(async move {
            let _ = stdin.write_all(payload.as_bytes()).await;
            let _ = stdin.shutdown().await;
        });

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::http(String::from("the transport helper has no stdout")))?;
        Ok((child, BufReader::new(stdout)))
    }

    pub async fn request(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, String)],
        body: Option<&str>,
        timeout: u64,
    ) -> AppResult<UpstreamResponse> {
        let payload = self.payload("request", method, url, headers, body, timeout);
        let (mut child, mut reader) = self.launch(&payload).await?;
        let mut line = String::new();
        let read = reader.read_line(&mut line).await.map_err(|err| {
            AppError::http(format!("the transport reply could not be read: {}", err))
        })?;
        if read == 0 {
            let _ = child.wait().await;
            return Err(AppError::http(String::from(
                "the transport helper closed before answering",
            )));
        }
        let _ = child.wait().await;
        let value: serde_json::Value = serde_json::from_str(line.trim())
            .map_err(|err| AppError::json(format!("the transport reply is not valid: {}", err)))?;
        if let Some(error) = value.get("error").and_then(|error| error.as_str()) {
            return Err(AppError::http(error.to_string()));
        }
        let status = value.get("status").and_then(|s| s.as_u64()).unwrap_or(0) as u16;
        let mut headers = HashMap::new();
        if let Some(map) = value.get("headers").and_then(|h| h.as_object()) {
            for (name, value) in map {
                if let Some(text) = value.as_str() {
                    headers.insert(name.clone(), text.to_string());
                }
            }
        }
        let body = value
            .get("body")
            .and_then(|b| b.as_str())
            .unwrap_or("")
            .to_string();
        Ok(UpstreamResponse {
            status,
            headers,
            body,
        })
    }

    pub async fn stream(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, String)],
        body: Option<&str>,
        timeout: u64,
    ) -> AppResult<(u16, HashMap<String, String>, mpsc::UnboundedReceiver<String>)> {
        let payload = self.payload("stream", method, url, headers, body, timeout);
        let (child, mut reader) = self.launch(&payload).await?;

        let mut line = String::new();
        let read = reader
            .read_line(&mut line)
            .await
            .map_err(|err| AppError::http(format!("the stream header could not be read: {}", err)))?;
        if read == 0 {
            return Err(AppError::http(String::from(
                "the transport helper closed before the stream started",
            )));
        }
        let value: serde_json::Value = serde_json::from_str(line.trim())
            .map_err(|err| AppError::json(format!("the stream header is not valid: {}", err)))?;
        if let Some(error) = value.get("error").and_then(|error| error.as_str()) {
            return Err(AppError::http(error.to_string()));
        }
        let status = value.get("status").and_then(|s| s.as_u64()).unwrap_or(0) as u16;
        let mut resp_headers = HashMap::new();
        if let Some(map) = value.get("headers").and_then(|h| h.as_object()) {
            for (name, value) in map {
                if let Some(text) = value.as_str() {
                    resp_headers.insert(name.clone(), text.to_string());
                }
            }
        }

        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut child = child;
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line).await {
                    Ok(0) => break,
                    Ok(_) => {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        let value: serde_json::Value = match serde_json::from_str(trimmed) {
                            Ok(value) => value,
                            Err(_) => continue,
                        };
                        if let Some(chunk) = value.get("chunk").and_then(|c| c.as_str()) {
                            if tx.send(chunk.to_string()).is_err() {
                                break;
                            }
                        }
                        if value.get("done").and_then(|d| d.as_bool()).unwrap_or(false) {
                            break;
                        }
                        if value.get("error").is_some() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let _ = child.wait().await;
        });
        Ok((status, resp_headers, rx))
    }
}

fn ensure_venv(base: &str, proxy: Option<&str>) -> AppResult<String> {
    let venv_dir = std::path::Path::new(".venv");
    let venv_python = if cfg!(windows) {
        venv_dir.join("Scripts").join("python.exe")
    } else {
        venv_dir.join("bin").join("python3")
    };
    if !venv_python.exists() {
        let _ = std::process::Command::new(base)
            .args(["-m", "venv", ".venv"])
            .output();
    }
    if !venv_python.exists() {
        return Err(AppError::config(String::from(
            "the isolated venv could not be created with the discovered python",
        )));
    }
    let mut pip = std::process::Command::new(&venv_python);
    pip.args(["-m", "pip", "install", "--quiet", "--disable-pip-version-check", "curl_cffi"]);
    if let Some(proxy) = proxy {
        pip.env("HTTPS_PROXY", proxy).env("HTTP_PROXY", proxy);
    }
    let _ = pip.output();
    let check = std::process::Command::new(&venv_python)
        .args(["-c", "import curl_cffi"])
        .output();
    match check {
        Ok(out) if out.status.success() => Ok(venv_python.to_string_lossy().to_string()),
        Ok(out) => {
            let tail = String::from_utf8_lossy(&out.stderr);
            let tail = tail.lines().rev().take(2).collect::<Vec<_>>().join(" ");
            Err(AppError::config(format!(
                "curl_cffi is missing in the transport venv, pip install failed {}",
                tail
            )))
        }
        Err(err) => Err(AppError::config(format!(
            "the transport venv python could not be executed: {}",
            err
        ))),
    }
}

fn pick_python() -> Option<String> {
    if let Some(found) = scan_python() {
        return Some(found);
    }
    install_python();
    scan_python()
}

fn scan_python() -> Option<String> {
    for candidate in ["python3", "python", "py"] {
        if resolves(candidate) {
            return Some(String::from(candidate));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        if let Some(exe) = newest_python_in(&std::path::PathBuf::from(local).join("Programs").join("Python")) {
            return Some(exe);
        }
    }
    let extra_dirs: Vec<std::path::PathBuf> = if cfg!(windows) {
        ["C:", "D:", "E:", "F:"].iter().map(std::path::PathBuf::from).collect()
    } else if cfg!(target_os = "macos") {
        vec![
            std::path::PathBuf::from("/opt/homebrew/bin"),
            std::path::PathBuf::from("/usr/local/bin"),
        ]
    } else {
        vec![
            std::path::PathBuf::from("/usr/bin"),
            std::path::PathBuf::from("/usr/local/bin"),
            std::path::PathBuf::from("/data/data/com.termux/files/usr/bin"),
        ]
    };
    for dir in extra_dirs {
        if cfg!(windows) {
            if let Some(exe) = newest_python_in(&dir) {
                return Some(exe);
            }
        } else {
            let exe = dir.join("python3");
            if exe.is_file() {
                return Some(exe.to_string_lossy().to_string());
            }
        }
    }
    None
}

fn newest_python_in(dir: &std::path::Path) -> Option<String> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().to_string());
        let is_python_dir = name.starts_with("Python3") || name.starts_with("python3.");
        if path.is_dir() && is_python_dir {
            let exe = path.join("python.exe");
            if exe.is_file() {
                found.push(exe);
            }
        }
    }
    found.sort();
    found.pop().map(|exe| exe.to_string_lossy().to_string())
}

fn install_python() {
    let managers: &[&[&str]] = if cfg!(windows) {
        &[&["winget", "install", "-e", "--id", "Python.Python.3.12", "--silent",
            "--accept-package-agreements", "--accept-source-agreements"]]
    } else if cfg!(target_os = "macos") {
        &[&["brew", "install", "python3"]]
    } else {
        &[
            &["apt-get", "install", "-y", "python3", "python3-venv", "python3-pip"],
            &["dnf", "install", "-y", "python3", "python3-pip"],
            &["pacman", "-S", "--noconfirm", "python"],
            &["apk", "add", "python3", "py3-pip"],
            &["pkg", "install", "-y", "python", "python-pip"],
        ]
    };
    for manager in managers.iter() {
        let command = &manager[0];
        if resolves(command) || which(command) {
            let _ = std::process::Command::new(command)
                .args(&manager[1..])
                .output();
            if scan_python().is_some() {
                return;
            }
            if !cfg!(windows) {
                let _ = std::process::Command::new("sudo")
                    .args(*manager)
                    .output();
                if scan_python().is_some() {
                    return;
                }
            }
        }
    }
}

fn resolves(binary: &str) -> bool {
    if cfg!(windows) {
        std::process::Command::new("where").arg(binary).output()
            .map(|out| out.status.success())
            .unwrap_or(false)
    } else {
        std::process::Command::new("sh")
            .args(["-c", &format!("command -v {} >/dev/null 2>&1", binary)])
            .output()
            .map(|out| out.status.success())
            .unwrap_or(false)
    }
}

fn which(binary: &str) -> bool {
    let path = std::env::var("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path) {
        if dir.join(binary).is_file() {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_python_interpreter_is_discovered() {
        assert!(pick_python().is_some());
    }
}
