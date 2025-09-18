use std::net::{TcpStream, SocketAddr};
use std::time::{Duration, Instant};
use std::collections::HashMap;
use crate::net::NetworkManager;
use crate::net::RawHandle;
use crate::http::{HttpRequest, HttpResponse};
use crate::errors::{ServerError, Result};

/// Connection state for tracking individual client connections
#[derive(Debug)]
pub struct Connection {
    /// The TCP stream for this connection
    pub stream: TcpStream,
    /// Client address
    pub addr: SocketAddr,
    /// File descriptor for epoll
    pub handle: RawHandle,
    /// Current state of the connection
    pub state: ConnectionState,
    /// Buffer for incoming data
    pub read_buffer: Vec<u8>,
    /// Buffer for outgoing data
    pub write_buffer: Vec<u8>,
    /// Current request being parsed
    pub current_request: Option<HttpRequest>,
    /// Response to send
    pub pending_response: Option<Vec<u8>>,
    /// Last activity timestamp for timeout detection
    pub last_activity: Instant,
    /// Whether this connection should be kept alive
    pub keep_alive: bool,
    /// Number of bytes written so far for current response
    pub bytes_written: usize,
}

/// States a connection can be in
#[derive(Debug, Clone, PartialEq)]
pub enum ConnectionState {
    /// Reading request headers
    ReadingHeaders,
    /// Reading request body
    ReadingBody { content_length: usize, bytes_read: usize },
    /// Processing request (ready to generate response)
    Processing,
    /// Writing response to client
    WritingResponse,
    /// Connection should be closed
    Closing,
}

impl Connection {
    /// Create a new connection
    pub fn new(stream: TcpStream, addr: SocketAddr, handle: RawHandle) -> Self {
        Self {
            stream,
            addr,
            handle,
            state: ConnectionState::ReadingHeaders,
            read_buffer: Vec::with_capacity(8192),
            write_buffer: Vec::new(),
            current_request: None,
            pending_response: None,
            last_activity: Instant::now(),
            keep_alive: true,
            bytes_written: 0,
        }
    }
    
    /// Update last activity timestamp
    pub fn touch(&mut self) {
        self.last_activity = Instant::now();
    }
    
    /// Check if connection has timed out
    pub fn is_timed_out(&self, timeout: Duration) -> bool {
        self.last_activity.elapsed() > timeout
    }
    
    /// Add data to the read buffer
    pub fn add_read_data(&mut self, data: &[u8]) {
        self.read_buffer.extend_from_slice(data);
        self.touch();
    }
    
    /// Try to parse HTTP request from buffer
    pub fn try_parse_request(&mut self) -> Result<bool> {
        match self.state {
            ConnectionState::ReadingHeaders => {
                // Look for end of headers (\r\n\r\n)
                if let Some(headers_end) = self.find_headers_end() {
                    let headers_data = &self.read_buffer[..headers_end];
                    
                    // Parse the request headers
                    match HttpRequest::parse(headers_data) {
                        Ok(request) => {
                            // Check if there's a body to read
                            if let Some(content_length) = request.headers.get("content-length") {
                                if let Ok(length) = content_length.parse::<usize>() {
                                    if length > 0 {
                                        // Switch to reading body
                                        self.state = ConnectionState::ReadingBody {
                                            content_length: length,
                                            bytes_read: 0,
                                        };
                                        // Remove headers from buffer
                                        self.read_buffer.drain(..headers_end + 4);
                                        self.current_request = Some(request);
                                        return Ok(false); // Not complete yet
                                    }
                                }
                            }
                            
                            // No body or zero-length body
                            self.current_request = Some(request);
                            self.state = ConnectionState::Processing;
                            self.read_buffer.clear();
                            return Ok(true); // Request complete
                        }
                        Err(e) => {
                            return Err(ServerError::ParseError(format!("Invalid HTTP request: {}", e)));
                        }
                    }
                }
                Ok(false) // Need more data
            }
            ConnectionState::ReadingBody { content_length, bytes_read } => {
                let available = self.read_buffer.len();
                let needed = content_length - bytes_read;
                
                if available >= needed {
                    // We have the complete body
                    if let Some(ref mut request) = self.current_request {
                        let body_data = self.read_buffer[..needed].to_vec();
                        request.body = body_data;
                    }
                    
                    self.state = ConnectionState::Processing;
                    self.read_buffer.drain(..needed);
                    Ok(true) // Request complete
                } else {
                    // Update bytes read and wait for more data
                    self.state = ConnectionState::ReadingBody {
                        content_length,
                        bytes_read: bytes_read + available,
                    };
                    Ok(false) // Need more data
                }
            }
            _ => Ok(false), // Not in a reading state
        }
    }
    
    /// Find the end of HTTP headers in the buffer
    fn find_headers_end(&self) -> Option<usize> {
        let pattern = b"\r\n\r\n";
        self.read_buffer.windows(4).position(|window| window == pattern)
    }
    
    /// Set the response to send
    pub fn set_response(&mut self, response: HttpResponse) {
        let response_bytes = response.to_bytes();
        self.pending_response = Some(response_bytes);
        self.state = ConnectionState::WritingResponse;
        self.bytes_written = 0;
        
        // Check if we should keep the connection alive
        self.keep_alive = !response.should_close_connection();
    }
    
    /// Get data to write (returns slice of pending response)
    pub fn get_write_data(&self) -> Option<&[u8]> {
        if let Some(ref response_data) = self.pending_response {
            if self.bytes_written < response_data.len() {
                return Some(&response_data[self.bytes_written..]);
            }
        }
        None
    }
    
    /// Mark bytes as written
    pub fn mark_bytes_written(&mut self, bytes: usize) {
        self.bytes_written += bytes;
        self.touch();
        
        // Check if response is complete
        if let Some(ref response_data) = self.pending_response {
            if self.bytes_written >= response_data.len() {
                // Response complete
                self.pending_response = None;
                self.bytes_written = 0;
                
                if self.keep_alive {
                    // Reset for next request
                    self.state = ConnectionState::ReadingHeaders;
                    self.current_request = None;
                } else {
                    // Close connection
                    self.state = ConnectionState::Closing;
                }
            }
        }
    }
    
    /// Check if connection should be closed
    pub fn should_close(&self) -> bool {
        matches!(self.state, ConnectionState::Closing)
    }
    
    /// Check if connection is ready for processing
    pub fn is_ready_for_processing(&self) -> bool {
        matches!(self.state, ConnectionState::Processing)
    }
    
    /// Check if connection has data to write
    pub fn has_data_to_write(&self) -> bool {
        matches!(self.state, ConnectionState::WritingResponse) && self.pending_response.is_some()
    }
}

/// Connection manager for tracking all active connections
pub struct ConnectionManager {
    connections: HashMap<RawHandle, Connection>,
    timeout: Duration,
}

impl ConnectionManager {
    /// Create a new connection manager
    pub fn new(timeout_seconds: u64) -> Self {
        Self {
            connections: HashMap::new(),
            timeout: Duration::from_secs(timeout_seconds),
        }
    }
    
    /// Add a new connection
    pub fn add_connection(&mut self, conn: Connection) {
        self.connections.insert(conn.handle, conn);
    }
    
    /// Get a mutable reference to a connection
    pub fn get_connection_mut(&mut self, handle: RawHandle) -> Option<&mut Connection> {
        self.connections.get_mut(&handle)
    }
    
    /// Get a reference to a connection
    pub fn get_connection(&self, handle: RawHandle) -> Option<&Connection> {
        self.connections.get(&handle)
    }
    
    /// Remove a connection
    pub fn remove_connection(&mut self, handle: RawHandle) -> Option<Connection> {
        self.connections.remove(&handle)
    }
    
    /// Get all connections that have timed out
    pub fn get_timed_out_connections(&self) -> Vec<RawHandle> {
        self.connections
            .iter()
            .filter(|(_, conn)| conn.is_timed_out(self.timeout))
            .map(|(handle, _)| *handle)
            .collect()
    }
    
    /// Get all connections ready for processing
    pub fn get_ready_connections(&self) -> Vec<RawHandle> {
        self.connections
            .iter()
            .filter(|(_, conn)| conn.is_ready_for_processing())
            .map(|(handle, _)| *handle)
            .collect()
    }
    
    /// Get all connections that need to write data
    pub fn get_write_ready_connections(&self) -> Vec<RawHandle> {
        self.connections
            .iter()
            .filter(|(_, conn)| conn.has_data_to_write())
            .map(|(handle, _)| *handle)
            .collect()
    }
    
    /// Get connection count
    pub fn connection_count(&self) -> usize {
        self.connections.len()
    }
    
    /// Get all connection handles
    pub fn get_all_handles(&self) -> Vec<RawHandle> {
        self.connections.keys().copied().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use crate::net::NetworkManager;
    
    #[test]
    fn test_connection_creation() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        
        // This is a mock test - in real usage we'd have actual connections
        let stream = std::net::TcpStream::connect(addr).unwrap();
        let handle = NetworkManager::get_handle(&stream);
        let conn = Connection::new(stream, addr, handle);
        
        assert_eq!(conn.state, ConnectionState::ReadingHeaders);
        assert!(conn.keep_alive);
        assert_eq!(conn.bytes_written, 0);
    }
    
    #[test]
    fn test_connection_manager() {
        let manager = ConnectionManager::new(30);
        assert_eq!(manager.connection_count(), 0);
        
        // Test would require actual connections to be meaningful
        // This is more of a structure test
    }
}