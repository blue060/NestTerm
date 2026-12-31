"""Local builds only. No changes to trust policy or default keychain."""
import hashlib, os, pathlib, secrets, shutil, subprocess, sys, tempfile, contextlib
P = pathlib.Path
ROOT = P(__file__).resolve().parents[1]
VAULT = P.home() / "Library/Application Support/TermNestBuild"
SOURCE = ROOT / "src-tauri/macos/keychain.c"
HELPER = VAULT / "TermNestKeychain"
KC = VAULT / "sign.keychain-db"
APPID = "dev.termnest.client"
SEC = "/usr/bin/security"
os.umask(0o077)

def run(*args, **opts):
    return subprocess.check_output([str(a) for a in args], **opts)

def secure(line):
    # Never place unlock passwords in argv, build logs, or environment variables.
    p=subprocess.run([SEC,"-i"],input=(line+"\n").encode(),capture_output=True)
    if p.returncode or b"SecKeychain" in p.stderr or b"SecItem" in p.stderr or b"error" in p.stderr.lower():
        raise RuntimeError("Build keychain command failed: "+line.split()[0])

def digest(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()

def initialize():
    if VAULT.exists():
        raise RuntimeError("Build identity already exists. Refusing to replace it.")
    VAULT.mkdir(mode=0o700,parents=True)
    with tempfile.TemporaryDirectory(prefix="tn-sign-",dir="/private/tmp") as d:
        d=P(d)
        key=d/"key.pem"
        cert=d/"cert.pem"
        temp=d/"sign.keychain-db"
        password=secrets.token_hex(32)
        run("/usr/bin/openssl","req","-x509","-newkey","rsa:3072","-sha256","-nodes",
            "-subj","/CN=TermNest Local Build "+secrets.token_hex(6),"-days","3650",
            "-addext","basicConstraints=critical,CA:FALSE","-addext","keyUsage=critical,digitalSignature",
            "-addext","extendedKeyUsage=critical,codeSigning","-keyout",key,"-out",cert,stderr=subprocess.DEVNULL)
        old=run(SEC,"list-keychains","-d","user")
        secure(f"create-keychain -p {password} {temp}")
        try:
            run(SEC,"import",key,"-k",temp,"-x","-T","/usr/bin/codesign")
            key.unlink()
            run(SEC,"import",cert,"-k",temp)
            secure(f"set-key-partition-list -S apple-tool:,apple: -s -k {password} {temp}")
            run(SEC,"lock-keychain",temp)
            shutil.copyfile(temp,KC)
        finally:
            run(SEC,"delete-keychain",temp)
        if old!=run(SEC,"list-keychains","-d","user"):
            raise RuntimeError("Keychain search list changed; check your environment")
        account="local-"+secrets.token_hex(16)
        secure(f'add-generic-password -s dev.termnest.build.local -a {account} -w {password} -T ""')
        (VAULT/"account").write_text(account)
        shutil.copyfile(cert,VAULT/"cert.pem")

@contextlib.contextmanager
def signing():
    if VAULT.stat().st_mode & 0o077 or VAULT.stat().st_uid != os.getuid():
        raise RuntimeError("Build identity directory must be private")
    thumb=run('/usr/bin/openssl','x509','-in',VAULT/'cert.pem','-noout','-fingerprint','-sha1').decode().split('=')[1].strip().replace(':','')
    with tempfile.TemporaryDirectory(prefix="tn-build-",dir="/private/tmp") as d:
        # Unlock a private, disposable copy, never the login keychain.
        path=P(d)/"sign.keychain-db"
        shutil.copyfile(KC,path)
        pwd=run(SEC,"find-generic-password","-s","dev.termnest.build.local","-a",(VAULT/"account").read_text(),"-w").decode().strip()
        if len(pwd)!=64 or not pwd.isalnum():raise RuntimeError("Invalid build credential")
        secure(f"unlock-keychain -p {pwd} {path}")
        def sign(binary,identifier):
            req=f'identifier "{identifier}" and certificate leaf = H"{thumb}"'
            run('/usr/bin/codesign','--keychain',path,'--options','runtime','--timestamp=none','-fs',thumb,
                '-i',identifier,'-r','=designated => '+req,binary)
            run('/usr/bin/codesign','--verify','--strict','-R='+req,binary)
        try:
            if not HELPER.exists():
                if (VAULT/'checks').exists():raise RuntimeError("Missing preserved helper")
                candidate=P(d)/HELPER.name
                run('clang','-O2','-Wno-deprecated-declarations',f'-DTN_CERT="{thumb}"',SOURCE,'-framework','Security','-framework','CoreFoundation','-o',candidate)
                sign(candidate,APPID+'.keychain')
                shutil.copy2(candidate,HELPER)
                (VAULT/'checks').write_text(digest(SOURCE)+digest(HELPER))
            if (VAULT/'checks').read_text()!=digest(SOURCE)+digest(HELPER):
                raise RuntimeError("Helper source or binary changed; explicit migration required")
            yield sign
        finally:
            run(SEC,"lock-keychain",path)

def probe(sign):
    with tempfile.TemporaryDirectory() as d:
        account=secrets.token_hex(32)
        a,b=[P(d)/x for x in ('a','b')]
        for exe,flag in [(a,"FIRST"),(b,"SECOND")]:
            run('swiftc','-D',flag,ROOT/'tests/signing-mac.swift','-o',exe)
            sign(exe,APPID)
        assert digest(a)!=digest(b)
        tool=P(d)/HELPER.name
        shutil.copy2(HELPER,tool)
        reject=subprocess.run([tool,'get',APPID,account],capture_output=True,input=b'')
        if reject.returncode!=77:raise RuntimeError("Unexpected caller accepted")
        run(a,tool,'set',account,timeout=15)
        try:
            # A fresh installation must also work from a different app directory.
            other=P(d)/"updated"/HELPER.name
            other.parent.mkdir()
            shutil.copy2(tool,other)
            run(b,other,'get',account,timeout=15)
            run(b,other,'set',account,timeout=15)
            run(a,tool,'get',account,timeout=15)
        finally:
            run(a,tool,'delete',account,timeout=15)
        print("PASS independent signed builds, shared test item, update, deletion, foreign caller rejection")

def fixed_env():
    return dict(os.environ,TERMNEST_HELPER_SHA256=digest(HELPER))

def install_reader(contents):
    target=contents/"Helpers"/HELPER.name
    target.parent.mkdir(exist_ok=True)
    shutil.copyfile(HELPER,target)
    target.chmod(0o755)
    if digest(target)!=digest(HELPER):raise RuntimeError("Helper install failed")

def test_auth():
    import json
    with tempfile.TemporaryDirectory() as d:
        contents=P(d)/"Contents"
        exe=contents/"MacOS"/"test_auth"
        exe.parent.mkdir(parents=True)
        output=run("cargo","test","--manifest-path","src-tauri/Cargo.toml","--locked","--no-run","--message-format=json",env=fixed_env())
        artifact=next(a["executable"] for a in map(json.loads,output.splitlines()) if a.get("executable") and a["profile"]["test"])
        shutil.copy2(artifact,exe)
        install_reader(contents)
        with signing() as sign:
            sign(exe,APPID)
        subprocess.run([sys.executable,"tests/auth.py"],check=True,env=dict(os.environ,TN_SIGNED_TEST=str(exe)))

def package():
    import json,platform
    version=json.loads((ROOT/'package.json').read_text())["version"]
    base=ROOT/"src-tauri/target/release/bundle"
    dmg=base/"dmg"/f"NestTerm_{version}_{'aarch64' if platform.machine()=='arm64' else 'x64'}.dmg"
    dmg.parent.mkdir(parents=True,exist_ok=True)
    app=base/"macos/NestTerm.app"
    env=dict(fixed_env(),CI="true",APPLE_SIGNING_IDENTITY="-")
    # Avoid embedding the developer's home directory in public diagnostics.
    env["RUSTFLAGS"]=(env.get("RUSTFLAGS","")+" --remap-path-prefix="+str(P.home())+"=/build").strip()
    env["CFLAGS"]=(env.get("CFLAGS","")+" -ffile-prefix-map="+str(P.home())+"=/build").strip()
    subprocess.run(["npm","run","tauri","build","--","--ci","--bundles","app"],check=True,
       env=env)
    install_reader(app/"Contents")
    with signing() as sign:
        probe(sign)
        sign(app,APPID)
    for path in [app,*app.rglob("*")]:
        if not path.is_symlink():
            path.chmod(0o755 if path.is_dir() or path.stat().st_mode & 0o100 else 0o644)
    run("codesign","--verify","--deep","--strict",app)
    if run("plutil","-extract","CFBundleShortVersionString","raw",app/"Contents/Info.plist").decode().strip()!=version:
        raise RuntimeError("App version mismatch")
    with tempfile.TemporaryDirectory(dir=base) as d:
        image=P(d)/"image.dmg"
        stage=P(d)/"stage"
        stage.mkdir(mode=0o755)
        stage.chmod(0o755)
        run("ditto",app,stage/app.name)
        (stage/"Applications").symlink_to("/Applications")
        run("hdiutil","create","-volname","NestTerm","-srcfolder",stage,"-format","UDZO","-fs","HFS+",image)
        run("hdiutil","verify",image)
        image.chmod(0o644)
        image.replace(dmg)
    print(dmg,digest(dmg))

if __name__=="__main__":
    os.chdir(ROOT)
    action=sys.argv[1] if len(sys.argv)>1 else "package"
    if action=="init":
        initialize()
    elif action=="probe":
        with signing() as sign:probe(sign)
    elif action=="test":test_auth()
    elif action=="package":
        package()
    else:raise SystemExit("init | probe | test | package")
