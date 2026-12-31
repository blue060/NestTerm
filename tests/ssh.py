import os, socket, subprocess, threading, paramiko

key = paramiko.RSAKey.generate(2048)
attempts = []
heartbeats = []

class Fixture(paramiko.ServerInterface):
    def check_auth_password(self, user, password):
        attempts.append(user)
        if user == 'fixture' and password == 'temporary':
            return paramiko.AUTH_SUCCESSFUL
        return paramiko.AUTH_FAILED

    def check_global_request(self, kind, msg):
        heartbeats.append(kind)
        return True

    def check_channel_request(self, kind, chanid):
        return paramiko.OPEN_SUCCEEDED

    def check_channel_pty_request(self, channel, *args):
        return True

    def check_channel_shell_request(self, channel):
        return True

def serve():
    while True:
        client, _ = listener.accept()
        transport = paramiko.Transport(client)
        transport.add_server_key(key)
        transport.start_server(server=Fixture())
        channel = transport.accept(5)
        if channel:
            channel.settimeout(5)
            request = channel.recv(1024)
            if request == b"drop":
                client.shutdown(socket.SHUT_RDWR)
                transport.close()
                continue
            if request == b"script\r":
                channel.sendall(b"Me")
                threading.Event().wait(.05)
                channel.sendall(b"nu:")
                assert channel.recv(32)==b"two\r"
                channel.sendall(b"READY2")
                assert channel.recv(32)==b"done\r"
                channel.sendall(b"script-ok")
            elif request == b"stream":
                threading.Event().wait(2.5)
                channel.sendall(b"x" * (2 * 1024 * 1024))
            else:
                channel.sendall(request)
            channel.shutdown_write()
            channel.closed or transport.join(2)
        transport.close()

listener = socket.socket()
listener.bind(('127.0.0.1', 0))
listener.listen()
threading.Thread(target=serve, daemon=True).start()
subprocess.run(['cargo','test','--offline','--manifest-path','src-tauri/Cargo.toml','--','--include-ignored','isolated_shell'],
               env=dict(os.environ, FIXTURE_PORT=str(listener.getsockname()[1])),check=True,timeout=90)
assert attempts == ['fixture'] * 4, attempts
assert 'keepalive@libssh2.org' in heartbeats, heartbeats
