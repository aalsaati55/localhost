use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// Session data structure
#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub data: HashMap<String, String>,
    pub created_at: u64,
    pub last_accessed: u64,
    pub expires_at: u64,
}

impl Session {
    /// Create a new session with a unique ID
    pub fn new(duration_seconds: u64) -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        
        let session_id = format!("sess_{}", now);
        
        Session {
            id: session_id,
            data: HashMap::new(),
            created_at: now,
            last_accessed: now,
            expires_at: now + duration_seconds,
        }
    }
    
    /// Check if session is expired
    pub fn is_expired(&self) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        now > self.expires_at
    }
    
    /// Update last accessed time
    pub fn touch(&mut self) {
        self.last_accessed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
    }
    
    /// Set session data
    pub fn set(&mut self, key: String, value: String) {
        self.data.insert(key, value);
        self.touch();
    }
    
    /// Get session data
    pub fn get(&mut self, key: &str) -> Option<&String> {
        self.touch();
        self.data.get(key)
    }
}

/// Session manager for handling multiple sessions
pub struct SessionManager {
    sessions: HashMap<String, Session>,
    default_duration: u64,
}

impl SessionManager {
    /// Create a new session manager
    pub fn new(default_duration_seconds: u64) -> Self {
        SessionManager {
            sessions: HashMap::new(),
            default_duration: default_duration_seconds,
        }
    }
    
    /// Create a new session
    pub fn create_session(&mut self) -> String {
        let session = Session::new(self.default_duration);
        let session_id = session.id.clone();
        self.sessions.insert(session_id.clone(), session);
        session_id
    }
    
    /// Get session by ID
    pub fn get_session(&mut self, session_id: &str) -> Option<&mut Session> {
        // Check if session exists and is not expired
        let is_expired = self.sessions.get(session_id)
            .map(|s| s.is_expired())
            .unwrap_or(true);
            
        if is_expired {
            self.sessions.remove(session_id);
            return None;
        }
        
        // Get mutable reference and touch
        if let Some(session) = self.sessions.get_mut(session_id) {
            session.touch();
            Some(session)
        } else {
            None
        }
    }
    
    /// Remove expired sessions
    pub fn cleanup_expired(&mut self) {
        let expired_ids: Vec<String> = self.sessions
            .iter()
            .filter(|(_, session)| session.is_expired())
            .map(|(id, _)| id.clone())
            .collect();
        
        for id in expired_ids {
            self.sessions.remove(&id);
        }
    }
    
    /// Get session count
    pub fn session_count(&self) -> usize {
        self.sessions.len()
    }
}

/// Cookie utilities
pub struct Cookie;

impl Cookie {
    /// Parse cookies from HTTP request headers
    pub fn parse_cookies(request_str: &str) -> HashMap<String, String> {
        let mut cookies = HashMap::new();
        
        for line in request_str.lines() {
            if line.to_lowercase().starts_with("cookie:") {
                let cookie_header = &line[7..].trim(); // Remove "Cookie: "
                for cookie_pair in cookie_header.split(';') {
                    let parts: Vec<&str> = cookie_pair.trim().splitn(2, '=').collect();
                    if parts.len() == 2 {
                        cookies.insert(parts[0].to_string(), parts[1].to_string());
                    }
                }
            }
        }
        
        cookies
    }
    
    /// Generate Set-Cookie header
    pub fn set_cookie(name: &str, value: &str, max_age_seconds: u64) -> String {
        format!("Set-Cookie: {}={}; Max-Age={}; Path=/; HttpOnly", name, value, max_age_seconds)
    }
    
    /// Generate cookie deletion header
    pub fn delete_cookie(name: &str) -> String {
        format!("Set-Cookie: {}=; Max-Age=0; Path=/; HttpOnly", name)
    }
}