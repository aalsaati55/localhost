//! # Localhost HTTP Server
//! 
//! A custom HTTP/1.1 server implementation in Rust that uses epoll for
//! single-threaded, event-driven connection handling.

// Core modules
pub mod config;
pub mod errors;
pub mod net;
pub mod conn;
pub mod epoll;

// HTTP protocol modules
pub mod http {
    pub mod headers;
    pub mod request;
    pub mod response;
    pub mod status;
    
    pub use headers::Headers;
    pub use request::{HttpRequest, HttpMethod, HttpVersion};
    pub use response::HttpResponse;
    pub use status::StatusCode;
}

// Handler modules
pub mod handlers {
    pub mod static_;
    pub mod cgi;
}

// Router module
pub mod router {
    pub mod matcher;
    pub mod route;
}

// Utility modules
pub mod util;
pub mod timer;
pub mod session;

// Test modules
#[cfg(test)]
pub mod tests {
    pub mod integration;
    pub mod stress;
}

use std::net::{TcpListener, TcpStream};
use std::path::Path;

// Cross-platform socket handle function
#[cfg(windows)]
fn get_socket_handle(stream: &TcpStream) -> RawHandle {
    use std::os::windows::io::AsRawSocket;
    stream.as_raw_socket() as RawHandle
}

#[cfg(unix)]
fn get_socket_handle(stream: &TcpStream) -> RawHandle {
    use std::os::unix::io::AsRawFd;
    stream.as_raw_fd() as RawHandle
}
use std::time::Duration;
use std::collections::HashMap;
use crate::net::RawHandle;
pub use crate::config::{Config, ServerConfig};
use crate::errors::{ServerError, Result};
use crate::net::{NetworkManager};
use crate::conn::{Connection, ConnectionManager};
use crate::epoll::{EventManager, IOEvents, IOEvent};
use crate::http::{HttpRequest, HttpResponse, StatusCode};

/// Main HTTP server
pub struct Server {
    config: Config,
    listeners: HashMap<RawHandle, (TcpListener, ServerConfig)>,
    connections: ConnectionManager,
    event_manager: EventManager,
    running: bool,
}

impl Server {
    /// Create a new server with the given configuration
    pub fn new(config: Config) -> Result<Self> {
        let connections = ConnectionManager::new(30); // 30 second timeout
        let event_manager = EventManager::new()?;
        
        Ok(Self {
            config,
            listeners: HashMap::new(),
            connections,
            event_manager,
            running: false,
        })
    }
    
    /// Start the server
    pub fn run(&mut self) -> Result<()> {
        println!("Starting HTTP server...");
        
        // Create listeners for each server in config
        self.setup_listeners()?;
        
        // Start the event loop
        self.event_manager.start();
        self.running = true;
        
        println!("Server started successfully!");
        println!("Listening on {} server(s)", self.listeners.len());
        
        // Main event loop
        self.event_loop()
    }
    
    /// Setup TCP listeners for all configured servers
    fn setup_listeners(&mut self) -> Result<()> {
        for server_config in &self.config.servers {
            let addr = format!("{}:{}", server_config.host, server_config.port);
            println!("🔌 Attempting to bind to {}", addr);
            
            let listener = NetworkManager::create_listener(&addr)?;
            let local_addr = listener.local_addr()
                .map_err(|e| ServerError::NetworkError(format!("Failed to get local address: {}", e)))?;
            
            println!("✅ Successfully bound to {}", local_addr);
            
            let handle = NetworkManager::get_listener_handle(&listener);
            
            // Add listener to event manager
            self.event_manager.add_handle(handle, IOEvents::readable())?;
            println!("📡 Added listener to event manager with handle: {:?}", handle);
            
            // Store listener with its config
            self.listeners.insert(handle, (listener, server_config.clone()));
        }
        
        println!("🎯 All {} listeners configured successfully", self.listeners.len());
        Ok(())
    }
    
    /// Main event loop
    fn event_loop(&mut self) -> Result<()> {
        let timeout = Duration::from_millis(100);
        
        println!("Event loop started, waiting for connections...");
        
        while self.running {
            // Wait for events
            let events = self.event_manager.wait_for_events(Some(timeout))?;
            
            if !events.is_empty() {
                println!("Received {} events", events.len());
            }
            
            // Process each event
            for event in events {
                if let Err(e) = self.handle_event(event) {
                    eprintln!("Error handling event: {}", e);
                    // Continue processing other events
                }
            }
            
            // Clean up timed out connections
            self.cleanup_connections();
            
            // Process ready connections
            self.process_ready_connections()?;
        }
        
        Ok(())
    }
    
    fn handle_event(&mut self, event: IOEvent) -> Result<()> {
        let handle = event.handle;
        println!("🔄 Handling event for handle: {:?}, readable: {}, writable: {}", 
                 handle, event.events.readable, event.events.writable);
        
        // Check if this is a listener (new connection)
        if self.listeners.contains_key(&handle) {
            println!("📡 This is a listener handle");
            if event.events.readable {
                println!("🔍 Attempting to accept connection...");
                // Clone the listener and config to avoid borrow issues
                let (listener, server_config) = self.listeners.get(&handle).unwrap();
                let listener = listener.try_clone().map_err(|e| ServerError::NetworkError(format!("Failed to clone listener: {}", e)))?;
                let server_config = server_config.clone();
                self.accept_new_connection(&listener, &server_config)?;
            }
            return Ok(());
        }
        
        // Check if this is an existing connection
        if self.connections.get_connection(handle).is_some() {
            println!("🔗 This is a connection handle - processing connection events");
            
            // Handle existing connection events
            if let Some(conn) = self.connections.get_connection_mut(handle) {
                if event.events.readable {
                    Self::handle_connection_read_inline(conn)?;
                }
                
                if event.events.writable {
                    Self::handle_connection_write_inline(conn)?;
                }
                
                if event.events.error {
                    conn.state = crate::conn::ConnectionState::Closing;
                }
            }
        } else {
            println!("⚠️  Unknown handle: {:?} - not a listener or connection", handle);
        }
        
        Ok(())
    }  
    
    /// Accept new connections from a listener with retry logic
    fn accept_new_connection(&mut self, listener: &TcpListener, _server_config: &ServerConfig) -> Result<()> {
        // Try once to accept connection - don't spam with retries
        match NetworkManager::accept_connection(listener)? {
            Some((stream, addr)) => {
                println!("✅ New connection accepted from {}", addr);
                
                // Create connection with proper parameters
                let handle = get_socket_handle(&stream);
                let conn = Connection::new(stream, addr, handle);
                
                // Store connection
                self.connections.add_connection(conn);
                
                // Add to event manager for monitoring
                self.event_manager.add_handle(handle, IOEvents::read_write())?;
                
                // Immediately try to process this connection
                if let Some(conn) = self.connections.get_connection_mut(handle) {
                    Self::handle_connection_read_inline(conn)?;
                }
                
                return Ok(());
            }
            None => {
                // No pending connections - this is normal, don't spam logs
                return Ok(());
            }
        }
    }
    
    /// Handle read event on a connection (inline version)
    fn handle_connection_read_inline(conn: &mut Connection) -> Result<()> {
        let mut buffer = [0u8; 4096];
        
        match NetworkManager::read_from_stream(&mut conn.stream, &mut buffer)? {
            Some(0) => {
                // Connection closed by client
                conn.state = crate::conn::ConnectionState::Closing;
                Ok(())
            }
            Some(n) => {
                // Add data to connection buffer
                conn.add_read_data(&buffer[..n]);
                println!("📥 Received {} bytes from client", n);
                
                // Parse the HTTP request
                let request_str = String::from_utf8_lossy(&buffer[..n]);
                let (method, path) = Self::parse_request_line(&request_str);
                
                // Generate response based on method and path
                let response = Self::handle_request(&method, &path, &request_str);
                
                // Write response directly to stream
                match NetworkManager::write_to_stream(&mut conn.stream, response.as_bytes())? {
                    Some(bytes_written) => {
                        println!("📤 Sent {} bytes response to client", bytes_written);
                        conn.state = crate::conn::ConnectionState::Closing;
                    }
                    None => {
                        println!("⚠️ Could not write response");
                    }
                }
                
                Ok(())
            }
            None => {
                // No data available right now
                Ok(())
            }
        }
    }
    
    /// Handle write event on a connection (inline version)
    fn handle_connection_write_inline(conn: &mut Connection) -> Result<()> {
        if let Some(data) = conn.get_write_data() {
            let data_clone = data.to_vec();
            match NetworkManager::write_to_stream(&mut conn.stream, &data_clone) {
                Ok(Some(bytes_written)) => {
                    conn.mark_bytes_written(bytes_written);
                    println!("Wrote {} bytes to {}", bytes_written, conn.addr);
                }
                Ok(None) => {
                    // Would block, socket buffer full
                }
                Err(e) => {
                    eprintln!("Write error to {}: {}", conn.addr, e);
                    conn.state = crate::conn::ConnectionState::Closing;
                }
            }
        }
        
        Ok(())
    }
    
    /// Handle write event on a connection
    fn handle_connection_write(&mut self, conn: &mut Connection) -> Result<()> {
        if let Some(data) = conn.get_write_data() {
            let data_clone = data.to_vec();
            match NetworkManager::write_to_stream(&mut conn.stream, &data_clone) {
                Ok(Some(bytes_written)) => {
                    conn.mark_bytes_written(bytes_written);
                    println!("Wrote {} bytes to {}", bytes_written, conn.addr);
                }
                Ok(None) => {
                    // Would block, socket buffer full
                }
                Err(e) => {
                    eprintln!("Write error to {}: {}", conn.addr, e);
                    conn.state = crate::conn::ConnectionState::Closing;
                }
            }
        }
        
        Ok(())
    }
    
    /// Process connections that are ready for request processing
    fn process_ready_connections(&mut self) -> Result<()> {
        let ready_handles = self.connections.get_ready_connections();
        
        for handle in ready_handles {
            // Get the request first to avoid borrowing issues
            let request = if let Some(conn) = self.connections.get_connection_mut(handle) {
                conn.current_request.take()
            } else {
                None
            };
            
            if let Some(request) = request {
                // Process request without borrowing conn
                let response = self.process_request_standalone(request, handle)?;
                
                // Set response
                if let Some(conn) = self.connections.get_connection_mut(handle) {
                    conn.set_response(response);
                    
                    // Update event manager to monitor for write events
                    self.event_manager.modify_handle(handle, IOEvents::read_write())?;
                }
            }
        }
        
        Ok(())
    }
    
    /// Process an HTTP request and generate a response
    fn process_request(&self, request: HttpRequest, conn: &Connection) -> Result<HttpResponse> {
        println!("Processing {} {} from {}", request.method, request.path, conn.addr);
        
        // For now, return a simple response
        // TODO: Implement proper routing and handlers
        let response = match request.path.as_str() {
            "/" => HttpResponse::html(
                StatusCode::OK,
                "<html><body><h1>Welcome to Localhost Server!</h1><p>Your Rust HTTP server is working!</p></body></html>".to_string()
            ),
            "/hello" => HttpResponse::text(StatusCode::OK, "Hello, World!".to_string()),
            _ => HttpResponse::html(
                StatusCode::NOT_FOUND,
                "<html><body><h1>404 Not Found</h1><p>The requested page was not found.</p></body></html>".to_string()
            ),
        };
        
        Ok(response)
    }
    
    /// Process an HTTP request without borrowing connection
    fn process_request_standalone(&self, request: HttpRequest, handle: RawHandle) -> Result<HttpResponse> {
        // Get connection info for logging
        let addr = if let Some(conn) = self.connections.get_connection(handle) {
            conn.addr
        } else {
            "unknown".parse().unwrap_or_else(|_| "127.0.0.1:0".parse().unwrap())
        };
        
        println!("Processing {} {} from {}", request.method, request.path, addr);
        
        // For now, return a simple response
        // TODO: Implement proper routing and handlers
        let response = match request.path.as_str() {
            "/" => HttpResponse::html(
                StatusCode::OK,
                "<html><body><h1>Welcome to Localhost Server!</h1><p>Your Rust HTTP server is working!</p></body></html>".to_string()
            ),
            "/hello" => HttpResponse::text(StatusCode::OK, "Hello, World!".to_string()),
            _ => HttpResponse::html(
                StatusCode::NOT_FOUND,
                "<html><body><h1>404 Not Found</h1><p>The requested page was not found.</p></body></html>".to_string()
            ),
        };
        
        Ok(response)
    }
    
    /// Clean up timed out and closed connections
    fn cleanup_connections(&mut self) {
        let timed_out = self.connections.get_timed_out_connections();
        
        for handle in timed_out {
            if let Some(conn) = self.connections.remove_connection(handle) {
                println!("Connection from {} timed out", conn.addr);
                let _ = self.event_manager.remove_handle(handle);
            }
        }
        
        // Also clean up connections marked for closing
        let all_handles: Vec<RawHandle> = self.connections.get_ready_connections()
            .into_iter()
            .chain(self.connections.get_write_ready_connections())
            .collect();
            
        for handle in all_handles {
            if let Some(conn) = self.connections.get_connection(handle) {
                if conn.should_close() {
                    if let Some(conn) = self.connections.remove_connection(handle) {
                        println!("Connection from {} closed", conn.addr);
                        let _ = self.event_manager.remove_handle(handle);
                    }
                }
            }
        }
    }
    
    /// Stop the server
    pub fn stop(&mut self) {
        println!("Stopping server...");
        self.running = false;
        self.event_manager.stop();
    }
    
    /// Get server statistics
    pub fn stats(&self) -> ServerStats {
        ServerStats {
            active_connections: self.connections.connection_count(),
            listeners: self.listeners.len(),
            running: self.running,
        }
    }
    
    /// Parse the HTTP request line to extract method and path
    fn parse_request_line(request_str: &str) -> (String, String) {
        // Parse the first line: "METHOD /path HTTP/1.1"
        let lines: Vec<&str> = request_str.lines().collect();
        if let Some(first_line) = lines.first() {
            let parts: Vec<&str> = first_line.split_whitespace().collect();
            if parts.len() >= 2 {
                let method = parts[0].to_string();
                let path = parts[1].to_string();
                return (method, path);
            }
        }
        ("GET".to_string(), "/".to_string())
    }
    
    /// Handle HTTP request based on method and path
    fn handle_request(method: &str, path: &str, request_str: &str) -> String {
        match method {
            "GET" => Self::handle_get_request(path),
            "POST" => Self::handle_post_request(path, request_str),
            "DELETE" => Self::handle_delete_request(path),
            _ => Self::generate_error_response(405, "Method Not Allowed"),
        }
    }
    
    /// Handle GET requests
    fn handle_get_request(path: &str) -> String {
        // Check if this is a CGI request
        if path.starts_with("/cgi-bin/") {
            return Self::handle_cgi_request(path, "GET", "");
        }
        
        // Check if this is a directory listing request
        if path == "/uploads" || path == "/uploads/" {
            return Self::handle_directory_listing("/uploads");
        }
        
        // Check if this is a file in uploads directory
        if path.starts_with("/uploads/") {
            return Self::generate_file_response_from_directory(path, "uploads");
        }
        
        // Default to index.html for root path
        let file_path = if path == "/" {
            "/index.html"
        } else {
            path
        };
        Self::generate_file_response(file_path)
    }
    
    /// Handle POST requests
    fn handle_post_request(path: &str, request_str: &str) -> String {
        // Check if this is a CGI request
        if path.starts_with("/cgi-bin/") {
            let body = Self::extract_request_body(request_str);
            return Self::handle_cgi_request(path, "POST", &body);
        }
        
        match path {
            "/upload" => Self::handle_upload_request(request_str),
            _ => Self::generate_error_response(404, "Not Found"),
        }
    }
    
    /// Handle DELETE requests
    fn handle_delete_request(path: &str) -> String {
        use std::fs;
        
        // Only allow deletion from uploads directory for security
        if !path.starts_with("/uploads/") {
            return Self::generate_error_response(403, "Forbidden");
        }
        
        // Remove leading slash and construct file path
        let file_path = format!(".{}", path);
        
        match fs::remove_file(&file_path) {
            Ok(_) => {
                let response_body = format!("File {} deleted successfully", path);
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\n{}",
                    response_body.len(),
                    response_body
                )
            }
            Err(_) => Self::generate_error_response(404, "File Not Found"),
        }
    }
    
    /// Handle file upload requests
    fn handle_upload_request(request_str: &str) -> String {
        use std::fs;
        use std::io::Write;
        
        // Extract request body
        let body = Self::extract_request_body(request_str);
        
        if body.is_empty() {
            return Self::generate_error_response(400, "Bad Request - No data provided");
        }
        
        // Generate unique filename with timestamp
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let filename = format!("upload_{}.txt", timestamp);
        let file_path = format!("uploads/{}", filename);
        
        // Ensure uploads directory exists
        if let Err(_) = fs::create_dir_all("uploads") {
            return Self::generate_error_response(500, "Internal Server Error - Cannot create uploads directory");
        }
        
        // Save the uploaded data to file
        match fs::File::create(&file_path) {
            Ok(mut file) => {
                if let Err(_) = file.write_all(body.as_bytes()) {
                    return Self::generate_error_response(500, "Internal Server Error - Cannot write file");
                }
                
                let response_body = format!("Upload successful! File saved as: {} (Size: {} bytes)", filename, body.len());
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\n{}",
                    response_body.len(),
                    response_body
                )
            }
            Err(_) => Self::generate_error_response(500, "Internal Server Error - Cannot create file"),
        }
    }
    
    /// Handle CGI script execution
    fn handle_cgi_request(path: &str, method: &str, body: &str) -> String {
        use std::process::{Command, Stdio};
        use std::io::Write;
        
        // Extract script name from path (e.g., "/cgi-bin/test.py" -> "test.py")
        let script_name = path.strip_prefix("/cgi-bin/").unwrap_or("");
        if script_name.is_empty() {
            return Self::generate_error_response(404, "Not Found");
        }
        
        // Check if script exists
        let script_path = format!("cgi-bin/{}", script_name);
        if !std::path::Path::new(&script_path).exists() {
            return Self::generate_error_response(404, "CGI Script Not Found");
        }
        
        // Determine interpreter based on file extension
        let interpreter = if script_name.ends_with(".py") {
            "python"
        } else if script_name.ends_with(".pl") {
            "perl"
        } else if script_name.ends_with(".sh") {
            "bash"
        } else {
            return Self::generate_error_response(500, "Unsupported CGI Script Type");
        };
        
        // Set up CGI environment variables
        let mut cmd = Command::new(interpreter);
        cmd.arg(&script_path)
            .env("REQUEST_METHOD", method)
            .env("CONTENT_LENGTH", body.len().to_string())
            .env("CONTENT_TYPE", "application/x-www-form-urlencoded")
            .env("SCRIPT_NAME", path)
            .env("PATH_INFO", "")
            .env("QUERY_STRING", "")
            .env("SERVER_NAME", "localhost")
            .env("SERVER_PORT", "8082")
            .env("SERVER_PROTOCOL", "HTTP/1.1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        
        // Execute the CGI script
        match cmd.spawn() {
            Ok(mut child) => {
                // Send POST data to script's stdin if present
                if !body.is_empty() {
                    if let Some(stdin) = child.stdin.as_mut() {
                        let _ = stdin.write_all(body.as_bytes());
                    }
                }
                
                // Wait for script to complete and get output
                match child.wait_with_output() {
                    Ok(output) => {
                        if output.status.success() {
                            let stdout = String::from_utf8_lossy(&output.stdout);
                            
                            // Check if output contains HTTP headers
                            if stdout.contains("Content-Type:") {
                                // CGI script provided headers - use as-is
                                format!("HTTP/1.1 200 OK\r\nConnection: close\r\n{}", stdout)
                            } else {
                                // No headers - add default HTML headers
                                format!(
                                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n{}",
                                    stdout.len(),
                                    stdout
                                )
                            }
                        } else {
                            let stderr = String::from_utf8_lossy(&output.stderr);
                            let stdout = String::from_utf8_lossy(&output.stdout);
                            eprintln!("CGI script error - stderr: {}", stderr);
                            eprintln!("CGI script error - stdout: {}", stdout);
                            eprintln!("CGI script exit code: {:?}", output.status.code());
                            Self::generate_error_response(500, "Internal Server Error")
                        }
                    }
                    Err(_) => Self::generate_error_response(500, "CGI Script Timeout"),
                }
            }
            Err(_) => Self::generate_error_response(500, "Cannot Execute CGI Script"),
        }
    }
    
    /// Extract request body from HTTP request
    fn extract_request_body(request_str: &str) -> String {
        // Find the empty line that separates headers from body
        if let Some(body_start) = request_str.find("\r\n\r\n") {
            return request_str[body_start + 4..].to_string();
        }
        String::new()
    }
    
    /// Generate HTTP error response with custom error pages
    fn generate_error_response(status_code: u16, status_text: &str) -> String {
        use std::fs;
        
        // Try to load custom error page
        let error_file_path = format!("errors/{}.html", status_code);
        
        match fs::read_to_string(&error_file_path) {
            Ok(html_content) => {
                // Use custom HTML error page
                format!(
                    "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n{}",
                    status_code,
                    status_text,
                    html_content.len(),
                    html_content
                )
            }
            Err(_) => {
                // Fallback to plain text if custom page not found
                let body = format!("{} - {}", status_code, status_text);
                format!(
                    "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\n{}",
                    status_code,
                    status_text,
                    body.len(),
                    body
                )
            }
        }
    }
    
    /// Generate a response based on the requested path
    fn generate_file_response(path: &str) -> String {
        use std::fs;
        
        // Remove leading slash and construct file path
        let file_path = if path.starts_with('/') {
            format!("www{}", path)
        } else {
            format!("www/{}", path)
        };
        
        // Check if file exists and read it
        match fs::read_to_string(&file_path) {
            Ok(content) => {
                let content_type = Self::get_content_type(&file_path);
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: {}\r\nConnection: close\r\n\r\n{}",
                    content.len(),
                    content_type,
                    content
                )
            }
            Err(_) => {
                // File not found - use custom 404 page
                Self::generate_error_response(404, "Not Found")
            }
        }
    }
    
    /// Generate a response based on the requested path from a specific directory
    fn generate_file_response_from_directory(path: &str, directory: &str) -> String {
        use std::fs;
        
        // Extract filename from path (e.g., "/uploads/file.txt" -> "file.txt")
        let filename = path.split('/').last().unwrap_or("");
        let file_path = format!("{}/{}", directory, filename);
        
        // Check if file exists and read it
        match fs::read_to_string(&file_path) {
            Ok(content) => {
                let content_type = Self::get_content_type(&file_path);
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: {}\r\nConnection: close\r\n\r\n{}",
                    content.len(),
                    content_type,
                    content
                )
            }
            Err(_) => {
                // File not found - use custom 404 page
                Self::generate_error_response(404, "Not Found")
            }
        }
    }
    
    /// Get content type based on file extension
    fn get_content_type(file_path: &str) -> &'static str {
        let path = Path::new(file_path);
        match path.extension().and_then(|ext| ext.to_str()) {
            Some("html") | Some("htm") => "text/html",
            Some("css") => "text/css",
            Some("js") => "application/javascript",
            Some("json") => "application/json",
            Some("png") => "image/png",
            Some("jpg") | Some("jpeg") => "image/jpeg",
            Some("gif") => "image/gif",
            Some("svg") => "image/svg+xml",
            Some("ico") => "image/x-icon",
            Some("txt") => "text/plain",
            _ => "text/plain",
        }
    }
    
    /// Handle directory listing request
    fn handle_directory_listing(path: &str) -> String {
        use std::fs;
        
        // Check if directory exists
        let dir_path = format!(".{}", path);
        if !fs::metadata(&dir_path).is_ok() {
            return Self::generate_error_response(404, "Not Found");
        }
        
        // Read directory contents
        let mut dir_contents = String::new();
        if let Ok(entries) = fs::read_dir(&dir_path) {
            for entry in entries {
                if let Ok(entry) = entry {
                    let filename = entry.file_name().to_string_lossy().to_string();
                    dir_contents.push_str(&format!("<li><a href=\"{}/{}\">{}</a></li>", path, filename, filename));
                }
            }
        }
        
        // Generate HTML directory listing
        let html = format!(
            "<html><head><title>Directory Listing</title></head><body><h1>Directory Listing: {}</h1><ul>{}</ul><p><a href=\"/\">Back to Home</a></p></body></html>",
            path, dir_contents
        );
        
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n{}",
            html.len(),
            html
        )
    }
}

/// Server statistics
#[derive(Debug)]
pub struct ServerStats {
    pub active_connections: usize,
    pub listeners: usize,
    pub running: bool,
}
