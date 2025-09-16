use localhost::config::Config;
use localhost::Server;

fn main() {
    println!("🚀 Starting Localhost HTTP Server");
    
    // Load configuration
    let config = match Config::from_file("config/server.toml") {
        Ok(config) => {
            println!("✅ Configuration loaded successfully");
            println!("📋 Found {} server(s) configured", config.servers.len());
            
            // Print server details
            for (i, server) in config.servers.iter().enumerate() {
                println!("   Server {}: {}:{} ({})", 
                    i + 1, server.host, server.port, server.server_name);
                println!("      Max body size: {} bytes", server.client_max_body_size);
                println!("      Routes: {}", server.routes.len());
                
                for route in &server.routes {
                    let methods = route.methods.as_ref()
                        .map(|m| m.join(", "))
                        .unwrap_or_else(|| "ALL".to_string());
                    println!("        {} -> {} [{}]", route.path, 
                        route.root.as_deref().unwrap_or("N/A"), methods);
                }
            }
            
            config
        }
        Err(e) => {
            eprintln!("❌ Failed to load configuration: {}", e);
            std::process::exit(1);
        }
    };
    
    // Create server instance
    let mut server = match Server::new(config) {
        Ok(server) => {
            println!("✅ Server instance created");
            server
        }
        Err(e) => {
            eprintln!("❌ Failed to create server: {}", e);
            std::process::exit(1);
        }
    };
    
    // Start the server
    println!("🌐 Starting server...");
    if let Err(e) = server.run() {
        eprintln!("❌ Server error: {}", e);
        std::process::exit(1);
    }
}