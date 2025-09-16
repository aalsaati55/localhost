//! # Localhost HTTP Server
//! 
//! A custom HTTP/1.1 server implementation in Rust that uses epoll for
//! single-threaded, event-driven connection handling.

// Core modules
pub mod config;      // Configuration parsing from TOML
pub mod epoll;       // Epoll wrapper for event-driven I/O
pub mod net;         // Network utilities and socket management
pub mod conn;        // Connection state management
pub mod timer;       // Timeout handling
pub mod session;     // Session and cookie management
pub mod errors;      // Error types and handling
pub mod util;        // Utility functions

// HTTP protocol implementation
pub mod http {
    pub mod request;   // HTTP request parsing
    pub mod response;  // HTTP response building
    pub mod headers;   // Header management
    pub mod status;    // HTTP status codes
}

// Request handlers
pub mod handlers {
    pub mod static_;   // Static file serving
    pub mod upload;    // File upload handling
    pub mod cgi;       // CGI script execution
}

// Routing system
pub mod router {
    pub mod route;     // Route definitions
    pub mod matcher;   // Route matching logic
}

// Testing modules
#[cfg(test)]
pub mod tests {
    pub mod integration;
    pub mod stress;
}

// Re-export main types for easy access
pub use config::Config;
pub use errors::{ServerError, Result};

/// Main server struct that holds all the state
pub struct Server {
    config: Config,
    // We'll add more fields as we build them
}

impl Server {
    /// Create a new server with the given configuration
    pub fn new(config: Config) -> Result<Self> {
        Ok(Server { config })
    }

    /// Start the server (we'll implement this later)
    pub fn run(&mut self) -> Result<()> {
        println!("Server starting...");
        // TODO: Implement the main event loop
        Ok(())
    }
}
