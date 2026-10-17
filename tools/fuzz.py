import sys, os, random, shutil
from drive import run
def once(seed, nkeys, flags, trace=True):
    rnd = random.Random(seed*7919+1)
    alphabet = "MMMMMMMMSSSSDPZwedcxzaAFPDSTCB0123456789 \nyn"
    ks=[]
    for _ in range(nkeys//2):
        ks.append("MS" if rnd.random()<0.85 else rnd.choice(["wedcxzaA","MFA","MPS","MT","MD","MA","M\n","ZM","DM","MdMd","MxMx"]))
    keys = "0\nA" + "".join(ks) + "S"
    res = {}
    for name in ("c","rs"):
        d = os.path.abspath("fz_"+name); shutil.rmtree(d, ignore_errors=True); os.makedirs(d)
        env = dict(os.environ, EMPSEED=str(seed), TERM="xterm", EMPTRACE="1")
        if name=="c": cmd=[os.path.abspath("cref/empire_c")]
        else: cmd=["/home/claude/vms-empire-rs/target/release/vms-empire","-r",str(seed)]
        run(cmd+flags+["-d","0","-S","0","-f","out.sav"], env, d, keys, delay=0.001)
        p=os.path.join(d,"out.sav"); res[name]=open(p,"rb").read() if os.path.exists(p) else None
        t=os.path.join(d,"trace.txt"); res[name+"t"]=open(t).read() if os.path.exists(t) else ""
    ok = res["c"]==res["rs"]
    tok = res["ct"]==res["rst"]
    return ok, tok, len(res["ct"].splitlines())
if __name__=="__main__":
    n=int(sys.argv[1]); nk=int(sys.argv[2])
    for seed in range(200, 200+n):
        flags = ["-g","40x30"] + (["-t"] if seed%2 else []) + (["-w","50"] if seed%3==0 else [])
        ok,tok,nt = once(seed,nk,flags)
        print(seed, flags, "save", "OK" if ok else "DIFF", "trace", "OK" if tok else "DIFF", nt, flush=True)
