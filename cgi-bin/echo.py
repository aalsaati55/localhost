import sys
print("Content-Type: text/plain")
print("")
data = sys.stdin.read()
print("Received:", repr(data))
print("Length:", len(data))

