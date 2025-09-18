use crate::config::RouteConfig;
use crate::errors::Result;
use crate::http::{HttpRequest, HttpResponse, StatusCode};
use std::process::{Command, Stdio};
use std::io::Write;
use std::collections::HashMap;

/// Handle CGI script execution
pub fn handle_cgi_request(request: &HttpRequest, route: &RouteConfig) -> Result<HttpResponse> {
    // Extract script name from path (e.g., "/cgi-bin/test.py" -> "test.py")
    let script_name = request.path.strip_prefix("/cgi-bin/").unwrap_or("");
    if script_name.is_empty() {
        return Ok(HttpResponse::text(StatusCode::NOT_FOUND, "CGI Script Not Found".to_string()));
    }
    
    // Check if script exists
    let script_path = format!("cgi-bin/{}", script_name);
    if !std::path::Path::new(&script_path).exists() {
        return Ok(HttpResponse::text(StatusCode::NOT_FOUND, "CGI Script Not Found".to_string()));
    }
    
    // Determine interpreter based on file extension
    let interpreter = if script_name.ends_with(".py") {
        "python"
    } else if script_name.ends_with(".pl") {
        "perl"
    } else if script_name.ends_with(".sh") {
        "bash"
    } else {
        return Ok(HttpResponse::text(StatusCode::INTERNAL_SERVER_ERROR, "Unsupported CGI Script Type".to_string()));
    };
    
    // Set up CGI environment variables
    let mut cmd = Command::new(interpreter);
    cmd.arg(&script_path)
        .env("REQUEST_METHOD", request.method.as_str())
        .env("CONTENT_LENGTH", request.body.len().to_string())
        .env("CONTENT_TYPE", "application/x-www-form-urlencoded")
        .env("SCRIPT_NAME", &format!("/cgi-bin/{}", script_name))
        .env("PATH_INFO", &request.path)
        .env("QUERY_STRING", request.query_string.as_deref().unwrap_or(""))
        .env("SERVER_NAME", "localhost")
        .env("SERVER_PORT", "8080")
        .env("SERVER_PROTOCOL", "HTTP/1.1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    
    // Execute the CGI script
    match cmd.spawn() {
        Ok(mut child) => {
            // Write POST data to stdin if available
            if !request.body.is_empty() {
                if let Some(stdin) = child.stdin.as_mut() {
                    let _ = stdin.write_all(&request.body);
                }
            }
            
            // Wait for the process to complete
            match child.wait_with_output() {
                Ok(output) => {
                    if output.status.success() {
                        let stdout = String::from_utf8_lossy(&output.stdout);
                        
                        // Parse CGI output to separate headers from body
                        let (cgi_headers, cgi_body) = parse_cgi_output(&stdout);
                        
                        // Create response with chunked encoding for dynamic content
                        let mut response = if cgi_headers.contains_key("content-type") {
                            // Use CGI-provided content type
                            let content_type = cgi_headers.get("content-type").unwrap();
                            if content_type.starts_with("text/html") {
                                HttpResponse::html(StatusCode::OK, cgi_body)
                            } else {
                                HttpResponse::text(StatusCode::OK, cgi_body)
                            }
                        } else {
                            // Default to HTML for CGI output
                            HttpResponse::html(StatusCode::OK, cgi_body)
                        };
                        
                        // Add any other CGI headers
                        for (key, value) in cgi_headers {
                            if key != "content-type" {
                                response = response.header(&key, &value);
                            }
                        }
                        
                        // Use chunked encoding for CGI responses (streaming)
                        response = response.chunked();
                        
                        Ok(response)
                    } else {
                        let stderr = String::from_utf8_lossy(&output.stderr);
                        let stdout = String::from_utf8_lossy(&output.stdout);
                        eprintln!("CGI script failed with exit code: {:?}", output.status.code());
                        eprintln!("CGI stderr: {}", stderr);
                        eprintln!("CGI stdout: {}", stdout);
                        
                        // Return more detailed error for debugging
                        let error_msg = format!("CGI Script Error: {}", stderr);
                        Ok(HttpResponse::text(StatusCode::INTERNAL_SERVER_ERROR, error_msg))
                    }
                }
                Err(_) => Ok(HttpResponse::text(StatusCode::INTERNAL_SERVER_ERROR, "CGI Script Timeout".to_string())),
            }
        }
        Err(_) => Ok(HttpResponse::text(StatusCode::INTERNAL_SERVER_ERROR, "Cannot Execute CGI Script".to_string())),
    }
}

/// Parse CGI output to separate headers from body
fn parse_cgi_output(output: &str) -> (HashMap<String, String>, String) {
    let mut headers = HashMap::new();
    let mut body = String::new();
    
    // Look for the double newline that separates headers from body
    if let Some(separator_pos) = output.find("\n\n") {
        let headers_section = &output[..separator_pos];
        body = output[separator_pos + 2..].to_string();
        
        // Parse headers
        for line in headers_section.lines() {
            if let Some(colon_pos) = line.find(':') {
                let key = line[..colon_pos].trim().to_lowercase();
                let value = line[colon_pos + 1..].trim().to_string();
                headers.insert(key, value);
            }
        }
    } else if let Some(separator_pos) = output.find("\r\n\r\n") {
        let headers_section = &output[..separator_pos];
        body = output[separator_pos + 4..].to_string();
        
        // Parse headers
        for line in headers_section.lines() {
            if let Some(colon_pos) = line.find(':') {
                let key = line[..colon_pos].trim().to_lowercase();
                let value = line[colon_pos + 1..].trim().to_string();
                headers.insert(key, value);
            }
        }
    } else {
        // No headers found, treat entire output as body
        body = output.to_string();
    }
    
    (headers, body)
}