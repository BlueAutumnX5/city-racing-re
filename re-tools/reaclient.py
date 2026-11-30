r"""reaclient.py - REA (Ghidra) decompiler without the Claude app's 2-minute request limit (2026-11-14).

Starts the same server the app's connector uses (npx rea-agents@6.10.1 mcp, same env; 6.8.0 until 2026-11-26), speaks MCP JSON-RPC over stdio,
opens the factory exe copy once (~2 min first analysis), then decompiles every procedure given and writes
<out>/<addr>.c (pseudo code) and, with --asm, <addr>.asm.

usage: reaclient.py <out dir> <proc> [<proc> ...] [--asm]      (proc = 0x0043c660 or a symbol)
"""
import json
import os
import subprocess
import sys
import threading
import time

TARGET = r"C:\Users\USER\AppData\Local\Packages\Claude_pzs8sxrjxfjjc\LocalCache\Local\CityRacing-analysis\game-factory.exe"
# 2026-11-26: the same chain as the app's config (RE Tools\rea_610_config.py): REA 6.10.1, Ghidra 12.2, Oracle GraalVM
# 25, the portable Node 26.13.1 first on PATH
RT = r"D:\Projects Overflow\RE Tools"
NODE = os.path.join(RT, "node-v26.13.1-win-x64")
ENV = dict(os.environ, GHIDRA_INSTALL_DIR=os.path.join(RT, "ghidra_12.2_PUBLIC"),
           JAVA_HOME=os.path.join(RT, "graalvm-jdk-25.0.4+7.1"),
           PATH=NODE + r";C:\Windows\system32;C:\Windows;C:\Windows\System32\Wbem;C:\Windows\System32\WindowsPowerShell\v1.0")


class Client:
    def __init__(self):
        self.p = subprocess.Popen(["cmd.exe", "/d", "/c", os.path.join(NODE, "npx.cmd"), "-y", "rea-agents@6.10.1", "mcp"],
                                  stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=ENV)
        self.n = 0
        self.replies = {}
        self.cv = threading.Condition()
        threading.Thread(target=self._reader, daemon=True).start()

    def _reader(self):
        for line in self.p.stdout:
            try:
                m = json.loads(line)
            except Exception:
                continue
            if "id" in m and ("result" in m or "error" in m):
                with self.cv:
                    self.replies[m["id"]] = m
                    self.cv.notify_all()

    def send(self, method, params=None, notify=False):
        msg = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            msg["params"] = params
        if not notify:
            self.n += 1
            msg["id"] = self.n
        self.p.stdin.write((json.dumps(msg) + "\n").encode())
        self.p.stdin.flush()
        if notify:
            return None
        with self.cv:
            while msg["id"] not in self.replies:
                self.cv.wait(5)
            return self.replies.pop(msg["id"])

    def call(self, tool, **args):
        r = self.send("tools/call", {"name": tool, "arguments": args})
        if "error" in r:
            return "ERROR " + json.dumps(r["error"])
        parts = r["result"].get("content", [])
        return "\n".join(p.get("text", "") for p in parts)


def main():
    out = sys.argv[1]
    procs = [a for a in sys.argv[2:] if not a.startswith("--")]
    os.makedirs(out, exist_ok=True)
    c = Client()
    print(c.send("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                                "clientInfo": {"name": "reaclient", "version": "1"}}).get("result", {}).get("serverInfo"))
    c.send("notifications/initialized", notify=True)
    t = time.time()
    print("open:", c.call("open_binary", path=TARGET)[:200], f"({time.time() - t:.0f} s)", flush=True)
    for pr in procs:
        t = time.time()
        txt = c.call("procedure_pseudo_code", procedure=pr)
        open(os.path.join(out, pr + ".c"), "w", encoding="utf-8").write(txt)
        line = f"{pr}: {len(txt)} chars ({time.time() - t:.0f} s)"
        if "--asm" in sys.argv:
            a = c.call("procedure_assembly", procedure=pr)
            open(os.path.join(out, pr + ".asm"), "w", encoding="utf-8").write(a)
        print(line, flush=True)
    c.p.kill()


if __name__ == "__main__":
    main()
