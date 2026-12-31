"""Isolated FTP and path-style S3 fixture. Requires pyftpdlib."""
import logging; logging.disable(logging.INFO)
import http.server, os, subprocess, tempfile, threading
from urllib.parse import urlsplit, parse_qs, unquote, quote
from pyftpdlib.authorizers import DummyAuthorizer
from pyftpdlib.handlers import FTPHandler
from pyftpdlib.servers import FTPServer

restarts = []
tls = "--tls" in __import__("sys").argv
if tls:
    from pyftpdlib.handlers import TLS_FTPHandler  # requires pyOpenSSL
class ResumeFTP(TLS_FTPHandler if tls else FTPHandler):
    def ftp_REST(self, line):
        restarts.append(int(line))
        return super().ftp_REST(line)

objects = {}
parts = {}
range_seen = False
class Bucket(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def serve(self):
        url = urlsplit(self.path)
        args = parse_qs(url.query)
        assert args["X-Amz-Algorithm"] == ["AWS4-HMAC-SHA256"]
        assert len(args["X-Amz-Signature"][0]) == 64
        assert url.path.startswith("/fixture/")
        key = unquote(url.path[len("/fixture/"):])
        data = b""
        global range_seen
        body=self.rfile.read(int(self.headers.get("Content-Length",0)))
        ns='xmlns="http://s3.amazonaws.com/doc/2006-03-01/"'
        headers={}
        status=200
        if self.command=="POST":
            if "uploadId" in args:
                assert len(parts)==3 and body.count(b"<Part>")==3
                objects[key]=b"".join(parts[i] for i in sorted(parts))
                data=f'<CompleteMultipartUploadResult {ns}><ETag>"done"</ETag></CompleteMultipartUploadResult>'.encode()
            else:
                data=f'<InitiateMultipartUploadResult {ns}><UploadId>abc</UploadId></InitiateMultipartUploadResult>'.encode()
        elif self.command=="PUT":
            if "partNumber" in args:
                i=int(args["partNumber"][0])
                assert i not in parts
                parts[i]=body
                headers["ETag"]=f'"part{i}"'
            else:
                objects[key]=body
        elif self.command=="DELETE":
            del objects[key]
        elif key:
            data=objects[key]
            headers["ETag"]='"fixture"'
            if self.headers.get("Range"):
                start=int(self.headers["Range"][6:-1])
                assert start>0 and self.headers.get("If-Match")=='"fixture"'
                headers["Content-Range"]=f"bytes {start}-{len(data)-1}/{len(data)}"
                status=206
                range_seen=True
                data=data[start:]
        else:
            prefix=args.get("prefix",[""])[0]
            xml=f'<ListBucketResult {ns}><EncodingType>url</EncodingType>'
            if "continuation-token" not in args:
                dirs={name[len(prefix):].split("/")[0] for name in objects if name.startswith(prefix) and "/" in name[len(prefix):]}
                for d in dirs:
                    xml+=f'<CommonPrefixes><Prefix>{quote(prefix+d+"/",safe="")}</Prefix></CommonPrefixes>'
                xml+='<IsTruncated>true</IsTruncated><NextContinuationToken>next</NextContinuationToken>'
            else:
                assert args["continuation-token"]==["next"]
                for name,content in objects.items():
                    if name.startswith(prefix) and "/" not in name[len(prefix):] and name!=prefix:
                        xml+=f'<Contents><Key>{quote(name)}</Key><Size>{len(content)}</Size></Contents>'
            data=(xml+'</ListBucketResult>').encode()
        self.send_response(status)
        for name,value in headers.items(): self.send_header(name,value)
        self.send_header("Content-Length",str(len(data)))
        self.end_headers()
        try: self.wfile.write(data)
        except (ConnectionResetError,BrokenPipeError): pass
    do_POST = do_GET = do_PUT = do_DELETE = serve

with tempfile.TemporaryDirectory() as root, http.server.HTTPServer(("127.0.0.1",0),Bucket) as storage:
    if tls:
        import pathlib
        d=pathlib.Path(root)
        def openssl(*args):
            subprocess.run(["openssl",*args],check=True,cwd=root,stderr=subprocess.DEVNULL)
        openssl("req","-new","-x509","-newkey","rsa:2048","-nodes","-days","1","-subj","/CN=TN fixture CA","-keyout","ca.key","-out","ca.pem","-addext","basicConstraints=critical,CA:TRUE")
        openssl("req","-new","-newkey","rsa:2048","-nodes","-subj","/CN=127.0.0.1","-keyout","tls.key","-out","tls.csr")
        (d/"ext").write_text("subjectAltName=IP:127.0.0.1\nextendedKeyUsage=serverAuth\n")
        openssl("x509","-req","-in","tls.csr","-CA","ca.pem","-CAkey","ca.key","-CAcreateserial","-days","1","-out","tls.pem","-extfile","ext")
        ResumeFTP.certfile=str(d/"tls.pem")
        ResumeFTP.keyfile=str(d/"tls.key")
        ResumeFTP.tls_control_required=ResumeFTP.tls_data_required=True
        os.environ["FTPS_TEST_CA"]=str(d/"ca.pem")
        root=str(d/"home")
        os.mkdir(root)
    FTPHandler.authorizer = DummyAuthorizer()
    FTPHandler.authorizer.add_user("fixture","fixturepass",root,perm="elradfmw")
    ftp = FTPServer(("127.0.0.1",0), ResumeFTP)
    done = threading.Event()
    def serve_ftp():
        while not done.is_set():
            ftp.serve_forever(timeout=.05,blocking=False,handle_exit=False)
    worker = threading.Thread(target=serve_ftp,daemon=True)
    worker.start()
    threading.Thread(target=storage.serve_forever,daemon=True).start()
    env = dict(os.environ,FTP_TEST=str(ftp.socket.getsockname()[1]),S3_TEST=f"http://127.0.0.1:{storage.server_port}")
    subprocess.run(["cargo","test","--offline","--manifest-path","src-tauri/Cargo.toml","isolated_storage","--","--ignored"],env=env,check=True,timeout=180)
    assert len([n for n in restarts if n>0])>=2, restarts
    print("FTP REST offsets", restarts, "S3 parts", sorted(parts), "Range", range_seen)
    assert tls or range_seen
    storage.shutdown()
    done.set()
    worker.join()
    ftp.close_all()
