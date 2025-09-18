use crate::errors::{Result, ServerError};
use crate::http::headers::Headers;
use crate::http::status::StatusCode;
use crate::http::request::HttpVersion;
use std::fmt;
use chrono::{DateTime, Utc};

/// HTTP response builder and container
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: StatusCode,
    pub version: HttpVersion,
    pub headers: Headers,
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// Create a new HTTP response
    pub fn new(status: StatusCode) -> Self {
        let mut response = HttpResponse {
            status,
            version: HttpVersion::Http11,
            headers: Headers::new(),
            body: Vec::new(),
        };
        
        // Add default headers
        response.add_default_headers();
        response
    }
    
    /// Create a response with text body
    pub fn text<T: AsRef<str>>(status: StatusCode, text: T) -> Self {
        let mut response = Self::new(status);
        response.set_body_text(text);
        response
    }
    
    /// Create a response with HTML body
    pub fn html<T: AsRef<str>>(status: StatusCode, html: T) -> Self {
        let mut response = Self::new(status);
        response.set_body_html(html);
        response
    }
    
    /// Create a response with JSON body
    pub fn json<T: AsRef<str>>(status: StatusCode, json: T) -> Self {
        let mut response = Self::new(status);
        response.set_body_json(json);
        response
    }
    
    /// Create a response with binary body
    pub fn binary(status: StatusCode, data: Vec<u8>, content_type: &str) -> Self {
        let mut response = Self::new(status);
        response.set_body_binary(data, content_type);
        response
    }
    
    /// Create a redirect response
    pub fn redirect<T: AsRef<str>>(location: T) -> Self {
        let mut response = Self::new(StatusCode::FOUND);
        response.headers.insert("location", location.as_ref());
        response.set_body_html(&format!(
            "<html><body><h1>302 Found</h1><p>The document has moved <a href=\"{}\">here</a>.</p></body></html>",
            location.as_ref()
        ));
        response
    }
    
    /// Create an error response with custom error page
    pub fn error(status: StatusCode, error_page_content: Option<String>) -> Self {
        let mut response = Self::new(status);
        
        let body = match error_page_content {
            Some(content) => content,
            None => Self::default_error_page(status),
        };
        
        response.set_body_html(body);
        response
    }
    
    /// Set the HTTP version
    pub fn version(mut self, version: HttpVersion) -> Self {
        self.version = version.clone();
        
        // Update connection header based on new version
        match version {
            HttpVersion::Http10 => {
                // HTTP/1.0 defaults to close
                self.headers.insert("connection", "close");
            }
            HttpVersion::Http11 => {
                // HTTP/1.1 defaults to keep-alive
                self.headers.insert("connection", "keep-alive");
            }
        }
        
        self
    }
    
    /// Add a header
    pub fn header<K: AsRef<str>, V: AsRef<str>>(mut self, key: K, value: V) -> Self {
        self.headers.insert(key, value);
        self
    }
    
    /// Set text body
    pub fn set_body_text<T: AsRef<str>>(&mut self, text: T) {
        self.body = text.as_ref().as_bytes().to_vec();
        self.headers.insert("content-type", "text/plain; charset=utf-8");
        self.update_content_length();
    }
    
    /// Set HTML body
    pub fn set_body_html<T: AsRef<str>>(&mut self, html: T) {
        self.body = html.as_ref().as_bytes().to_vec();
        self.headers.insert("content-type", "text/html; charset=utf-8");
        self.update_content_length();
    }
    
    /// Set JSON body
    pub fn set_body_json<T: AsRef<str>>(&mut self, json: T) {
        self.body = json.as_ref().as_bytes().to_vec();
        self.headers.insert("content-type", "application/json; charset=utf-8");
        self.update_content_length();
    }
    
    /// Set binary body
    pub fn set_body_binary(&mut self, data: Vec<u8>, content_type: &str) {
        self.body = data;
        self.headers.insert("content-type", content_type);
        self.update_content_length();
    }
    
    /// Set body from file content with MIME type detection
    pub fn set_body_file(&mut self, data: Vec<u8>, file_path: &str) -> Result<()> {
        let content_type = mime_guess::from_path(file_path)
            .first_or_octet_stream()
            .to_string();
        
        self.set_body_binary(data, &content_type);
        Ok(())
    }
    
    /// Enable chunked transfer encoding
    pub fn chunked(mut self) -> Self {
        self.headers.remove("content-length");
        self.headers.insert("transfer-encoding", "chunked");
        self
    }
    
    /// Set cache control headers
    pub fn cache_control<T: AsRef<str>>(mut self, value: T) -> Self {
        self.headers.insert("cache-control", value.as_ref());
        self
    }
    
    /// Set no-cache headers
    pub fn no_cache(mut self) -> Self {
        self.headers.insert("cache-control", "no-cache, no-store, must-revalidate");
        self.headers.insert("pragma", "no-cache");
        self.headers.insert("expires", "0");
        self
    }
    
    /// Add CORS headers
    pub fn cors(mut self, origin: Option<&str>) -> Self {
        match origin {
            Some(origin) => self.headers.insert("access-control-allow-origin", origin),
            None => self.headers.insert("access-control-allow-origin", "*"),
        }
        self.headers.insert("access-control-allow-methods", "GET, POST, PUT, DELETE, OPTIONS");
        self.headers.insert("access-control-allow-headers", "Content-Type, Authorization");
        self
    }
    
    /// Set a cookie
    pub fn cookie<N: AsRef<str>, V: AsRef<str>>(mut self, name: N, value: V) -> Self {
        let cookie_value = format!("{}={}", name.as_ref(), value.as_ref());
        self.headers.insert("set-cookie", cookie_value);
        self
    }
    
    /// Set a cookie with options
    pub fn cookie_with_options<N: AsRef<str>, V: AsRef<str>>(
        mut self, 
        name: N, 
        value: V, 
        max_age: Option<u64>,
        path: Option<&str>,
        domain: Option<&str>,
        secure: bool,
        http_only: bool
    ) -> Self {
        let mut cookie_value = format!("{}={}", name.as_ref(), value.as_ref());
        
        if let Some(age) = max_age {
            cookie_value.push_str(&format!("; Max-Age={}", age));
        }
        
        if let Some(path) = path {
            cookie_value.push_str(&format!("; Path={}", path));
        }
        
        if let Some(domain) = domain {
            cookie_value.push_str(&format!("; Domain={}", domain));
        }
        
        if secure {
            cookie_value.push_str("; Secure");
        }
        
        if http_only {
            cookie_value.push_str("; HttpOnly");
        }
        
        self.headers.insert("set-cookie", cookie_value);
        self
    }
    
    /// Convert response to bytes for sending over the network
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut response = Vec::new();
        
        // Status line
        let status_line = format!("{} {}\r\n", self.version, self.status);
        response.extend_from_slice(status_line.as_bytes());
        
        // Headers
        for (key, value) in self.headers.iter() {
            let header_line = format!("{}: {}\r\n", key, value);
            response.extend_from_slice(header_line.as_bytes());
        }
        
        // Empty line separating headers from body
        response.extend_from_slice(b"\r\n");
        
        // Body - handle chunked encoding
        if self.is_chunked() {
            self.encode_chunked_body(&mut response);
        } else {
            response.extend_from_slice(&self.body);
        }
        
        response
    }
    
    /// Check if response uses chunked encoding
    pub fn is_chunked(&self) -> bool {
        self.headers.get("transfer-encoding")
            .map(|v| v.to_lowercase().contains("chunked"))
            .unwrap_or(false)
    }
    
    /// Encode body as chunked transfer encoding
    fn encode_chunked_body(&self, response: &mut Vec<u8>) {
        if self.body.is_empty() {
            // Send final chunk for empty body
            response.extend_from_slice(b"0\r\n\r\n");
            return;
        }
        
        // Split body into chunks (8KB chunks for efficiency)
        const CHUNK_SIZE: usize = 8192;
        let mut pos = 0;
        
        while pos < self.body.len() {
            let end = std::cmp::min(pos + CHUNK_SIZE, self.body.len());
            let chunk_data = &self.body[pos..end];
            let chunk_size = chunk_data.len();
            
            // Write chunk size in hex
            let chunk_header = format!("{:X}\r\n", chunk_size);
            response.extend_from_slice(chunk_header.as_bytes());
            
            // Write chunk data
            response.extend_from_slice(chunk_data);
            
            // Write chunk trailer
            response.extend_from_slice(b"\r\n");
            
            pos = end;
        }
        
        // Write final chunk (0-length chunk)
        response.extend_from_slice(b"0\r\n\r\n");
    }
    
    /// Get response as string (for debugging)
    pub fn to_string(&self) -> String {
        String::from_utf8_lossy(&self.to_bytes()).to_string()
    }
    
    /// Check if this response should close the connection
    pub fn should_close_connection(&self) -> bool {
        match self.headers.get("connection") {
            Some(value) => value.to_lowercase() == "close",
            None => match self.version {
                HttpVersion::Http10 => true,  // HTTP/1.0 defaults to close
                HttpVersion::Http11 => false, // HTTP/1.1 defaults to keep-alive
            },
        }
    }
    
    /// Add default headers
    fn add_default_headers(&mut self) {
        // Server identification
        self.headers.insert("server", "localhost/0.1.0");
        
        // Current date
        let now: DateTime<Utc> = Utc::now();
        let date_str = now.format("%a, %d %b %Y %H:%M:%S GMT").to_string();
        self.headers.insert("date", date_str);
        
        // Connection handling
        match self.version {
            HttpVersion::Http10 => {
                // HTTP/1.0 defaults to close unless keep-alive is requested
                if !self.headers.contains_key("connection") {
                    self.headers.insert("connection", "close");
                }
            }
            HttpVersion::Http11 => {
                // HTTP/1.1 defaults to keep-alive unless close is requested
                if !self.headers.contains_key("connection") {
                    self.headers.insert("connection", "keep-alive");
                }
            }
        }
    }
    
    /// Update content-length header based on body size
    fn update_content_length(&mut self) {
        // Only set content-length if not using chunked encoding
        if !self.headers.contains_key("transfer-encoding") {
            self.headers.insert("content-length", self.body.len().to_string());
        }
    }
    
    /// Generate default error page HTML
    fn default_error_page(status: StatusCode) -> String {
        format!(
            r#"<!DOCTYPE html>
<html>
<head>
    <title>{} {}</title>
    <style>
        body {{ font-family: Arial, sans-serif; margin: 40px; }}
        h1 {{ color: #333; }}
        p {{ color: #666; }}
        .error-code {{ font-size: 3em; color: #e74c3c; }}
    </style>
</head>
<body>
    <div class="error-code">{}</div>
    <h1>{}</h1>
    <p>The server encountered an error while processing your request.</p>
    <hr>
    <p><em>localhost HTTP Server</em></p>
</body>
</html>"#,
            status.code, status.reason_phrase(),
            status.code, status.reason_phrase()
        )
    }
}

impl fmt::Display for HttpResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_simple_response() {
        let response = HttpResponse::text(StatusCode::OK, "Hello, World!");
        let response_str = response.to_string();
        
        assert!(response_str.contains("HTTP/1.1 200 OK"));
        assert!(response_str.contains("content-type: text/plain; charset=utf-8"));
        assert!(response_str.contains("content-length: 13"));
        assert!(response_str.contains("Hello, World!"));
    }
    
    #[test]
    fn test_html_response() {
        let html = "<html><body><h1>Test</h1></body></html>";
        let response = HttpResponse::html(StatusCode::OK, html);
        let response_str = response.to_string();
        
        assert!(response_str.contains("content-type: text/html; charset=utf-8"));
        assert!(response_str.contains(html));
    }
    
    #[test]
    fn test_json_response() {
        let json = r#"{"message": "Hello"}"#;
        let response = HttpResponse::json(StatusCode::OK, json);
        let response_str = response.to_string();
        
        assert!(response_str.contains("content-type: application/json; charset=utf-8"));
        assert!(response_str.contains(json));
    }
    
    #[test]
    fn test_redirect_response() {
        let response = HttpResponse::redirect("/new-location");
        let response_str = response.to_string();
        
        assert!(response_str.contains("HTTP/1.1 302 Found"));
        assert!(response_str.contains("location: /new-location"));
    }
    
    #[test]
    fn test_error_response() {
        let response = HttpResponse::error(StatusCode::NOT_FOUND, None);
        let response_str = response.to_string();
        
        assert!(response_str.contains("HTTP/1.1 404 Not Found"));
        assert!(response_str.contains("content-type: text/html; charset=utf-8"));
        assert!(response_str.contains("404"));
        assert!(response_str.contains("Not Found"));
    }
    
    #[test]
    fn test_custom_headers() {
        let response = HttpResponse::text(StatusCode::OK, "test")
            .header("x-custom-header", "custom-value")
            .cache_control("max-age=3600")
            .cors(Some("https://example.com"));
        
        let response_str = response.to_string();
        
        assert!(response_str.contains("x-custom-header: custom-value"));
        assert!(response_str.contains("cache-control: max-age=3600"));
        assert!(response_str.contains("access-control-allow-origin: https://example.com"));
    }
    
    #[test]
    fn test_chunked_encoding() {
        let response = HttpResponse::text(StatusCode::OK, "test").chunked();
        let response_str = response.to_string();
        
        assert!(response_str.contains("transfer-encoding: chunked"));
        assert!(!response_str.contains("content-length:"));
        
        // Check that chunked encoding is properly formatted
        let response_bytes = response.to_bytes();
        let response_str = String::from_utf8_lossy(&response_bytes);
        
        // Should contain chunk size in hex (4 = "test".len())
        assert!(response_str.contains("4\r\ntest\r\n"));
        // Should end with final chunk
        assert!(response_str.contains("0\r\n\r\n"));
    }
    
    #[test]
    fn test_connection_handling() {
        let http10_response = HttpResponse::text(StatusCode::OK, "test")
            .version(HttpVersion::Http10);
        assert!(http10_response.should_close_connection());
        
        let http11_response = HttpResponse::text(StatusCode::OK, "test")
            .version(HttpVersion::Http11);
        assert!(!http11_response.should_close_connection());
        
        let explicit_close = HttpResponse::text(StatusCode::OK, "test")
            .header("connection", "close");
        assert!(explicit_close.should_close_connection());
    }
}