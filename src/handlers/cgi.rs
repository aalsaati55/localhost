use crate::config::RouteConfig;
use crate::errors::Result;
use crate::http::{HttpRequest, HttpResponse, StatusCode};
use std::process::{Command, Stdio};
use std::io::Write;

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
                        if stdout.starts_with("Content-Type:") {
                            // CGI script provided headers, return as HTML
                            Ok(HttpResponse::html(StatusCode::OK, stdout.to_string()))
                        } else {
                            // Add default content type
                            Ok(HttpResponse::html(StatusCode::OK, stdout.to_string()))
                        }
                    } else {
                        let stderr = String::from_utf8_lossy(&output.stderr);
                        eprintln!("CGI script error: {}", stderr);
                        Ok(HttpResponse::text(StatusCode::INTERNAL_SERVER_ERROR, "CGI Script Error".to_string()))
                    }
                }
                Err(_) => Ok(HttpResponse::text(StatusCode::INTERNAL_SERVER_ERROR, "CGI Script Timeout".to_string())),
            }
        }
        Err(_) => Ok(HttpResponse::text(StatusCode::INTERNAL_SERVER_ERROR, "Cannot Execute CGI Script".to_string())),
    }
}