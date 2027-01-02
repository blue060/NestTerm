"""Temporary SSH/SFTP credentials, random profile ID and a loopback-only server."""
import os
import socket
import subprocess
import tempfile
import threading
import uuid
import paramiko
from webdav_fixture import endpoint

class TestServer(paramiko.ServerInterface):
    def get_allowed_auths(self, username):
        return "password,publickey,keyboard-interactive"

    def check_auth_interactive(self,user,submethods):
        self.step=1
        return paramiko.InteractiveQuery("test","isolated",("first",False))
    def check_auth_interactive_response(self,responses):
        if responses!=["fixture-%d"%self.step]: return paramiko.AUTH_FAILED
        self.step+=1
        return paramiko.AUTH_SUCCESSFUL if self.step==3 else paramiko.InteractiveQuery("test","isolated",("second",False))

    def check_auth_password(self, username, password):
        return paramiko.AUTH_SUCCESSFUL if password == "test-only-389" else paramiko.AUTH_FAILED

    def check_auth_publickey(self, username, key):
        return paramiko.AUTH_SUCCESSFUL if key == client_key or key == generated else paramiko.AUTH_FAILED

    def check_channel_request(self, kind, chanid):
        return paramiko.OPEN_SUCCEEDED

    def check_channel_shell_request(self, channel):
        channel.sendall(b"ok")
        return True

class Empty(paramiko.SFTPServerInterface):
    def list_folder(self, path):
        return []

def handle(client):
    with paramiko.Transport(client) as transport:
        transport.add_server_key(server_key)
        transport.set_subsystem_handler("sftp", paramiko.SFTPServer, Empty)
        transport.start_server(server=TestServer())
        channel = transport.accept(10)
        transport.join(20)

def serve():
    while not stop.is_set():
        try:
            client, _ = listener.accept()
        except socket.timeout:
            continue
        threading.Thread(target=handle, args=(client,), daemon=True).start()

with tempfile.TemporaryDirectory() as tmp, socket.socket() as listener:
    server_key = paramiko.RSAKey.generate(2048)
    path = os.path.join(tmp, "test-key")
    subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "test-only-389", "-f", path], check=True)
    client_key = paramiko.Ed25519Key.from_private_key_file(path, password="test-only-389")
    def test_command(name):
        if "TN_SIGNED_TEST" in os.environ:
            return [os.environ["TN_SIGNED_TEST"],name,"--ignored"]
        return ["cargo","test","--offline","--manifest-path","src-tauri/Cargo.toml",name,"--","--ignored"]
    subprocess.run(test_command("generate_fixture"),check=True,timeout=120,env=dict(os.environ,TN_FIXTURE_DIR=tmp))
    generated_path = os.path.join(tmp, "tn-fixture.key")
    generated = paramiko.Ed25519Key.from_private_key_file(generated_path, password="test-only-389")
    listener.bind(("127.0.0.1", 0))
    listener.listen()
    stop = threading.Event()
    listener.settimeout(0.2)
    thread = threading.Thread(target=serve, daemon=True)
    thread.start()
    with endpoint(tmp) as dav:
        subprocess.run(test_command("isolated_credentials"), check=True, timeout=120,
                   env=dict(os.environ, **dav, TN_AUTH_PORT=str(listener.getsockname()[1]),
                            TN_KEY=path, TN_GENERATED=generated_path, TN_TEST_ID=str(uuid.uuid4())))
    stop.set()
    thread.join()
