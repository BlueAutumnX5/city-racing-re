"""Probe (2026-11-13): drivesim2 section 7's exact sequence for the AI Thunder - why does it drive off in 2nd?"""
import json, sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import drivesim2 as d2, racemod, crdrive_table
from drivesim2 import Car, DCar, build, DT

st = json.load(open(r"D:\Projects Overflow\City Racing Work\racemod_state.json"))
base = [n for n in st.get("extras", []) if n in racemod.EXTRAS and n not in d2.GEARBOXES]
model = sys.argv[1] if len(sys.argv) > 1 else "05"
name, kind, gears = crdrive_table.MODELS[int(model)]
s = Car(build(d2.stock_names(base)), model)
d = DCar(build(base + ["drivetrain", "aigears"]), model)
d.init_car(d.CAR, "Data/Vehicles/02/Main.obj")
d.init_car(d.OTHER, f"Data/Vehicles/{model}/Main.obj")
for c in (s, d):
    c.player = False
    c.v = 0.0
for i in range(int(40 / DT)):
    fs, fd = s.step(2000.0), d.step(2000.0)
for c in (s, d):
    c.v = 30.0
for i in range(int(5 / DT)):
    s.step(0.0, 100.0), d.step(0.0, 100.0)
    d.v = s.v
    if i % 30 == 0:
        print(f"brake t {i * DT:4.2f} v {d.v:6.1f} dbg {[round(x, 2) for x in d.dbg(d.OTHER)[:8]]} F {d.f32(d.OTHER + 0x7f80):.0f}")
d.v = 1.0
d.wf(d.OTHER + 0x7F80, 0.0)
for k in range(90):
    d.step(1500.0)
    if k % 10 == 0:
        print(f"off   t {k * DT:4.2f} v {d.v:6.1f} dbg {[round(x, 2) for x in d.dbg(d.OTHER)[:8]]} F {d.f32(d.OTHER + 0x7f80):.0f}")
