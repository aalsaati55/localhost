use std::net::{SocketAddr, TcpListener, TcpStream};
use std::io::{self, Read, Write};
use crate::errors::{ServerError, Result};

#[cfg(unix)]
use std::os::unix::io::{AsRawFd, RawFd};

#[cfg(windows)]
use std::os::windows::io::{AsRawSocket, RawSocket};

// Cross-platform file descriptor type
#[cfg(unix)]
pub type RawHandle = RawFd;

#[cfg(windows)]
pub type RawHandle = RawSocket;

/// Network utilities for socket management
pub struct NetworkManager;

impl NetworkManager {
    /// Create and bind a TCP listener to the given address
    pub fn create_listener(addr: &str) -> Result<TcpListener> {
        let listener = TcpListener::bind(addr)
            .map_err(|e| ServerError::NetworkError(format!("Failed to bind to {}: {}", addr, e)))?;
        
        // Set to non-blocking mode
        listener.set_nonblocking(true)
            .map_err(|e| ServerError::NetworkError(format!("Failed to set non-blocking: {}", e)))?;
        
        Ok(listener)
    }
    
    /// Accept a new connection from the listener
    pub fn accept_connection(listener: &TcpListener) -> Result<Option<(TcpStream, SocketAddr)>> {
        // Ensure listener is in non-blocking mode
        if let Err(_) = listener.set_nonblocking(true) {
            // Silently ignore - already set
        }
        
        match listener.accept() {
            Ok((stream, addr)) => {
                // Set the stream to non-blocking mode
                stream.set_nonblocking(true)
                    .map_err(|e| ServerError::NetworkError(format!("Failed to set stream non-blocking: {}", e)))?;
                
                Ok(Some((stream, addr)))
            }
            Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => {
                // No pending connections - this is normal
                Ok(None)
            }
            Err(e) => {
                println!("❌ accept() failed with error: {}", e);
                Err(ServerError::NetworkError(format!("Accept failed: {}", e)))
            }
        }
    }
    
    /// Read data from a stream into a buffer
    pub fn read_from_stream(stream: &mut TcpStream, buffer: &mut [u8]) -> Result<Option<usize>> {
        match stream.read(buffer) {
            Ok(0) => {
                // Connection closed by client
                Ok(Some(0))
            }
            Ok(n) => Ok(Some(n)),
            Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => {
                // No data available right now
                Ok(None)
            }
            Err(e) => Err(ServerError::NetworkError(format!("Read failed: {}", e))),
        }
    }
    
    /// Write data to a stream
    pub fn write_to_stream(stream: &mut TcpStream, data: &[u8]) -> Result<Option<usize>> {
        match stream.write(data) {
            Ok(n) => Ok(Some(n)),
            Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => {
                // Socket buffer is full, try again later
                Ok(None)
            }
            Err(e) => Err(ServerError::NetworkError(format!("Write failed: {}", e))),
        }
    }
    
    /// Get the raw handle for platform-specific operations
    #[cfg(unix)]
    pub fn get_handle(stream: &TcpStream) -> RawHandle {
        stream.as_raw_fd()
    }
    
    #[cfg(windows)]
    pub fn get_handle(stream: &TcpStream) -> RawHandle {
        stream.as_raw_socket()
    }
    
    /// Get the raw handle for a listener
    #[cfg(unix)]
    pub fn get_listener_handle(listener: &TcpListener) -> RawHandle {
        listener.as_raw_fd()
    }
    
    #[cfg(windows)]
    pub fn get_listener_handle(listener: &TcpListener) -> RawHandle {
        listener.as_raw_socket()
    }
}

/// Utility functions for network operations
pub mod utils {
    use std::net::SocketAddr;
    
    /// Parse a host:port string into a SocketAddr
    pub fn parse_address(addr: &str) -> Result<SocketAddr, std::net::AddrParseError> {
        addr.parse()
    }
    
    /// Format a SocketAddr as a string
    pub fn format_address(addr: &SocketAddr) -> String {
        addr.to_string()
    }
    
    /// Check if an address is localhost
    pub fn is_localhost(addr: &SocketAddr) -> bool {
        match addr {
            SocketAddr::V4(v4) => v4.ip().is_loopback(),
            SocketAddr::V6(v6) => v6.ip().is_loopback(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use std::thread;
    
    #[test]
    fn test_create_listener() {
        let result = NetworkManager::create_listener("127.0.0.1:0");
        assert!(result.is_ok());
        
        let listener = result.unwrap();
        assert!(listener.local_addr().is_ok());
    }
    
    #[test]
    fn test_parse_address() {
        let addr = utils::parse_address("127.0.0.1:8080");
        assert!(addr.is_ok());
        
        let addr = addr.unwrap();
        assert_eq!(addr.port(), 8080);
    }
    
    #[test]
    fn test_is_localhost() {
        let addr: SocketAddr = "127.0.0.1:8080".parse().unwrap();
        assert!(utils::is_localhost(&addr));
        
        let addr: SocketAddr = "0.0.0.0:8080".parse().unwrap();
        assert!(!utils::is_localhost(&addr));
    }
}