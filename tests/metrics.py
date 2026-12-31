"""Exercise the real SSH exec channel with a deterministic Linux fixture."""
import os, socket, threading, subprocess
import paramiko

samples = []
class Metrics(paramiko.ServerInterface):
    def check_auth_password(self, username, password):
        return paramiko.AUTH_SUCCESSFUL if (username,password)==('fixture','temporary') else paramiko.AUTH_FAILED
    def check_channel_request(self, kind, chanid):
        return paramiko.OPEN_SUCCEEDED
    def check_channel_exec_request(self, channel, command):
        assert b'/proc/stat' in command and b'df -Pk /' in command
        samples.append(command)
        n=len(samples)
        channel.sendall(f"{n*10} 0 0 {n*30} 0 0 0 0\n1024 400 50 40\n0.42\n{100+n}\n{n*500} {n*10}\n1000 333\n".encode())
        channel.shutdown_write()
        return True

def serve():
    client,_=listener.accept()
    with paramiko.Transport(client) as transport:
        transport.add_server_key(key)
        transport.start_server(server=Metrics())
        while transport.is_active():
            channel=transport.accept(5)
            if channel is None:
                break
            channel.settimeout(4)
            channel.recv(1)

with socket.socket() as listener:
    key=paramiko.RSAKey.generate(2048)
    listener.bind(('127.0.0.1',0))
    listener.listen()
    threading.Thread(target=serve,daemon=True).start()
    subprocess.run(['cargo','test','--offline','--manifest-path','src-tauri/Cargo.toml','metrics::tests','--','--include-ignored'],env=dict(os.environ,TN_STATS_PORT=str(listener.getsockname()[1])),check=True,timeout=90)
    assert len(samples)==30 and len(set(samples))==1
