"""Run from project root on macOS after npm run build."""
import sys
import functools, http.server, subprocess, threading, tempfile
from pathlib import Path

handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory="dist")
with tempfile.TemporaryDirectory() as tmp, http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
    binary = Path(tmp, "WebKitStress")
    subprocess.run(["swiftc", "tests/"+("sidebar" if "--sidebar" in sys.argv else "webkit")+".swift", "-o", binary], check=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    subprocess.run([binary, "http://127.0.0.1:%d/" % server.server_port + ("#desktop" if "--desktop" in sys.argv else "")], check=True, timeout=70)
    server.shutdown()
