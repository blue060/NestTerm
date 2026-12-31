"""In-process loopback fixture. Never runs shell commands or opens user keys."""
import os
import socket
import subprocess
import tempfile
import threading
from pathlib import Path

import paramiko


class Server(paramiko.ServerInterface):
    def check_auth_publickey(self, user, key):
        return paramiko.AUTH_SUCCESSFUL if user == "fixture" and key == identity else paramiko.AUTH_FAILED

    def check_auth_password(self, user, password):
        if (user, password) == ("fixture", "temporary"):
            return paramiko.AUTH_SUCCESSFUL
        return paramiko.AUTH_FAILED

    def check_channel_request(self, kind, chanid):
        return paramiko.OPEN_SUCCEEDED if kind == "session" else paramiko.OPEN_FAILED_ADMINISTRATIVELY_PROHIBITED


class Storage(paramiko.SFTPServerInterface):
    def __init__(self, server):
        super().__init__(server)
        self.sock = server.sock

    def resolve(self, path):
        return Path(root, self.canonicalize(path).lstrip("/"))

    def list_folder(self, path):
        return [paramiko.SFTPAttributes.from_stat(f.stat(), f.name)
                for f in self.resolve(path).iterdir()]

    def stat(self, path):
        try:
            return paramiko.SFTPAttributes.from_stat(self.resolve(path).stat())
        except OSError as exc:
            return paramiko.SFTPServer.convert_errno(exc.errno)

    lstat = stat

    def mkdir(self, path, attr):
        try:
            self.resolve(path).mkdir()
            return paramiko.SFTP_OK
        except OSError as exc:
            return paramiko.SFTPServer.convert_errno(exc.errno)

    def rmdir(self, path):
        self.resolve(path).rmdir()
        return paramiko.SFTP_OK

    def rename(self, path, dest):
        self.resolve(path).rename(self.resolve(dest))
        return paramiko.SFTP_OK

    def chattr(self, path, attr):
        self.resolve(path).chmod(attr.st_mode)
        return paramiko.SFTP_OK

    def remove(self, path):
        self.resolve(path).unlink()
        return paramiko.SFTP_OK

    def open(self, path, flags, attr):
        try:
            fd = os.open(self.resolve(path), flags, 0o600)
        except OSError as exc:
            return paramiko.SFTPServer.convert_errno(exc.errno)
        handle = paramiko.SFTPHandle(flags)
        stream = os.fdopen(fd, "r+b" if flags & os.O_RDWR else "wb" if flags & os.O_WRONLY else "rb")
        handle.readfile = handle.writefile = stream
        handle.stat = lambda: paramiko.SFTPAttributes.from_stat(os.fstat(fd))
        if path == "/fault.bin":
            original = handle.write
            # A pipelined packet may still be delivered after socket shutdown.
            # Allow the replacement connection only, never the failed handle.
            broken = False
            def write(offset, data):
                nonlocal broken
                if broken:
                    return paramiko.SFTP_FAILURE
                if offset >= 300000 and not dropped.is_set():
                    broken = True
                    dropped.set()
                    self.sock.shutdown(socket.SHUT_RDWR)
                    return paramiko.SFTP_FAILURE
                return original(offset, data)
            handle.write = write
        return handle


def serve():
    client, _ = listener.accept()
    transport = paramiko.Transport(client)
    transport.add_server_key(key)
    transport.set_subsystem_handler("sftp", paramiko.SFTPServer, Storage)
    server=Server()
    server.sock=client
    transport.start_server(server=server)
    channel = transport.accept(5)
    transport.join(60)
    transport.close()
    if not dropped.is_set() or not reopened.is_set():
        if dropped.is_set(): reopened.set()
        serve()


with tempfile.TemporaryDirectory() as root, tempfile.TemporaryDirectory() as local, socket.socket() as listener:
    key = paramiko.RSAKey.generate(2048)
    dropped = threading.Event()
    reopened = threading.Event()
    identity = paramiko.RSAKey.generate(2048)
    identity.write_private_key_file(str(Path(local, "temporary-key")))
    listener.bind(("127.0.0.1", 0))
    listener.listen()
    threading.Thread(target=serve, daemon=True).start()
    subprocess.run(["cargo", "test", "--offline", "--manifest-path", "src-tauri/Cargo.toml",
                    "isolated_sftp", "--", "--ignored","--nocapture"],
                   env=dict(os.environ, SFTP_FIXTURE_PORT=str(listener.getsockname()[1]),
                            SFTP_FIXTURE_LOCAL=local), check=True, timeout=90)
    assert dropped.is_set() and reopened.is_set()
