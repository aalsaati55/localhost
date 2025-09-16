#!/usr/bin/env python3
"""
Simple HTTP Server Stress Testing Script
Uses only built-in Python libraries (urllib, threading)
"""

import urllib.request
import urllib.error
import threading
import time
import statistics
import sys

class SimpleStressTester:
    def __init__(self, base_url="http://localhost:8081"):
        self.base_url = base_url
        self.results = []
        self.lock = threading.Lock()
        
    def make_request(self, endpoint):
        """Make a single HTTP request and record timing"""
        start_time = time.time()
        try:
            url = f"{self.base_url}{endpoint}"
            with urllib.request.urlopen(url, timeout=10) as response:
                response.read()  # Read the response body
                end_time = time.time()
                response_time = (end_time - start_time) * 1000  # Convert to milliseconds
                
                return {
                    'status_code': response.getcode(),
                    'response_time': response_time,
                    'success': True,
                    'endpoint': endpoint
                }
        except urllib.error.HTTPError as e:
            end_time = time.time()
            response_time = (end_time - start_time) * 1000
            return {
                'status_code': e.code,
                'response_time': response_time,
                'success': 200 <= e.code < 400,
                'endpoint': endpoint
            }
        except Exception as e:
            end_time = time.time()
            response_time = (end_time - start_time) * 1000
            return {
                'status_code': 0,
                'response_time': response_time,
                'success': False,
                'endpoint': endpoint,
                'error': str(e)
            }
    
    def worker_thread(self, endpoints, duration_seconds, worker_id):
        """Worker thread that makes requests for specified duration"""
        start_time = time.time()
        local_results = []
        
        while time.time() - start_time < duration_seconds:
            for endpoint in endpoints:
                result = self.make_request(endpoint)
                result['worker_id'] = worker_id
                local_results.append(result)
                time.sleep(0.1)  # Small delay between requests
        
        # Add results to shared list
        with self.lock:
            self.results.extend(local_results)
    
    def run_concurrent_test(self, endpoints, concurrent_users, duration_seconds, test_name):
        """Run concurrent requests for specified duration"""
        print(f"\n🔥 {test_name}")
        print("=" * len(test_name))
        
        self.results = []  # Reset results
        
        # Start concurrent workers
        threads = []
        for i in range(concurrent_users):
            thread = threading.Thread(
                target=self.worker_thread, 
                args=(endpoints, duration_seconds, i)
            )
            thread.start()
            threads.append(thread)
        
        # Wait for all threads to complete
        for thread in threads:
            thread.join()
        
        # Analyze results
        self.analyze_results(self.results, test_name)
        return self.results
    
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
            if len(response_times) > 1:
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
            concurrent_users=3, 
            duration_seconds=20, 
            test_name="Light Load (3 users, 20s)"
        )
        
        # Test 2: Medium load
        self.run_concurrent_test(
            endpoints, 
            concurrent_users=8, 
            duration_seconds=30, 
            test_name="Medium Load (8 users, 30s)"
        )
        
        # Test 3: Heavy load
        self.run_concurrent_test(
            endpoints, 
            concurrent_users=15, 
            duration_seconds=20, 
            test_name="Heavy Load (15 users, 20s)"
        )
        
        print("\n✅ Stress testing completed!")
        print("\n📈 Summary:")
        print("   - Monitor server logs for any errors")
        print("   - Check memory usage during tests")
        print("   - Verify server remains responsive")

def main():
    # Check if server is running
    try:
        with urllib.request.urlopen("http://localhost:8081/", timeout=5) as response:
            response.read()
        print("✅ Server is running and responsive")
    except Exception as e:
        print(f"❌ Server is not running or not accessible: {e}")
        print("Please start the server with 'cargo run' before running stress tests")
        sys.exit(1)
    
    tester = SimpleStressTester()
    tester.run_all_tests()

if __name__ == "__main__":
    main()
