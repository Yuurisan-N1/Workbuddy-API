use std::path::Path;

use crate::support::error::{AppError, AppResult};

#[derive(Debug, Clone)]
pub struct Proxy {
    pub url: String,
}

impl Proxy {
    pub fn masked(&self) -> String {
        let Some(after_scheme) = self.url.split("://").nth(1) else {
            return String::from("http://user:pass@***:***");
        };
        let after_at = after_scheme.rsplit('@').next().unwrap_or(after_scheme);
        let (host, port) = match after_at.rsplit_once(':') {
            Some((host, port)) => (host, port),
            None => (after_at, ""),
        };
        let octets: Vec<&str> = host.split('.').collect();
        let hidden = if octets.len() == 4 {
            format!("{}*****{}", octets[0], octets[3])
        } else if host.len() > 4 {
            format!("{}*****{}", &host[..2], &host[host.len() - 2..])
        } else {
            String::from("***")
        };
        if port.is_empty() {
            format!("http://user:pass@{}:***", hidden)
        } else {
            format!("http://user:pass@{}:{}", hidden, port)
        }
    }
}

pub fn read(path: &Path) -> AppResult<Vec<Proxy>> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => {
            return Err(AppError::config(format!(
                "proxy.txt could not be read: {}",
                err
            )))
        }
    };
    let mut list = Vec::new();
    for raw in text.lines() {
        let row = raw.trim();
        if row.is_empty() || row.starts_with('#') {
            continue;
        }
        list.push(Proxy {
            url: row.to_string(),
        });
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv4_host_is_masked_at_edges() {
        let proxy = Proxy {
            url: "http://u:p@203.0.113.77:8080".into(),
        };
        assert!(proxy.masked().contains("203*****77"));
        assert!(!proxy.masked().contains("192.168"));
    }

    #[test]
    fn hostname_is_masked_at_edges() {
        let proxy = Proxy {
            url: "http://u:p@gate.example.com:8080".into(),
        };
        assert!(proxy.masked().contains("ga*****om"));
    }
}
