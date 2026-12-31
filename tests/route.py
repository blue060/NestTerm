"""Only in-memory direct-tcpip destinations inside an isolated loopback fixture."""
import base64, hashlib, os, socket, subprocess, tempfile, threading
import paramiko as ssh

gateway, dest, identity = [ssh.RSAKey.generate(2048) for _ in range(3)]
def pin(key):
    return 'SHA256:' + base64.b64encode(hashlib.sha256(key.asbytes()).digest()).decode().rstrip('=')

class Fixture(ssh.ServerInterface):
    def check_port_forward_request(self, address, port):
        if address != "127.0.0.1": return False
        def send():
            threading.Event().wait(.1)
            with self.tr.open_forwarded_tcpip_channel(("127.0.0.1",30123),(address,42555)) as chan:
                chan.sendall(b"reverse")
                chan.shutdown_write()
                chan.settimeout(3)
                chan.recv(10)
        threading.Thread(target=send,daemon=True).start()
        return 42555
    def check_auth_publickey(self,user,key):
        return ssh.AUTH_SUCCESSFUL if user=='fixture' and key==identity else ssh.AUTH_FAILED
    def check_channel_direct_tcpip_request(self,chanid,origin,destination):
        self.dest=destination
        if destination in [('target.test',22),('echo.test',4321)]:
            return ssh.OPEN_SUCCEEDED
        return ssh.OPEN_FAILED_ADMINISTRATIVELY_PROHIBITED

def handle(client):
    with ssh.Transport(client) as tr:
        server=Fixture();server.tr=tr
        tr.add_server_key(gateway)
        tr.start_server(server=server)
        chan=tr.accept(8)
        if not chan: return
        if server.dest[1]==22:
            with ssh.Transport(chan) as inner:
                inner.add_server_key(dest)
                middle=Fixture()
                inner.start_server(server=middle)
                sub=inner.accept(8)
                if sub:
                    with ssh.Transport(sub) as final:
                        final.add_server_key(dest)
                        final.start_server(server=Fixture())
                        final.join(10)
        else:
            while data:=chan.recv(8192):
                chan.sendall(data)

def serve(listener):
    while True:
        try: client,_=listener.accept()
        except OSError: return
        threading.Thread(target=handle,args=(client,),daemon=True).start()

with tempfile.TemporaryDirectory() as tmp, socket.socket() as listener:
    path=os.path.join(tmp,'key')
    identity.write_private_key_file(path)
    listener.bind(('127.0.0.1',0))
    listener.listen()
    threading.Thread(target=serve,args=(listener,),daemon=True).start()
    subprocess.run(['cargo','test','--manifest-path','src-tauri/Cargo.toml','--offline','isolated_route','--','--ignored','--nocapture'],check=True,timeout=90,env=dict(os.environ,GATE_PORT=str(listener.getsockname()[1]),GATE_KEY=path,GATE_PIN=pin(gateway),DEST_PIN=pin(dest)))
