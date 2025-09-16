#!/bin/bash

# HTTP Server Stress Testing Script
# Tests server under various load conditions

echo "🚀 Starting HTTP Server Stress Testing"
echo "======================================"

# Check if siege is installed
if ! command -v siege &> /dev/null; then
    echo "❌ Siege is not installed. Please install it first:"
    echo "   - Windows: Download from https://github.com/JoeDog/siege"
    echo "   - Linux: sudo apt-get install siege"
    echo "   - macOS: brew install siege"
    exit 1
fi

# Server endpoints to test
BASE_URL="http://localhost:8081"
ENDPOINTS=(
    "$BASE_URL/"
    "$BASE_URL/uploads"
    "$BASE_URL/cgi-bin/test.py"
)

echo "📊 Testing server endpoints: ${ENDPOINTS[@]}"
echo ""

# Test 1: Light load - 10 concurrent users for 30 seconds
echo "🔥 Test 1: Light Load (10 concurrent users, 30 seconds)"
echo "------------------------------------------------------"
siege -c 10 -t 30s --no-parser "${ENDPOINTS[@]}"
echo ""

# Test 2: Medium load - 50 concurrent users for 60 seconds  
echo "🔥 Test 2: Medium Load (50 concurrent users, 60 seconds)"
echo "--------------------------------------------------------"
siege -c 50 -t 60s --no-parser "${ENDPOINTS[@]}"
echo ""

# Test 3: Heavy load - 100 concurrent users for 30 seconds
echo "🔥 Test 3: Heavy Load (100 concurrent users, 30 seconds)"
echo "--------------------------------------------------------"
siege -c 100 -t 30s --no-parser "${ENDPOINTS[@]}"
echo ""

# Test 4: File upload stress test
echo "🔥 Test 4: File Upload Stress Test (20 concurrent uploads)"
echo "----------------------------------------------------------"
# Create test file
echo "Stress test file content $(date)" > stress_test_file.txt

# Run upload stress test
siege -c 20 -r 5 --no-parser -H "Content-Type: multipart/form-data" \
    --content-type "multipart/form-data" \
    "$BASE_URL/upload POST < stress_test_file.txt"
echo ""

# Test 5: Mixed operations stress test
echo "🔥 Test 5: Mixed Operations (GET, POST, DELETE - 30 users, 45 seconds)"
echo "----------------------------------------------------------------------"
# Create URLs file for mixed operations
cat > urls.txt << EOF
$BASE_URL/
$BASE_URL/uploads
$BASE_URL/cgi-bin/test.py
EOF

siege -c 30 -t 45s -f urls.txt --no-parser
echo ""

# Cleanup
rm -f stress_test_file.txt urls.txt

echo "✅ Stress testing completed!"
echo ""
echo "📈 Key metrics to monitor:"
echo "   - Availability should be > 99.5%"
echo "   - Response time should be reasonable"
echo "   - No failed transactions under normal load"
echo "   - Server should not crash or hang"
