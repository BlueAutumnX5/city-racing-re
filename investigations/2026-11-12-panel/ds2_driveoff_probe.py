"""Probe (2026-11-13): drivesim2 section 7 - after an AI car brakes to a stop, which gear does it drive off in, over time?"""
import json, sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import drivesim2 as d2, racemod, crdrive_table
from drivesim2 import Car, DCar, build, DT

st = json.load(open(r"D:\Projects Overflow\City Racing Work\racemod_state.json"))
base = [n for n in st.get("extras", []) if n in racemod.EXTRAS and n not in d2.GEARBOXES]
for model in ("05", "04", "08", "01"):
    name, kind, gears = crdrive_table.MODELS[int(model)]
    d = DCar(build(base + ["drivetrain", "aigears"]), model)
    d.init_car(d.CAR, "Data/Vehicles/02/Main.obj")
    d.init_car(d.OTHER, f"Data/Vehicles/{model}/Main.obj")
    d.player = False
    d.v = 0.0
    for i in range(int(20 / DT)):                 # drive up
        d.step(2000.0)
    top = int(d.dbg(d.OTHER)[0])
    d.v = 30.0
    for i in range(int(5 / DT)):                  # brake to a stop
        d.step(0.0, 100.0)
        if d.v < 0:
            d.v = 0.0
    stopped = int(d.dbg(d.OTHER)[0])
    d.v = 1.0
    d.wf(d.OTHER + 0x7F80, 0.0)
    tr = []
    for k in range(int(1.5 / DT)):
        d.step(1500.0)
        tr.append(int(d.dbg(d.OTHER)[0]))
    print(f"{model} {name:16s} {kind:6s} top {top}, stopped in {stopped}, drive-off gears every 0.1 s: {tr[::6]}")
