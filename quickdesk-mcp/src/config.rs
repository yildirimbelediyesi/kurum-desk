use std::path::PathBuf;

use clap::Parser;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportMode {
    Stdio,
    Http,
}

impl std::str::FromStr for TransportMode {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "stdio" => Ok(TransportMode::Stdio),
            "http" => Ok(TransportMode::Http),
            other => Err(format!(
                "unknown transport mode '{}', expected 'stdio' or 'http'",
                other
            )),
        }
    }
}

impl std::fmt::Display for TransportMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TransportMode::Stdio => write!(f, "stdio"),
            TransportMode::Http => write!(f, "http"),
        }
    }
}

#[derive(Parser, Clone)]
#[command(name = "quickdesk-mcp", about = "MCP bridge for QuickDesk remote desktop")]
pub struct AppConfig {
    /// Transport mode: "stdio" (default) or "http"
    #[arg(long, default_value = "stdio", env = "QUICKDESK_TRANSPORT")]
    pub transport: TransportMode,

    /// QuickDesk WebSocket server URL
    #[arg(long, default_value = "ws://127.0.0.1:9600")]
    pub ws_url: String,

    /// Authentication token for full-control access
    #[arg(long, env = "QUICKDESK_TOKEN")]
    pub token: Option<String>,

    /// File holding the full-control token. QuickDesk rewrites it on every launch,
    /// so it is read again on each (re)connect.
    #[arg(long, env = "QUICKDESK_TOKEN_FILE")]
    pub token_file: Option<PathBuf>,

    /// Authentication token for read-only access (screenshot, status only — no input)
    #[arg(long, env = "QUICKDESK_READONLY_TOKEN")]
    pub readonly_token: Option<String>,

    /// Comma-separated list of allowed device IDs (restrict which devices AI can connect to)
    #[arg(long, env = "QUICKDESK_ALLOWED_DEVICES", value_delimiter = ',')]
    pub allowed_devices: Option<Vec<String>>,

    /// Maximum API requests per minute per client (0 = unlimited)
    #[arg(long, env = "QUICKDESK_RATE_LIMIT", default_value = "0")]
    pub rate_limit: i32,

    /// Session timeout in seconds (0 = no timeout)
    #[arg(long, env = "QUICKDESK_SESSION_TIMEOUT", default_value = "0")]
    pub session_timeout: i32,

    /// HTTP listen port (only used when transport=http)
    #[arg(long, default_value = "8080", env = "QUICKDESK_HTTP_PORT")]
    pub port: u16,

    /// HTTP listen host (only used when transport=http)
    #[arg(long, default_value = "127.0.0.1", env = "QUICKDESK_HTTP_HOST")]
    pub host: String,

    /// Bearer token HTTP clients must send (required when transport=http)
    #[arg(long, env = "QUICKDESK_HTTP_TOKEN", hide_env_values = true)]
    pub http_token: Option<String>,

    /// Allowed CORS origins, comma-separated (only used when transport=http, empty = no CORS headers)
    #[arg(long, env = "QUICKDESK_CORS_ORIGIN", value_delimiter = ',')]
    pub cors_origin: Option<Vec<String>>,

    /// Enable stateless HTTP mode (no session tracking). Default is stateful.
    #[arg(long, default_value = "false")]
    pub stateless: bool,
}

impl AppConfig {
    /// Where the WebSocket token comes from.
    /// Prefers an explicit full-control token, then readonly, then the token file.
    pub fn token_source(&self) -> TokenSource {
        if let Some(t) = self.token.as_ref().or(self.readonly_token.as_ref()) {
            TokenSource::Fixed(t.clone())
        } else if let Some(p) = &self.token_file {
            TokenSource::File(p.clone())
        } else {
            TokenSource::None
        }
    }
}

#[derive(Clone)]
pub enum TokenSource {
    None,
    Fixed(String),
    File(PathBuf),
}

impl TokenSource {
    pub fn load(&self) -> Result<Option<String>, String> {
        match self {
            TokenSource::None => Ok(None),
            TokenSource::Fixed(t) => Ok(Some(t.clone())),
            TokenSource::File(p) => {
                let raw = std::fs::read_to_string(p).map_err(|e| {
                    format!("Cannot read token file {} (is QuickDesk running?): {e}", p.display())
                })?;
                let token = raw.trim();
                if token.is_empty() {
                    return Err(format!("Token file {} is empty", p.display()));
                }
                Ok(Some(token.to_string()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_file_is_reread_and_must_not_be_empty() {
        let path = std::env::temp_dir().join(format!("qd-token-{}", uuid::Uuid::new_v4()));
        let source = TokenSource::File(path.clone());
        assert!(source.load().is_err());
        std::fs::write(&path, "first\n").unwrap();
        assert_eq!(source.load().unwrap().as_deref(), Some("first"));
        std::fs::write(&path, "second").unwrap();
        assert_eq!(source.load().unwrap().as_deref(), Some("second"));
        std::fs::write(&path, " \n").unwrap();
        assert!(source.load().is_err());
        std::fs::remove_file(&path).unwrap();
    }
}
