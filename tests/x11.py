"""Test OpenSSH requesting untrusted X11 forwarding without a live desktop."""
import os, threading, socket, tempfile, subprocess, base64, hashlib, pathlib
if os.name == 'nt':
    raise SystemExit(0)
import paramiko
key = paramiko.RSAKey.generate(2048)
pin = 'SHA256:' + base64.b64encode(hashlib.sha256(key.asbytes()).digest()).decode().rstrip('=')
requested = threading.Event()
class Server(paramiko.ServerInterface):
    def check_auth_none(self, username):
        return paramiko.AUTH_SUCCESSFUL if username == 'fixture' else paramiko.AUTH_FAILED
    def check_channel_request(self, kind, chanid):
        return paramiko.OPEN_SUCCEEDED
    def check_channel_x11_request(self, channel, single, proto, cookie, screen):
        if proto in (b'MIT-MAGIC-COOKIE-1', 'MIT-MAGIC-COOKIE-1') and len(cookie)==32:
            requested.set()
            return True
        return False
    def check_channel_shell_request(self, ch):
        if requested.is_set():
            ch.sendall(b'display-ok')
        return True
def serve():
    for _ in range(3):
        sock, _ = listener.accept()
        with paramiko.Transport(sock) as t:
            t.add_server_key(key)
            t.start_server(server=Server())
            ch = t.accept(4)
            if ch:
                requested.wait(2)
                threading.Event().wait(.2)
                ch.send_exit_status(0)
                ch.close()
with tempfile.TemporaryDirectory() as tmp, socket.socket() as listener:
    xa=pathlib.Path(tmp,'xauth')
    xa.write_text('#!/bin/sh\necho "localhost:88 MIT-MAGIC-COOKIE-1 0123456789abcdef0123456789abcdef"\n')
    xa.chmod(0o700)
    listener.bind(('127.0.0.1',0))
    listener.listen()
    threading.Thread(target=serve,daemon=True).start()
    env=dict(os.environ,TN_X_PORT=str(listener.getsockname()[1]),TN_X_PIN=pin,TN_FIXTURE_XAUTH=str(xa),DISPLAY='localhost:88',XAUTHORITY=str(pathlib.Path(tmp,'auth')))
    subprocess.run(['cargo','test','--offline','--manifest-path','src-tauri/Cargo.toml','isolated_display','--','--ignored'],env=env,check=True,timeout=60)
    assert requested.is_set()
