import socket
import time

print("Creating connection to server...")
s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
s.connect(('localhost', 8081))
print("✅ Connected! Now waiting for server timeout...")
print("(Server should timeout this connection after 5 seconds)")

# Wait longer than the 5-second server timeout
time.sleep(7)

print("Closing connection...")
s.close()
print("Done!")