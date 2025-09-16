use crate::errors::{Result, ServerError};
use crate::http::headers::Headers;
use crate::http::status::StatusCode;
use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

/// HTTP request methods
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
    Delete,
    Put,
    Head,
    Options,
    Patch,
}

impl fmt::Display for HttpMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HttpMethod::Get => write!(f, "GET"),
            HttpMethod::Post => write!(f, "POST"),
            HttpMethod::Delete => write!(f, "DELETE"),
            HttpMethod::Put => write!(f, "PUT"),
            HttpMethod::Head => write!(f, "HEAD"),
            HttpMethod::Options => write!(f, "OPTIONS"),
            HttpMethod::Patch => write!(f, "PATCH"),
        }
    }
}

impl FromStr for HttpMethod {
    type Err = ServerError;

    fn from_str(s: &str) -> Result<Self> {
        match s.to_uppercase().as_str() {
            "GET" => Ok(HttpMethod::Get),
            "POST" => Ok(HttpMethod::Post),
            "DELETE" => Ok(HttpMethod::Delete),
            "PUT" => Ok(HttpMethod::Put),
            "HEAD" => Ok(HttpMethod::Head),
            "OPTIONS" => Ok(HttpMethod::Options),
            "PATCH" => Ok(HttpMethod::Patch),
            _ => Err(ServerError::InvalidMethod(s.to_string())),
        }
    }
}

/// HTTP version
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpVersion {
    Http10,
    Http11,
}

impl fmt::Display for HttpVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HttpVersion::Http10 => write!(f, "HTTP/1.0"),
            HttpVersion::Http11 => write!(f, "HTTP/1.1"),
        }
    }
}

impl FromStr for HttpVersion {
    type Err = ServerError;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "HTTP/1.0" => Ok(HttpVersion::Http10),
            "HTTP/1.1" => Ok(HttpVersion::Http11),
            _ => Err(ServerError::InvalidVersion(s.to_string())),
        }
    }
}

/// Parsed HTTP request
#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub method: HttpMethod,
    pub path: String,
    pub query_string: Option<String>,
    pub version: HttpVersion,
    pub headers: Headers,
    pub body: Vec<u8>,
    pub query_params: HashMap<String, String>,
}

impl HttpRequest {
    /// Create a new HTTP request
    pub fn new(method: HttpMethod, path: String, version: HttpVersion) -> Self {
        HttpRequest {
            method,
            path,
            query_string: None,
            version,
            headers: Headers::new(),
            body: Vec::new(),
            query_params: HashMap::new(),
        }
    }

    /// Parse an HTTP request from raw bytes
    pub fn parse(data: &[u8]) -> Result<Self> {
        let request_str = std::str::from_utf8(data)
            .map_err(|_| ServerError::BadRequest("Invalid UTF-8 in request".to_string()))?;

        // Split request into lines
        let lines: Vec<&str> = request_str.lines().collect();
        if lines.is_empty() {
            return Err(ServerError::BadRequest("Empty request".to_string()));
        }

        // Parse request line
        let (method, path, query_string, version) = parse_request_line(lines[0])?;

        // Find the empty line that separates headers from body
        let mut header_end = 1;
        while header_end < lines.len() && !lines[header_end].is_empty() {
            header_end += 1;
        }

        // Parse headers
        let headers = if header_end > 1 {
            Headers::parse_from_lines(&lines[1..header_end])
                .map_err(|e| ServerError::HttpParse(e))?
        } else {
            Headers::new()
        };

        // Parse body (if present)
        let body = if header_end + 1 < lines.len() {
            let body_str = lines[header_end + 1..].join("\n");
            body_str.into_bytes()
        } else {
            Vec::new()
        };

        // Parse query parameters
        let query_params = if let Some(ref query) = query_string {
            parse_query_string(query)?
        } else {
            HashMap::new()
        };

        Ok(HttpRequest {
            method,
            path,
            query_string,
            version,
            headers,
            body,
            query_params,
        })
    }

    /// Parse an HTTP request from a string (for testing)
    pub fn parse_from_string(request: &str) -> Result<Self> {
        Self::parse(request.as_bytes())
    }

    /// Get the content length from headers
    pub fn content_length(&self) -> Option<usize> {
        self.headers.content_length()
    }

    /// Check if the request expects a chunked response
    pub fn is_chunked(&self) -> bool {
        self.headers.is_chunked()
    }

    /// Check if connection should be kept alive
    pub fn is_keep_alive(&self) -> bool {
        match self.version {
            HttpVersion::Http10 => self.headers.is_keep_alive(),
            HttpVersion::Http11 => {
                // HTTP/1.1 defaults to keep-alive unless explicitly closed
                match self.headers.get("connection") {
                    Some(value) => value.to_lowercase() != "close",
                    None => true,
                }
            }
        }
    }

    /// Get host from headers
    pub fn host(&self) -> Option<&String> {
        self.headers.host()
    }

    /// Get user agent
    pub fn user_agent(&self) -> Option<&String> {
        self.headers.user_agent()
    }

    /// Get a query parameter value
    pub fn query_param(&self, key: &str) -> Option<&String> {
        self.query_params.get(key)
    }

    /// Get the full URL path including query string
    pub fn full_path(&self) -> String {
        match &self.query_string {
            Some(query) => format!("{}?{}", self.path, query),
            None => self.path.clone(),
        }
    }

    /// Check if request body is form data
    pub fn is_form_data(&self) -> bool {
        self.headers.get("content-type")
            .map(|ct| ct.starts_with("application/x-www-form-urlencoded"))
            .unwrap_or(false)
    }

    /// Check if request is multipart (file upload)
    pub fn is_multipart(&self) -> bool {
        self.headers.get("content-type")
            .map(|ct| ct.starts_with("multipart/form-data"))
            .unwrap_or(false)
    }
}

/// Parse the HTTP request line (first line)
fn parse_request_line(line: &str) -> Result<(HttpMethod, String, Option<String>, HttpVersion)> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.len() != 3 {
        return Err(ServerError::BadRequest(
            "Invalid request line format".to_string()
        ));
    }

    let method = HttpMethod::from_str(parts[0])?;
    let version = HttpVersion::from_str(parts[2])?;

    // Parse path and query string
    let (path, query_string) = if let Some(query_pos) = parts[1].find('?') {
        let path = parts[1][..query_pos].to_string();
        let query = parts[1][query_pos + 1..].to_string();
        (path, Some(query))
    } else {
        (parts[1].to_string(), None)
    };

    // URL decode the path
    let path = percent_encoding::percent_decode_str(&path)
        .decode_utf8()
        .map_err(|_| ServerError::BadRequest("Invalid URL encoding".to_string()))?
        .to_string();

    Ok((method, path, query_string, version))
}

/// Parse query string into key-value pairs
fn parse_query_string(query: &str) -> Result<HashMap<String, String>> {
    let mut params = HashMap::new();

    for pair in query.split('&') {
        if let Some(eq_pos) = pair.find('=') {
            let key = &pair[..eq_pos];
            let value = &pair[eq_pos + 1..];

            // URL decode key and value
            let key = percent_encoding::percent_decode_str(key)
                .decode_utf8()
                .map_err(|_| ServerError::BadRequest("Invalid URL encoding in query".to_string()))?
                .to_string();

            let value = percent_encoding::percent_decode_str(value)
                .decode_utf8()
                .map_err(|_| ServerError::BadRequest("Invalid URL encoding in query".to_string()))?
                .to_string();

            params.insert(key, value);
        } else {
            // Handle keys without values (e.g., "?debug&verbose")
            let key = percent_encoding::percent_decode_str(pair)
                .decode_utf8()
                .map_err(|_| ServerError::BadRequest("Invalid URL encoding in query".to_string()))?
                .to_string();
            params.insert(key, String::new());
        }
    }

    Ok(params)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_simple_get_request() {
        let request = "GET / HTTP/1.1\r\nHost: localhost\r\n\r\n";
        let parsed = HttpRequest::parse_from_string(request).unwrap();

        assert_eq!(parsed.method, HttpMethod::Get);
        assert_eq!(parsed.path, "/");
        assert_eq!(parsed.version, HttpVersion::Http11);
        assert_eq!(parsed.headers.get("host"), Some(&"localhost".to_string()));
    }

    #[test]
    fn test_parse_request_with_query() {
        let request = "GET /search?q=rust&page=1 HTTP/1.1\r\nHost: localhost\r\n\r\n";
        let parsed = HttpRequest::parse_from_string(request).unwrap();

        assert_eq!(parsed.path, "/search");
        assert_eq!(parsed.query_string, Some("q=rust&page=1".to_string()));
        assert_eq!(parsed.query_param("q"), Some(&"rust".to_string()));
        assert_eq!(parsed.query_param("page"), Some(&"1".to_string()));
    }

    #[test]
    fn test_parse_post_request_with_body() {
        let request = "POST /submit HTTP/1.1\r\nHost: localhost\r\nContent-Length: 13\r\n\r\nname=John&age=30";
        let parsed = HttpRequest::parse_from_string(request).unwrap();

        assert_eq!(parsed.method, HttpMethod::Post);
        assert_eq!(parsed.path, "/submit");
        assert_eq!(parsed.content_length(), Some(13));
        assert_eq!(String::from_utf8_lossy(&parsed.body), "name=John&age=30");
    }

    #[test]
    fn test_invalid_method() {
        let request = "INVALID / HTTP/1.1\r\n\r\n";
        let result = HttpRequest::parse_from_string(request);
        assert!(result.is_err());
    }

    #[test]
    fn test_url_decoding() {
        let request = "GET /hello%20world?name=John%20Doe HTTP/1.1\r\n\r\n";
        let parsed = HttpRequest::parse_from_string(request).unwrap();

        assert_eq!(parsed.path, "/hello world");
        assert_eq!(parsed.query_param("name"), Some(&"John Doe".to_string()));
    }

    #[test]
    fn test_keep_alive_detection() {
        // HTTP/1.1 defaults to keep-alive
        let request = "GET / HTTP/1.1\r\n\r\n";
        let parsed = HttpRequest::parse_from_string(request).unwrap();
        assert!(parsed.is_keep_alive());

        // HTTP/1.0 defaults to close
        let request = "GET / HTTP/1.0\r\n\r\n";
        let parsed = HttpRequest::parse_from_string(request).unwrap();
        assert!(!parsed.is_keep_alive());

        // Explicit connection: close
        let request = "GET / HTTP/1.1\r\nConnection: close\r\n\r\n";
        let parsed = HttpRequest::parse_from_string(request).unwrap();
        assert!(!parsed.is_keep_alive());
    }
}