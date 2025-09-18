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
        let connections = ConnectionManager::new(30); // 5 second timeout for testing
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
    
    /// Setup TCP listeners for all configured servers with duplicate port handling
    fn setup_listeners(&mut self) -> Result<()> {
        let mut bound_ports = std::collections::HashSet::new();
        let mut successful_listeners = 0;
        let mut skipped_duplicates = 0;
        let mut failed_binds = 0;
        
        for server_config in &self.config.servers {
            let addr = format!("{}:{}", server_config.host, server_config.port);
            let port_key = (server_config.host.clone(), server_config.port);
            
            // Check for duplicate port
            if bound_ports.contains(&port_key) {
                println!("⚠️ Skipping duplicate server: {} ({}:{}) - port already bound", 
                         server_config.server_name, server_config.host, server_config.port);
                skipped_duplicates += 1;
                continue;
            }
            
            println!("🔌 Attempting to bind to {} ({})", addr, server_config.server_name);
            
            // Try to create listener with graceful error handling
            match NetworkManager::create_listener(&addr) {
                Ok(listener) => {
                    match listener.local_addr() {
                        Ok(local_addr) => {
                            println!("✅ Successfully bound to {} ({})", local_addr, server_config.server_name);
                            
                            let handle = NetworkManager::get_listener_handle(&listener);
                            
                            // Add listener to event manager
                            match self.event_manager.add_handle(handle, IOEvents::readable()) {
                                Ok(_) => {
                                    println!("📡 Added listener to event manager with handle: {:?}", handle);
                                    
                                    // Store listener with its config
                                    self.listeners.insert(handle, (listener, server_config.clone()));
                                    bound_ports.insert(port_key);
                                    successful_listeners += 1;
                                }
                                Err(e) => {
                                    println!("❌ Failed to add listener to event manager: {}", e);
                                    failed_binds += 1;
                                }
                            }
                        }
                        Err(e) => {
                            println!("❌ Failed to get local address for {}: {}", addr, e);
                            failed_binds += 1;
                        }
                    }
                }
                Err(e) => {
                    println!("❌ Failed to bind to {} ({}): {}", addr, server_config.server_name, e);
                    println!("   This could be due to: port already in use, permission denied, or invalid address");
                    failed_binds += 1;
                }
            }
        }
        
        // Summary report
        println!("🎯 Listener setup complete:");
        println!("   ✅ Successful: {} listeners", successful_listeners);
        if skipped_duplicates > 0 {
            println!("   ⚠️ Skipped duplicates: {}", skipped_duplicates);
        }
        if failed_binds > 0 {
            println!("   ❌ Failed binds: {}", failed_binds);
        }
        
        // Check if we have at least one working listener
        if successful_listeners == 0 {
            return Err(ServerError::NetworkError(
                "No listeners could be created. Server cannot start.".to_string()
            ));
        }
        
        println!("🚀 Server ready with {} active listener(s)", self.listeners.len());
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
            
            // Only log when we have actual events to process (commented out to reduce spam)
            // if !events.is_empty() {
            //     println!("Received {} events", events.len());
            // }
            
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
        // Reduce logging spam - only log important events
        // println!("🔄 Handling event for handle: {:?}, readable: {}, writable: {}", 
        //          handle, event.events.readable, event.events.writable);
        
        // Check if this is a listener (new connection)
        if self.listeners.contains_key(&handle) {
            // println!("📡 This is a listener handle");
            if event.events.readable {
                // println!("🔍 Attempting to accept connection...");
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
            // println!("🔗 This is a connection handle - processing connection events");
            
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
                    println!("📥 Received {} bytes from client", n);
                    
                    let request_str = String::from_utf8_lossy(&buffer[..n]);
                    
                    // Quick check for Content-Length header to detect large requests
                    if let Some(content_length_line) = request_str.lines().find(|line| 
                        line.to_lowercase().starts_with("content-length:")) {
                        if let Some(length_str) = content_length_line.split(':').nth(1) {
                            if let Ok(content_length) = length_str.trim().parse::<usize>() {
                                let server_config = self.config.servers[0].clone(); // Clone to avoid borrow issues
                                if content_length > server_config.client_max_body_size {
                                    println!("🚫 Request Content-Length too large: {} bytes (limit: {} bytes)", 
                                             content_length, server_config.client_max_body_size);
                                    
                                    // Get connection info before dropping borrow
                                    let conn_addr = conn.addr;
                                    drop(conn);
                                    
                                    // Send 413 error immediately
                                    let error_response = self.create_error_response(StatusCode::REQUEST_ENTITY_TOO_LARGE, &server_config)?;
                                    let response_bytes = error_response.to_bytes();
                                    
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
                        }
                    }
                    
                    // Parse the HTTP request
                    match HttpRequest::parse(request_str.as_bytes()) {
                        Ok(request) => {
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
                            
                            // Get connection info before dropping borrow
                            let conn_addr = conn.addr;
                            drop(conn);
                            
                            // Send custom 400 error response
                            let server_config = self.config.servers[0].clone();
                            let error_response = self.create_error_response(StatusCode::BAD_REQUEST, &server_config)?;
                            let response_bytes = error_response.to_bytes();
                            
                            if let Some(conn) = self.connections.get_connection_mut(handle) {
                                match NetworkManager::write_to_stream(&mut conn.stream, &response_bytes)? {
                                    Some(bytes_written) => {
                                        println!("📤 Sent 400 error response ({} bytes) to {}", bytes_written, conn_addr);
                                        conn.state = crate::conn::ConnectionState::Closing;
                                    }
                                    None => {
                                        println!("⚠️ Could not write 400 response to {}", conn_addr);
                                        conn.state = crate::conn::ConnectionState::Closing;
                                    }
                                }
                            }
                        }
                    }
                }
                None => {}
            }
        }
        Ok(())
    }
    
    /// Handle write event on a connection by handle with improved activity tracking
    fn handle_connection_write(&mut self, handle: RawHandle) -> Result<()> {
        if let Some(conn) = self.connections.get_connection_mut(handle) {
            // Update activity timestamp for any write attempt
            conn.touch();
            
            if let Some(data) = conn.get_write_data() {
                let data_clone = data.to_vec();
                let conn_addr = conn.addr; // Get address before borrow
                
                match NetworkManager::write_to_stream(&mut conn.stream, &data_clone) {
                    Ok(Some(bytes_written)) => {
                        conn.mark_bytes_written(bytes_written);
                        println!("📤 Wrote {} bytes to {} (activity updated)", bytes_written, conn_addr);
                    }
                    Ok(None) => {
                        // No bytes written but connection is still active
                        println!("⏸️ Write would block for {}", conn_addr);
                    }
                    Err(e) => {
                        eprintln!("❌ Write error to {}: {}", conn_addr, e);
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
        
        // Find the appropriate server config based on Host header and connection port
        let default_host = "localhost".to_string();
        let host = request.host().unwrap_or(&default_host);
        println!("Request host: {}", host);
        
        // Determine which port this connection came from
        let connection_port = self.get_connection_port(handle).unwrap_or(8081);
        println!("Connection port: {}", connection_port);
        
        // Find server config by Host header first, then by port as fallback
        let server_config = self.find_server_config_by_host_and_port(host, connection_port);
        
        // Check client body size limit
        if request.body.len() > server_config.client_max_body_size {
            println!("🚫 Request body too large: {} bytes (limit: {} bytes)", request.body.len(), server_config.client_max_body_size);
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
    
    /// Get the port number for a connection handle
    fn get_connection_port(&self, handle: RawHandle) -> Result<u16> {
        // First check if this handle is a listener
        for (listener_handle, (listener, server_config)) in &self.listeners {
            if *listener_handle == handle {
                return Ok(server_config.port);
            }
        }
        
        // For connection handles, we need to track which listener they came from
        // Since we don't have direct mapping, we'll use a different approach:
        // Check which listeners are active and match by process of elimination
        
        // Try to get the local address of the connection's socket
        if let Some(connection) = self.connections.get_connection(handle) {
            // Try to get the local address from the stream
            if let Ok(local_addr) = connection.stream.local_addr() {
                let local_port = local_addr.port();
                println!("🔍 Connection local port: {}", local_port);
                return Ok(local_port);
            }
        }
        
        // Fallback: return the first server's port
        println!("⚠️ Could not determine connection port, using fallback");
        Ok(self.config.servers.first().map(|s| s.port).unwrap_or(8081))
    }
    
    /// Find server config by Host header and port (proper virtual hosting)
    fn find_server_config_by_host_and_port(&self, host: &str, port: u16) -> &ServerConfig {
        println!("Looking for server config: host='{}', port={}", host, port);
        
        // Step 1: Try to find exact match by host and port
        for server_config in &self.config.servers {
            if server_config.server_name == host && server_config.port == port {
                println!("✅ Found exact match: {}:{}", host, port);
                return server_config;
            }
        }
        
        // Step 2: Try to find match by host only (any port)
        for server_config in &self.config.servers {
            if server_config.server_name == host {
                println!("✅ Found host match: {} (port {})", host, server_config.port);
                return server_config;
            }
        }
        
        // Step 3: Try to find match by port only
        for server_config in &self.config.servers {
            if server_config.port == port {
                println!("✅ Found port match: port {} (host {})", port, server_config.server_name);
                return server_config;
            }
        }
        
        // Step 4: Fallback to first server config
        println!("⚠️ No match found, using default server config");
        &self.config.servers[0]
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
    
    /// Clean up timed out and closed connections with improved efficiency
    fn cleanup_connections(&mut self) {
        let mut connections_to_remove = Vec::new();
        let mut timeout_count = 0;
        let mut close_count = 0;
        
        // Single pass through connections to identify what needs cleanup
        let timed_out = self.connections.get_timed_out_connections();
        
        for handle in timed_out {
            if let Some(conn) = self.connections.get_connection(handle) {
                println!("⏰ Connection from {} timed out after {:.2}s", 
                         conn.addr, conn.last_activity.elapsed().as_secs_f64());
                connections_to_remove.push(handle);
                timeout_count += 1;
            }
        }
        
        // Check for connections marked for closing
        let all_handles: Vec<RawHandle> = self.connections.get_all_handles();
        
        for handle in all_handles {
            if let Some(conn) = self.connections.get_connection(handle) {
                if conn.should_close() && !connections_to_remove.contains(&handle) {
                    println!("🔒 Connection from {} closed gracefully", conn.addr);
                    connections_to_remove.push(handle);
                    close_count += 1;
                }
            }
        }
        
        // Remove all identified connections in batch
        for handle in connections_to_remove {
            if let Some(_conn) = self.connections.remove_connection(handle) {
                if let Err(e) = self.event_manager.remove_handle(handle) {
                    println!("⚠️ Failed to remove handle from event manager: {}", e);
                }
            }
        }
        
        // Log cleanup summary if any connections were removed
        if timeout_count > 0 || close_count > 0 {
            println!("🧹 Cleanup complete: {} timeouts, {} closures, {} active connections remaining", 
                     timeout_count, close_count, self.connections.connection_count());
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
