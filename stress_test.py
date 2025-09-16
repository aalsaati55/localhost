#!/usr/bin/env python3
"""
HTTP Server Stress Testing Script
Tests server under various load conditions using Python
"""

import requests
import threading
import time
import statistics
from concurrent.futures import ThreadPoolExecutor, as_completed
import sys

class StressTester:
    def __init__(self, base_url="http://localhost:8081"):
        self.base_url = base_url
        self.results = []
        self.errors = []
        
    def make_request(self, endpoint, method="GET", data=None, files=None):
        """Make a single HTTP request and record timing"""
        start_time = time.time()
        try:
            if method == "GET":
                response = requests.get(f"{self.base_url}{endpoint}", timeout=10)
            elif method == "POST":
                if files:
                    response = requests.post(f"{self.base_url}{endpoint}", files=files, timeout=10)
                else:
                    response = requests.post(f"{self.base_url}{endpoint}", data=data, timeout=10)
            elif method == "DELETE":
                response = requests.delete(f"{self.base_url}{endpoint}", timeout=10)
            
            end_time = time.time()
            response_time = (end_time - start_time) * 1000  # Convert to milliseconds
            
            return {
                'status_code': response.status_code,
                'response_time': response_time,
                'success': 200 <= response.status_code < 400,
                'endpoint': endpoint,
                'method': method
            }
        except Exception as e:
            end_time = time.time()
            response_time = (end_time - start_time) * 1000
            self.errors.append(str(e))
            return {
                'status_code': 0,
                'response_time': response_time,
                'success': False,
                'endpoint': endpoint,
                'method': method,
                'error': str(e)
            }
    
    def run_concurrent_test(self, endpoints, concurrent_users, duration_seconds, test_name):
        """Run concurrent requests for specified duration"""
        print(f"\n🔥 {test_name}")
        print("=" * len(test_name))
        
        results = []
        start_time = time.time()
        
        def worker():
            while time.time() - start_time < duration_seconds:
                for endpoint_info in endpoints:
                    if isinstance(endpoint_info, tuple):
                        endpoint, method = endpoint_info
                        result = self.make_request(endpoint, method)
                    else:
                        result = self.make_request(endpoint_info)
                    results.append(result)
                time.sleep(0.1)  # Small delay between requests
        
        # Start concurrent workers
        threads = []
        for _ in range(concurrent_users):
            thread = threading.Thread(target=worker)
            thread.start()
            threads.append(thread)
        
        # Wait for all threads to complete
        for thread in threads:
            thread.join()
        
        # Analyze results
        self.analyze_results(results, test_name)
        return results
    
    def analyze_results(self, results, test_name):
        """Analyze and display test results"""
        if not results:
            print("❌ No results to analyze")
            return
        
        total_requests = len(results)
        successful_requests = sum(1 for r in results if r['success'])
        failed_requests = total_requests - successful_requests
        
        response_times = [r['response_time'] for r in results if r['success']]
        
        availability = (successful_requests / total_requests) * 100 if total_requests > 0 else 0
        
        print(f"📊 Results for {test_name}:")
        print(f"   Total Requests: {total_requests}")
        print(f"   Successful: {successful_requests}")
        print(f"   Failed: {failed_requests}")
        print(f"   Availability: {availability:.2f}%")
        
        if response_times:
            print(f"   Avg Response Time: {statistics.mean(response_times):.2f}ms")
            print(f"   Min Response Time: {min(response_times):.2f}ms")
            print(f"   Max Response Time: {max(response_times):.2f}ms")
            print(f"   Median Response Time: {statistics.median(response_times):.2f}ms")
        
        # Status code breakdown
        status_codes = {}
        for result in results:
            code = result['status_code']
            status_codes[code] = status_codes.get(code, 0) + 1
        
        print(f"   Status Codes: {status_codes}")
        
        # Check if availability meets requirement
        if availability >= 99.5:
            print("   ✅ Availability requirement met (≥99.5%)")
        else:
            print("   ❌ Availability requirement NOT met (<99.5%)")
    
    def run_all_tests(self):
        """Run comprehensive stress tests"""
        print("🚀 Starting HTTP Server Stress Testing")
        print("======================================")
        
        # Test endpoints
        endpoints = [
            "/",
            "/uploads", 
            "/cgi-bin/test.py"
        ]
        
        # Test 1: Light load
        self.run_concurrent_test(
            endpoints, 
            concurrent_users=5, 
            duration_seconds=30, 
            test_name="Light Load (5 users, 30s)"
        )
        
        # Test 2: Medium load
        self.run_concurrent_test(
            endpoints, 
            concurrent_users=15, 
            duration_seconds=45, 
            test_name="Medium Load (15 users, 45s)"
        )
        
        # Test 3: Heavy load
        self.run_concurrent_test(
            endpoints, 
            concurrent_users=30, 
            duration_seconds=30, 
            test_name="Heavy Load (30 users, 30s)"
        )
        
        # Test 4: Mixed operations
        mixed_endpoints = [
            ("/", "GET"),
            ("/uploads", "GET"),
            ("/cgi-bin/test.py", "GET"),
        ]
        
        self.run_concurrent_test(
            mixed_endpoints,
            concurrent_users=20,
            duration_seconds=60,
            test_name="Mixed Operations (20 users, 60s)"
        )
        
        print("\n✅ Stress testing completed!")
        print("\n📈 Summary:")
        print("   - Monitor server logs for any errors")
        print("   - Check memory usage during tests")
        print("   - Verify server remains responsive")

def main():
    # Check if server is running
    try:
        response = requests.get("http://localhost:8081/", timeout=5)
        print("✅ Server is running and responsive")
    except Exception as e:
        print(f"❌ Server is not running or not accessible: {e}")
        print("Please start the server with 'cargo run' before running stress tests")
        sys.exit(1)
    
    tester = StressTester()
    tester.run_all_tests()

if __name__ == "__main__":
    main()
