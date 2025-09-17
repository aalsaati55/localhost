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

use std::path::Path;
use std::time::Duration;
use std::collections::HashMap;
use std::net::{TcpListener, TcpStream, SocketAddr};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::thread;

#[cfg(windows)]
use std::os::windows::io::AsRawSocket;
#[cfg(unix)]
use std::os::unix::io::AsRawFd;

use crate::config::{Config, ServerConfig, RouteConfig};
use crate::conn::{Connection, ConnectionManager};
use crate::epoll::{EventManager, IOEvent, IOEvents};
use crate::errors::{Result, ServerError};
use crate::http::{HttpRequest, HttpResponse, StatusCode};
use crate::net::{NetworkManager, RawHandle};
use crate::session::SessionManager;

/// Main HTTP server
pub struct Server {
    config: Config,
    listeners: HashMap<RawHandle, (TcpListener, ServerConfig)>,
    connections: ConnectionManager,
    event_manager: EventManager,
    session_manager: SessionManager,
    running: bool,
}

impl Server {
    /// Create a new server with the given configuration
    pub fn new(config: Config) -> Result<Self> {
        let connections = ConnectionManager::new(30); // 30 second timeout
        let event_manager = EventManager::new()?;
        let session_manager = SessionManager::new(3600); // 1 hour session duration
        
        Ok(Self {
            config,
            listeners: HashMap::new(),
            connections,
            event_manager,
            session_manager,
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
        loop {
            if !self.running {
                break;
            }
            
            // Wait for events with very short timeout for better responsiveness
            let events = self.event_manager.wait_for_events(Some(Duration::from_millis(1)))?;
            
            if !events.is_empty() {
                println!("Received {} events", events.len());
            }
            
            // Process each event quickly
            for event in events {
                if let Err(e) = self.handle_event(event) {
                    eprintln!("Error handling event: {}", e);
                    // Don't let one error stop processing other events
                    continue;
                }
            }
            
            // Clean up timed out connections periodically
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
            if event.events.readable {
                self.handle_connection_read(handle)?;
            }
            
            if event.events.writable {
                self.handle_connection_write(handle)?;
            }
            
            if event.events.error {
                if let Some(conn) = self.connections.get_connection_mut(handle) {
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
                let handle = NetworkManager::get_handle(&stream);
                let conn = Connection::new(stream, addr, handle);
                
                // Store connection
                self.connections.add_connection(conn);
                
                // Add to event manager for monitoring
                self.event_manager.add_handle(handle, IOEvents::read_write())?;
                
                // Immediately try to process this connection
                self.handle_connection_read(handle)?;
                
                return Ok(());
            }
            None => {
                // No pending connections - this is normal, don't spam logs
                return Ok(());
            }
        }
    }
    
    /// Handle read event on a connection by handle
    fn handle_connection_read(&mut self, handle: RawHandle) -> Result<()> {
        let mut buffer = [0u8; 4096];
        
        if let Some(conn) = self.connections.get_connection_mut(handle) {
            match NetworkManager::read_from_stream(&mut conn.stream, &mut buffer)? {
                Some(0) => {
                    conn.state = crate::conn::ConnectionState::Closing;
                }
                Some(n) => {
                    conn.add_read_data(&buffer[..n]);
                    println!("📥 Received {} bytes from client (total: {} bytes)", n, conn.read_buffer.len());
                    
                    // Try to parse headers first to get Content-Length
                    let request_data = &conn.read_buffer;
                    let request_str = String::from_utf8_lossy(request_data);
                    
                    // Check if we have complete headers (look for \r\n\r\n or \n\n)
                    let headers_end = request_str.find("\r\n\r\n").or_else(|| request_str.find("\n\n"));
                    
                    if let Some(headers_end_pos) = headers_end {
                        // We have complete headers, parse them to get Content-Length
                        let headers_section = &request_str[..headers_end_pos];
                        let content_length = Self::extract_content_length(headers_section);
                        
                        println!("📏 Content-Length from headers: {:?}", content_length);
                        
                        // Check body size limit BEFORE reading the full body
                        if let Some(length) = content_length {
                            // Find the appropriate server config
                            let server_config = self.config.servers[0].clone(); // Clone to avoid borrow issues
                            
                            if length > server_config.client_max_body_size {
                                println!("🚫 Request body too large: {} bytes (limit: {} bytes)", length, server_config.client_max_body_size);
                                
                                // Get connection info before dropping the borrow
                                let conn_addr = conn.addr;
                                
                                // Drop the connection borrow temporarily
                                drop(conn);
                                
                                // Create 413 error response
                                let error_response = self.create_error_response(StatusCode::REQUEST_ENTITY_TOO_LARGE, &server_config)?;
                                let response_bytes = error_response.to_bytes();
                                
                                // Get connection again for writing
                                if let Some(conn) = self.connections.get_connection_mut(handle) {
                                    match NetworkManager::write_to_stream(&mut conn.stream, &response_bytes)? {
                                        Some(bytes_written) => {
                                            println!("📤 Sent 413 error response ({} bytes) to {}", bytes_written, conn_addr);
                                            conn.state = crate::conn::ConnectionState::Closing;
                                        }
                                        None => {
                                            println!("⚠️ Could not write 413 response to {}", conn_addr);
                                            conn.state = crate::conn::ConnectionState::Closing;
                                        }
                                    }
                                }
                                return Ok(());
                            }
                        }
                        
                        // Calculate expected total request size
                        let separator_len = if request_str.contains("\r\n\r\n") { 4 } else { 2 };
                        let headers_len = headers_end_pos + separator_len;
                        let expected_total = headers_len + content_length.unwrap_or(0);
                        
                        // Check if we have the complete request
                        if request_data.len() >= expected_total {
                            println!("✅ Complete request received ({} bytes)", request_data.len());
                            
                            // Parse the complete HTTP request
                            match HttpRequest::parse(request_data) {
                                Ok(request) => {
                                    println!("📋 Parsed request: {} {} (body: {} bytes)", request.method, request.path, request.body.len());
                                    
                                    // Drop the connection borrow before processing request
                                    let conn_addr = conn.addr;
                                    drop(conn);
                                    
                                    match self.process_request_standalone(request, handle) {
                                        Ok(http_response) => {
                                            let response_bytes = http_response.to_bytes();
                                            
                                            // Get connection again for writing response
                                            if let Some(conn) = self.connections.get_connection_mut(handle) {
                                                match NetworkManager::write_to_stream(&mut conn.stream, &response_bytes)? {
                                                    Some(bytes_written) => {
                                                        println!("📤 Sent {} bytes response to {}", bytes_written, conn_addr);
                                                        conn.state = crate::conn::ConnectionState::Closing;
                                                    }
                                                    None => {
                                                        println!("⚠️ Could not write response to {}", conn_addr);
                                                    }
                                                }
                                            }
                                        }
                                        Err(e) => {
                                            println!("❌ Error processing request from {}: {}", conn_addr, e);
                                            // Send error response
                                            let error_response = HttpResponse::text(StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error".to_string());
                                            let response_bytes = error_response.to_bytes();
                                            
                                            if let Some(conn) = self.connections.get_connection_mut(handle) {
                                                let _ = NetworkManager::write_to_stream(&mut conn.stream, &response_bytes);
                                                conn.state = crate::conn::ConnectionState::Closing;
                                            }
                                        }
                                    }
                                }
                                Err(e) => {
                                    println!("❌ Failed to parse HTTP request from {}: {}", conn.addr, e);
                                    
                                    // Get connection info before dropping
                                    let conn_addr = conn.addr;
                                    drop(conn);
                                    
                                    // Send custom 400 error response
                                    let server_config = self.config.servers[0].clone();
                                    let error_response = self.create_error_response(StatusCode::BAD_REQUEST, &server_config)?;
                                    let response_bytes = error_response.to_bytes();
                                    
                                    if let Some(conn) = self.connections.get_connection_mut(handle) {
                                        let _ = NetworkManager::write_to_stream(&mut conn.stream, &response_bytes);
                                        conn.state = crate::conn::ConnectionState::Closing;
                                    }
                                }
                            }
                        } else {
                            println!("⏳ Waiting for more data: have {} bytes, need {} bytes", request_data.len(), expected_total);
                            // Continue reading - request is incomplete
                        }
                    } else {
                        println!("⏳ Waiting for complete headers...");
                        // Continue reading - headers are incomplete
                    }
                }
                None => {}
            }
        }
        Ok(())
    }
    
    /// Handle write event on a connection by handle
    fn handle_connection_write(&mut self, handle: RawHandle) -> Result<()> {
        if let Some(conn) = self.connections.get_connection_mut(handle) {
            if let Some(data) = conn.get_write_data() {
                let data_clone = data.to_vec();
                match NetworkManager::write_to_stream(&mut conn.stream, &data_clone) {
                    Ok(Some(bytes_written)) => {
                        conn.mark_bytes_written(bytes_written);
                        println!("Wrote {} bytes to {}", bytes_written, conn.addr);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        eprintln!("Write error to {}: {}", conn.addr, e);
                        conn.state = crate::conn::ConnectionState::Closing;
                    }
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
    fn process_request_standalone(&mut self, request: HttpRequest, handle: RawHandle) -> Result<HttpResponse> {
        // Get connection info for logging
        let addr = if let Some(conn) = self.connections.get_connection(handle) {
            conn.addr
        } else {
            "unknown".parse().unwrap_or_else(|_| "127.0.0.1:0".parse().unwrap())
        };
        
        println!("Processing {} {} from {}", request.method, request.path, addr);
        
        // Find the appropriate server config based on host header and port
        let default_host = "localhost".to_string();
        let host = request.host().unwrap_or(&default_host);
        println!("Request host: {}", host);
        
        // Try to determine which server config to use based on request path
        let server_config = if request.path.starts_with("/uploads") {
            // Use port 8081 config which has the uploads route
            self.config.servers.iter().find(|s| s.port == 8081)
                .unwrap_or(&self.config.servers[0])
        } else {
            // Use first available config as default
            &self.config.servers[0]
        };
        
        // Check client body size limit
        if request.body.len() > server_config.client_max_body_size {
            return Ok(self.create_error_response(StatusCode::REQUEST_ENTITY_TOO_LARGE, server_config)?);
        }
        
        // Find matching route
        println!("Looking for route for path: {}", request.path);
        println!("Available routes: {:?}", server_config.routes.iter().map(|r| (&r.path, &r.methods)).collect::<Vec<_>>());
        if let Some(route) = server_config.find_route(&request.path) {
            println!("Found route: {} with methods: {:?}", route.path, route.methods);
            // Check if this is a redirect route
            if route.is_redirect() {
                if let Some(redirect_url) = &route.redirect {
                    let mut response = HttpResponse::redirect(redirect_url.clone());
                    
                    // Add session cookie if needed
                    if let Some(session_id) = request.get_cookie("session_id") {
                        if self.session_manager.get_session(&session_id).is_some() {
                            response = response.cookie_with_options(
                                "session_id", 
                                &session_id, 
                                Some(3600), // 1 hour
                                Some("/"),
                                None,
                                false,
                                true
                            );
                        }
                    }
                    
                    return Ok(response);
                }
            }
            
            // Check if method is allowed
            if !route.is_method_allowed(request.method.as_str()) {
                return Ok(self.create_error_response(StatusCode::METHOD_NOT_ALLOWED, server_config)?);
            }
            
            // Handle different route types and add session management
            let mut response = if request.path.starts_with("/cgi-bin/") {
                crate::handlers::cgi::handle_cgi_request(&request, route)?
            } else if request.path == "/upload" && request.method == crate::http::request::HttpMethod::Post {
                self.handle_upload_request(&request, route)?
            } else if request.path.starts_with("/uploads") {
                self.handle_uploads_request(&request, route)?
            } else {
                self.handle_static_request(&request, route, server_config)?
            };
            
            // Handle session management for all responses
            let session_id = if let Some(existing_id) = request.get_cookie("session_id") {
                // Check if session exists and is valid
                if self.session_manager.get_session(&existing_id).is_some() {
                    existing_id
                } else {
                    // Create new session if existing one is invalid
                    self.session_manager.create_session()
                }
            } else {
                // Create new session
                self.session_manager.create_session()
            };
            
            // Set session cookie
            response = response.cookie_with_options(
                "session_id", 
                &session_id, 
                Some(3600), // 1 hour
                Some("/"),
                None,
                false,
                true
            );
            
            return Ok(response);
        }
        
        // No route found - return 404
        Ok(self.create_error_response(StatusCode::NOT_FOUND, server_config)?)
    }
    
    /// Create error response with custom error page
    fn get_port_for_handle(&self, handle: RawHandle) -> Result<u16> {
        // Check if this handle is a listener by comparing with stored handles
        for (port, (listener, _)) in &self.listeners {
            // Get the raw handle from the TcpListener
            #[cfg(windows)]
            let listener_handle = listener.as_raw_socket() as RawHandle;
            #[cfg(unix)]
            let listener_handle = listener.as_raw_fd() as RawHandle;
            
            if listener_handle == handle {
                return Ok((*port) as u16);
            }
        }
        
        // For connection handles, we need to determine which port they came from
        // Since we can't easily track this, let's use the connection's local address
        if let Some(connection) = self.connections.get_connection(handle) {
            // Parse the port from the connection address
            // This is a workaround - in production we'd track listener->connection mapping
            let addr_str = connection.addr.to_string();
            if addr_str.contains(":8081") {
                return Ok(8081);
            } else if addr_str.contains(":8082") {
                return Ok(8082);
            }
        }
        
        // Default fallback
        Ok(8081)
    }

    fn create_error_response(&self, status: StatusCode, server_config: &ServerConfig) -> Result<HttpResponse> {
        let error_page_content = server_config.get_error_page(status.code)
            .and_then(|path| std::fs::read_to_string(path).ok());
        
        Ok(HttpResponse::error(status, error_page_content))
    }
    

    /// Handle CGI request
    fn handle_cgi_request(&self, request: &HttpRequest, route: &RouteConfig) -> Result<HttpResponse> {
        // Use existing CGI handler
        crate::handlers::cgi::handle_cgi_request(request, route)
    }
    
    /// Handle file upload request
    fn handle_upload_request(&self, request: &HttpRequest, route: &RouteConfig) -> Result<HttpResponse> {
        // Use existing upload handler
        crate::handlers::static_::handle_upload_request(request, route)
    }
    
    /// Handle uploads directory request
    fn handle_uploads_request(&self, request: &HttpRequest, route: &RouteConfig) -> Result<HttpResponse> {
        // Use existing uploads handler
        crate::handlers::static_::handle_uploads_request(request, route)
    }
    
    /// Handle static file request
    fn handle_static_request(&self, request: &HttpRequest, route: &RouteConfig, server_config: &ServerConfig) -> Result<HttpResponse> {
        // Use existing static file handler
        crate::handlers::static_::handle_static_request(request, route, server_config)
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
    
    /// Extract Content-Length from headers section
    fn extract_content_length(headers_section: &str) -> Option<usize> {
        for line in headers_section.lines() {
            if let Some(colon_pos) = line.find(':') {
                let header_name = line[..colon_pos].trim().to_lowercase();
                let header_value = line[colon_pos + 1..].trim();
                
                if header_name == "content-length" {
                    if let Ok(length) = header_value.parse::<usize>() {
                        return Some(length);
                    }
                }
            }
        }
        None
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
    fn handle_request(&mut self, method: &str, path: &str, request_str: &str) -> String {
        // This is a legacy method that returns a String response
        // For now, return a simple response
        format!("HTTP/1.1 501 Not Implemented\r\nContent-Type: text/plain\r\nContent-Length: 15\r\n\r\nNot Implemented")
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
                format!("HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 9\r\n\r\nNot Found")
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
                format!("HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 9\r\n\r\nNot Found")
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
            return format!("HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 9\r\n\r\nNot Found");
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
