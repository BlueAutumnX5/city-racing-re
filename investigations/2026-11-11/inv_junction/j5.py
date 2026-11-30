from render import *
W=world("ST")
import time; t=time.time()
render(W,178.1,-326.2,half=30,out="st_4way_178_-326.png")
render(W,212.1,940.1,half=30,out="st_T_212_940.png")
render(W,-80.0,-477.6,half=30,out="st_dirt_-80_-477.png")
print(time.time()-t)
