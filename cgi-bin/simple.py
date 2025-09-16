#!/usr/bin/env python3

import os
import sys

print("Content-Type: text/html")
print()

print("<html><body>")
print("<h1>Simple CGI Test</h1>")
print("<p>REQUEST_METHOD:", os.environ.get('REQUEST_METHOD', 'Not set'), "</p>")
print("<p>SCRIPT_NAME:", os.environ.get('SCRIPT_NAME', 'Not set'), "</p>")
print("</body></html>")
