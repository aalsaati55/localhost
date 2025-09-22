# Rust HTTP/1.1 Server

A high-performance, production-ready HTTP/1.1 server implementation written in Rust from scratch, featuring event-driven architecture, CGI support, and comprehensive file management capabilities.

## 🚀 Features

### Core HTTP Server
- **HTTP/1.1 Protocol Compliance** - Full implementation with proper headers and status codes
- **Single-threaded Event Loop** - Non-blocking I/O using epoll for maximum efficiency
- **Multiple HTTP Methods** - GET, POST, DELETE support
- **Multi-port Configuration** - Support for multiple servers on different ports
- **Session Management** - Cookie-based sessions with configurable expiration
- **Keep-alive Connections** - Efficient connection reuse

### File Operations
- **Static File Serving** - HTML, CSS, JavaScript, images, and other static content
- **File Upload System** - Multipart form data handling with size limits
- **File Download** - Direct file serving with proper MIME types
- **File Deletion** - RESTful DELETE operations
- **Directory Listing** - Configurable directory browsing with HTML interface
- **Default File Serving** - Automatic index.html serving for directories

### CGI Support
- **Python CGI Execution** - Execute Python scripts with proper environment variables
- **Environment Variables** - Full CGI specification compliance (REQUEST_METHOD, PATH_INFO, etc.)
- **POST Data Handling** - Pass form data to CGI scripts via stdin
- **Process Management** - Safe forking and process cleanup

### Error Handling
- **Custom Error Pages** - Beautiful HTML error pages for all HTTP status codes
- **Comprehensive Status Codes** - 200, 400, 403, 404, 405, 413, 500 support
- **Graceful Degradation** - Server never crashes, handles all error conditions
- **Timeout Management** - Proper handling of long-running requests

### Configuration
- **TOML Configuration** - Human-readable configuration files
- **Route Definitions** - Flexible routing with method restrictions
- **HTTP Redirections** - 301/302 redirect support
- **Directory Listing Toggle** - Enable/disable directory browsing per route
- **Body Size Limits** - Configurable upload size restrictions

## 📁 Project Structure

```
localhost/
├── src/
│   ├── main.rs              # Application entry point
│   ├── lib.rs               # Core server implementation
│   ├── config.rs            # Configuration parsing
│   ├── session.rs           # Session management
│   ├── conn.rs              # Connection management
│   ├── net.rs               # Network utilities
│   ├── epoll.rs             # Event loop implementation
│   ├── errors.rs            # Error handling
│   ├── http/
│   │   ├── mod.rs           # HTTP module
│   │   ├── request.rs       # HTTP request parsing
│   │   ├── response.rs      # HTTP response generation
│   │   ├── headers.rs       # Header management
│   │   └── status.rs        # Status code definitions
│   └── handlers/
│       ├── mod.rs           # Handler module
│       ├── static_.rs       # Static file handler
│       └── cgi.rs           # CGI execution handler
├── config/
│   └── server.toml          # Server configuration
├── www/                     # Static web content
│   ├── index.html           # Main page
│   └── test.html            # Test pages
├── cgi-bin/                 # CGI scripts
│   ├── test.py              # Python CGI example
│   └── broken.py            # Error testing script
├── errors/                  # Custom error pages
│   ├── 400.html             # Bad Request
│   ├── 403.html             # Forbidden
│   ├── 404.html             # Not Found
│   ├── 405.html             # Method Not Allowed
│   ├── 413.html             # Request Entity Too Large
│   └── 500.html             # Internal Server Error
├── uploads/                 # File upload directory
├── target/                  # Rust build artifacts
├── Cargo.toml               # Rust dependencies
├── Cargo.lock               # Dependency lock file
├── simple_stress_test.py    # Performance testing script
└── README.md                # This file
```

## 🛠️ Installation & Setup

### Prerequisites
- Rust 1.70+ (https://rustup.rs/)
- Python 3.x (for CGI scripts)
- Git (for cloning)

### Build Instructions

1. **Clone the repository:**
   ```bash
   git clone <repository-url>
   cd localhost
   ```

2. **Build the project:**
   ```bash
   cargo build --release
   ```

3. **Run the server:**
   ```bash
   cargo run
   ```

4. **Access the server:**
   - Main server: http://localhost:8081/
   - Secondary server: http://localhost:8082/

## ⚙️ Configuration

The server is configured via `config/server.toml`:

```toml
[[servers]]
host = "127.0.0.1"
port = 8081
server_name = "localhost"
client_max_body_size = 2097152  # 2MB

[servers.error_pages]
400 = "errors/400.html"
403 = "errors/403.html"
404 = "errors/404.html"
405 = "errors/405.html"
413 = "errors/413.html"
500 = "errors/500.html"

[[servers.routes]]
path = "/"
methods = ["GET", "POST"]
root = "www"
index = "index.html"
directory_listing = true

[[servers.routes]]
path = "/upload"
methods = ["POST"]
upload_path = "uploads"

[[servers.routes]]
path = "/uploads"
methods = ["GET", "DELETE"]
upload_path = "uploads"
directory_listing = true

[[servers.routes]]
path = "/cgi-bin"
methods = ["GET", "POST"]
root = "cgi-bin"
cgi_extension = "py"
cgi_path = "/usr/bin/python3"

[[servers.routes]]
path = "/redirect-test"
methods = ["GET"]
redirect = "/"
```

### Configuration Options

- **host/port**: Server binding address and port
- **server_name**: Virtual host name
- **client_max_body_size**: Maximum request body size in bytes
- **error_pages**: Custom error page paths
- **routes**: URL routing configuration
  - **path**: URL path pattern
  - **methods**: Allowed HTTP methods
  - **root**: Document root directory
  - **index**: Default file for directories
  - **directory_listing**: Enable/disable directory browsing
  - **upload_path**: File upload destination
  - **cgi_extension**: CGI script file extension
  - **cgi_path**: CGI interpreter path
  - **redirect**: HTTP redirect destination

## 🧪 Complete Testing Guide

### 🚀 1. Server Startup Test

**Command:**
```bash
cargo run --release
```

**Expected Output:**
```
🚀 Starting Localhost HTTP Server v0.1.0
📋 Loading configuration from: config/server.toml
✅ Configuration loaded successfully
🌐 Server starting on 127.0.0.1:8081
🌐 Server starting on 127.0.0.1:8082
📡 Listening on 127.0.0.1:8081
📡 Listening on 127.0.0.1:8082
Event loop started, waiting for connections...
```

### 🌐 2. Basic HTTP Tests

**Test 2.1: Homepage (Port 8081)**
```bash
curl -i http://localhost:8081/
```
*Expected: 200 OK with beautiful terminal-themed HTML page*

**Test 2.2: Homepage (Port 8082)**
```bash
curl -i http://localhost:8082/
```
*Expected: 200 OK with same content from different port*

### 📁 3. File Management Tests

**Test 3.1: Create and Upload Test File**
```bash
echo "Hello World Test File" > test_upload.txt
curl -i -X POST -F "file=@test_upload.txt" http://localhost:8081/upload
```
*Expected: 200 OK with "Upload successful! File saved as: upload_XXXXXXXXX.txt"*

**Test 3.2: View Uploads Directory**
```bash
curl -i http://localhost:8081/uploads
```
*Expected: 200 OK with HTML directory listing showing uploaded files*

**Test 3.3: Download File**
```bash
curl -i http://localhost:8081/uploads/upload_XXXXXXXXX.txt
```
*Expected: 200 OK with file content "Hello World Test File"*

**Test 3.4: Delete File**
```bash
curl -i -X DELETE http://localhost:8081/uploads/upload_XXXXXXXXX.txt
```
*Expected: 200 OK with "File deleted successfully" message*

### 🐍 4. CGI Script Tests

**Test 4.1: GET CGI Script**
```bash
curl -i http://localhost:8081/cgi-bin/test.py
```
*Expected: 200 OK with HTML response from Python script*

**Test 4.2: POST CGI Script**
```bash
curl -i -X POST -d "input=hello" http://localhost:8081/cgi-bin/test.py
```
*Expected: 200 OK with processed POST data in response*

### 🚨 5. Error Testing (All Status Codes)

**Test 5.1: 404 Not Found**
```bash
curl -i http://localhost:8081/does-not-exist
```
*Expected: 404 with beautiful terminal-themed error page and ASCII art*

**Test 5.2: 405 Method Not Allowed**
```bash
curl -i -X PUT http://localhost:8081/
```
*Expected: 405 with terminal-themed error page and Allow header*

**Test 5.3: 400 Bad Request**
```bash
curl -i "http://localhost:8081/$(python -c 'print("a" * 10000)')"
```
*Expected: 400 with terminal-themed error page for oversized URL*

**Test 5.4: 413 Request Entity Too Large**
```bash
python -c "with open('large_test.txt', 'w') as f: f.write('A' * 2500000)"
curl -i -X POST --data-binary @large_test.txt http://localhost:8081/upload
```
*Expected: 413 with terminal-themed error page for large request*

**Test 5.5: 403 Forbidden**
*First, edit config/server.toml and change directory_listing = false for /uploads route, then restart server*
```bash
curl -i http://localhost:8081/uploads/
```
*Expected: 403 with terminal-themed error page for forbidden directory access*

**Test 5.6: 500 Internal Server Error**
```bash
echo "print('Hello World'" > cgi-bin/broken.py  # Syntax error
curl -i http://localhost:8081/cgi-bin/broken.py
```
*Expected: 500 with terminal-themed error page for CGI execution failure*

### 🔄 6. Redirect Test

**Test 6.1: HTTP Redirect**
```bash
curl -i http://localhost:8081/redirect-test
```
*Expected: 302 Found with Location header pointing to /*

### 🌐 7. Virtual Host Testing

**Test 7.1: Default Host Header**
```bash
curl -i -H "Host: localhost:8081" http://localhost:8081/
```
*Expected: 200 OK with proper routing*

**Test 7.2: Different Host Header**
```bash
curl -i -H "Host: example.com" http://localhost:8081/
```
*Expected: 200 OK (server handles different host headers gracefully)*

**Test 7.3: Missing Host Header**
```bash
curl -i -H "Host:" http://localhost:8081/
```
*Expected: Server handles gracefully (may return 400 or default behavior)*

**Test 7.4: Port-based Routing**
```bash
curl -i -H "Host: localhost:8081" http://localhost:8081/
curl -i -H "Host: localhost:8082" http://localhost:8082/
```
*Expected: Both work with proper port-based virtual hosting*

### 📦 8. Chunked Transfer Encoding Test

**Test 8.1: Chunked Upload**
```bash
python test_chunked.py
```
*Expected: 200 OK with successful chunked data processing*

**Create test_chunked.py if not exists:**
```python
import socket

request = (
    "POST /upload HTTP/1.1\r\n"
    "Host: localhost:8081\r\n"
    "Transfer-Encoding: chunked\r\n"
    "\r\n"
    "5\r\n"
    "hello\r\n"
    "5\r\n"
    "world\r\n"
    "0\r\n"
    "\r\n"
)

sock = socket.socket()
sock.connect(('localhost', 8081))
sock.send(request.encode())
response = sock.recv(4096).decode()
print(response)
sock.close()
```

### 🔄 9. Duplicate Port Handling Test

**Test 9.1: Add Duplicate Port to Config**
*Add duplicate port entry to config/server.toml:*
```toml
[[servers]]
host = "127.0.0.1"
port = 8081  # Duplicate port
server_name = "duplicate"
```

**Test 9.2: Restart Server**
```bash
cargo run --release
```
*Expected: Server starts gracefully, skips duplicate port with warning message*

### 🧪 10. Stress Testing with siege

run siege -b http://172.20.176.1:8081/ in wsl and wait then ctrl + c to see the results

*Expected: All requests complete successfully without server crashes with 100% availability, no memory leaks, stable performance*

### ✅ Success Criteria

**🎯 ALL TESTS PASS IF:**
- ✅ Server starts without errors on both ports
- ✅ All HTTP status codes return correctly (200, 400, 403, 404, 405, 413, 500)
- ✅ File upload/download/delete operations work perfectly
- ✅ CGI scripts execute with proper environment variables
- ✅ All error pages display beautiful terminal theme with ASCII art
- ✅ Virtual hosting works with different host headers
- ✅ Chunked transfer encoding processes correctly
- ✅ Duplicate port configuration handled gracefully
- ✅ No crashes or memory leaks under concurrent load
- ✅ Redirects work with proper HTTP status codes
- ✅ Session management with cookies functions correctly

### Browser Testing

**Open in web browser for visual verification:**
- http://localhost:8081/ - Main terminal-themed interface
- http://localhost:8081/uploads - File management interface  
- http://localhost:8081/cgi-bin/test.py - Dynamic CGI content
- http://localhost:8082/ - Secondary port verification

**Expected Results:**
- **Availability**: 100% (exceeds 99.5% requirement)
- **Response Times**: <100ms for static files, 2-5s for CGI
- **Stability**: No crashes or memory leaks
- **Concurrency**: Handles 15+ concurrent users
- **Error Handling**: Beautiful terminal-themed error pages for all status codes

## 📊 Performance

### Benchmarks
- **Concurrent Users**: 15+ simultaneous connections
- **Availability**: 100% uptime under stress
- **Memory Usage**: Stable, no memory leaks
- **Response Time**: <100ms for static files, 2-5s for CGI
- **Throughput**: 20+ requests/second

### Architecture Benefits
- **Single-threaded**: No context switching overhead
- **Event-driven**: Non-blocking I/O for maximum efficiency
- **Zero-copy**: Efficient memory management
- **Connection pooling**: Keep-alive connection reuse

## 🔧 API Reference

### HTTP Endpoints

| Method | Endpoint | Description |
|--------|----------|-------------|
| GET | `/` | Serve main page |
| GET | `/path/to/file` | Serve static file |
| GET | `/uploads` | List uploaded files |
| GET | `/uploads/filename` | Download file |
| POST | `/upload` | Upload file |
| DELETE | `/uploads/filename` | Delete file |
| GET | `/cgi-bin/script.py` | Execute CGI script |
| POST | `/cgi-bin/script.py` | Execute CGI with POST data |

### Response Codes

| Code | Description | Custom Page |
|------|-------------|-------------|
| 200 | OK | - |
| 301/302 | Redirect | - |
| 400 | Bad Request | ✅ |
| 403 | Forbidden | ✅ |
| 404 | Not Found | ✅ |
| 405 | Method Not Allowed | ✅ |
| 413 | Request Entity Too Large | ✅ |
| 500 | Internal Server Error | ✅ |

## 🛡️ Security Features

- **Path Traversal Prevention**: Blocks `../` attacks
- **File Size Limits**: Configurable upload size restrictions
- **Method Restrictions**: Per-route HTTP method validation
- **Session Security**: HttpOnly cookies with expiration
- **Error Information**: Minimal error disclosure
- **CGI Sandboxing**: Safe process execution

### System Requirements
- Linux/Windows/macOS
- 512MB RAM minimum
- 100MB disk space
- Network connectivity

## ❓ Frequently Asked Questions (FAQ)

**Q: How do I change the server port?**
A: Edit `config/server.toml` and change the port number:
```toml
[[servers]]
host = "127.0.0.1"
port = 9000  # Change to your desired port
```

**Q: How do I add a new route?**
A: Add a new route section in `config/server.toml`:
```toml
[[servers.routes]]
path = "/api"
methods = ["GET", "POST"]
root = "api"
```

**Q: How do I run CGI scripts?**
A: Place Python scripts in `cgi-bin/` directory and access them via `/cgi-bin/script.py`. Make sure scripts are executable:
```bash
chmod +x cgi-bin/script.py
```

**Q: How do I upload files?**
A: Use a POST request to `/upload` with multipart form data:
```bash
curl -X POST -F "file=@myfile.txt" http://localhost:8081/upload
```

**Q: How do I customize error pages?**
A: Place your HTML files in `errors/` directory and reference them in config:
```toml
[servers.error_pages]
404 = "errors/my-404.html"
```

**Q: How do I enable/disable directory listing?**
A: Set `directory_listing = true` or `false` in your route configuration:
```toml
[[servers.routes]]
path = "/uploads"
directory_listing = false  # Disable directory browsing
```

**Built with ❤️ in Rust** 🦀
