"""A temporary HTTPS WebDAV endpoint for tests/auth.py. Trust is process local."""
import base64
import datetime
import http.server
import ipaddress
import ssl
import threading
from contextlib import contextmanager
from pathlib import Path

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import rsa
from cryptography.x509.oid import NameOID, ExtendedKeyUsageOID


@contextmanager
def endpoint(directory):
    now = datetime.datetime.now(datetime.timezone.utc)
    ca_key, key = (rsa.generate_private_key(65537, 2048) for _ in range(2))
    ca_name = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "NestTerm temporary test CA")])
    def cert(name, private, is_ca):
        b = (x509.CertificateBuilder().issuer_name(ca_name).subject_name(name)
             .public_key(private.public_key()).serial_number(x509.random_serial_number())
             .not_valid_before(now - datetime.timedelta(minutes=5))
             .not_valid_after(now + datetime.timedelta(days=1))
             .add_extension(x509.BasicConstraints(ca=is_ca, path_length=None), True))
        if not is_ca:
            b = b.add_extension(x509.SubjectAlternativeName([
                x509.IPAddress(ipaddress.ip_address("127.0.0.1"))]), False)
            b = b.add_extension(x509.ExtendedKeyUsage([ExtendedKeyUsageOID.SERVER_AUTH]), False)
        return b.sign(ca_key, hashes.SHA256()).public_bytes(serialization.Encoding.PEM)

    ca = Path(directory, "ca.pem")
    ca.write_bytes(cert(ca_name, ca_key, True))
    pem = Path(directory, "localhost.pem")
    name = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "127.0.0.1")])
    pem.write_bytes(cert(name, key, False) + key.private_bytes(
        serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption()))
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(pem)
    objects = {}

    class Handler(http.server.BaseHTTPRequestHandler):
        def handle_request(self):
            if self.headers.get("Authorization") != "Basic " + base64.b64encode(b"demo:fixture-only").decode():
                return self.send_error(401)
            magic = {"/test/NestTerm.bin.passwords": b"NP01", "/test/NestTerm.bin.keys": b"NK01"}.get(self.path)
            if not magic:
                return self.send_error(400)
            body = b""
            if self.command == "PUT":
                if self.path in objects or self.headers.get("If-None-Match") != "*":
                    return self.send_error(412)
                data = self.rfile.read(int(self.headers["Content-Length"]))
                if not data.startswith(magic) or b"test-only-389" in data:
                    return self.send_error(400)
                objects[self.path] = data
            elif self.path not in objects:
                return self.send_error(404)
            else:
                body = objects[self.path]
            self.send_response(200)
            self.send_header("ETag", '"v1"')
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        do_GET = do_PUT = handle_request

    with http.server.HTTPServer(("127.0.0.1", 0), Handler) as server:
        server.socket = ctx.wrap_socket(server.socket, server_side=True)
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        try:
            yield {"TN_DAV_PORT": str(server.server_port), "TN_DAV_CA": str(ca)}
            assert objects
        finally:
            server.shutdown()
            worker.join()


if __name__ == "__main__":
    import os
    import subprocess
    import tempfile

    with tempfile.TemporaryDirectory() as directory, endpoint(directory) as env:
        subprocess.run(["cargo", "test", "--locked", "--manifest-path", "src-tauri/Cargo.toml",
                        "webdav_https_scopes", "--", "--ignored"], check=True,
                       env={**os.environ, **env}, timeout=120)
