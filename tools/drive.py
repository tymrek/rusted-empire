import os, pty, sys, time, select, struct, fcntl, termios, subprocess, shutil
def run(cmd, env, cwd, keys, delay=0.002):
    pid, fd = pty.fork()
    if pid == 0:
        os.chdir(cwd); os.execvpe(cmd[0], cmd, env)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
    out = b""
    def drain(t):
        nonlocal out
        end = time.time()+t
        while time.time() < end:
            r,_,_ = select.select([fd],[],[],0.01)
            if r:
                try: d = os.read(fd, 65536)
                except OSError: return False
                if not d: return False
                out += d
        return True
    drain(0.5)
    for k in keys:
        try: os.write(fd, k.encode())
        except OSError: break
        if not drain(delay): break
    drain(0.5)
    try: os.kill(pid, 9)
    except: pass
    try: os.waitpid(pid, 0)
    except: pass
    return out
if __name__ == "__main__":
    seed, nmoves = sys.argv[1], int(sys.argv[2])
    keys = "0\nA" + ("M" + "S")*nmoves + "S"
    res = {}
    for name, cmd in (("c", [os.path.abspath("cref/empire_c")]), ("rs", ["/home/claude/vms-empire-rs/target/release/vms-empire", "-r", seed])):
        d = os.path.abspath("run_"+name); shutil.rmtree(d, ignore_errors=True); os.makedirs(d)
        env = dict(os.environ, EMPSEED=seed, TERM="xterm")
        run(cmd[:1]+(cmd[1:] if name=="rs" else [])+["-g","40x30","-d","0","-S","0","-f","out.sav"], env, d, keys)
        p = os.path.join(d,"out.sav")
        res[name] = open(p,"rb").read() if os.path.exists(p) else None
        print(name, "save", None if res[name] is None else len(res[name]))
    print("IDENTICAL" if res["c"] is not None and res["c"]==res["rs"] else "DIFFERENT")
