use std::fmt;
use std::io;
use std::error::Error;

/// Result type used throughout the server
pub type Result<T> = std::result::Result<T, ServerError>;

/// All possible errors that can occur in our server
#[derive(Debug)]
pub enum ServerError {
    /// I/O errors (file operations, network)
    Io(io::Error),
    
    /// Configuration parsing errors
    Config(String),
    
    /// HTTP parsing errors
    HttpParse(String),
    
    /// Invalid HTTP method
    InvalidMethod(String),
    
    /// Invalid HTTP version
    InvalidVersion(String),
    
    /// Request timeout
    Timeout,
    
    /// Request too large
    RequestTooLarge,
    
    /// Internal server error
    Internal(String),
    
    /// CGI execution error
    CgiError(String),
    
    /// Route not found
    NotFound,
    
    /// Method not allowed
    MethodNotAllowed,
    
    /// Bad request
    BadRequest(String),
    
    /// Network-related errors
    NetworkError(String),
    
    /// Request parsing errors
    ParseError(String),
    
    /// System call errors
    SystemError(String),
}

impl fmt::Display for ServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ServerError::Io(err) => write!(f, "I/O error: {}", err),
            ServerError::Config(msg) => write!(f, "Configuration error: {}", msg),
            ServerError::HttpParse(msg) => write!(f, "HTTP parsing error: {}", msg),
            ServerError::InvalidMethod(method) => write!(f, "Invalid HTTP method: {}", method),
            ServerError::InvalidVersion(version) => write!(f, "Invalid HTTP version: {}", version),
            ServerError::Timeout => write!(f, "Request timeout"),
            ServerError::RequestTooLarge => write!(f, "Request entity too large"),
            ServerError::Internal(msg) => write!(f, "Internal server error: {}", msg),
            ServerError::CgiError(msg) => write!(f, "CGI error: {}", msg),
            ServerError::NotFound => write!(f, "Not found"),
            ServerError::MethodNotAllowed => write!(f, "Method not allowed"),
            ServerError::BadRequest(msg) => write!(f, "Bad request: {}", msg),
            ServerError::NetworkError(msg) => write!(f, "Network error: {}", msg),
            ServerError::ParseError(msg) => write!(f, "Parse error: {}", msg),
            ServerError::SystemError(msg) => write!(f, "System error: {}", msg),
        }
    }
}

impl std::error::Error for ServerError {}

impl From<io::Error> for ServerError {
    fn from(err: io::Error) -> Self {
        ServerError::Io(err)
    }
}

impl From<toml::de::Error> for ServerError {
    fn from(err: toml::de::Error) -> Self {
        ServerError::Config(err.to_string())
    }
}

impl ServerError {
    /// Convert error to HTTP status code
    pub fn to_status_code(&self) -> u16 {
        match self {
            ServerError::BadRequest(_) => 400,
            ServerError::NotFound => 404,
            ServerError::MethodNotAllowed => 405,
            ServerError::RequestTooLarge => 413,
            ServerError::Timeout => 408,
            ServerError::NetworkError(_) => 500,
            ServerError::ParseError(_) => 400,
            ServerError::SystemError(_) => 500,
            _ => 500, // Internal server error for everything else
        }
    }
    
    /// Get error message for HTTP response
    pub fn to_http_message(&self) -> &'static str {
        match self {
            ServerError::BadRequest(_) => "Bad Request",
            ServerError::NotFound => "Not Found",
            ServerError::MethodNotAllowed => "Method Not Allowed",
            ServerError::RequestTooLarge => "Request Entity Too Large",
            ServerError::Timeout => "Request Timeout",
            ServerError::NetworkError(_) => "Internal Server Error",
            ServerError::ParseError(_) => "Bad Request",
            ServerError::SystemError(_) => "Internal Server Error",
            _ => "Internal Server Error",
        }
    }
}