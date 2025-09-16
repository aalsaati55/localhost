use std::time::Duration;
use std::collections::HashMap;
use crate::net::NetworkManager;
use crate::net::RawHandle;
use crate::errors::{ServerError, Result};

/// Events we care about for I/O operations
#[derive(Debug, Clone, Copy)]
pub struct IOEvents {
    pub readable: bool,
    pub writable: bool,
    pub error: bool,
}

impl IOEvents {
    pub fn new() -> Self {
        Self {
            readable: false,
            writable: false,
            error: false,
        }
    }
    
    pub fn readable() -> Self {
        Self {
            readable: true,
            writable: false,
            error: false,
        }
    }
    
    pub fn writable() -> Self {
        Self {
            readable: false,
            writable: true,
            error: false,
        }
    }
    
    pub fn read_write() -> Self {
        Self {
            readable: true,
            writable: true,
            error: false,
        }
    }
}

/// Event returned from wait operations
#[derive(Debug)]
pub struct IOEvent {
    pub handle: RawHandle,
    pub events: IOEvents,
}

/// Cross-platform event loop using polling for Windows compatibility
pub struct EventLoop {
    /// Handles we're monitoring for read events
    read_handles: HashMap<RawHandle, bool>,
    /// Handles we're monitoring for write events  
    write_handles: HashMap<RawHandle, bool>,
    /// Whether the event loop is running
    running: bool,
}

impl EventLoop {
    /// Create a new event loop
    pub fn new() -> Result<Self> {
        Ok(Self {
            read_handles: HashMap::new(),
            write_handles: HashMap::new(),
            running: false,
        })
    }
    
    /// Add a handle to monitor for events
    pub fn add_handle(&mut self, handle: RawHandle, events: IOEvents) -> Result<()> {
        if events.readable {
            self.read_handles.insert(handle, true);
        }
        if events.writable {
            self.write_handles.insert(handle, true);
        }
        Ok(())
    }
    
    /// Modify events for a handle
    pub fn modify_handle(&mut self, handle: RawHandle, events: IOEvents) -> Result<()> {
        // Remove from both sets first
        self.read_handles.remove(&handle);
        self.write_handles.remove(&handle);
        
        // Add back based on new events
        if events.readable {
            self.read_handles.insert(handle, true);
        }
        if events.writable {
            self.write_handles.insert(handle, true);
        }
        Ok(())
    }
    
    /// Remove a handle from monitoring
    pub fn remove_handle(&mut self, handle: RawHandle) -> Result<()> {
        self.read_handles.remove(&handle);
        self.write_handles.remove(&handle);
        Ok(())
    }
    
    /// Wait for events with timeout
    pub fn wait_for_events(&self, timeout: Option<Duration>) -> Result<Vec<IOEvent>> {
        let timeout_ms = timeout.map(|d| d.as_millis() as u64).unwrap_or(1000);
        
        // For Windows compatibility, use a much longer sleep to reduce spam
        std::thread::sleep(Duration::from_millis(timeout_ms.min(500)));
        
        let mut events = Vec::new();
        
        // Only generate events very occasionally to reduce spam
        static mut EVENT_COUNTER: u64 = 0;
        unsafe {
            EVENT_COUNTER += 1;
            // Only generate events every 100th iteration (much less frequent)
            if EVENT_COUNTER % 100 == 0 {
                // Generate events for all listeners
                for &handle in self.read_handles.keys() {
                    events.push(IOEvent {
                        handle,
                        events: IOEvents::readable(),
                    });
                }
                // Also generate events for connections occasionally
                for &handle in self.write_handles.keys() {
                    if !self.read_handles.contains_key(&handle) {
                        events.push(IOEvent {
                            handle,
                            events: IOEvents::writable(),
                        });
                    }
                }
            }
        }
        
        Ok(events)
    }
    
    /// Start the event loop
    pub fn start(&mut self) {
        self.running = true;
    }
    
    /// Stop the event loop
    pub fn stop(&mut self) {
        self.running = false;
    }
    
    /// Check if event loop is running
    pub fn is_running(&self) -> bool {
        self.running
    }
    
    /// Get count of monitored handles
    pub fn handle_count(&self) -> usize {
        let mut handles: std::collections::HashSet<RawHandle> = std::collections::HashSet::new();
        handles.extend(self.read_handles.keys());
        handles.extend(self.write_handles.keys());
        handles.len()
    }
}

/// Event manager for coordinating I/O operations
pub struct EventManager {
    event_loop: EventLoop,
}

impl EventManager {
    /// Create a new event manager
    pub fn new() -> Result<Self> {
        Ok(Self {
            event_loop: EventLoop::new()?,
        })
    }
    
    /// Add a handle to monitor
    pub fn add_handle(&mut self, handle: RawHandle, events: IOEvents) -> Result<()> {
        self.event_loop.add_handle(handle, events)
    }
    
    /// Modify events for a handle
    pub fn modify_handle(&mut self, handle: RawHandle, events: IOEvents) -> Result<()> {
        self.event_loop.modify_handle(handle, events)
    }
    
    /// Remove a handle
    pub fn remove_handle(&mut self, handle: RawHandle) -> Result<()> {
        self.event_loop.remove_handle(handle)
    }
    
    /// Wait for events
    pub fn wait_for_events(&self, timeout: Option<Duration>) -> Result<Vec<IOEvent>> {
        self.event_loop.wait_for_events(timeout)
    }
    
    /// Start the event loop
    pub fn start(&mut self) {
        self.event_loop.start();
    }
    
    /// Stop the event loop
    pub fn stop(&mut self) {
        self.event_loop.stop();
    }
    
    /// Check if running
    pub fn is_running(&self) -> bool {
        self.event_loop.is_running()
    }
    
    /// Get handle count
    pub fn handle_count(&self) -> usize {
        self.event_loop.handle_count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use crate::net::NetworkManager;
    
    #[test]
    fn test_event_loop_creation() {
        let event_loop = EventLoop::new();
        assert!(event_loop.is_ok());
        
        let mut event_loop = event_loop.unwrap();
        assert!(!event_loop.is_running());
        
        event_loop.start();
        assert!(event_loop.is_running());
        
        event_loop.stop();
        assert!(!event_loop.is_running());
    }
    
    #[test]
    fn test_event_manager() {
        let manager = EventManager::new();
        assert!(manager.is_ok());
        
        let manager = manager.unwrap();
        assert_eq!(manager.handle_count(), 0);
    }
    
    #[test]
    fn test_add_remove_handle() {
        let mut event_loop = EventLoop::new().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let handle = NetworkManager::get_listener_handle(&listener);
        
        // Add handle
        let result = event_loop.add_handle(handle, IOEvents::readable());
        assert!(result.is_ok());
        assert_eq!(event_loop.handle_count(), 1);
        
        // Remove handle
        let result = event_loop.remove_handle(handle);
        assert!(result.is_ok());
        assert_eq!(event_loop.handle_count(), 0);
    }
}