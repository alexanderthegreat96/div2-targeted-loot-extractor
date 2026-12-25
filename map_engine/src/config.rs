//! Scan-server configuration, read from a `.env` file with `env_parser_rs`.
//!
//! Keys (all optional; sensible defaults apply when absent or when there is no
//! `.env` at all):
//!   MAP_ENGINE_HOST     bind address        (default 0.0.0.0)
//!   MAP_ENGINE_PORT     bind port           (default 8820)
//!   MAP_ENGINE_WORKERS  accept threads      (default: available parallelism)
//!
//! An explicit address on the command line (`--serve <addr>`) overrides the
//! host/port read here.

use env_parser_rs::EnvParser;

pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub workers: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: "0.0.0.0".to_string(),
            port: 8820,
            workers: default_workers(),
        }
    }
}

impl ServerConfig {
    /// Load from `.env` in the working directory, falling back to defaults for
    /// any key that is missing or unparsable (and for a missing file entirely).
    pub fn load() -> Self {
        let defaults = Self::default();
        let Ok(env) = EnvParser::from_file(".env", false) else {
            return defaults;
        };
        Self {
            host: env.get_str("MAP_ENGINE_HOST").unwrap_or(defaults.host),
            port: env.get_int::<u16>("MAP_ENGINE_PORT").unwrap_or(defaults.port),
            workers: env
                .get_int::<usize>("MAP_ENGINE_WORKERS")
                .filter(|&n| n > 0)
                .unwrap_or(defaults.workers),
        }
    }

    pub fn addr(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

fn default_workers() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get().min(8))
}
