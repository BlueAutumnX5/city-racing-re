"""one-off: give linkpathcheck.py a --part=ABC switch and per-job progress lines in part A (run 4, 2026-11-12)"""
p = r"D:\Projects Overflow\City Racing Work\linkpathcheck.py"
s = open(p, encoding="utf-8", newline="").read()
nl = "\r\n" if "\r\n" in s else "\n"
s = s.replace("\r\n", "\n")

old_doc = "    linkpathcheck.py [--quick]\n"
new_doc = ("    linkpathcheck.py [--quick] [--part=ABC]      (--part=B runs only part B, and so on; the parts are independent,\n"
           "                                                  so the three can run side by side: part A takes ~20-30 min)\n")
assert s.count(old_doc) == 1
s = s.replace(old_doc, new_doc)

old_main = s[s.index("def main():\n"):s.index('    print("B  PLAYER\'s map')]
assert "res_a, res_q = ra.get(), rq.get()" in old_main
new_main = old_main.replace(
    '    quick = "--quick" in sys.argv\n',
    '    quick = "--quick" in sys.argv\n'
    '    parts = "".join(a.split("=", 1)[1].upper() for a in sys.argv if a.startswith("--part=")) or "ABC"\n')
new_main = new_main.replace(
    '    print("A  FACTORY map',
    '    if "A" in parts:\n        part_a(n_a, n_q)\n        print(f"     ({time.time() - t0:.0f} s)")\n'
    '    if "B" in parts:\n        print("B  PLAYER\'s map (RE install World.pak): routes over the saved links, the step rule, '
    'the open-list cap")\n        part_b(quick)\n        print(f"     ({time.time() - t0:.0f} s)")\n'
    '    if "C" in parts:\n        print("C  race generator (racesim) on the PLAYER\'s map")\n'
    '        part_c(150 if quick else 400)\n        print(f"     ({time.time() - t0:.0f} s)")\n'
    '    print(f"\\n{\'ALL GOOD\' if not FAILS else str(len(FAILS)) + \' FAILED\'}" + ("" if parts == "ABC" else f"  (parts {parts} only)"))\n'
    '    return 1 if FAILS else 0\n\n\n'
    'def job_any(t):\n    idx, which, args = t\n    t0 = time.time()\n'
    '    return idx, which, (job_astar if which == "a" else job_nearest)(args), time.time() - t0\n\n\n'
    'def part_a(n_a, n_q):\n    import multiprocessing as mp\n    t0 = time.time()\n'
    '    print("A  FACTORY map', 1)
new_main = new_main.replace(
    "    with mp.Pool(min(len(jobs) + len(qjobs), os.cpu_count() or 4)) as pool:\n"
    "        ra = pool.map_async(job_astar, jobs)\n"
    "        rq = pool.map_async(job_nearest, qjobs)\n"
    "        res_a, res_q = ra.get(), rq.get()\n",
    "    res_a, res_q = [None] * len(jobs), [None] * len(qjobs)\n"
    "    # the slow jobs first (far kinds 1..4 searches), one result line as each job ends\n"
    "    todo = [(i, 'a', j) for i, j in enumerate(jobs)] + [(i, 'q', j) for i, j in enumerate(qjobs)]\n"
    "    todo.sort(key=lambda t: -(t[2][5] * (t[2][4] - t[2][3] + 1) ** 3) if t[1] == 'a' else 0)\n"
    "    with mp.Pool(min(len(todo), os.cpu_count() or 4)) as pool:\n"
    "        for idx, which, res, dt in pool.imap_unordered(job_any, todo, chunksize=1):\n"
    "            (res_a if which == 'a' else res_q)[idx] = res\n"
    "            print(f\"     .. job {which}{idx} {(jobs if which == 'a' else qjobs)[idx][1:]} done in {dt:.0f} s \"\n"
    "                  f\"({time.time() - t0:.0f} s since the start)\", flush=True)\n")
# the old tail of main (parts B, C, the verdict) is now inside the new main's head; cut it from the end
tail_from = s.index('    print("B  PLAYER\'s map')
tail_to = s.index('if __name__ == "__main__":')
# part A's own trailing time line stays; drop the old B / C / verdict block
s = s[:s.index("def main():\n")] + new_main + s[tail_to:].join(["", ""]) if False else \
    s[:s.index("def main():\n")] + new_main.rstrip("\n") + "\n\n\n" + s[tail_to:]
# part_a must not end with main's old lines: remove the duplicated 'import multiprocessing' in main
s = s.replace('    parts = "".join', '    parts = "".join', 1)
open(p, "w", encoding="utf-8", newline="").write(s.replace("\n", nl))
print("patched")
