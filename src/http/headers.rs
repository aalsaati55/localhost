use std::collections::HashMap;
use std::fmt;

/// HTTP headers collection with case-insensitive lookup
#[derive(Debug, Clone)]
pub struct Headers {
    inner: HashMap<String, String>,
}

impl Headers {
    /// Create a new empty headers collection
    pub fn new() -> Self {
        Headers {
            inner: HashMap::new(),
        }
    }
    
    /// Insert a header (case-insensitive)
    pub fn insert<K: AsRef<str>, V: AsRef<str>>(&mut self, key: K, value: V) {
        self.inner.insert(
            key.as_ref().to_lowercase(),
            value.as_ref().to_string(),
        );
    }
    
    /// Get a header value (case-insensitive)
    pub fn get<K: AsRef<str>>(&self, key: K) -> Option<&String> {
        self.inner.get(&key.as_ref().to_lowercase())
    }
    
    /// Check if a header exists (case-insensitive)
    pub fn contains_key<K: AsRef<str>>(&self, key: K) -> bool {
        self.inner.contains_key(&key.as_ref().to_lowercase())
    }
    
    /// Remove a header (case-insensitive)
    pub fn remove<K: AsRef<str>>(&mut self, key: K) -> Option<String> {
        self.inner.remove(&key.as_ref().to_lowercase())
    }
    
    /// Get all headers as an iterator
    pub fn iter(&self) -> impl Iterator<Item = (&String, &String)> {
        self.inner.iter()
    }
    
    /// Get the number of headers
    pub fn len(&self) -> usize {
        self.inner.len()
    }
    
    /// Check if headers collection is empty
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }
    
    /// Parse headers from raw HTTP header lines
    pub fn parse_from_lines(lines: &[&str]) -> Result<Self, String> {
        let mut headers = Headers::new();
        
        for line in lines {
            if let Some((key, value)) = parse_header_line(line)? {
                headers.insert(key, value);
            }
        }
        
        Ok(headers)
    }
    
    /// Get content length as usize if present and valid
    pub fn content_length(&self) -> Option<usize> {
        self.get(CONTENT_LENGTH)?
            .parse()
            .ok()
    }
    
    /// Check if connection should be kept alive
    pub fn is_keep_alive(&self) -> bool {
        match self.get(CONNECTION) {
            Some(value) => value.to_lowercase() == "keep-alive",
            None => false, // HTTP/1.0 default is close
        }
    }
    
    /// Check if transfer encoding is chunked
    pub fn is_chunked(&self) -> bool {
        match self.get(TRANSFER_ENCODING) {
            Some(value) => value.to_lowercase().contains("chunked"),
            None => false,
        }
    }
    
    /// Get host header
    pub fn host(&self) -> Option<&String> {
        self.get(HOST)
    }
    
    /// Get user agent
    pub fn user_agent(&self) -> Option<&String> {
        self.get(USER_AGENT)
    }
}

impl Default for Headers {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for Headers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (key, value) in &self.inner {
            writeln!(f, "{}: {}", key, value)?;
        }
        Ok(())
    }
}

/// Parse a single header line
fn parse_header_line(line: &str) -> Result<Option<(String, String)>, String> {
    let line = line.trim();
    
    // Skip empty lines
    if line.is_empty() {
        return Ok(None);
    }
    
    // Find the colon separator
    if let Some(colon_pos) = line.find(':') {
        let key = line[..colon_pos].trim();
        let value = line[colon_pos + 1..].trim();
        
        if key.is_empty() {
            return Err("Empty header name".to_string());
        }
        
        // Validate header name (basic validation)
        if !is_valid_header_name(key) {
            return Err(format!("Invalid header name: {}", key));
        }
        
        Ok(Some((key.to_string(), value.to_string())))
    } else {
        Err(format!("Invalid header line: {}", line))
    }
}

/// Basic validation for header names
fn is_valid_header_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| {
        c.is_ascii_alphanumeric() || c == '-' || c == '_'
    })
}

// Common HTTP header names as constants
pub const ACCEPT: &str = "accept";
pub const ACCEPT_ENCODING: &str = "accept-encoding";
pub const ACCEPT_LANGUAGE: &str = "accept-language";
pub const AUTHORIZATION: &str = "authorization";
pub const CACHE_CONTROL: &str = "cache-control";
pub const CONNECTION: &str = "connection";
pub const CONTENT_ENCODING: &str = "content-encoding";
pub const CONTENT_LENGTH: &str = "content-length";
pub const CONTENT_TYPE: &str = "content-type";
pub const COOKIE: &str = "cookie";
pub const DATE: &str = "date";
pub const ETAG: &str = "etag";
pub const EXPECT: &str = "expect";
pub const HOST: &str = "host";
pub const IF_MODIFIED_SINCE: &str = "if-modified-since";
pub const IF_NONE_MATCH: &str = "if-none-match";
pub const LAST_MODIFIED: &str = "last-modified";
pub const LOCATION: &str = "location";
pub const REFERER: &str = "referer";
pub const SERVER: &str = "server";
pub const SET_COOKIE: &str = "set-cookie";
pub const TRANSFER_ENCODING: &str = "transfer-encoding";
pub const USER_AGENT: &str = "user-agent";
pub const WWW_AUTHENTICATE: &str = "www-authenticate";

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_headers_case_insensitive() {
        let mut headers = Headers::new();
        headers.insert("Content-Type", "text/html");
        
        assert_eq!(headers.get("content-type"), Some(&"text/html".to_string()));
        assert_eq!(headers.get("CONTENT-TYPE"), Some(&"text/html".to_string()));
        assert_eq!(headers.get("Content-Type"), Some(&"text/html".to_string()));
    }
    
    #[test]
    fn test_parse_header_line() {
        let result = parse_header_line("Content-Type: text/html").unwrap();
        assert_eq!(result, Some(("Content-Type".to_string(), "text/html".to_string())));
        
        let result = parse_header_line("  Host:   example.com  ").unwrap();
        assert_eq!(result, Some(("Host".to_string(), "example.com".to_string())));
        
        assert!(parse_header_line("Invalid header line").is_err());
        assert!(parse_header_line(": no name").is_err());
    }
    
    #[test]
    fn test_content_length() {
        let mut headers = Headers::new();
        headers.insert("Content-Length", "1024");
        
        assert_eq!(headers.content_length(), Some(1024));
        
        headers.insert("Content-Length", "invalid");
        assert_eq!(headers.content_length(), None);
    }
    
    #[test]
    fn test_is_chunked() {
        let mut headers = Headers::new();
        headers.insert("Transfer-Encoding", "chunked");
        assert!(headers.is_chunked());
        
        headers.insert("Transfer-Encoding", "gzip, chunked");
        assert!(headers.is_chunked());
        
        headers.insert("Transfer-Encoding", "gzip");
        assert!(!headers.is_chunked());
    }
}