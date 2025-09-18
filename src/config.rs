use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use crate::errors::{Result, ServerError};

/// Main configuration structure
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Config {
    pub servers: Vec<ServerConfig>,
}

/// Configuration for a single server instance
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub server_name: String,
    pub client_max_body_size: usize,
    #[serde(default)]
    pub error_pages: HashMap<String, String>, // TOML keys are strings, we'll convert them
    pub routes: Vec<RouteConfig>,
}

/// Configuration for a single route
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RouteConfig {
    pub path: String,
    pub methods: Option<Vec<String>>,
    pub root: Option<String>,
    pub index: Option<String>,
    pub directory_listing: Option<bool>,
    pub upload_path: Option<String>,
    pub redirect: Option<String>,
    pub cgi_extension: Option<String>,
    pub cgi_path: Option<String>,
}

impl Config {
    /// Load configuration from a TOML file with partial failure handling
    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self> {
        let content = fs::read_to_string(path)
            .map_err(|e| ServerError::Config(format!("Failed to read config file: {}", e)))?;
        
        let raw_config: Config = toml::from_str(&content)?;
        
        // Validate and filter servers, keeping only valid ones
        let (valid_servers, invalid_count) = Self::validate_and_filter_servers(raw_config.servers);
        
        if valid_servers.is_empty() {
            return Err(ServerError::Config(
                "No valid server configurations found. Server cannot start.".to_string()
            ));
        }
        
        if invalid_count > 0 {
            println!("⚠️ Skipped {} invalid server configuration(s)", invalid_count);
        }
        
        println!("✅ Loaded {} valid server configuration(s)", valid_servers.len());
        
        Ok(Config {
            servers: valid_servers,
        })
    }

    /// Validate and filter server configurations, keeping only valid ones
    fn validate_and_filter_servers(servers: Vec<ServerConfig>) -> (Vec<ServerConfig>, usize) {
        let mut valid_servers = Vec::new();
        let mut invalid_count = 0;
        
        for (index, server) in servers.into_iter().enumerate() {
            match server.validate_with_details() {
                Ok(()) => {
                    println!("✅ Server {} ({}:{}) - Valid", 
                             index + 1, server.host, server.port);
                    valid_servers.push(server);
                }
                Err(e) => {
                    println!("❌ Server {} ({}:{}) - Invalid: {}", 
                             index + 1, server.host, server.port, e);
                    invalid_count += 1;
                }
            }
        }
        
        (valid_servers, invalid_count)
    }
    
    /// Validate the configuration
    fn validate(&self) -> Result<()> {
        if self.servers.is_empty() {
            return Err(ServerError::Config("No servers configured".to_string()));
        }
        
        for server in &self.servers {
            server.validate()?;
        }
        
        Ok(())
    }
    
    /// Find server configuration by host and port
    pub fn find_server(&self, host: &str, port: u16) -> Option<&ServerConfig> {
        self.servers.iter()
            .find(|s| s.host == host && s.port == port)
    }
    
    /// Get all unique host:port combinations
    pub fn get_listen_addresses(&self) -> Vec<(String, u16)> {
        self.servers.iter()
            .map(|s| (s.host.clone(), s.port))
            .collect()
    }
}

impl ServerConfig {
    /// Validate server configuration
    fn validate(&self) -> Result<()> {
        if self.host.is_empty() {
            return Err(ServerError::Config("Server host cannot be empty".to_string()));
        }
        
        if self.port == 0 {
            return Err(ServerError::Config("Server port cannot be 0".to_string()));
        }
        
        if self.client_max_body_size == 0 {
            return Err(ServerError::Config("client_max_body_size cannot be 0".to_string()));
        }
        
        // Validate error pages - ensure all keys are valid status codes
        for key in self.error_pages.keys() {
            if key.parse::<u16>().is_err() {
                return Err(ServerError::Config(
                    format!("Invalid status code in error_pages: {}", key)
                ));
            }
        }
        
        for route in &self.routes {
            route.validate()?;
        }
        
        Ok(())
    }
    
    /// Validate server configuration with detailed error reporting
    fn validate_with_details(&self) -> Result<()> {
        let mut errors = Vec::new();
        
        // Basic validation
        if self.host.is_empty() {
            errors.push("Host cannot be empty".to_string());
        }
        
        if self.port == 0 {
            errors.push("Port cannot be 0".to_string());
        }
        
        if self.server_name.is_empty() {
            errors.push("Server name cannot be empty".to_string());
        }
        
        if self.client_max_body_size == 0 {
            errors.push("client_max_body_size cannot be 0".to_string());
        }
        
        if self.routes.is_empty() {
            errors.push("At least one route must be configured".to_string());
        }
        
        // Validate error pages
        for (key, path) in &self.error_pages {
            if key.parse::<u16>().is_err() {
                errors.push(format!("Invalid status code in error_pages: {}", key));
            }
            
            // Check if error page file exists (optional validation)
            if !std::path::Path::new(path).exists() {
                println!("   ⚠️ Warning: Error page file not found: {}", path);
            }
        }
        
        // Validate routes with detailed reporting
        for (i, route) in self.routes.iter().enumerate() {
            if let Err(e) = route.validate_with_details() {
                errors.push(format!("Route {}: {}", i + 1, e));
            }
        }
        
        // Check for CGI path validity
        for route in &self.routes {
            if let Some(ref cgi_path) = route.cgi_path {
                if !std::path::Path::new(cgi_path).exists() {
                    println!("   ⚠️ Warning: CGI interpreter not found: {}", cgi_path);
                }
            }
        }
        
        if !errors.is_empty() {
            return Err(ServerError::Config(errors.join("; ")));
        }
        
        Ok(())
    }
    
    /// Find route configuration for a given path
    pub fn find_route(&self, path: &str) -> Option<&RouteConfig> {
        // Find the most specific route that matches
        let mut matching_routes: Vec<_> = self.routes.iter()
            .filter(|route| {
                if route.path == "/" {
                    // Root path only matches exact "/" or as absolute fallback
                    path == "/"
                } else {
                    // For other paths, check if request path starts with route path
                    path.starts_with(&route.path) && 
                    (path.len() == route.path.len() || path.chars().nth(route.path.len()) == Some('/'))
                }
            })
            .collect();
        
        // Sort by path length (longest first) to get most specific match
        matching_routes.sort_by(|a, b| b.path.len().cmp(&a.path.len()));
        
        // If no specific route found, try root as fallback
        if matching_routes.is_empty() {
            return self.routes.iter().find(|route| route.path == "/");
        }
        
        matching_routes.first().copied()
    }
    
    /// Get error page path for a status code
    pub fn get_error_page(&self, status_code: u16) -> Option<&String> {
        self.error_pages.get(&status_code.to_string())
    }
}

impl RouteConfig {
    /// Validate route configuration
    fn validate(&self) -> Result<()> {
        if self.path.is_empty() {
            return Err(ServerError::Config("Route path cannot be empty".to_string()));
        }
        
        // Validate HTTP methods
        if let Some(ref methods) = self.methods {
            for method in methods {
                match method.as_str() {
                    "GET" | "POST" | "DELETE" | "PUT" | "HEAD" | "OPTIONS" => {},
                    _ => return Err(ServerError::Config(
                        format!("Invalid HTTP method: {}", method)
                    )),
                }
            }
        }
        
        // Validate that CGI routes have both extension and path
        if self.cgi_extension.is_some() && self.cgi_path.is_none() {
            return Err(ServerError::Config(
                "CGI extension specified without CGI path".to_string()
            ));
        }
        
        Ok(())
    }
    
    /// Validate route configuration with detailed error reporting
    fn validate_with_details(&self) -> Result<()> {
        let mut errors = Vec::new();
        
        if self.path.is_empty() {
            errors.push("Path cannot be empty".to_string());
        }
        
        // Validate HTTP methods
        if let Some(ref methods) = self.methods {
            for method in methods {
                match method.as_str() {
                    "GET" | "POST" | "DELETE" | "PUT" | "HEAD" | "OPTIONS" => {},
                    _ => errors.push(format!("Invalid HTTP method: {}", method)),
                }
            }
        }
        
        // Validate CGI configuration
        if self.cgi_extension.is_some() && self.cgi_path.is_none() {
            errors.push("CGI extension specified without CGI path".to_string());
        }
        
        // Check if root directory exists (for static file routes)
        if let Some(ref root) = self.root {
            if !std::path::Path::new(root).exists() {
                println!("   ⚠️ Warning: Root directory not found: {}", root);
            }
        }
        
        // Check if upload directory exists (for upload routes)
        if let Some(ref upload_path) = self.upload_path {
            if !std::path::Path::new(upload_path).exists() {
                println!("   ⚠️ Warning: Upload directory not found: {}", upload_path);
            }
        }
        
        if !errors.is_empty() {
            return Err(ServerError::Config(errors.join("; ")));
        }
        
        Ok(())
    }
    
    /// Check if a method is allowed for this route
    pub fn is_method_allowed(&self, method: &str) -> bool {
        match &self.methods {
            Some(methods) => methods.contains(&method.to_string()),
            None => true, // If no methods specified, allow all
        }
    }
    
    /// Check if this route handles CGI
    pub fn is_cgi_route(&self) -> bool {
        self.cgi_extension.is_some() && self.cgi_path.is_some()
    }
    
    /// Check if this is a redirect route
    pub fn is_redirect(&self) -> bool {
        self.redirect.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_config_validation() {
        let mut error_pages = HashMap::new();
        error_pages.insert("404".to_string(), "errors/404.html".to_string());
        
        let config = Config {
            servers: vec![
                ServerConfig {
                    host: "127.0.0.1".to_string(),
                    port: 8080,
                    server_name: "localhost".to_string(),
                    client_max_body_size: 1024,
                    error_pages,
                    routes: vec![
                        RouteConfig {
                            path: "/".to_string(),
                            methods: Some(vec!["GET".to_string()]),
                            root: Some("www".to_string()),
                            index: Some("index.html".to_string()),
                            directory_listing: Some(true),
                            upload_path: None,
                            redirect: None,
                            cgi_extension: None,
                            cgi_path: None,
                        }
                    ],
                }
            ],
        };
        
        assert!(config.validate().is_ok());
    }
    
    #[test]
    fn test_error_page_lookup() {
        let mut error_pages = HashMap::new();
        error_pages.insert("404".to_string(), "errors/404.html".to_string());
        error_pages.insert("500".to_string(), "errors/500.html".to_string());
        
        let server_config = ServerConfig {
            host: "127.0.0.1".to_string(),
            port: 8080,
            server_name: "localhost".to_string(),
            client_max_body_size: 1024,
            error_pages,
            routes: vec![],
        };
        
        assert_eq!(server_config.get_error_page(404), Some(&"errors/404.html".to_string()));
        assert_eq!(server_config.get_error_page(500), Some(&"errors/500.html".to_string()));
        assert_eq!(server_config.get_error_page(403), None);
    }
}