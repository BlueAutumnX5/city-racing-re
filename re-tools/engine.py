import re, sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work\re-tools")
data = open(r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\game.exe", "rb").read()
strs = set(m.group().decode("latin-1") for m in re.finditer(rb"[\x20-\x7e]{5,}", data))
def show(label, pat, n=12):
    hits = sorted(s for s in strs if re.search(pat, s))
    print(f"--- {label}: {len(hits)}")
    for s in hits[:n]: print("   ", s[:100])
show("Bullet", r"^bt[A-Z]|Bullet|stepSimulation")
show("D3DX / DirectX", r"D3DX|d3dx|DirectX|d3d9|D3D9|dsound|DirectSound|dinput", 15)
show("compiler / runtime", r"Microsoft|Visual C|MSVC|msvcr|\.pdb|RSDS", 10)
show("C-classes", r"^\.\?AV[A-Z]", 40)
show("copyright / company", r"[Cc]opyright|\(c\)|Studio|Games|Entertainment|Software|Ltd|LLC|GmbH|Inc\.", 20)
show("engine words", r"[Ee]ngine|Render(er)?\b|Scene", 15)
