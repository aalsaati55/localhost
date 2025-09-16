// Static file handler - stub implementation
// TODO: Implement static file serving

use crate::config::RouteConfig;
use crate::errors::{Result, ServerError};
use crate::http::{HttpRequest, HttpResponse, StatusCode};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Handle static file requests
pub fn handle_static_request(request: &HttpRequest, route: &RouteConfig, server_config: &crate::config::ServerConfig) -> Result<HttpResponse> {
    let default_root = "www".to_string();
    let root = route.root.as_ref().unwrap_or(&default_root);
    let mut file_path = PathBuf::from(root);
    
    // Remove leading slash and add to path
    let clean_path = request.path.strip_prefix('/').unwrap_or(&request.path);
    if !clean_path.is_empty() {
        file_path.push(clean_path);
    }
    
    // Security check - prevent directory traversal
    if file_path.to_string_lossy().contains("..") {
        return Ok(HttpResponse::error(StatusCode::FORBIDDEN, None));
    }
    
    // Check if path exists
    if !file_path.exists() {
        return Ok(create_error_response(StatusCode::NOT_FOUND, server_config));
    }
    
    // Handle directory requests
    if file_path.is_dir() {
        // Try to serve index file if specified
        if let Some(index_file) = &route.index {
            let index_path = file_path.join(index_file);
            if index_path.exists() && index_path.is_file() {
                return serve_file(&index_path);
            }
        }
        
        // Try common default files if no index specified
        let default_files = ["index.html", "index.htm", "default.html"];
        for default_file in &default_files {
            let default_path = file_path.join(default_file);
            if default_path.exists() && default_path.is_file() {
                return serve_file(&default_path);
            }
        }
        
        // Check if directory listing is enabled
        if route.directory_listing.unwrap_or(false) {
            return serve_directory_listing(&file_path, &request.path);
        } else {
            return Ok(create_error_response(StatusCode::FORBIDDEN, server_config));
        }
    }
    
    // Serve file
    serve_file(&file_path)
}

/// Handle file upload requests with multipart parsing
pub fn handle_upload_request(request: &HttpRequest, route: &RouteConfig) -> Result<HttpResponse> {
    let default_upload_path = "uploads".to_string();
    let upload_path = route.upload_path.as_ref().unwrap_or(&default_upload_path);
    
    // Create upload directory if it doesn't exist
    fs::create_dir_all(upload_path)
        .map_err(|e| ServerError::Io(format!("Failed to create upload directory: {}", e)))?;
    
    if request.is_multipart() {
        handle_multipart_upload(request, upload_path)
    } else {
        // Handle simple form data upload
        handle_simple_upload(request, upload_path)
    }
}

/// Handle multipart form data upload
fn handle_multipart_upload(request: &HttpRequest, upload_path: &str) -> Result<HttpResponse> {
    let content_type = request.headers.get("content-type")
        .ok_or_else(|| ServerError::BadRequest("Missing content-type header".to_string()))?;
    
    // Extract boundary from content-type
    let boundary = extract_boundary(content_type)
        .ok_or_else(|| ServerError::BadRequest("Missing boundary in multipart data".to_string()))?;
    
    // Parse multipart data
    let parts = parse_multipart_data(&request.body, &boundary)?;
    
    let mut uploaded_files = Vec::new();
    
    for part in parts {
        if let Some(filename) = part.filename {
            // Generate unique filename with timestamp
            let timestamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs();
            let unique_filename = format!("upload_{}_{}", timestamp, filename);
            let file_path = Path::new(upload_path).join(&unique_filename);
            
            // Write file content (without headers)
            fs::write(&file_path, &part.content)
                .map_err(|e| ServerError::Io(format!("Failed to write file: {}", e)))?;
            
            uploaded_files.push((unique_filename, part.content.len()));
        }
    }
    
    if uploaded_files.is_empty() {
        return Ok(HttpResponse::text(StatusCode::BAD_REQUEST, "No files uploaded"));
    }
    
    // Create success response
    let mut response_text = String::from("Upload successful!\n");
    for (filename, size) in uploaded_files {
        response_text.push_str(&format!("File saved as: {} (Size: {} bytes)\n", filename, size));
    }
    
    Ok(HttpResponse::text(StatusCode::OK, response_text))
}

/// Handle simple form data upload (fallback)
fn handle_simple_upload(request: &HttpRequest, upload_path: &str) -> Result<HttpResponse> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let filename = format!("upload_{}.txt", timestamp);
    let file_path = Path::new(upload_path).join(&filename);
    
    // Write raw body content
    fs::write(&file_path, &request.body)
        .map_err(|e| ServerError::Io(format!("Failed to write file: {}", e)))?;
    
    let response_text = format!(
        "Upload successful! File saved as: {} (Size: {} bytes)",
        filename,
        request.body.len()
    );
    
    Ok(HttpResponse::text(StatusCode::OK, response_text))
}

/// Handle uploads directory listing and file downloads
pub fn handle_uploads_request(request: &HttpRequest, route: &RouteConfig) -> Result<HttpResponse> {
    let default_upload_path = "uploads".to_string();
    let upload_path = route.upload_path.as_ref().unwrap_or(&default_upload_path);
    
    if request.path == "/uploads" || request.path == "/uploads/" {
        // Check if directory listing is enabled for this route
        if route.directory_listing.unwrap_or(false) {
            // Show directory listing
            serve_directory_listing(Path::new(upload_path), "/uploads")
        } else {
            // Directory listing disabled - return 403 Forbidden
            Ok(HttpResponse::error(StatusCode::FORBIDDEN, None))
        }
    } else {
        // Handle file download or deletion
        let file_path = request.path.strip_prefix("/uploads/")
            .ok_or_else(|| ServerError::BadRequest("Invalid uploads path".to_string()))?;
        
        let full_path = Path::new(upload_path).join(file_path);
        
        // Security check
        if file_path.contains("..") || !full_path.starts_with(upload_path) {
            return Ok(HttpResponse::error(StatusCode::FORBIDDEN, None));
        }
        
        match request.method {
            crate::http::request::HttpMethod::Get => {
                if full_path.exists() && full_path.is_file() {
                    serve_file(&full_path)
                } else {
                    Ok(HttpResponse::error(StatusCode::NOT_FOUND, None))
                }
            }
            crate::http::request::HttpMethod::Delete => {
                if full_path.exists() && full_path.is_file() {
                    fs::remove_file(&full_path)
                        .map_err(|e| ServerError::Io(format!("Failed to delete file: {}", e)))?;
                    Ok(HttpResponse::text(StatusCode::OK, format!("File {} deleted successfully", file_path)))
                } else {
                    Ok(HttpResponse::error(StatusCode::NOT_FOUND, None))
                }
            }
            _ => Ok(HttpResponse::error(StatusCode::METHOD_NOT_ALLOWED, None))
        }
    }
}

/// Multipart form data part
#[derive(Debug)]
struct MultipartPart {
    filename: Option<String>,
    content_type: Option<String>,
    content: Vec<u8>,
}

/// Extract boundary from Content-Type header
fn extract_boundary(content_type: &str) -> Option<String> {
    for part in content_type.split(';') {
        let part = part.trim();
        if part.starts_with("boundary=") {
            return Some(part[9..].trim_matches('"').to_string());
        }
    }
    None
}

/// Parse multipart form data
fn parse_multipart_data(body: &[u8], boundary: &str) -> Result<Vec<MultipartPart>> {
    let boundary_bytes = format!("--{}", boundary).into_bytes();
    let end_boundary_bytes = format!("--{}--", boundary).into_bytes();
    
    let mut parts = Vec::new();
    let mut pos = 0;
    
    // Skip initial boundary
    if let Some(first_boundary) = find_bytes(body, &boundary_bytes, pos) {
        pos = first_boundary + boundary_bytes.len();
        // Skip CRLF after boundary
        if body.get(pos) == Some(&b'\r') { pos += 1; }
        if body.get(pos) == Some(&b'\n') { pos += 1; }
    } else {
        return Err(ServerError::BadRequest("Invalid multipart data: no initial boundary".to_string()));
    }
    
    while pos < body.len() {
        // Find next boundary
        let next_boundary = find_bytes(body, &boundary_bytes, pos);
        let end_boundary = find_bytes(body, &end_boundary_bytes, pos);
        
        let part_end = match (next_boundary, end_boundary) {
            (Some(next), Some(end)) => std::cmp::min(next, end),
            (Some(next), None) => next,
            (None, Some(end)) => end,
            (None, None) => break,
        };
        
        // Parse this part
        if let Ok(part) = parse_multipart_part(&body[pos..part_end]) {
            parts.push(part);
        }
        
        // Move to next part
        pos = part_end + boundary_bytes.len();
        // Skip CRLF after boundary
        if body.get(pos) == Some(&b'\r') { pos += 1; }
        if body.get(pos) == Some(&b'\n') { pos += 1; }
        
        // Check if this was the end boundary
        if end_boundary.is_some() && part_end == end_boundary.unwrap() {
            break;
        }
    }
    
    Ok(parts)
}

/// Parse a single multipart part
fn parse_multipart_part(data: &[u8]) -> Result<MultipartPart> {
    // Find empty line separating headers from content
    let header_end = find_bytes(data, b"\r\n\r\n", 0)
        .or_else(|| find_bytes(data, b"\n\n", 0))
        .ok_or_else(|| ServerError::BadRequest("Invalid multipart part: no header separator".to_string()))?;
    
    let headers_data = &data[..header_end];
    let content_start = header_end + if data.get(header_end..header_end + 4) == Some(b"\r\n\r\n") { 4 } else { 2 };
    let content = data[content_start..].to_vec();
    
    // Parse headers
    let headers_str = std::str::from_utf8(headers_data)
        .map_err(|_| ServerError::BadRequest("Invalid UTF-8 in multipart headers".to_string()))?;
    
    let mut filename = None;
    let mut content_type = None;
    
    for line in headers_str.lines() {
        if line.to_lowercase().starts_with("content-disposition:") {
            filename = extract_filename(line);
        } else if line.to_lowercase().starts_with("content-type:") {
            content_type = Some(line.split(':').nth(1).unwrap_or("").trim().to_string());
        }
    }
    
    Ok(MultipartPart {
        filename,
        content_type,
        content,
    })
}

/// Extract filename from Content-Disposition header
fn extract_filename(header: &str) -> Option<String> {
    for part in header.split(';') {
        let part = part.trim();
        if part.starts_with("filename=") {
            let filename = part[9..].trim_matches('"').trim_matches('\'');
            if !filename.is_empty() {
                return Some(filename.to_string());
            }
        }
    }
    None
}

/// Find bytes pattern in data starting from position
fn find_bytes(data: &[u8], pattern: &[u8], start: usize) -> Option<usize> {
    if start >= data.len() || pattern.is_empty() {
        return None;
    }
    
    for i in start..=data.len().saturating_sub(pattern.len()) {
        if data[i..i + pattern.len()] == *pattern {
            return Some(i);
        }
    }
    None
}

/// Serve a file with proper MIME type
fn serve_file(file_path: &Path) -> Result<HttpResponse> {
    let content = fs::read(file_path)
        .map_err(|e| ServerError::Io(format!("Failed to read file: {}", e)))?;
    
    let mut response = HttpResponse::new(StatusCode::OK);
    response.set_body_file(content, &file_path.to_string_lossy())?;
    
    Ok(response)
}

/// Serve directory listing as HTML
fn serve_directory_listing(dir_path: &Path, url_path: &str) -> Result<HttpResponse> {
    let entries = fs::read_dir(dir_path)
        .map_err(|e| ServerError::Io(format!("Failed to read directory: {}", e)))?;
    
    let mut html = format!(
        r#"<!DOCTYPE html>
<html>
<head>
    <title>Directory listing for {}</title>
    <style>
        body {{ font-family: Arial, sans-serif; margin: 40px; }}
        h1 {{ color: #333; }}
        .file-list {{ list-style: none; padding: 0; }}
        .file-item {{ margin: 10px 0; }}
        .file-link {{ text-decoration: none; color: #0066cc; }}
        .file-link:hover {{ text-decoration: underline; }}
        .file-size {{ color: #666; margin-left: 10px; }}
    </style>
</head>
<body>
    <h1>Directory listing for {}</h1>
    <ul class="file-list">
"#,
        url_path, url_path
    );
    
    // Add parent directory link if not root
    if url_path != "/" {
        let parent = if url_path.ends_with('/') {
            &url_path[..url_path.len() - 1]
        } else {
            url_path
        };
        if let Some(last_slash) = parent.rfind('/') {
            let parent_path = &parent[..last_slash + 1];
            html.push_str(&format!(
                r#"        <li class="file-item"><a href="{}" class="file-link">📁 ../</a></li>"#,
                parent_path
            ));
        }
    }
    
    // List directory contents
    for entry in entries {
        let entry = entry.map_err(|e| ServerError::Io(format!("Failed to read directory entry: {}", e)))?;
        let file_name_os = entry.file_name();
        let file_name = file_name_os.to_string_lossy();
        let metadata = entry.metadata().ok();
        
        let (icon, size_info) = if entry.path().is_dir() {
            ("📁", String::new())
        } else {
            let size = metadata.map(|m| m.len()).unwrap_or(0);
            ("📄", format!(" <span class=\"file-size\">({} bytes)</span>", size))
        };
        
        let file_url = if url_path.ends_with('/') {
            format!("{}{}", url_path, file_name)
        } else {
            format!("{}/{}", url_path, file_name)
        };
        
        html.push_str(&format!(
            r#"        <li class="file-item"><a href="{}" class="file-link">{} {}</a>{}</li>"#,
            file_url, icon, file_name, size_info
        ));
    }
    
    html.push_str(
        r#"    </ul>
</body>
</html>"#
    );
    
    Ok(HttpResponse::html(StatusCode::OK, html))
}

/// Create error response with server config
fn create_error_response(status: StatusCode, server_config: &crate::config::ServerConfig) -> HttpResponse {
    let error_page_content = server_config.get_error_page(status.code)
        .and_then(|path| std::fs::read_to_string(path).ok());
    
    HttpResponse::error(status, error_page_content)
}