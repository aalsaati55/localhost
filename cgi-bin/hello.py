#!/usr/bin/env python3

print("Content-Type: text/plain")
print()
print("Hello from Python CGI!")
print("Current time:", __import__('datetime').datetime.now())
