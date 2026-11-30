"""find the A* call that ends with a wrong stack in linkpathcheck part A"""
import os
import sys
import time
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import linkpathcheck as L
from unicorn.x86_const import UC_X86_REG_ESP, UC_X86_REG_EIP, UC_X86_REG_EBX


def job(args):
    data_dir, a_name, b_name, kmin, kmax, n, seed, cap = args
    route, way, _ = L.world(data_dir)
    G = {a_name: L.Game(L.SETS[a_name], route, way), b_name: L.Game(L.SETS[b_name], route, way)}
    kinds = G[a_name].mem[::L.REC]
    out = []
    t0 = time.time()
    slow = (0, None)
    for k, (sc, sr, ec, er) in enumerate(L.pairs(kinds, kmin, kmax, n, seed)):
        for nm, g in G.items():
            t = time.time()
            try:
                g.astar(sc, sr, ec, er, kmin, kmax, cap)
            except AssertionError as e:
                mu = g.mu
                out.append((nm, k, (sc, sr, ec, er), hex(mu.reg_read(UC_X86_REG_EIP)), mu.reg_read(UC_X86_REG_EBX)))
                return args[1:8], out, time.time() - t0, slow
            dt = time.time() - t
            if dt > slow[0]:
                slow = (dt, (nm, (sc, sr, ec, er)))
    return args[1:8], out, time.time() - t0, slow


if __name__ == "__main__":
    import multiprocessing as mp
    n_a = 1500
    jobs = [(L.FACTORY_DATA, "factory", "link", kmin, kmax, n_a, 1000 + kmin * 10 + kmax, L.CAP) for kmin, kmax in L.RANGES]
    jobs += [(L.FACTORY_DATA, "keep", "link", kmin, kmax, n_a // 3, 2000 + kmin * 10 + kmax, L.CAP) for kmin, kmax in L.RANGES]
    jobs += [(L.FACTORY_DATA, "factory", "link", 3, 3, n_a // 3, 3000, 0x40)]
    with mp.Pool(len(jobs)) as pool:
        for r in pool.imap_unordered(job, jobs):
            print(r, flush=True)
