/// HTTP status codes and their reason phrases
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusCode {
    pub code: u16,
}

impl StatusCode {
    // Success codes
    pub const OK: StatusCode = StatusCode { code: 200 };
    pub const CREATED: StatusCode = StatusCode { code: 201 };
    pub const NO_CONTENT: StatusCode = StatusCode { code: 204 };
    
    // Redirection codes
    pub const MOVED_PERMANENTLY: StatusCode = StatusCode { code: 301 };
    pub const FOUND: StatusCode = StatusCode { code: 302 };
    pub const NOT_MODIFIED: StatusCode = StatusCode { code: 304 };
    
    // Client error codes
    pub const BAD_REQUEST: StatusCode = StatusCode { code: 400 };
    pub const FORBIDDEN: StatusCode = StatusCode { code: 403 };
    pub const NOT_FOUND: StatusCode = StatusCode { code: 404 };
    pub const METHOD_NOT_ALLOWED: StatusCode = StatusCode { code: 405 };
    pub const REQUEST_TIMEOUT: StatusCode = StatusCode { code: 408 };
    pub const REQUEST_ENTITY_TOO_LARGE: StatusCode = StatusCode { code: 413 };
    
    // Server error codes
    pub const INTERNAL_SERVER_ERROR: StatusCode = StatusCode { code: 500 };
    pub const NOT_IMPLEMENTED: StatusCode = StatusCode { code: 501 };
    pub const BAD_GATEWAY: StatusCode = StatusCode { code: 502 };
    pub const SERVICE_UNAVAILABLE: StatusCode = StatusCode { code: 503 };
    
    /// Create a new status code
    pub const fn new(code: u16) -> Self {
        StatusCode { code }
    }
    
    /// Get the reason phrase for this status code
    pub fn reason_phrase(&self) -> &'static str {
        match self.code {
            200 => "OK",
            201 => "Created",
            204 => "No Content",
            301 => "Moved Permanently",
            302 => "Found",
            304 => "Not Modified",
            400 => "Bad Request",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            408 => "Request Timeout",
            413 => "Request Entity Too Large",
            500 => "Internal Server Error",
            501 => "Not Implemented",
            502 => "Bad Gateway",
            503 => "Service Unavailable",
            _ => "Unknown",
        }
    }
    
    /// Check if this is a success status (2xx)
    pub fn is_success(&self) -> bool {
        self.code >= 200 && self.code < 300
    }
    
    /// Check if this is a redirection status (3xx)
    pub fn is_redirection(&self) -> bool {
        self.code >= 300 && self.code < 400
    }
    
    /// Check if this is a client error status (4xx)
    pub fn is_client_error(&self) -> bool {
        self.code >= 400 && self.code < 500
    }
    
    /// Check if this is a server error status (5xx)
    pub fn is_server_error(&self) -> bool {
        self.code >= 500 && self.code < 600
    }
}

impl From<u16> for StatusCode {
    fn from(code: u16) -> Self {
        StatusCode::new(code)
    }
}

impl From<StatusCode> for u16 {
    fn from(status: StatusCode) -> Self {
        status.code
    }
}

impl std::fmt::Display for StatusCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.code, self.reason_phrase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_status_codes() {
        assert_eq!(StatusCode::OK.code, 200);
        assert_eq!(StatusCode::OK.reason_phrase(), "OK");
        assert!(StatusCode::OK.is_success());
        
        assert_eq!(StatusCode::NOT_FOUND.code, 404);
        assert_eq!(StatusCode::NOT_FOUND.reason_phrase(), "Not Found");
        assert!(StatusCode::NOT_FOUND.is_client_error());
        
        assert_eq!(StatusCode::INTERNAL_SERVER_ERROR.code, 500);
        assert!(StatusCode::INTERNAL_SERVER_ERROR.is_server_error());
    }
    
    #[test]
    fn test_status_display() {
        assert_eq!(StatusCode::OK.to_string(), "200 OK");
        assert_eq!(StatusCode::NOT_FOUND.to_string(), "404 Not Found");
    }
}