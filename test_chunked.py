import socket

# Create the chunked request
request = (
    "POST /cgi-bin/echo.py HTTP/1.1\r\n"
    "Host: localhost\r\n"
    "Transfer-Encoding: chunked\r\n"
    "\r\n"
    "5\r\n"
    "hello\r\n"
    "5\r\n"
    "world\r\n"
    "0\r\n"
    "\r\n"
)

print("Sending chunked request...")
print("Request data:", repr(request))

# Send to server
sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
try:
    sock.connect(('localhost', 8081))
    sock.send(request.encode())

    # Read response
    response = sock.recv(4096).decode()
    print("\nServer response:")
    print(response)
except Exception as e:
    print(f"Error: {e}")
finally:
    sock.close()
