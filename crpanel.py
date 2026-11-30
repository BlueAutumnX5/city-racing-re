r"""crpanel.py - the City Racing RE Project control panel (player request 2026-09-27).

"Can you make a GUI app so I can turn on or turn off every single thing that we make? Like turn on
the Panini, turn on the Fixed Physics Rate with an input of what value, etc. All of them. So I never
open your chat, search for values, and put it on PowerShell every time. Make sure Car Tuner and the
Path editor thing is in there too." + "a default value as ghost text when a box is empty" + "a
tooltip that explains everything, understandable by normal gamers" + "a slider, but keep the text
box too".

Every extra with its settings (slider + text box, the default as grey ghost text when the box is
empty), the race-route (chaos) switch, and the tools, in one window; hover anything for a plain
explanation. Apply runs `racemod.py setup <json>`: ONE rebuild of game.exe from the pristine backup,
the same code path as `Race Chaos.bat` (which still works). Settings are checked first and saved
only after a verified write. Preview = the same build in memory, nothing written. The game must be
CLOSED to apply; the panel watches for it. Launch: `RE Control Panel.exe` (no console; the .bat still works).
"""
import ctypes
import ctypes.wintypes as wt
import datetime
import importlib
import json
import os
import queue
import subprocess
import sys
import threading
import tkinter as tk
from tkinter import messagebox, ttk

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import panini    # noqa: E402  (the saved Panini settings are applied at import)
import racemod   # noqa: E402
import realtime  # noqa: E402  (the Real-Time tab: things done live in the running game)

PYDIR = os.path.join(os.environ.get("LOCALAPPDATA", ""), r"Programs\Python\Python314")
PY = os.path.join(PYDIR, "python.exe")
PYW = os.path.join(PYDIR, "pythonw.exe")
CFG = os.path.join(HERE, "crpanel_apply.json")
LOGFILE = os.path.join(HERE, "crpanel.log")
BACKUPS = os.path.join(HERE, "backups")
NOWIN = 0x08000000                                    # CREATE_NO_WINDOW
GHOST, INK, BAD_BG, OK_BG = "#9a9a9a", "#000000", "#ffe3e3", "#ffffff"
PREFS = os.path.join(HERE, "crpanel_prefs.json")
# ---------------------------------------------------------------- light / dark colours
THEMES = {
    "light": dict(bg=None, fg="#000000", small="#555555", field="#ffffff", ghost="#9a9a9a", ink="#000000",
                  bad_bg="#ffe3e3", tip_bg="#fffbe0", tip_fg="#000000", log_bg="#fbfbfb", log_fg="#000000",
                  canvas="#fbfbfb", good="#1b7a1b", bad="#b00020", warn="#b36b00"),
    "dark": dict(bg="#1f2228", fg="#e6e6e6", small="#a8adb5", field="#2b2f37", ghost="#7d828b", ink="#f2f2f2",
                 bad_bg="#5a2a2e", tip_bg="#2f343d", tip_fg="#eeeeee", log_bg="#17191d", log_fg="#d8d8d8",
                 canvas="#1b1e23", good="#5fd068", bad="#ff6b6b", warn="#ffb347",
                 panel="#272b33", border="#3a3f48", accent="#3d7be0", trough="#3a3f48"),
}
# the light-mode drawing colours on the two chart canvases -> their dark-mode stand-ins
CANVAS_DARK = {"#555555": "#b4b8bf", "#9a9a9a": "#8c9099", "#e3e3e3": "#363b44", "#bdbdbd": "#575d67",
               "#111111": "#f0f0f0", "#8a8a8a": "#9da2aa", "black": "#e6e6e6", "#000000": "#e6e6e6"}
TIP_COLOURS = ["#fffbe0", "#000000"]


def windows_dark():
    """True when Windows apps are set to dark (Settings > Personalization > Colors)."""
    try:
        import winreg
        k = winreg.OpenKey(winreg.HKEY_CURRENT_USER,
                           r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        return winreg.QueryValueEx(k, "AppsUseLightTheme")[0] == 0
    except OSError:
        return False


def load_prefs():
    try:
        with open(PREFS) as f:
            return json.load(f)
    except Exception:
        return {}


def save_prefs(p):
    try:
        with open(PREFS, "w") as f:
            json.dump(p, f, indent=2)
    except OSError:
        pass

# ---------------------------------------------------------------- words for gamers
EXTRA = {
    "trafspread": ("Traffic everywhere", "New traffic appears anywhere from 60 m out to the spawn distance, evenly.",
                   "Normally every new traffic car appears on a ring exactly at the spawn distance, so with a long spawn "
                   "distance the cars crowd far away and your own streets are empty.\n\nWith this, each new car picks "
                   "a random spot from 60 m out to the spawn distance, with the same number of cars per street near "
                   "you as far away. Cars that appear in view fade in over a second. Needs Traffic Behavior."),
    "view": ("Traffic Behavior",
             "View 1600 m, up to 60 cars around you, far cars keep their bodies and collisions.",
             "Pushes everything further out.\n\n"
             "- You see 1600 m instead of about 600 m (fog starts at 1200 m).\n"
             "- Up to 60 cars around you. They appear about 140 m away and fade in smoothly "
             "instead of popping in.\n"
             "- Far cars keep their bodies (no more 'lights only' ghosts) and still bump into "
             "things up to 250 m away.\n"
             "- Streetlights, loose objects and race billboards stay visible to 1000 m.\n"
             "- Ad screens never turn white.\n\n"
             "Costs some FPS in the busy city centre. Off = the stock distances."),
    "overlay": ("Developer overlay", "FPS, loaded chunks and car count on screen.",
                "Shows the developers' info in a corner of the screen: FPS, loaded map chunks, number "
                "of cars and more.\n\nWith \"G hides the HUD\" ticked, the G key hides it in the game.\n\n"
                "Great for testing. Turn it off for clean videos and screenshots."),
    "hudkey": ("G hides the HUD", "G: everything, then no stats, then a clean picture with no HUD.",
               "The G key, while you drive, for screenshots and videos:\n\n"
               "1st press: the developer stats in the corner hide.\n"
               "2nd press: the whole driving HUD hides too - speedometer, gear, shift bar, minimap, race arrow "
               "and messages - a clean picture.\n"
               "3rd press: everything is back.\n\n"
               "Without the Developer overlay, G simply flips between the HUD and a clean picture. "
               "The pause menu (Esc) always shows. Every new game starts with everything shown."),
    "racers": ("More racers", "4, 6, 8, 10 or 12 opponents per race.",
               "Every race picks 4, 6, 8, 10 or 12 opponents (equally likely) instead of the stock "
               "number. Opponents don't take away from the normal traffic."),
    "shadows": ("Working shadows", "Shadows render again on modern graphics cards.",
                "Cars and objects cast shadows again.\n\nThe original shadows used an image format "
                "that modern graphics cards don't support, so they silently disappeared."),
    "nodamage": ("God mode", "Your car takes no damage.",
                 "Crashes don't dent YOUR car, pop its tyres or hurt its engine. Other cars still take "
                 "damage, and you still hear the crash.\n\nIf your car was already damaged, repair it "
                 "once in the garage after turning this on."),
    "panini": ("Panini wide view", "Wide lens without stretched edges, sharper image, closer camera.",
               "A special wide-angle lens (the 'Panini' projection, used by photographers for wide "
               "shots of streets and rooms).\n\n"
               "You see much more to the sides, but without the ugly stretched edges of a normal wide "
               "field of view: straight up-and-down lines stay straight.\n\n"
               "Also includes: supersampling (smooth, sharp edges), a fix for the sky and sea being "
               "cut off at the sides, the 3D arrow drawn at the right size, and a closer chase camera.\n\n"
               "Off = the stock camera (113 deg wide, slightly stretched)."),
    "fixedstep": ("Fixed physics rate", "Car physics runs the same at any FPS.",
                  "Makes the physics (crashes, bumps, suspension) run at the same speed no matter "
                  "your FPS.\n\nIn the original game the physics took one big step per frame, so at "
                  "low FPS cars could sink into each other and get launched into the air. Now it "
                  "always runs at the rate set below."),
    "engineloop": ("Gapless engine sound", "The engine sound never cuts out when it loops.",
                   "Fixes the engine sound going silent for a moment every time it loops, which "
                   "happened more the higher the revs (up to a few seconds on some cars).\n\n"
                   "The engine sounds the same as before, just without the gaps."),
    # ---- Stage 2 (2026-10-04)
    "awdfix": ("AWD fix", "All-wheel-drive cars no longer get double power.",
               "Bug in the original game: an AWD car (front AND rear 'Tyre Driving' set to 1 in the Car "
               "Tuner) pushed every one of its four wheels with the car's FULL engine force, so it had "
               "twice the power of the same car with 2-wheel drive.\n\n"
               "With this fix an AWD car has the same power as a 2-wheel-drive one, spread over four "
               "tyres: better grip off the line, not double the speed.\n\n"
               "All stock cars are rear-wheel drive, so this only changes cars you set to AWD - right "
               "now your police cars and cars 03 and 05. They will feel weaker: raise their Engine "
               "Force in the Car Tuner if you want them as fast as before."),
    "revboost": ("Stronger reverse", "Reverse pulls like first gear, so you can back up hills.",
                 "In the original game, pressing the gas gets a big 'launch boost' at low speed (up "
                 "to 3.5x the engine force), but reverse never gets it - so reverse has under a third "
                 "of the push, and a normal car can't even back up a steep hill.\n\n"
                 "With this, reverse gets the same boost as driving forward. Reverse top speed is "
                 "unchanged. Other cars (traffic, police, racers) also back out of crashes faster."),
    "gravity": ("Custom gravity", "Moon gravity - or any gravity you like.",
                "Changes gravity for the whole physics world: your car, traffic, police and every "
                "loose object.\n\nThe original game uses 10 (Earth). The Moon is 1.62: huge, slow "
                "jumps and floaty crashes. Mars is 3.71. Jupiter is 24.8 (cars feel glued down).\n\n"
                "Sparks and pedestrians are not physics objects, so they don't change."),
    "policeeyes": ("Sharper police", "Police notice you from further away.",
                   "In the original game a police car only starts chasing you when it is within 40 m "
                   "of you (and you are wanted). With this they spot you from the distance set "
                   "below."),
    "evade": ("Evade distance", "How far you must get from chasing police before your wanted level drops.",
              "The original game lets your wanted level drain whenever no CHASING police car is within "
              "60 m of you. Set your own distance below: bigger = harder to escape.\n\n"
              "Tip: keep it below 'Police sight', or a chase can never be shaken off."),
    "boardkeep": ("Keep race billboards", "A race billboard you drive away from no longer vanishes at 175 m.",
                  "The original game DELETES the race billboard once you are 175 m from it (so a new one can "
                  "appear elsewhere) - with the long view distance you see it vanish, e.g. when you look back "
                  "after accepting a race - and during a race it deletes it the moment it leaves your view. Both are fixed; the race end still removes it. Set the distance below. Bigger = it stays in view longer, but new race "
                  "offers appear less often (a new board only spawns once the old one is gone)."),
    "racereset": ("Free racing line", "In races you are no longer put back on the route 24 m away from it.",
                  "The original game teleports YOU (never the opponents) back onto the racing line as soon as "
                  "you are 24 m from your next route point - one wide drift or detour is enough. Set your own "
                  "distance below. Note: the race still counts the route points in order, so if you skip one "
                  "you must go back to it; the reset is what rescues you when lost. 2000 = practically off."),
    "fastrays": ("Faster rays", "Each ray checks only the objects near it, not the whole city.",
                 "Every car checks the ground under each wheel every physics step, and the 2005 physics library "
                 "answers each check by looping over EVERY object in the city (about 800-1100 of them). Even with "
                 "'Faster physics' that loop was a quarter of the game's main CPU core in your profile.\n\n"
                 "With this, objects that cannot move right now (buildings, poles, sleeping props) sit in a map of "
                 "16 m squares, refreshed every physics step; a ray only looks at the squares it crosses, plus "
                 "everything that is moving. The ORIGINAL physics code then does the exact test on that short list, "
                 "in the original order - so every hit is the same as before.\n\n"
                 "Check: the original answers every ray (the game drives exactly as before, a bit slower while it "
                 "checks), and the new way runs beside it on a copy; every difference is counted, and "
                 "re-tools\\fastrays_watch.py shows the count and the speed of both.\n"
                 "On: the new way answers.\n\n"
                 "Replaces 'Faster physics' (they work on the same code). Needs the real drivetrain (crdrive.dll)."),
    "rayfast": ("Faster physics", "Car wheels stop checking every object in the city, every step.",
                "Your CPU profiles showed 65-75% of the game's main thread going to one thing: every car "
                "checks the ground under each wheel every physics step, and the 2005 physics library "
                "answers each check by testing EVERY object in the world.\n\n"
                "With this, the game remembers where each object is once per step and skips the ones that "
                "are clearly far away. Anything near a wheel is still tested exactly as before, so the "
                "driving and crashes do not change - only the CPU work drops (about 3-4x less for those "
                "checks)."),
    "smartpolice": ("Smart police", "Chasing police follow the roads and brake for corners.",
                    "In the original game a chasing police car steers straight at you: it does work out a "
                    "route along the roads, but then aims at the end of it nearest to YOU (a bug), so it "
                    "cuts corners into buildings. Within 22 m it ignores the roads completely.\n\n"
                    "With this, police drive along the road route (looking ahead about half a second), "
                    "plan it twice as often, and slow down in time for corners. Within 8 m of you they "
                    "still ram you as before.\n\n"
                    "Tested on the real city map: 186 of 200 test chases reached you without hitting a "
                    "building (original: 56)."),
    "policefix": ("Police: original + road fix", "The original chase AI, with only its backwards-route bug fixed.",
                  "The 2005 chase AI exactly as it was (its speed, its ramming, going straight at you when "
                  "close) - except that in route mode it now aims along the road from its own end instead "
                  "of at the end next to YOU (the original bug that made it cut through buildings).\n\n"
                  "Pick ONE: this or 'Smart police' (they change the same code - Apply refuses both)."),
    "milkyway": ("Milky Way night sky", "A real photo of the Milky Way in the sky at night.",
                 "Adds the whole Milky Way to the night sky, as you would see it far from any city lights. "
                 "It fades in after sunset and is gone by day; buildings, clouds and the moon still cover it.\n\n"
                 "Photo: ESO/S. Brunier (CC BY 4.0) - credit it if it appears in a video.\n\n"
                 "Brightness: the slider below (1.0 = full strength)."),
    "wantedhits": ("Harsher wanted level", "Hitting people or police raises your wanted level more.",
                   "The wanted bar has 10 bars.\n\nHitting a pedestrian: +4 bars (original +2).\n"
                   "Hitting a police car: at least 5 bars (original at least 3). Like the original, "
                   "this is a minimum, not an addition - otherwise one long scrape along a police car "
                   "would fill the bar instantly. Every crash also adds a little by itself, as before."),
    "kerbs": ("Kerbs you can feel (2008)", "Sidewalks lift the wheels again, like the original 2008 game.",
              "In the original 2008 City Racing, driving onto a sidewalk lifts the car's wheels up the kerb. The "
              "2011 GameTop version lost that: its newer physics engine reads the sidewalks' saved collision 8 bytes "
              "off, so every sidewalk is ghost-like and the wheels stay at road height.\n\nWith this, the game "
              "rebuilds each sidewalk's collision from its own triangles when the map loads (the same sidewalks, "
              "the same heights as 2008). Every car feels them - yours, traffic, police and racers.\n\nSidewalks "
              "you add or move with the World Editor have no collision yet."),
    "smartracers": ("Racer driving", "Blind = the shipped racers; Reckless / Aware look ahead.",
                    "How the race opponents drive round other cars.\n\n"
                    "Blind (shipped): the original racers. They only see the first car right on their line and swerve "
                    "at the last moment - never braking. This is what makes races such chaos.\n\n"
                    "Reckless: they look about 2.5 seconds ahead at every car near them (traffic, police, other "
                    "racers), pick an overtaking line early and swerve round, but never lift off. Boxed in with no "
                    "gap, they take the least bad line flat out.\n\n"
                    "Aware: the same, and when there is no gap they brake - follow the car ahead, or stop short of "
                    "a car crossing in front.\n\n"
                    "Both still race YOU: they never move out of your way, so they can bump and block you. Needs the "
                    "real drivetrain (crdrive.dll)."),
    "hairpins": ("AI follows hairpins (no shortcuts)", "Racers and traffic stay on the road in hairpins and tight corners.",
                 "Racers and traffic no longer take a shortcut across the inside of hairpins and tight corners.\n\n"
                 "Racers aim at a point 12-16 m down the road. In a hairpin that point is already round the bend, "
                 "so they drove straight across the inside (up to 6.6 m off the road on your volcano roads). Now, "
                 "only where that line would leave the road, they steer at a nearer point and use the road's width "
                 "like a racing line, and they brake early enough for the bend they really drive. On straights and "
                 "gentle bends nothing changes.\n\n"
                 "Traffic planned only about 80 m ahead and planned the next stretch at the last moment, so a turn "
                 "right after it came as a surprise and they cut the corner. Now they plan the next stretch about "
                 "30 m early and add it on, so they see the turn coming like any other.\n\n"
                 "Works with every 'Racer driving' choice and with Smart traffic on or off. Needs the real "
                 "drivetrain (crdrive.dll)."),
    "racerchase": ("Police chase", "Who the police go after: you, and racers who run people over or ram them.",
                   "Who the police chase.\n\n"
                   "You: the original game - they chase you once your wanted level is high enough. Untick it and they "
                   "never start chasing you.\n\n"
                   "Racers: a race opponent that runs over a pedestrian (+0.4 wanted) or rams a police car hard (+0.5) "
                   "gets a wanted level of its own, by the same rules as yours. Every police car that sees it (within "
                   "'Police sight', 125 m) chases it. Away from them (past 'Evade distance', 100 m) its wanted level "
                   "drains like yours, and below 0.25 they give up. Caught - a police car right next to it and it "
                   "nearly stopped for 5 seconds - it is OUT OF THE RACE: it stops for good. The next race starts "
                   "clean.\n\n"
                   "Traffic: not yet - it comes once the racers are proven in the game.\n\n"
                   "Needs the real drivetrain (crdrive.dll)."),
    "smarttraffic": ("Smart traffic", "Traffic predicts, gives way, untangles jams and dodges fast cars.",
                     "Traffic drivers that think ahead instead of only stopping for whatever is in front of them.\n\n"
                     "- They predict where every nearby car will be in the next 3 seconds, so a car that is only turning "
                     "away or parked beside the road no longer stops them.\n"
                     "- Queues keep a safe gap and roll smoothly.\n"
                     "- At junctions they give way like real drivers: racers, police and you first, then whoever is "
                     "already in the crossing or gets there first; a left-turner gives way to oncoming cars; give way "
                     "to the right.\n"
                     "- Gridlock (four cars each waiting for the next) is spotted and one of them goes first.\n"
                     "- Stuck in a pile, a car tries short moves in its head (back up left or right, creep around) "
                     "and drives the one that misses the other cars and the walls, poles and buildings. After about "
                     "8 seconds with no clean way out it may gently nudge a STANDING car at walking speed.\n"
                     "- A racer, police car or you coming fast: they move over if the side is clear, else brake. From "
                     "BEHIND most drivers don't notice - about 1 in 3 checks the mirrors.\n"
                     "- Poles and boards in the lane: they drive around if a side is free, else stop.\n"
                     "- Honking only when stuck long (6 s), boxed in, or when you block them for 3 s.\n\n"
                     "Racers and police drive as before. Needs the drivetrain (crdrive.dll)."),
    "boardbridge": ("Billboards near bridges", "Race offers can appear near a bridge, just not on or under it.",
                    "The game keeps race billboards away from every bridge, measuring from a big ball around the "
                    "whole bridge: a long bridge blocks billboards far around it (your 420 m bridge: 271 m from its "
                    "middle, both cliffs included).\n\nWith this, the distance is measured to the bridge itself (its "
                    "deck and piers seen from above), plus the margin below. Billboards still never stand on or "
                    "under a bridge, and a race still never ends on one."),
    "carlimit": ("More cars", "Room for more than 64 cars at once (traffic, police and racers together).",
                 "The game keeps every car - yours, traffic, police and race opponents - in one list of 64 places. "
                 "This gives it a bigger list (Car limit below, 64..256), so the Traffic cars slider can go past 60 "
                 "and a big spawn distance does not leave your own streets empty.\n\n"
                 "More cars cost frame rate, mostly in the city centre (every car drives and checks the others "
                 "around it). Try 128 first and watch the FPS."),
    "morepolice": ("More police", "Fixes the 'police disappear' bug and adds more patrols.",
                   "Bug in the original game: it only allows 4 police cars to appear EVER until the "
                   "next race or reset - when they drive away, no new police come.\n\n"
                   "With this, the limit counts the police that are actually around you right now "
                   "(set below), and a new car is police twice as often (about 1 in 5).\n\n"
                   "Police replace normal traffic, so the total number of cars stays the same."),
    "adaptive": ("Physics follows FPS", "The physics rate is a minimum; above it, it matches your FPS.",
                 "Your idea: the 'Physics rate' becomes a FLOOR.\n\n"
                 "- FPS above it (say 144): the physics runs once per frame at your FPS (144 Hz) - "
                 "perfectly smooth, in step with the screen.\n"
                 "- FPS below it (say 40 in the city centre): exactly like now, fixed steps at the "
                 "physics rate.\n\n"
                 "It never costs more CPU than the higher of the two. Needs 'Fixed physics rate' (it "
                 "is switched on with it)."),
    "nightlock": ("Eternal night", "The clock stops: always the time you set (midnight by default).",
                  "Freezes the time of day. Everything follows it: sun, moon, sky colours, stars, the Milky Way "
                  "and the street lamps.\n\n"
                  "Set the hour below: 0 = midnight (the default), 12 = noon. Handy for looking at cars in "
                  "daylight too.\n\n"
                  "This is the live 'nightlock 0' from Night Mode (live).bat, built into game.exe."),
    "darknight": ("Realistic dark nights", "A darker night lit only by a full moon, in its real colour.",
                  "The original night is bright and blue. With this the night is dark, and the moon light is "
                  "warm grey like a real full moon (the game's blue night tint is cancelled). The moon is a bit "
                  "stronger than before, so lit and shadowed sides still differ.\n\n"
                  "Only the night changes: the day is untouched, and the street lamps, windows, glows and "
                  "headlights keep their brightness.\n\n"
                  "Night brightness below: 0.22 = what you tuned live (Night Mode). Higher = brighter."),
    "headlights": ("Headlights light the world", "Every car's headlights light the road, buildings, cars and trees.",
                   "Real per-pixel headlight beams for the nearest cars (yours included), like the street lamps "
                   "do: roads, bridges, buildings, lamp posts, loose objects, trees, rocks and other cars' bodies. "
                   "Leaky reflector beams with a soft top; overlapping beams add up like real light. No shadows.\n\n"
                   "Works at night only (from dusk). Best with 'Realistic dark nights'.\n\n"
                   "This is version v15c, the one you tuned live with Night Mode (live).bat - now built into "
                   "game.exe, so it is there every time the game starts.\n\n"
                   "Brightness below: 40 = what you tuned. The live sliders (Headlight Sliders (live).bat) still "
                   "work on top of it while the game runs."),
    "hlcars": ("Limit lit cars", "Only the nearest cars light the world (for FPS).",
               "Without this, the 16 nearest cars light the world. Each lit car costs a little FPS in busy "
               "streets, so set a smaller number below if the game gets slow.\n\n"
               "Needs 'Headlights light the world' (it is switched on with it)."),
    "blinkers": ("Turn signals", "Real blinkers: AI cars signal before junction turns; you use Q / E, W = hazards.",
                 "Every car's amber corner lamps stop being 'always on'. They glow a little softer than before "
                 "and FLASH brighter on the side a car turns to, about 86 times a minute (both brightnesses are "
                 "set below).\n\n"
                 "Traffic, police and racers read their own planned route: about 3 seconds before a junction "
                 "where they turn (20-45 m), that side starts blinking, and it stops once they are on the new "
                 "road. Driving straight through a junction or round an ordinary bend: no signal.\n\n"
                 "Your car: Q = left, E = right (press again to switch off), W = hazards (all four).\n\n"
                 "Needs the drivetrain (it runs in crdrive.dll); it is switched on with it."),
    "mapicons": ("Minimap passenger icons", "Brings back two unused icons: a person hailing, and a house for the drop-off.",
                 "The game's icon sheet has a person with an arm out and a house, which nothing in the original game "
                 "ever draws.\n\n"
                 "Yellow person: someone is hailing a ride. Far away, the icon sits at the edge of the minimap and "
                 "points you the right way.\n\n"
                 "Green house: where your passenger wants to go, instead of the old blinking green dot."),
    "birdcam": ("Bird's-eye camera", "C also cycles to a high view behind your car, with the full HUD - drive in it.",
                "One more step on the C key: close, far, third view, bird's-eye, then back to close.\n\n"
                "The view sits high above and behind your car and turns with it, so your car's nose always points "
                "up the screen. It does not spin, and the speedometer, minimap and the rest of the HUD stay on. "
                "Height and Tilt below set it (Apply after a change).\n\n"
                "The original game's circling view still shows when your car goes under water; C leaves it once "
                "the car is out of the water (only Reset did before). Cutscenes are not affected."),
    "waterlevel": ("Water level", "The sea, from drought to a sunken city.",
                   "Raises or lowers the sea everywhere: the surface, the shore, car floating, the camera, what grows by the water."),
    "surfaces": ("Painted surfaces", "Off for now: factory grip. Painted ground with its own grip.",
                 "OFF BY DEFAULT FOR NOW: you chose factory grip everywhere (2026-11-07), dirt roads included. "
                 "The World Editor's surfaces all start at grip 1.00, the factory value.\n\n"
                 "The original game has no materials: the only thing it knows is how far you are from the road.\n\n"
                 "With this on, every wheel takes the grip of the surface painted under it in the World Editor (tool 5), "
                 "every car, yours included. Ground you never painted stays exactly as the original game.\n\n"
                 "New paint and new grip values come in with Apply world edits, without a new game.exe. Press Apply to "
                 "game.exe once, to turn this on."),
    "linger": ("Dust and smoke linger", "Dirt dust, tyre smoke and engine smoke hang in the air for 6 s.",
               "Real dust and smoke hang in the air. Here all three last 6 seconds:\n\n"
               "- Dirt-road dust (the game: 2 s).\n"
               "- Tyre smoke on asphalt.\n"
               "- Smoke from a damaged engine (the game: 0.5-1.25 s), as a thin trail: standing still, a third "
               "as many puffs, rising and growing slower, so a wreck trails a dark plume about 5 m tall instead of a "
               "tower. On the move a puff comes at least every metre (at most 20 a second), born wide enough to "
               "touch the last one, so a fast damaged car pulls one joined trail instead of separate black blobs. "
               "It gets darker with the damage: as in the original game up to half damage, 0.30 at 60 %, 0.35 at "
               "100 %.\n\n"
               "Each stays thick for 1 second, then fades away over 5.\n\n"
               "Room for 2048 dust and tyre-smoke puffs (the game had 256). When a pool is full, the oldest puffs "
               "make room for new ones instead of new ones never appearing. Needed by Tyre smoke on asphalt."),
    "tyresmoke": ("Tyre smoke on asphalt", "Sliding tyres on tarmac puff grey tyre smoke.",
                  "The original game only throws dust on dirt roads. Now a wheel that really slides on a paved "
                  "surface (harder than it takes to leave a tyre mark) puffs grey tyre smoke - the game's "
                  "own dirt-road dust puff, same size and rise, a little more see-through, dimmer at night like the dust, only "
                  "coloured like rubber smoke - every car, yours included.\n\n"
                  "The game can show 256 dust puffs at once (shared with the dirt-road dust): in a big pile-up the "
                  "newest puffs simply wait for room."),
    "shiftbar": ("Shift-light bar", "A row of shift lights at the top centre of the screen.",
                 "Ten LEDs at the top middle of the screen, like a race car's: green, then yellow, then red as "
                 "the revs climb towards the limiter. When it is time to shift (the same moment the small needle "
                 "blinks red) a manual or F1 box flashes them all red - shift now: 1st gear at 90 % of the "
                 "redline, every other gear about a quarter second before the limiter at the speed the revs "
                 "are climbing (never before 90 %, always by 98 %). An automatic shifts itself, so its bar just "
                 "fills.\n\n"
                 "Needs the widescreen HUD (it draws right after it); it is switched on with it."),
    "bridgemarks": ("Tyre marks on bridges", "Skid marks stay on bridges and ramps instead of the ground below.",
                    "In the original game a tyre mark always lies on the TERRAIN under the tyre - so a skid on a "
                    "bridge left its marks on the sea floor below the water.\n\n"
                    "Now a mark goes where the tyre really touches when that is clearly above the terrain (a "
                    "bridge deck, a ramp, a roof). On ordinary ground and roads nothing changes."),
    "water": ("Real water", "Water slows you by its depth and speed; deep water floats a car, then it sinks.",
              "The original game took 10 % of a car's speed EVERY FRAME in water, whatever the depth (a fast car "
              "dropped to walking pace in half a second, and faster or slower with the FPS), and deep water held "
              "every car up like a boat.\n\n"
              "Now the water pushes on what is under it, per second: in 10 cm only the tyres plough (a tug and "
              "spray), from the sills up the whole front - roughly 60-80 km/h flat out in 10 cm, 30-45 in 25 cm, "
              "15-30 in 40 cm. From about 45-60 cm (light to heavy cars) a car floats off its wheels, low in the "
              "water (about mid-door) with a slow, "
              "heavy bob and drifts. Like an intact car in real tests (they floated up to about a minute): the "
              "engine bay floods first, the cabin slowly; the nose dips gently, about a minute later it goes "
              "under at ~35 degrees and falls to the bottom. Crash damage floods it sooner. The engine keeps "
              "running (unless Engine hydrolock is on). Every car, the same at any frame rate. Deep water no longer swings your camera round.\n\n"
              "Needs the gearbox (crdrive.dll) on."),
    "sirens": ("Police sirens: one per car", "Every chasing police car has its own siren that moves with it.",
               "In the original game there was ONE siren for all police: the first chasing car got it, it was placed "
               "where that car was when it started and never moved with it, and only within 50 m of you.\n\n"
               "Now every chasing police car has its own siren that follows it as it drives (with the real Doppler "
               "effect as it passes), heard up to 300 m away and fading out over the last 50 m. Each one keeps the "
               "original sound: the game's two siren clips in turn, each at a random pitch like the original "
               "(about 2.5 s of siren, then a short pause). When a chase ends the siren fades out.\n\n"
               "Needs Real echoes (it is ticked for you) and the real drivetrain (crdrive.dll). New on 2026-11-28: "
               "checked against the game's code and real DirectSound, not yet heard in the game - tell Claude how "
               "it sounds."),
    "echoes": ("Real echoes", "Engines, crashes and tyre screech echo off buildings and hills; muffled behind buildings.",
               "In the original game an engine sounded the same everywhere, and only within 50 m of you.\n\n"
               "Now engines are heard up to 100 m away, and every engine near you also sounds off the world round "
               "it:\n"
               "- a building or a hill sends its echo back late (about 0.3 s from a wall 50 m away, 0.6 s from 100 m) "
               "and from its own side, with the revs of back then - a car revving past a wall revs again from the "
               "wall;\n"
               "- in a street the walls close by make an engine sound fuller and wider;\n"
               "- crashes and tyre screech echo too: a bang, then the bang again off the walls;\n"
               "- a building between you and a car muffles it: you hear it round the building, dull.\n"
               "A wall gives back nearly all of the sound, highs included (concrete keeps 98 %); a hill less.\n\n"
               "Engines, crashes and tyre screech (not horns or sirens), off buildings and the ground (not loose "
               "objects). Your own engine is right under the camera, so ITS echoes are quiet next to it - as in a real "
               "car; other cars, and every crash, echo the clearest. Strength 100 % = what a real wall gives back; up "
               "to 400 % = louder than real (easier to hear on laptop speakers); 0 % = no echoes, but engines are "
               "still heard to 100 m and muffled behind buildings.\n\n"
               "Needs the gearbox (crdrive.dll) and Gapless engine sound on."),
    "keeplinks": ("Keep my AI links", "The game keeps the yellow AI links exactly as you made them in the World Editor.",
                  "In the original game the yellow AI lines between the red boxes were rebuilt at every start: each red "
                  "box was linked to every red box touching it, and boxes apart were never linked.\n\n"
                  "Now the game keeps the links saved in the map, exactly as you made them in the World Editor (tool 9 "
                  "AI path): a link can join boxes far apart, and two touching boxes can stay apart. For the shipped "
                  "map nothing changes (its saved links are exactly what the old rebuild made - checked on the real "
                  "load code).\n\n"
                  "Needed before 'Apply world edits' brings your AI paths into the game: without it the game would "
                  "throw your links away.\n\n"
                  "Also: pressing R (reset) next to a red box that has no links no longer crashes the game - the car "
                  "goes onto that box, facing the way it pointed."),
    "tallland": ("Tall land", "Ground up to 240 m is solid; no more endless 'GetExactAltitude() error!' box.",
                 "In the original game the ground was only solid up to 81 m (80 m map maximum x 2, plus 1): on "
                 "higher ground - your cliffs at 86-89 m, the top of the long bridge - wheels found nothing and "
                 "the car fell through. People, traffic and objects looked for the ground from 160 m down, and "
                 "ground above that made the game show 'GetExactAltitude() error!' again and again (Alt-F4 was the "
                 "only way out).\n\n"
                 "Now the ground is solid up to 241 m and is looked for from 480 m down. If something is still "
                 "missed, the game takes the height of the land there instead of showing the box. The sea and "
                 "everything else that uses the map's height stay as they were; on the shipped map (80 m at most) "
                 "every wheel hits exactly as before (checked on the game's own code).\n\n"
                 "The World Editor sees this and lets you build up to the new limit."),
    "linkpath": ("AI follows my links", "New traffic and races drive along the AI links you made, and keep "
                                        "bridge and street levels apart.",
                 "In the original game the route finder (traffic routes, races, people, police) only stepped "
                 "between red boxes that TOUCH, and never looked at the yellow links: boxes you clicked apart "
                 "with tool 9, and a bridge deck joined by long links, were islands - no new traffic and no "
                 "race billboards there.\n\n"
                 "Now the route finder also follows your saved links (any length), and two touching boxes more "
                 "than 10 m apart in height (a deck over a street) are treated as different levels, so a route "
                 "never jumps between them. Finding the nearest road for a car or person prefers boxes on its "
                 "own level. On the shipped map nothing changes (all its links touch, and no touching road boxes "
                 "are more than 8.1 m apart in height - checked on the game's own code).\n\n"
                 "Needs 'Keep my AI links' (switched on with it). Pick 'Stock routes + A* fix' (or a chaos "
                 "level) as well: unreachable spots on an edited map trigger the game's old route bug."),
    "natureobj": ("Rocks + trees as objects", "Rocks and trees you took or placed in the World Editor are drawn.",
                  "The game makes most of its rocks and trees itself, from the ground map, and draws them its own way. "
                  "When the World Editor takes one of them (click it in Objects) or places a new one, it becomes a "
                  "normal object - and the original game never draws a rock or tree object: it stays invisible "
                  "(you can still bump into it).\n\n"
                  "With this, rock and tree objects are drawn like the generated ones. Nothing else changes."),
    "plantseed": ("Rocks + trees keep their look", "A generated rock or tree keeps its look when others near it change.",
                  "The game makes most of its rocks and trees itself, from the ground map, and picks each one's model (that "
                  "is its colour) and tilt with random numbers. Those numbers ran on from one rock or tree to the next, so "
                  "taking, planting or removing one in the World Editor gave every later rock and tree of that 120 m "
                  "square a different look - a rock next to it could turn from purple to yellow.\n\n"
                  "Now each rock and tree picks its look from its own spot on the map only, so changing one never changes "
                  "another. Where things grow stays exactly the same, and grass is not touched (checked on the game's own "
                  "planting code).\n\n"
                  "Once, when you switch this on, every generated rock and tree gets a new random look (same places). Tree "
                  "crowns can still shuffle a little when a square is rebuilt."),
    "objup": ("Object roll", "Objects you tilted sideways in the World Editor stay tilted in the game.",
              "In the original game every placed object stands with its top straight up: turning and tipping "
              "forward / back are saved, but a sideways tilt (roll) was thrown away when the map loaded.\n\n"
              "Now an object whose block in StaticObjects.obj has an 'Object up direction:' line (the World "
              "Editor writes it only for rolled objects) keeps that tilt. Every other object, and every object of "
              "the shipped map, loads exactly as before (checked on the game's own loader). A game without this "
              "simply ignores the line."),
    "hydrolock": ("Engine hydrolock", "Water in a running engine's air intake stops it dead, until the car is reset.",
                  "Off by default - for experimenting. With it on, when the water reaches a car's air intake "
                  "(behind the grille, about 60 cm off the road) while its engine runs, the engine sucks water: "
                  "it misfires and loses power, then the crank stops dead - in under 2 s at idle, under a second "
                  "at high revs. An engine that is not turning does not suck water. Out of the water before it "
                  "locks, the misfires fade.\n\n"
                  "A locked engine gives no drive and shows 0 revs. Reset the car (or a race reset puts a racer "
                  "back) and the engine runs again and the car is dry - every car, racers included.\n\n"
                  "Needs Real water on."),
    "airwheels": ("Wheels in the air", "Wheels keep spinning in jumps; driven wheels follow the engine.",
                  "In the original game a wheel in the air slowed down fast - and with the faster physics rate "
                  "even faster (half its spin gone every half second).\n\n"
                  "Now, for every car (yours, traffic, police, racers):\n"
                  "- a free wheel (not driven, or in neutral / clutch in) loses half its spin every 3 seconds, "
                  "like a real wheel with a lightly dragging brake - the same at any physics rate;\n"
                  "- a driven wheel in gear turns with the ENGINE: floor it mid-air and the wheels spin up, lift "
                  "off and they slow with the revs, the limiter shows on them. AI cars need 'AI gearboxes'.\n\n"
                  "Needs the drivetrain (it runs in crdrive.dll); it is switched on with it."),
    "revlights": ("Reverse lights", "A car in reverse shows white lamps beside its tail lamps.",
                  "When a car reverses, a WHITE lamp glows beside each tail lamp, nearer the middle of the car (the "
                  "car models have no reverse lamps of their own). The red tail lamps stay red.\n\n"
                  "Your car: whenever R is engaged (manual or automatic), even standing still - like a real "
                  "car's switch on the gearbox. Traffic, police and racers: when they back up.\n\n"
                  "Needs 'Turn signals' (it is switched on with it)."),
    "manual": ("Manual gearbox", "Shift gears yourself: X = up, Z = down, Shift = clutch. Real RPM, tachometer, engine sound.",
               "Your car gets a real manual gearbox (traffic, police and racers keep the original drive).\n\n"
               "X shifts up, Z shifts down, hold Shift for the clutch. You start in 1st. N (neutral) is "
               "below 1st.\n"
               "- Full power the moment you press the gas (no slow build-up).\n"
               "- The speedometer's small needle shows the engine revs and blinks red when it's time to "
               "shift up.\n"
               "- Clutch (hold Shift): the engine is disconnected - no pull, no engine braking, and you can "
               "rev it with the gas. Shifting also works without it.\n"
               "- Each gear has its own speed range; the engine has a torque curve (strongest at about 60% "
               "of the revs) and a rev limiter - stay too long in a gear and it stops pulling.\n"
               "- Shifting takes a quarter of a second without power, like pressing the clutch.\n"
               "- Let go of the gas in gear and the engine brakes the car a little.\n"
               "- Starting in 2nd or higher bogs down (weak), like a real car.\n"
               "- The engine sound follows the real revs: it drops when you shift up.\n"
               "- Reverse is a gear: Z from N into R (only when nearly stopped), X back to N. In R the gas "
               "drives you backwards. The Down arrow only brakes - it never reverses on its own.\n\n"
               "1st gear pulls exactly like the original launch, and top gear reaches the original top "
               "speed - the difference is in between, and that you choose when to shift.\n\n"
               "Number of gears: the slider below (4, 5 or 6)."),
    "manpower": ("Manual gearbox power", "How strong the manual gearbox's engine is (100 % = realistic).",
                 "100 % = a realistic engine: in the right gear it keeps pulling hard all the way up "
                 "(constant power). The original game's engine is weak between 50 km/h and top speed, so "
                 "100 % is clearly quicker than the original car - most of all on cars with high "
                 "acceleration, like the Uber Atom-2000.\n\n"
                 "0 % = never stronger than the original car: the best gear matches the original pull at "
                 "every speed, the wrong gear is weaker.\n\n"
                 "Top speed is the same at every setting. Needs 'Manual gearbox' (switched on with it)."),
    "drivetrain": ("Real gearboxes (every car its own)", "Each car gets its own gearbox and engine - "
                   "manual, automatic or F1. Replaces 'Manual gearbox'.",
                   "Every car model gets the gearbox and engine that suits it (your car for now; traffic, "
                   "police and racers keep the original drive):\n\n"
                   "- Galant S500: 4-speed automatic, 4th is the overdrive. Big torquey V8.\n"
                   "- Clio NSX: 5-speed manual, revvy little engine.\n"
                   "- Rover H1200: 6-speed quick-shift automatic.\n"
                   "- Cosmo R200: 6-speed close-ratio manual.\n"
                   "- Thunder-1960: 3-speed automatic, lazy V8.\n"
                   "- Accord Z8: 5-speed manual, tiny kei engine.\n"
                   "- Alpha GRX8: 6-speed manual with a ROTARY engine: weak low down, screams to the top, "
                   "hardly any engine braking.\n"
                   "- Uber Atom-2000: 6-speed F1-style box: you shift, it shifts in a tenth of a second; "
                   "the clutch button still works.\n\n"
                   "Manual / F1: X = up, Z = down, hold Shift = clutch. The small needle shows the revs and "
                   "blinks red when it's time to shift.\n"
                   "Automatic: X / Z move the lever P R N D 2 1 (2 = only 1st and 2nd, 1 = stays in 1st). "
                   "It shifts by itself and shows the lever and the gear, e.g. 'D 3'. P only when "
                   "(nearly) stopped, R at any speed. Down only brakes - it never reverses by itself.\n\n"
                   "Realistic gearing, 50/50: top speeds go halfway to the real cars' (Galant 155, Clio 129, "
                   "Rover 146, Cosmo 189, Thunder 146, Accord 106, Alpha 191, Uber 222 km/h; police +10 %), "
                   "every gear gets longer with them, and the punch comes down halfway to the real cars' 0-100 "
                   "(Galant 6.2 s, Cosmo 4.7 s, Uber 3.8 s...). Tick 'Real-car acceleration' for the full "
                   "real-car feel.\n\n"
                   "Needs crdrive.dll (built from the rust folder; Apply copies it next to game.exe). "
                   "Ticking this switches 'Manual gearbox' and 'Gearbox power' off."),
    "realcar": ("Real-car acceleration", "The real cars' 0-100 times instead of the 50/50 middle way.",
                "With 'Real gearboxes' every car already has realistic gearing in a 50/50 mix: top speed "
                "halfway to the real car's, acceleration halfway between the original game and the real "
                "car. Tick this for the REAL cars' acceleration (same top speeds, every gear lasts longer):\n\n"
                "  0-100 km/h     50/50    real car\n"
                "  Galant         6.2 s    9.0 s\n"
                "  Clio           8.2 s   10.5 s\n"
                "  Rover          6.8 s    9.5 s\n"
                "  Cosmo          4.7 s    6.0 s\n"
                "  Thunder        7.7 s   10.5 s\n"
                "  Accord        15.4 s   16.0 s\n"
                "  Alpha          4.5 s    5.3 s\n"
                "  Uber           3.8 s    4.7 s\n\n"
                "Untick it for the 50/50 mix again. AI cars (with 'AI gearboxes') get the same. "
                "Needs 'Real gearboxes' (switched on with it)."),
    "aigears": ("AI gearboxes", "Traffic, police and racers drive through their own gearboxes too.",
                "Every AI car gets the same gearbox and engine as its model has for you (Galant police = "
                "4-speed automatic, Rover police = 6-speed automatic, racers in a Cosmo = 6-speed manual, "
                "and so on). They shift by themselves - automatics in D, manual cars near the redline - and "
                "their engine sound follows the real revs.\n\n"
                "With 'Engine power' at 100 % they pull as hard in the mid-range as you do, which evens out "
                "the realistic engines. Their braking and reversing stay exactly as in the original game.\n\n"
                "Needs 'Real gearboxes' (switched on with it)."),
    "carsounds": ("Fixed engine sounds", "Every car model always has the same engine sound - you pick which.",
                  "The original game gives every car a RANDOM one of its 8 engine sounds each time the car is "
                  "built - so your own car sounds different after every Continue, and two cars of the same "
                  "model sound different.\n\n"
                  "With this on, each model (and the two police cars) always uses the sound you pick below; "
                  "press \u25b6 to hear it rev. 'random' keeps the original behaviour for that car. Traffic, "
                  "police and racers use the same choice as your car of that model."),
    "keeplivery": ("Keep your livery", "Your car keeps its paint and decal after Save + Continue.",
                   "In the original game a loaded save shows your car with random paint and a random decal: the "
                   "save keeps the colours but the game never repaints the car with them, and the decal is not "
                   "saved at all.\n\n"
                   "With this on, loading repaints your car with its saved colour, and saving also remembers "
                   "the decal (a small extra block at the end of the save file - the original game ignores it).\n\n"
                   "The first Save after switching this on stores the decal you have at that moment."),
    "hudfix": ("Widescreen HUD", "The driving HUD is no longer stretched on wide screens: a round speedometer.",
               "The game draws its interface for an 800x600 screen and stretches it to yours, so on a 16:9 "
               "screen everything is a third too wide (the speedometer is an oval).\n\n"
               "With this on, the driving HUD keeps its real shape and stays pinned to its corner or edge. "
               "Menus and shops are left as they are, so their buttons still line up with the mouse.\n\n"
               "Needs the per-car gearboxes (it lives in the same crdrive.dll)."),
    "rpmdial": ("RPM dial", "Each car's speedometer shows its own rpm scale and red zone; the speed needle reads true.",
                "The small needle is the rev counter. With this on, every car gets its own speedometer face: "
                "an rpm scale (x1000 RPM) from 0 to the car's dial max, with the red zone starting at its "
                "redline, plus 'Km/h' and a tick every 5 km/h on the speed scale.\n\n"
                "It also fixes an original-game bug: the speed needle turned too little, so it read about 5 % "
                "low (95 at a true 100).\n\n"
                "Needs the Widescreen HUD. Apply also copies the 8 dial pictures into the game's Data folder."),
    "racergod": ("God mode for racers", "Race opponents take no crash damage; traffic and police still do.",
                 "Like the god mode for your own car, but for the cars you race against: they still crash "
                 "(and you hear it), they just never dent, lose tyres or hurt their engine.\n\n"
                 "Traffic and police are not affected. Works with or without your own car's god mode."),
    "policedmg": ("Weaker police cars", "Police cars take 1x, 2x or 3x crash damage - disabled sooner.",
                  "Every crash hits a police car this many times as hard: each dent, burst tyre and engine "
                  "hit is 2x or 3x, so they are wrecked (and turn into harmless traffic, with your +200 bonus) "
                  "in about half or a third of the hits.\n\n"
                  "1x = the original game. Only police cars: traffic, racers and your car are unchanged. Works "
                  "with 'God mode for racers' and your own god mode."),
    "markskeep": ("Marks stay", "Tyre marks and blood splats stay for an hour (or as long as you set).",
                  "In the original game a tyre mark lasts 10 seconds (6 dark, then a 4-second fade) and a blood "
                  "splat 10-20 seconds - so they are always gone by the time you come back (driving away only "
                  "hides them; they were simply used up).\n\n"
                  "With this both stay at full colour for the minutes you set (60 = one hour), then fade as "
                  "before. How many tyre-mark strips and splats the game keeps is set below (originally 64 and "
                  "512): when they are all used, the newest replaces the oldest instead of not appearing at all."),
    "camfix": ("Camera: higher, close view farther", "Both chase views sit a bit higher; the close one a bit farther back.",
               "The close chase view moves 10 % farther back (the far view stays). Both views are lifted by a "
               "tenth of their distance - the camera and the point it looks at move up together, so the angle "
               "is the same, you just see over tall roofs (Accord Z8, Rover).\n\n"
               "Works with the Panini chase-distance slider (that one moves both views)."),
    "quietexit": ("Quiet exit", "Quitting the game opens nothing (no Explorer window on the game folder).",
                  "The original game opens a gametop.com web page when you quit. That address was blanked "
                  "long ago so the game cannot phone home, but Windows then opens the current folder instead "
                  "- the game folder pops up in Explorer every time you exit.\n\n"
                  "With this on, the game simply skips that step and closes."),
    "newaudio": ("New music + ambience", "Adds your race music track and the new city / night countryside ambience.",
                 "Adds the sounds from D:\\My Downloads\\Music (built by newaudio.py):\n"
                 "- race music: a 9th track, picked at random with the game's 8 originals;\n"
                 "- city sounds: a 5th city ambience, day and night;\n"
                 "- dirt roads night: a 4th countryside ambience at night.\n\n"
                 "Apply copies the 4 files into the game's Data folder; the game's own archives stay untouched."),
    "laa": ("Use 4 GB of memory", "Lets the game use 4 GB of RAM instead of 2 GB.",
            "The game is a 32-bit program, which normally only gets 2 GB of memory. With all the "
            "extras (long view distance, 60 cars, big supersampling) it has used up to about 1.7 GB, "
            "close to that limit; running out would crash it.\n\n"
            "This flag lets it use up to 4 GB. It changes no game code. Very old games sometimes "
            "dislike it - if the game acts strange with it on, turn it off."),
    "recorder": ("Debug recorder (for Claude)", "While you play, write what happens to a log Claude can read. F9 marks a moment.",
                 "For finding bugs together. While this is on, every play session is written to a text file in the "
                 "game's folder: Play logs\\<date> <time>.log. It records your driving (speed, gear, wanted level, "
                 "lightbar, where you are) twice a second; the cars near you once a second (what each one is doing, "
                 "how fast, the ground and road under it); when a car gets stuck; what the police do (who is blamed, "
                 "chased, caught, and why a chase ends); what racers and traffic decide (dodge, hold, go around); slow "
                 "frames and pauses; and a last line when the game closes normally - if that line is missing, the game "
                 "crashed.\n\n"
                 "Press F9 when you see something odd: it beeps and marks the moment, and Claude reads what happened "
                 "around it.\n\n"
                 "The files stay on your PC: about 10-20 MB per hour of play (the game's drive, C:) - delete old ones "
                 "any time. Nothing shows on screen (unless you also tick 'last event on screen'). Turn it off when "
                 "you do not need it."),
    "rechud": ("Debug recorder: last event on screen", "Show the recorder's newest line under the top-left stats.",
               "One small yellow line under the top-left stats, in the same font: the newest thing the debug recorder "
               "wrote - police (blame, chase, caught), racer and traffic decisions, your F9 marks. It changes often.\n\n"
               "It needs the debug recorder and the top-left stats (they tick themselves), and it hides with the stats "
               "when you press G. It shows in screen recordings, so untick it for YouTube videos - the log keeps "
               "recording either way."),
}
# extras that start TICKED for an installed state that never knew them (racemod saves known_extras at each Apply)
DEFAULT_ON = ("hairpins",)   # 2026-11-28 player's modal: "Own panel box, on"
# The panel's tabs (player 2026-11-12: themed tabs, every box A-Z by the name shown). Each tab: (title, boxes), each box:
# (box title, extras). An extra in racemod.EXTRAS that no box names lands in "Other extras" on the first tab, so none can vanish.
TABS = (
    ("AI Behavior", (
        ("Racers, traffic and police", ("aigears", "evade", "racergod", "wantedhits", "morepolice", "racers", "policefix",
                                        "view", "trafspread", "carlimit",
                                        "policeeyes", "smartpolice", "policedmg", "smarttraffic", "smartracers",
                                        "hairpins", "racerchase")),)),
    ("Screen", (
        ("Camera and screen", ("birdcam", "camfix", "overlay", "hudkey", "mapicons", "panini", "rpmdial", "shiftbar", "hudfix",
                               "shadows")),)),
    ("Driving Dynamics", (
        ("Your car", ("awdfix", "gravity", "manual", "manpower", "drivetrain", "realcar", "revboost", "airwheels")),
        ("Physics engine", ("fastrays", "rayfast", "fixedstep", "adaptive")))),
    ("Sound", (
        ("Sound", ("carsounds", "engineloop", "newaudio", "echoes", "sirens")),)),
    ("The World", (
        ("World and water", ("hydrolock", "markskeep", "surfaces", "water", "bridgemarks", "kerbs", "tyresmoke", "linger", "waterlevel")),
        ("For World Editor maps (they matter once you Apply world edits)", ("linkpath", "keeplinks", "objup", "natureobj", "plantseed", "tallland")))),
    ("Lighting", (
        ("Night and headlights (what you tuned live with Night Mode, built into game.exe)",
         ("nightlock", "headlights", "hlcars", "milkyway", "darknight", "revlights", "blinkers")),)),
    ("Miscellaneous", (
        ("Everything else", ("racereset", "nodamage", "boardkeep", "boardbridge", "keeplivery", "quietexit", "laa")),
        ("For Claude (debugging)", ("recorder", "rechud")))),
    ("Real-Time", ()),   # 2026-11-28 player: things done LIVE while the game runs, no Apply (realtime.py)
)


def az(names):
    """Rows A-Z by the name the panel shows (case and apostrophes ignored)."""
    return sorted(names, key=lambda n: EXTRA.get(n, (n,))[0].lower().replace("'", ""))


# more value rows under an extra's own row: settings that belong to it but are not extras themselves
SUB_ROWS = {"view": ("trafcars", "trafspawn", "trafdespawn", "trafrender"), "markskeep": ("tmpool", "blpool"), "blinkers": ("blinkflash", "blinksize"), "birdcam": ("birdtilt",)}
# extras shown as radio buttons instead of a tick box: (text, mode or None = the extra off, tip)
RADIO_ROWS = {
    "fastrays": (("Off (shipped)", None, "Every ray loops over every object in the city (or 'Faster physics' does, "
                                         "if ticked)."),
                 ("Check", 2, "The original answers every ray; the new way runs beside it and every difference is "
                              "counted (re-tools\\fastrays_watch.py). Use this first."),
                 ("On", 1, "The new way answers: a ray looks only at the objects near it.")),
    "smartracers": (("Blind (shipped)", None, "The original racers: they swerve at the last moment round the first car "
                                              "on their line and never brake. The chaos."),
                    ("Reckless", 1, "They see cars about 2.5 s ahead and swerve round early - but never lift off."),
                    ("Aware", 2, "They see cars about 2.5 s ahead, swerve round early, and brake when there is no "
                                 "gap. They still race you.")),
}
# extras shown as tick boxes that add up to a mask (racerchase: who the police chase): (text, bit, tip, ready)
MASK_ROWS = {
    "racerchase": (("You", 1, "The police chase you, as in the original game. Untick: they never start chasing you.",
                    True),
                   ("Racers", 2, "A racer that runs over a pedestrian or rams a police car hard is chased like you; "
                                 "caught = out of the race.", True),
                   ("Traffic", 4, "Not yet: it comes once the racers are proven in the game.", False)),
}
MASK_STOCK = {"racerchase": 1}          # this mask = the shipped game = the extra off
# slider settings for valued extras besides the physics rate: label, step, format
VALUE_ROWS = {
    "fastrays": ("Faster rays", 1, "%.0f"),
    "smartracers": ("Racer driving", 1, "%.0f"),
    "racerchase": ("Police chase", 1, "%.0f"),
    "gravity": ("Gravity", 0.01, "%.2f"),
    "waterlevel": ("Water level (metres)", 0.5, "%.1f"),
    "policeeyes": ("Police sight", 5, "%.0f"),
    "evade": ("Evade distance", 5, "%.0f"),
    "milkyway": ("Milky Way brightness", 0.1, "%.1f"),
    "morepolice": ("Police at once", 1, "%.0f"),
    "carlimit": ("Car limit", 8, "%.0f"),
    "boardbridge": ("Margin", 5, "%.0f"),
    "policedmg": ("Police damage x", 1, "%.0f"),
    "echoes": ("Echo strength (%)", 10, "%.0f"),
    "markskeep": ("Marks stay (minutes)", 5, "%.0f"),
    "blinkers": ("Glow when not blinking", 0.05, "%.2f"),
    "birdcam": ("Height", 1, "%.0f"),
    "birdtilt": ("Tilt", 1, "%.0f"),
    "blinkflash": ("Blink brightness", 0.05, "%.2f"),
    "blinksize": ("Corona size", 0.05, "%.2f"),
    "trafcars": ("Traffic cars", 1, "%.0f"),
    "trafspawn": ("Traffic spawn distance", 20, "%.0f"),
    "trafdespawn": ("Traffic despawn distance", 20, "%.0f"),
    "trafrender": ("Traffic render distance", 20, "%.0f"),
    "viewdist": ("Render distance (the whole world)", 200, "%.0f"),
    "physstatic": ("Solid: buildings, trees, rocks within", 10, "%.0f"),
    "physcars": ("Solid: traffic and racers within", 10, "%.0f"),
    "physlamps": ("Solid: streetlights, loose objects within", 10, "%.0f"),
    "tmpool": ("Tyre-mark strips", 64, "%.0f"),
    "blpool": ("Blood splats", 64, "%.0f"),
    "boardkeep": ("Billboard keep distance", 25, "%.0f"),
    "racereset": ("Race reset distance", 25, "%.0f"),
    "nightlock": ("Locked time of day", 0.5, "%.1f"),
    "darknight": ("Night brightness", 0.01, "%.2f"),
    "headlights": ("Headlight brightness", 1, "%.0f"),
    "hlcars": ("Cars with headlights", 1, "%.0f"),
    "manual": ("Gears", 1, "%.0f"),
    "manpower": ("Engine power", 5, "%.0f"),
    "drivetrain": ("Engine power", 5, "%.0f"),
}
VALUE_TIPS = {
    "fov": "How WIDE you see, left to right, in degrees.\n\nStock game: about 113. Higher = you see more "
           "to the sides, but things near the edges get squeezed. 160 is a good wide view; 170 is the "
           "maximum that has been tested.",
    "vfov": "How TALL the view is in the middle of the screen, in degrees.\n\nLower = things in the "
            "middle look bigger and sharper. Higher = more sky and road visible, but the sides get "
            "stretched more.\n\nThe allowed range depends on the width: the slider adjusts itself.",
    "scale": "Supersampling: the 3D world is drawn bigger than your screen and then shrunk down, for "
             "smooth, sharp edges.\n\n1.00 = off (fastest). 2.00 = 4 times the pixels (sharp; your RTX "
             "handles it easily). 4.00 = 16 times the pixels: the sharpest middle of the screen, but "
             "heavy - the graphics card may become the limit and FPS can drop a lot. The far left and "
             "right edges gain little above about 2.5. In between works too.",
    "arrow": "Where the race arrow sits: % of the way from the middle of the screen to the top.\n\n82 = the default, a little above the original game's 75. It stays at this place whatever width or height you give Panini (before, it sank lower the wider the view). In every view, the bird's-eye too.",
    "chase": "How far the chase camera sits behind your car.\n\n1.00 = the stock distance. Lower = "
             "closer, so your car looks bigger. 0.84 makes the car look the same size as in the "
             "original game, with the wide lens.",
    "waterlevel": "How high the sea stands, in metres. 6.4 = the original game.\n\n0 = drought: the rivers run dry and you can drive the "
                  "sea bed. 11 = flooded shores, about half the map is water but the roads mostly hold. 16 = sunken: most of the "
                  "map is gone and about half the roads are under water, and the opening scene may never finish because the car "
                  "floats away. 30 = only the hills are left.\n\nTraffic, races and police do not know about the water: they drive "
                  "into it. Cars float and do not die. Roads you placed on water, and bridges, were built for 6.4 m, so they end up "
                  "under water or high and dry.",
    "gravity": "How strong gravity is, in m/s2.\n\n10 = the original game (Earth). 1.62 = the Moon. "
               "3.71 = Mars. 24.8 = Jupiter.",
    "policeeyes": "How close (in metres) a police car must be to notice you and start a chase - if you "
                  "are wanted.\n\nOriginal game: 40 m. Police only exist up to about 160 m from you, "
                  "so higher would do nothing.",
    "milkyway": "How bright the Milky Way is at full night.\n\n1.0 = full strength (the maximum). Lower is "
                "subtler.",
    "evade": "Your wanted level starts dropping once every chasing police car is farther than this "
             "(in metres).\n\nOriginal game: 60 m. Default here: 80 m.",
    "boardkeep": "How far (in metres) you can get from a race billboard before the game removes it."
                 "\n\nOriginal game: 175 m. Things are drawn up to 1000 m, so at 175 you can see it vanish. "
                 "Default here: 175 m (= original; bigger means fewer new race offers).",
    "racereset": "How far (in metres) you may get from your next route point in a race before the game "
                 "puts you back on the line.\n\nOriginal game: 24 m. Default here: 150 m. 2000 = practically off.",
    "nightlock": "The hour the clock is frozen at.\n\n0 = midnight (the default). 6 = dawn. 12 = noon. "
                 "18 = dusk.",
    "darknight": "How bright the night is.\n\n0.22 = what you tuned live (dark, full moon). Higher = "
                 "brighter, still in the realistic moon colour.",
    "headlights": "How strong the headlight beams are.\n\n40 = what you tuned live. Higher = brighter "
                  "beams on everything they hit.",
    "hlcars": "How many of the nearest cars light the world (yours always counts).\n\nMore = more real, "
              "but costs FPS in busy streets. 16 = the most.",
    "drivetrain": "100 % = realistic engines (strong mid-range). 0 % = never stronger than the original car. "
                  "Top speed is the same either way.",
    "manpower": "100 % = realistic (strong mid-range). 0 % = never stronger than the original car. "
                "Top speed is the same either way.",
    "manual": "How many forward gears the gearbox has.\n\n5 = a normal car. 4 = longer gears (fewer shifts). "
              "6 = closer gears (more shifts, the engine stays nearer its best revs).",
    "markskeep": "How many minutes tyre marks and blood splats stay at full colour before they fade.\n\n"
                 "The original game: about 6-10 seconds.",
    "blinkers": "How bright the amber corner lamps glow while a car is NOT signalling, times the original "
                "game's glow.\n\n1.00 = exactly the original 'always on' look, 0 = dark. 1.00 = what you chose "
                "(the original glow; only the blink is brighter).",
    "birdcam": "How high above your car the bird's-eye view sits, in metres.\n\n15 = the default: high enough to see the junctions around you. Higher shows more of the city, but your car gets smaller. The car stays at the same place on the screen.",
    "birdtilt": "How steeply the bird's-eye view looks down, in degrees.\n\n47 = the default: you see the road far ahead. 85 = almost straight down, like old top-down racers; 20 = a flat view from far behind.",
    "blinkflash": "How bright a turn signal's flash is, times the original game's glow.\n\n1.00 = the "
                  "original brightness, 2.50 = what you chose (the maximum: the blink clearly stands out). At night the colour is capped at full amber.",
    "blinksize": "How big the amber lamps' glow (corona) is, times the original game's size.\n\n1.00 = the "
                 "original, 1.50 = a bit bigger. It takes effect when the game loads the cars.",
    "boardbridge": "How far from a bridge (its deck and piers, seen from above) a race billboard or a race finish must stay, in metres (0..60; 60 = the game's own margin).",
    "carlimit": "How many cars the game can hold at once, all kinds together (64..256, the game had 64). Set it at least 4 above Traffic cars, plus room for race opponents and police.",
    "trafcars": "How many traffic cars the game keeps around you in a busy place, your own car included (10..252, normal 60). Quiet places (forest, countryside) get fewer, as the map says. Race opponents come on top.\n\nAbove 60 needs More cars (with its Car limit at least 4 above this); without it the game stops at 64 cars in all.",
    "trafspawn": "How far from the camera new traffic cars start, in metres (60..1024, normal 140).\n\nThe game can only hold 60 "
                 "cars, however far this goes: a wider circle spreads them thinner, so your own streets get emptier. As a "
                 "guide, measured with the camera parked in the city: normally about 50 of the 60 are within 140 m of you, at "
                 "300 m about 28, at 1024 m only 1 to 4. "
                 "After loading, cars also need time to drive in from that far.",
    "trafdespawn": "How far from the camera traffic cars are removed, in metres (80..1100, normal 160).\n\nIt has to stay 20 m "
                   "beyond the spawn distance, otherwise new cars would be deleted at once: if you set it lower, Apply "
                   "raises it for you and says so in the log.",
    "trafrender": "How far you can see traffic cars, body and lights, in metres (60..1100, normal 150). They fade out over the "
                  "last 10 m.\n\nKeep it at or below the despawn distance, or cars vanish in plain sight. Keep it below "
                  "the spawn distance if you don't want to see cars appear (they do fade in over a second).",
    "viewdist": "How far you can see the world, in metres (600..2400 in steps of 200, normal 1600; the original game: 600)."
                "\n\nEverything follows it: the land and its city blocks, buildings, trees, the far end of the view and the "
                "fog (it starts at three quarters of it, never later than 1200 m). Higher = more to draw: lower FPS and more "
                "memory. 1600 is what you have played with; above it is untested - go one step at a time. 2400 m shows the "
                "whole map.",
    "physstatic": "How far from the camera buildings, the city blocks, trees and rocks are SOLID, in metres (20..600, normal "
                  "250; the original game: 20).\n\nBeyond it, traffic and racers drive straight through them (you are "
                  "always close enough). Higher = more solid things for the physics to check every frame: it costs CPU. "
                  "Traffic only lives as far as its despawn distance; racers can be anywhere.",
    "physcars": "How far from the camera traffic cars and racers are SOLID, in metres (20..600, normal 250; the original "
                "game: 20).\n\nBeyond it a car has no body and drives through buildings and other cars. Police cars are "
                "always solid (the game's own rule), and so is any car touching a bridge or another car.",
    "physlamps": "How far from the camera streetlights and loose objects (chairs, tables, ramps, race billboards) are SOLID, "
                 "in metres (20..600, normal 160; the original game: 20).\n\nBeyond it cars pass through them. One group, "
                 "as you asked on 2026-09-26 ('make the loose objects the same as streetlights').",
    "tmpool": "How many tyre-mark strips the game keeps at once (one strip = one wheel's skid, until it "
              "lifts or jumps).\n\nThe original game: 64. When all are used, the oldest one is reused. More "
              "strips cost memory only as they fill up (16384 = up to 55 MB); the game only draws the ones on "
              "screen. Steps of 64.",
    "blpool": "How many blood splats the game keeps at once.\n\nThe original game: 512. When all are used, the "
              "oldest one is reused. All splats are drawn every frame, so very high values cost a little "
              "speed. 8192 is the limit (the graphics card's 16-bit vertex numbers). Steps of 64.",
    "echoes": "How loud the echoes are.\n\n100 % = the real thing: a wall gives back nearly all the sound, a hill about half. 200 % = twice as loud (+6 dB), 400 % = four times (+12 dB): louder than real, easy to hear even on laptop speakers - but never louder than the sound itself. 0 % = no echoes at all, but engines are still heard to 100 m and muffled behind buildings. Steps of 10.",
    "policedmg": "How many times as hard every crash hits a police car.\n\n1 = the original game, 2 = "
                 "wrecked in about half the hits, 3 = about a third.",
    "morepolice": "The most police cars allowed around you at the same time.\n\nThe original game "
                  "meant 4 (but its bug made it 4 per race). More = busier chases.",
    "hz": "How many times per second the physics is calculated.\n\nHigher = more precise crashes, but "
          "it costs CPU. If it's too high for your CPU, the FPS collapses in busy areas (144 dropped the "
          "city centre to 17 FPS). 60 is tested and smooth. Below about 30 the physics gets coarser "
          "than the original game.",
}
LEVEL_TIPS = {
    1: "mild - races feel normal, the routes are just different.",
    2: "twisty - random race length, a few U-turns.",
    3: "wild - always long races, about 10 U-turns.",
    4: "insane - like wild, and the scenery can reshuffle as you drive.",
    5: "anarchy - about 20 U-turns, frantic zig-zags on a few streets.",
    6: "chaos - U-turns and random lengths, with the original game's route bug switched ON (rare "
       "straight lines across water). Long races can crash the game.",
    7: "chaos leap - chaos plus deliberate straight-line leaps between roads. Safe: it can't crash.",
}


# ---------------------------------------------------------------- is OUR game.exe running?
class PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [("dwSize", wt.DWORD), ("cntUsage", wt.DWORD), ("th32ProcessID", wt.DWORD),
                ("th32DefaultHeapID", ctypes.c_size_t), ("th32ModuleID", wt.DWORD),
                ("cntThreads", wt.DWORD), ("th32ParentProcessID", wt.DWORD),
                ("pcPriClassBase", ctypes.c_long), ("dwFlags", wt.DWORD), ("szExeFile", wt.WCHAR * 260)]


EDITOR_EXE = r"D:\Projects Overflow\City Racing Editor\game.exe"     # the World Editor's own copy of the game


def game_running(path=None):
    """True when THIS install's game.exe (or the game.exe at `path`) runs (the other GameTop games also call theirs game.exe).
    A game.exe whose path can't be read counts as ours - the safe side. If the Windows calls fail,
    racemod's name-only check decides."""
    try:
        k32 = ctypes.windll.kernel32
        k32.CreateToolhelp32Snapshot.restype = wt.HANDLE
        k32.OpenProcess.restype = wt.HANDLE
        snap = k32.CreateToolhelp32Snapshot(0x2, 0)
        if not snap or snap == wt.HANDLE(-1).value:
            raise OSError("no snapshot")
        e = PROCESSENTRY32W()
        e.dwSize = ctypes.sizeof(e)
        pids = []
        ok = k32.Process32FirstW(snap, ctypes.byref(e))
        while ok:
            if e.szExeFile.lower() == "game.exe":
                pids.append(e.th32ProcessID)
            ok = k32.Process32NextW(snap, ctypes.byref(e))
        k32.CloseHandle(snap)
        want = os.path.normcase(os.path.abspath(path or racemod.GAME))
        for pid in pids:
            h = k32.OpenProcess(0x1000, False, pid)            # PROCESS_QUERY_LIMITED_INFORMATION
            if not h:
                return True
            buf = ctypes.create_unicode_buffer(1024)
            n = wt.DWORD(1024)
            got = k32.QueryFullProcessImageNameW(wt.HANDLE(h), 0, buf, ctypes.byref(n))
            k32.CloseHandle(wt.HANDLE(h))
            if not got or os.path.normcase(buf.value) == want:
                return True
        return False
    except Exception:
        return racemod.game_running()


# ---------------------------------------------------------------- widgets
class Tip:
    """A hover tooltip."""
    def __init__(self, widget, text, wrap=440):
        self.w, self.text, self.wrap, self.top, self.job = widget, text, wrap, None, None
        widget.bind("<Enter>", self._enter, add="+")
        widget.bind("<Leave>", self._hide, add="+")
        widget.bind("<ButtonPress>", self._hide, add="+")

    def _enter(self, e):
        self._hide()
        self.job = self.w.after(450, self._show)

    def _show(self):
        text = self.text() if callable(self.text) else self.text
        if not text:
            return
        self.top = t = tk.Toplevel(self.w)
        t.wm_overrideredirect(True)
        t.attributes("-topmost", True)
        tk.Label(t, text=text, justify="left", wraplength=self.wrap, background=TIP_COLOURS[0],
                 foreground=TIP_COLOURS[1], relief="solid", borderwidth=1, font=("Segoe UI", 9),
                 padx=8, pady=6).pack()
        t.update_idletasks()
        x = self.w.winfo_pointerx() + 16
        y = self.w.winfo_pointery() + 18
        x = min(x, self.w.winfo_screenwidth() - t.winfo_reqwidth() - 8)
        if y + t.winfo_reqheight() > self.w.winfo_screenheight() - 40:
            y = self.w.winfo_pointery() - t.winfo_reqheight() - 12
        t.wm_geometry(f"+{x}+{y}")

    def _hide(self, e=None):
        if self.job:
            self.w.after_cancel(self.job)
            self.job = None
        if self.top:
            self.top.destroy()
            self.top = None


class RadioControl:
    """Radio buttons for an extra with modes (smartracers: Blind / Reckless / Aware). The first button is the extra
    OFF (its tick variable False), the others ON with that mode. Speaks ValueControl's language (set / value / valid,
    ghost, entry, var) so saving, comparing and applying treat it like a slider; it follows its tick variable, so when
    another row unticks it (a needed extra switched off) the buttons show Blind."""

    class _NoEntry:
        def configure(self, **kw):
            pass

    def __init__(self, check, choices, on_change):
        self.check, self.on_change = check, on_change
        self.mode = next(m for _, m, _ in choices if m is not None)
        self.var = tk.StringVar(value="off")
        self.ghost, self.entry, self.lbl = False, RadioControl._NoEntry(), None
        check.trace_add("write", lambda *a: self._show())

    def _show(self):
        self.var.set(str(int(self.mode)) if self.check.get() else "off")

    def picked(self):
        v = self.var.get()
        if v == "off":
            self.check.set(False)
        else:
            self.mode = int(v)
            self.check.set(True)
        self.on_change()

    def set(self, v):
        if v is not None:
            self.mode = int(round(float(v)))
        self._show()

    def value(self):
        return float(self.mode)

    def valid(self):
        return True


class MaskControl:
    """Tick boxes that add up to one number (racerchase: 1 you, 2 racers, 4 traffic). The extra is ON unless the
    boxes say the shipped game (MASK_STOCK). Speaks ValueControl's language like RadioControl; the mask is
    remembered while the extra is off, and the boxes follow the extra's tick variable (a needed extra unticked ->
    they show the shipped game)."""

    def __init__(self, check, choices, stock, on_change):
        self.check, self.stock, self.on_change = check, stock, on_change
        self.bits = [b for _, b, _, _ in choices]
        self.mode = sum(b for _, b, _, ready in choices if ready)
        self.vars = {b: tk.BooleanVar(value=False) for b in self.bits}
        self.ghost, self.entry, self.lbl = False, RadioControl._NoEntry(), None
        self._quiet = False
        check.trace_add("write", lambda *a: self._show())

    def _show(self):
        m = self.mode if self.check.get() else self.stock
        self._quiet = True
        for b, v in self.vars.items():
            v.set(bool(m & b))
        self._quiet = False

    def picked(self):
        if self._quiet:
            return
        m = sum(b for b, v in self.vars.items() if v.get())
        if m == self.stock:
            self.check.set(False)
        else:
            self.mode = m
            self.check.set(True)
        self.on_change()

    def set(self, v):
        if v is not None:
            self.mode = int(round(float(v)))
        self._show()

    def value(self):
        return float(self.mode)

    def valid(self):
        return True


class ValueControl:
    """A slider and a text box for one bounded number, kept in step with each other. An empty text
    box shows the default in grey ghost text and means "use the default"."""
    def __init__(self, parent, row, label, lo, hi, step, fmt, default, unit, tip, on_change):
        self.lo, self.hi, self.step, self.fmt = lo, hi, step, fmt
        self.default, self.unit, self.on_change = default, unit, on_change
        self.ghost, self._quiet, self.multiple = False, False, None
        self.lbl = ttk.Label(parent, text=label)
        self.lbl.grid(row=row, column=0, sticky="e", padx=(24, 6), pady=1)
        self.scale = ttk.Scale(parent, from_=lo, to=hi, orient="horizontal", length=240,
                               command=self._slid)
        self.scale.grid(row=row, column=1, sticky="w", pady=1)
        self.var = tk.StringVar()
        self.entry = tk.Entry(parent, width=8, textvariable=self.var, justify="right",
                              font=("Segoe UI", 10), relief="solid", borderwidth=1)
        self.entry.grid(row=row, column=2, sticky="w", padx=6, pady=1)
        self.rng = ttk.Label(parent, text="", style="Small.TLabel")
        self.rng.grid(row=row, column=3, sticky="w", pady=1)
        self.entry.bind("<FocusIn>", self._focus_in)
        self.entry.bind("<FocusOut>", self._focus_out)
        self.entry.bind("<KeyRelease>", self._typed)
        for w in (self.lbl, self.scale, self.entry, self.rng):
            Tip(w, lambda: f"{tip}\n\nRange {self.fmt % self.lo} to {self.fmt % self.hi}, default "
                           f"{self.fmt % self.default_value()}. Drag the slider or type a number; "
                           f"an empty box = the default.")
        self._label()

    def default_value(self):
        return self.default() if callable(self.default) else self.default

    def _label(self):
        self.rng.configure(text=f"{self.unit}  ({self.fmt % self.lo} - {self.fmt % self.hi}, "
                                f"default {self.fmt % self.default_value()})")

    def _snap(self, v):
        v = round(round(float(v) / self.step) * self.step, 6)
        return min(max(v, self.lo), self.hi)

    def _set_scale(self, v):
        self._quiet = True
        try:
            self.scale.set(min(max(v, self.lo), self.hi))
        finally:
            self._quiet = False

    def _show_ghost(self):
        self.ghost = True
        self.var.set(self.fmt % self.default_value())
        self.entry.configure(fg=GHOST, bg=OK_BG)
        self._set_scale(self.default_value())

    def _ink(self):
        self.ghost = False
        self.entry.configure(fg=INK)

    def _focus_in(self, e):
        if self.ghost:
            self.var.set("")
            self._ink()

    def _focus_out(self, e):
        if not self.var.get().strip():
            self._show_ghost()
            self.on_change()

    def _typed(self, e):
        if self.ghost:
            self._ink()
        v = self._parse()
        ok = self._ok(v)
        self.entry.configure(bg=OK_BG if ok or not self.var.get().strip() else BAD_BG)
        if ok:
            self._set_scale(v)
        self.on_change()

    def _slid(self, v):
        if self._quiet:
            return
        v = self._snap(v)
        self._ink()
        self.var.set(self.fmt % v)
        self.entry.configure(bg=OK_BG)
        self.on_change()

    def _parse(self):
        t = self.var.get().strip().replace(",", ".")
        try:
            return float(t)
        except ValueError:
            return None

    def set(self, v):
        if v is None:
            self._show_ghost()
            return
        self._ink()
        self.var.set(self.fmt % v)
        self.entry.configure(bg=OK_BG)
        self._set_scale(v)

    def set_range(self, lo, hi):
        """New limits (the vertical FOV follows the width). A typed value outside them is pulled in."""
        self.lo, self.hi = lo, hi
        self.scale.configure(from_=lo, to=hi)
        self._label()
        if self.ghost:
            self._show_ghost()
            return
        v = self._parse()
        if v is not None and not lo <= v <= hi:
            self.set(min(max(v, lo), hi))
        elif v is not None:
            self._set_scale(v)

    def value(self):
        """The number to use: the default when empty, None when it isn't a number."""
        if self.ghost or not self.var.get().strip():
            return float(self.default_value())
        return self._parse()

    def valid(self):
        return self._ok(self.value())

    def _ok(self, v):
        """in range, and a whole multiple of `multiple` when set (the pool sizes: steps of 64)"""
        return v is not None and self.lo - 1e-9 <= v <= self.hi + 1e-9 and \
            (not self.multiple or abs(v / self.multiple - round(v / self.multiple)) < 1e-9)


# ---------------------------------------------------------------- the window
class ChangedBox:
    """The "Changed:" list (player 2026-11-28): where the Log used to be (bottom left), 3 per row - 1 on the left, 2 in
    the centre, 3 on the right - and rows go DOWN (it scrolls when long), so it never widens or grows the window.
    cget("text") gives the plain text, like the Label it replaced (the panel checks read it)."""

    def __init__(self, parent, title=None):
        self.text, self.items, self.title = "", [], title
        self.t = tk.Text(parent, height=8, width=1, wrap="none", font=("Segoe UI", 9), state="disabled",
                         relief="flat", borderwidth=0, highlightthickness=0, cursor="arrow", padx=6, pady=4)
        sb = ttk.Scrollbar(parent, command=self.t.yview)
        self.t.configure(yscrollcommand=sb.set)
        sb.pack(side="right", fill="y")
        self.t.pack(fill="both", expand=True)
        self.t.tag_configure("head", font=("Segoe UI", 9, "bold"))
        self.t.tag_configure("none", font=("Segoe UI", 9, "italic"))
        self.t.bind("<Configure>", self._tabs)
        self._draw()

    def _tabs(self, e=None):
        w = self.t.winfo_width() - 2 * 6          # minus padx
        if w > 40:
            self.t.configure(tabs=(w // 3, "left", 2 * w // 3, "left"))   # 3 left-aligned columns

    def cget(self, key):
        return self.text if key == "text" else self.t.cget(key)

    def set_items(self, items):
        items = list(items)
        if items == self.items:
            return
        self.items = items
        rows = ["\t".join(f"{i + j + 1}. {x}" for j, x in enumerate(items[i:i + 3])) for i in range(0, len(items), 3)]
        self.text = ("Changed:\n" + "\n".join(rows)) if items else ""
        self._draw()

    def _draw(self):
        t = self.t
        t.configure(state="normal")
        t.delete("1.0", "end")
        if self.text:
            t.insert("end", self.text.partition("\n")[2])      # "Changed:" is the box's yellow title
        else:
            t.insert("end", "Nothing changed since the last Apply.", "none")
        t.configure(state="disabled")

    def theme(self, T):
        self.t.configure(background=T["log_bg"], foreground=T["log_fg"])
        self.t.tag_configure("head", foreground=T["warn"])
        if self.title is not None:
            self.title.configure(foreground=T["warn"], background=T["bg"] or ttk.Style(self.t).lookup(
                "TLabelframe", "background") or "SystemButtonFace")
        self.t.tag_configure("none", foreground=T["small"])


class Panel(tk.Tk):
    def __init__(self):
        super().__init__()
        self.title("City Racing RE Project - Control Panel")
        self.minsize(1000, 600)
        self.q = queue.Queue()
        self.busy = False
        self.running = None
        self._loading = True
        self.check, self.inst, self.v_extra, self.cbs = {}, {}, {}, {}
        self.cs_box = {}
        self._ticks = set()
        self.custom_chaos = None
        prefs = load_prefs()
        self.dark = tk.BooleanVar(value=prefs.get("dark", windows_dark()))
        self.T = THEMES["light"]
        self._styles()
        self._build()
        self.apply_theme()
        self.load_saved(fresh=True)
        self.refresh_installed()
        self._fit_screen()
        threading.Thread(target=self._watch_game, daemon=True).start()
        self.after(50, self._pump)
        self.after(400, self._tick)

    def _styles(self):
        st = ttk.Style(self)
        try:
            st.theme_use("vista")
        except tk.TclError:
            pass
        st.configure("Title.TLabel", font=("Segoe UI", 14, "bold"))
        st.configure("Name.TCheckbutton", font=("Segoe UI", 10, "bold"))
        st.configure("Small.TLabel", font=("Segoe UI", 9), foreground="#555555")
        st.configure("Apply.TButton", font=("Segoe UI", 10, "bold"))

    # ---------- layout
    def _build(self):
        pad = dict(padx=8, pady=3)
        top = ttk.Frame(self)
        top.pack(fill="x", **pad)
        ttk.Label(top, text="City Racing RE Project", style="Title.TLabel").pack(side="left")
        ttk.Label(top, text="   hover anything for an explanation", style="Small.TLabel").pack(side="left")
        self.game_lbl = tk.Label(top, text="checking the game...", font=("Segoe UI", 10, "bold"))
        self.game_lbl.pack(side="right")
        dm = ttk.Checkbutton(top, text="Dark mode", variable=self.dark, command=self._toggle_dark)
        dm.pack(side="right", padx=14)
        Tip(dm, "Dark colours for this window. Remembered for next time.")
        Tip(self.game_lbl, "The panel checks every 2 seconds whether City Racing is running. Changes "
                           "to game.exe can only be applied while the game is closed.")
        self.exe_lbl = ttk.Label(self, text="", style="Small.TLabel")
        self.exe_lbl.pack(fill="x", padx=10)
        Tip(self.exe_lbl, "The game.exe that is installed right now: a short fingerprint of the file, "
                          "its size, and when it was last written.")

        nb = self.nb = ttk.Notebook(self)
        nb.pack(fill="both", expand=True, **pad)
        self._scrollers = []
        pages = {}
        for title, _boxes in TABS:
            pg = ttk.Frame(nb)
            nb.add(pg, text=f"  {title}  ")
            pages[title] = self._scroll_page(pg)
        tab2 = ttk.Frame(nb)
        nb.add(tab2, text="  What it looks like  ")
        self._build_pictures(tab2)
        tab1 = pages[TABS[0][0]]

        # race routes
        rf = ttk.LabelFrame(tab1, text="Race routes")
        rf.pack(fill="x", **pad)
        self.race_mode = tk.StringVar(value="stock")
        rb1 = ttk.Radiobutton(rf, text="Stock routes (chaos OFF) - the game as it was meant to be",
                              variable=self.race_mode, value="stock", command=self._changed)
        rb1.grid(row=0, column=0, columnspan=2, sticky="w", padx=6, pady=2)
        Tip(rb1, "Races use the original route generator, exactly like the unmodified game - "
                 "including its very rare weird route (a straight line over water).")
        rbf = ttk.Radiobutton(rf, text="Stock routes + A* fix - the same races, without the old route bug",
                              variable=self.race_mode, value="fix", command=self._changed)
        rbf.grid(row=1, column=0, columnspan=2, sticky="w", padx=6, pady=2)
        Tip(rbf, "Races, traffic and people use the original route generator with ONE change: the 2005 "
                 "route-finder bug is fixed (racemod 'astarfix', the same fix every chaos level except 6 "
                 "carries).\n\n"
                 "The bug: when the route finder cannot reach its goal it leaves the LAST race's route in "
                 "the buffer, so the next race line runs across the city to an old spot and back (the rare "
                 "straight line over water). On the shipped map that almost never happens; on an edited "
                 "map with unreachable red boxes (tool 9 islands, cliff roads) it can happen much more often, "
                 "and a long race can then overflow the route buffer.\n\n"
                 "With the fix the routes are the same as stock wherever stock works (checked on the "
                 "game's own code). Recommended with 'AI follows my links'.")
        rb2 = ttk.Radiobutton(rf, text="Chaos:", variable=self.race_mode, value="chaos",
                              command=self._changed)
        rb2.grid(row=2, column=0, sticky="w", padx=6, pady=2)
        levels_tip = ("Our 'cursed' race generator: routes can U-turn, loop back on themselves and "
                      "vary wildly in length. Pick how wild:\n\n"
                      + "\n".join(f"{n}  {t}" for n, t in LEVEL_TIPS.items()))
        Tip(rb2, levels_tip)
        self.levels = [f"{n} - {v[0]}" for n, v in racemod.LEVELS.items()]
        self.level_box = ttk.Combobox(rf, values=self.levels, state="readonly", width=46)
        self.level_box.grid(row=2, column=1, sticky="w", pady=2)
        self.level_box.bind("<<ComboboxSelected>>",
                            lambda e: (self.race_mode.set("chaos"), self._changed()))
        Tip(self.level_box, levels_tip)

        # extras, tab by tab
        placed = {n for _t, boxes in TABS for _b, names in boxes for n in names}
        other = [n for n in racemod.EXTRAS if n not in placed]
        for title, boxes in TABS:
            page = pages[title]
            if other and title == TABS[0][0]:
                boxes = boxes + (("Other extras", tuple(other)),)
            for box, names in boxes:
                bf = ttk.LabelFrame(page, text=box)
                bf.pack(fill="x", **pad)
                self._extra_rows(bf, az([n for n in names if n in racemod.EXTRAS]))
                if box == "World and water":
                    world_box = bf
        self._build_calc(pages["Screen"])
        # the 4 distance sliders (2026-11-28; built by `view`, which stays ticked): where they belong, not under traffic
        vb = ttk.LabelFrame(pages["Screen"], text="View distance")
        vb.pack(fill="x", **pad)
        vf = ttk.Frame(vb)
        vf.pack(fill="x", padx=6, pady=3)
        self._valued_row(vf, "viewdist")
        r0 = world_box.grid_size()[1]          # the 3 collision sliders at the bottom of "World and water" (player 11-28)
        ttk.Label(world_box, text="Solid around you (collision distances):",
                  font=("Segoe UI", 10, "bold")).grid(
            row=r0, column=0, columnspan=3, sticky="w", padx=6, pady=(8, 0))
        sf = ttk.Frame(world_box)
        sf.grid(row=r0 + 1, column=0, columnspan=3, sticky="w", padx=6, pady=(0, 4))
        for i, n in enumerate(("physstatic", "physcars", "physlamps")):
            self._valued_row(sf, n, i)
        ttk.Label(pages["Lighting"], style="Small.TLabel", wraplength=900, justify="left",
                  text="Tick what you want and press Apply - then Night Mode (live).bat is not needed any more "
                       "(the live Headlight Sliders still work on top while the game runs). All of them were "
                       "checked in the emulator against the game's own code; the headlight code itself is the "
                       "live v15c you played with. The headlight shader compiles when the first night frame "
                       "is drawn, so the very first night frame can stutter for a moment."
                  ).pack(fill="x", padx=12, pady=4)
        self._build_realtime(pages["Real-Time"])
        for title in (t for t, _b in TABS if t not in ("Lighting", "Real-Time")):
            ttk.Label(pages[title], style="Small.TLabel", wraplength=900, justify="left",
                      text="Every extra is OFF until you tick it and press Apply. Each one was tested in an "
                           "emulator against the game's own code first - try new ones one at a time. Untick + "
                           "Apply puts it back exactly as before."
                      ).pack(fill="x", padx=12, pady=4)
        self._build_actions(pad)

    def _scroll_page(self, page):
        """A tab whose contents scroll (mouse wheel or scrollbar), so the window still fits on the
        screen when a tab gets many rows. Returns the frame to put the tab's contents in."""
        c = tk.Canvas(page, highlightthickness=0, borderwidth=0, yscrollincrement=20)
        sb = ttk.Scrollbar(page, command=c.yview)
        c.configure(yscrollcommand=sb.set)
        c.pack(side="left", fill="both", expand=True)
        inner = ttk.Frame(c)
        item = c.create_window(0, 0, window=inner, anchor="nw")

        def fit(_e=None):
            c.configure(scrollregion=(0, 0, inner.winfo_reqwidth(), inner.winfo_reqheight()),
                        width=inner.winfo_reqwidth())
            if inner.winfo_reqheight() > c.winfo_height() + 1:
                if not sb.winfo_ismapped():
                    sb.pack(side="right", fill="y", before=c)
            elif sb.winfo_ismapped():
                sb.pack_forget()
                c.yview_moveto(0)
        inner.bind("<Configure>", fit)
        c.bind("<Configure>", lambda e: (c.itemconfigure(item, width=e.width), fit()))
        self._scrollers.append((c, inner))
        return inner

    def _snap_work(self):
        """Once shown: move/size so the VISIBLE frame is exactly the work area (corrects the first guess)."""
        vis, outer = self._frame_rects()
        if vis is None:
            return
        wl, wtop, wr, wb = self._work_area()
        dw, dh = (wr - wl) - (vis[2] - vis[0]), (wb - wtop) - (vis[3] - vis[1])
        dx, dy = wl - vis[0], wtop - vis[1]
        if dw or dh or dx or dy:
            self.geometry(f"{self.winfo_width() + dw}x{self.winfo_height() + dh}+{outer[0] + dx}+{outer[1] + dy}")

    def _wheel(self, e):
        w = self.winfo_containing(e.x_root, e.y_root)
        for c, inner in self._scrollers:
            if w is not None and str(w).startswith(str(c)) and inner.winfo_reqheight() > c.winfo_height():
                c.yview_scroll(-3 if e.delta > 0 else 3, "units")

    def _work_area(self):
        """The screen minus the taskbar (Windows' work area), in real pixels."""
        r = wt.RECT()
        if ctypes.windll.user32.SystemParametersInfoW(0x30, 0, ctypes.byref(r), 0):     # SPI_GETWORKAREA
            return r.left, r.top, r.right, r.bottom
        return 0, 0, self.winfo_screenwidth(), self.winfo_screenheight() - 48

    def _frame_rects(self):
        """(visible frame, outer window) rectangles: Windows 10/11 windows have invisible borders, the visible
        frame is DWM's extended frame bounds. None, None if not measurable."""
        try:
            hwnd = int(self.wm_frame(), 16)
            o, v = wt.RECT(), wt.RECT()
            ctypes.windll.user32.GetWindowRect(hwnd, ctypes.byref(o))
            if ctypes.windll.dwmapi.DwmGetWindowAttribute(hwnd, 9, ctypes.byref(v), ctypes.sizeof(v)) != 0:
                v = o
            return (v.left, v.top, v.right, v.bottom), (o.left, o.top, o.right, o.bottom)
        except Exception:
            return None, None

    def _fit_screen(self):
        """Fill the work area EXACTLY (player 11-28: "fit perfectly for this 1080p screen and aware of the taskbar"):
        the left side keeps its width, the Log on the right takes the rest, the tabs scroll to fit the height."""
        self.update()                                    # shown: the real frame can be measured
        wl, wtop, wr, wb = self._work_area()
        vis, outer = self._frame_rects()
        cw, ch = self.winfo_width(), self.winfo_height()
        if vis is None or cw <= 1:
            nc_w, nc_h, ox, oy = 2, 32, 0, 0             # a guess; _snap_work corrects it
        else:
            nc_w, nc_h = (vis[2] - vis[0]) - cw, (vis[3] - vis[1]) - ch
            ox, oy = vis[0] - outer[0], vis[1] - outer[1]
        W, H = (wr - wl) - nc_w, (wb - wtop) - nc_h
        other = self.winfo_reqheight() - max(self.nametowidget(t).winfo_reqheight() for t in self.nb.tabs())
        h = max(220, H - other)
        for c, _ in self._scrollers:
            c.configure(height=h)
        self.update_idletasks()
        over = self.winfo_reqheight() - H                # never taller than the work area
        if over > 0:
            for c, _ in self._scrollers:
                c.configure(height=max(220, h - over))
        self.geometry(f"{W}x{H}+{wl - ox}+{wtop - oy}")
        self.after(300, self._snap_work)
        self.bind_all("<MouseWheel>", self._wheel)
        self.unbind_class("TCombobox", "<MouseWheel>")   # scrolling over a dropdown must not change it

    def _extra_rows(self, ef, names):
        ef.columnconfigure(1, weight=1)
        r = 0
        for name in names:
            title, short, long = EXTRA.get(name, (name, "", ""))
            if name in RADIO_ROWS:
                self._radio_row(ef, r, name, title, short, long)
                r += 1
                continue
            if name in MASK_ROWS:
                self._mask_row(ef, r, name, title, short, long)
                r += 1
                continue
            v = tk.BooleanVar()
            self.check[name] = v
            cb = self.cbs[name] = ttk.Checkbutton(ef, text=title, variable=v, style="Name.TCheckbutton",
                                                  command=self._changed)
            cb.grid(row=r, column=0, sticky="w", padx=6, pady=(3, 0))
            dl = ttk.Label(ef, text=short, style="Small.TLabel")
            dl.grid(row=r, column=1, sticky="w", pady=(3, 0))
            il = ttk.Label(ef, text="", style="Small.TLabel", width=24)
            il.grid(row=r, column=2, sticky="e", padx=6, pady=(3, 0))
            for w in (cb, dl):
                Tip(w, long)
            Tip(il, "What the installed game.exe has right now. 'installed: other values' means this "
                    "extra is in game.exe, but built with different settings than the saved ones.")
            self.inst[name] = il
            r += 1
            if name in ("panini", "fixedstep", "carsounds") or name in VALUE_ROWS or name in SUB_ROWS:
                sub = ttk.Frame(ef)
                sub.grid(row=r, column=0, columnspan=3, sticky="w", pady=(0, 3))
                if name == "panini":
                    self._panini_rows(sub)
                elif name == "fixedstep":
                    self._fixed_rows(sub)
                elif name == "carsounds":
                    self._carsound_rows(sub)
                else:
                    if name in VALUE_ROWS:
                        self._valued_row(sub, name)
                    for i, extra in enumerate(SUB_ROWS.get(name, ()), 1):
                        self._valued_row(sub, extra, i)
                r += 1

    def _radio_row(self, ef, r, name, title, short, long):
        v = tk.BooleanVar()
        self.check[name] = v
        ctl = self.v_extra[name] = RadioControl(v, RADIO_ROWS[name], self._changed)
        f = self.cbs[name] = ttk.Frame(ef)          # the row's widget, as a tick box is for the others
        f.grid(row=r, column=0, columnspan=2, sticky="w", padx=6, pady=(3, 0))
        lbl = ttk.Label(f, text=title + ":")
        lbl.pack(side="left", padx=(0, 8))
        ctl.lbl = lbl
        Tip(lbl, long)
        for text, mode, tip in RADIO_ROWS[name]:
            rb = ttk.Radiobutton(f, text=text, variable=ctl.var, value="off" if mode is None else str(mode),
                                 command=ctl.picked)
            rb.pack(side="left", padx=(0, 10))
            Tip(rb, tip + "\n\n" + long)
        dl = ttk.Label(f, text=short, style="Small.TLabel")
        dl.pack(side="left", padx=(6, 0))
        Tip(dl, long)
        il = ttk.Label(ef, text="", style="Small.TLabel", width=24)
        il.grid(row=r, column=2, sticky="e", padx=6, pady=(3, 0))
        Tip(il, "What the installed game.exe has right now.")
        self.inst[name] = il

    def _mask_row(self, ef, r, name, title, short, long):
        v = tk.BooleanVar()
        self.check[name] = v
        ctl = self.v_extra[name] = MaskControl(v, MASK_ROWS[name], MASK_STOCK[name], self._changed)
        f = self.cbs[name] = ttk.Frame(ef)          # the row's widget, as a tick box is for the others
        f.grid(row=r, column=0, columnspan=2, sticky="w", padx=6, pady=(3, 0))
        lbl = ttk.Label(f, text=title + ":")
        lbl.pack(side="left", padx=(0, 8))
        ctl.lbl = lbl
        Tip(lbl, long)
        ctl.boxes = []
        for text, bit, tip, ready in MASK_ROWS[name]:
            cb = ttk.Checkbutton(f, text=text, variable=ctl.vars[bit], command=ctl.picked)
            if not ready:
                cb.state(["disabled"])
            cb.pack(side="left", padx=(0, 10))
            Tip(cb, tip + "\n\n" + long)
            ctl.boxes.append(cb)
        dl = ttk.Label(f, text=short, style="Small.TLabel")
        dl.pack(side="left", padx=(6, 0))
        Tip(dl, long)
        il = ttk.Label(ef, text="", style="Small.TLabel", width=24)
        il.grid(row=r, column=2, sticky="e", padx=6, pady=(3, 0))
        Tip(il, "What the installed game.exe has right now.")
        self.inst[name] = il
        ctl._show()

    def _valued_row(self, f, name, row=0):
        key, setter, cur, unit, (lo, hi), dflt = racemod.VALUED[name]
        label, step, fmt = VALUE_ROWS[name]
        f.columnconfigure(0, minsize=150)
        unit = {"m/s2": "m/s\u00b2", "m": "metres", "cars": "police cars", "h": "o'clock"}.get(unit, unit)
        self.v_extra[name] = ValueControl(f, row, label, lo, hi, step, fmt, dflt, unit,
                                          VALUE_TIPS[name], self._changed)
        if name in ("tmpool", "blpool"):
            self.v_extra[name].multiple = 64       # racemod.set_pools refuses anything else

    def _build_actions(self, pad):
        # actions
        af = ttk.Frame(self)
        af.pack(fill="x", **pad)
        self.apply_btn = ttk.Button(af, text="Apply to game.exe", style="Apply.TButton",
                                    command=lambda: self.run_setup(dry=False))
        self.apply_btn.pack(side="left")
        Tip(self.apply_btn, "Rebuilds game.exe from the clean original with everything ticked above "
                            "and these values. The game must be closed. It takes a few seconds; the "
                            "Log on the right says when it's done. Your settings are saved only if it worked.")
        self._dirty_full = ""
        for text, cmd, tip in (
                ("Restore stock game...", self.restore,
                 "Puts back the original, unmodified game.exe: no extras, stock race routes. Your "
                 "values are remembered for next time. Asks before doing anything."),
                ("Patch details", lambda: self.run_racemod(["show"], "patch details"),
                 "Lists every single change inside game.exe, with addresses (technical)."),
                ("Undo changes", self.load_saved,
                 "Throws away what you changed in this window and shows the saved settings again."),
                ("Preview (no write)", lambda: self.run_setup(dry=True),
                 "Checks your settings and builds the result in memory only - game.exe is not "
                 "touched, so it works while playing. Tells you whether it would be identical to "
                 "what's installed.")):
            b = ttk.Button(af, text=text, command=cmd)
            b.pack(side="right", padx=4)
            Tip(b, tip)

        # tools
        tf = ttk.LabelFrame(self, text="Tools")
        tf.pack(fill="x", **pad)
        for text, cmd, tip in (
                ("Start the game", lambda: self.start_exe(racemod.GAME, "the game"),
                 "Starts City Racing RE with everything applied, the same as its desktop shortcut."),
                ("Car Tuner", lambda: self.launch("cartuner.py"),
                 "Opens the Car Tuner: edit car stats like engine power, speed, grip and weight. It "
                 "edits the car data, not game.exe, so it works together with everything here."),
                ("Map Editor (race paths)", lambda: self.launch("mapeditor.py"),
                 "Opens the Map Editor: draw new yellow race lines on the map. Races can only drive "
                 "on yellow lines, so new lines = new race routes."),
                ("CPU profile (30 s)", lambda: os.startfile(os.path.join(HERE, "CPU Profile.bat")),
                 "Measures where the game spends its CPU time (physics, traffic, rendering, the graphics "
                 "driver...). Start the game and drive somewhere slow (the city centre), then press this: "
                 "a window counts 30 seconds and saves a report in the work folder. Changes nothing."),
                ("Open work folder", lambda: os.startfile(HERE),
                 "Opens the folder with all the project's tools and notes."),
                ("Open backups", lambda: os.startfile(BACKUPS),
                 "Opens the folder with a backup of game.exe from before every change."),
                ("Open game folder", lambda: os.startfile(os.path.dirname(racemod.GAME)),
                 "Opens the game's install folder.")):
            b = ttk.Button(tf, text=text, command=cmd)
            b.pack(side="left", padx=4, pady=4)
            Tip(b, tip)

        wf = ttk.LabelFrame(self, text="World Editor")
        wf.pack(fill="x", **pad)
        for text, cmd, tip in (
                ("Start World Editor", lambda: self.start_exe(EDITOR_EXE, "the World Editor"),
                 "Starts the in-game World Editor, in its own copy of the game: place asphalt and dirt roads, "
                 "walkways, buildings, paint the ground. Nothing there reaches your game until you press Apply world edits."),
                ("Apply world edits to the game", self.world_apply,
                 "Brings what you saved in the World Editor into your game: roads, bridges, routes, buildings, "
                 "objects, ground paint and the shape of the ground. Close the game and the editor first. Makes a backup first, your "
                 "car stats and your lines from the Map Editor stay. Press it again after more editing."),
                ("Preview (no write)", lambda: self.run_racemod(["status"], "world edits preview", script="worldlayer.py"),
                 "Tells you how much would change. Writes nothing, so it works while playing."),
                ("Restore original world...", self.world_restore,
                 "Puts the original map back into your game. Asks first. The work saved in the World "
                 "Editor stays there, so Apply brings it all back.")):
            b = ttk.Button(wf, text=text, command=cmd)
            b.pack(side="left", padx=4, pady=4)
            Tip(b, tip)

        # where the Log was: what you changed and haven't applied yet (player 11-28)
        ct = tk.Label(self, text="Changed:", font=("Segoe UI", 9, "bold"))
        cf = ttk.LabelFrame(self, labelwidget=ct)
        cf.pack(fill="both", expand=True, **pad)
        self.dirty_lbl = ChangedBox(cf, ct)
        Tip(self.dirty_lbl.t, "What you changed in this window but haven't applied yet. Apply builds it into game.exe; "
                              "Undo changes throws it away.")
        # the Log: its own column on the right, taking all the width that is left (player 11-28)
        lf = ttk.LabelFrame(self, text="Log")
        lf.pack(side="right", fill="both", expand=True, before=self.nb, padx=(0, 8), pady=3)
        self.log = tk.Text(lf, height=8, width=30, wrap="word", font=("Consolas", 9), state="disabled",
                           background="#fbfbfb")
        sb = ttk.Scrollbar(lf, command=self.log.yview)
        self.log.configure(yscrollcommand=sb.set)
        sb.pack(side="right", fill="y")
        self.log.pack(fill="both", expand=True)
        self.log.tag_configure("bad", foreground="#b00020")
        self.log.tag_configure("good", foreground="#1b7a1b")

    def _panini_rows(self, f):
        d = panini.DEFAULTS
        lo, hi = panini.LIMITS["fov"]
        self.v_fov = ValueControl(f, 0, "Width", lo, hi, 1, "%.0f", d["fov"], "deg",
                                  VALUE_TIPS["fov"], self._fov_changed)
        vlo, vhi = panini.vfov_range(d["fov"])
        self.v_vfov = ValueControl(f, 1, "Height (centre)", vlo, vhi, 0.5, "%.1f", self._vfov_default,
                                   "deg", VALUE_TIPS["vfov"], self._changed)
        lo, hi = panini.LIMITS["scale"]
        self.v_scale = ValueControl(f, 2, "Supersampling", lo, hi, 0.05, "%.2f", d["scale"], "x",
                                    VALUE_TIPS["scale"], self._changed)
        lo, hi = panini.LIMITS["chase"]
        self.v_chase = ValueControl(f, 3, "Chase camera", lo, hi, 0.01, "%.2f", d["chase"], "x",
                                    VALUE_TIPS["chase"], self._changed)
        lo, hi = panini.LIMITS["arrow"]
        self.v_arrow = ValueControl(f, 4, "Race arrow height", lo, hi, 1, "%.0f", d["arrow"], "%",
                                    VALUE_TIPS["arrow"], self._changed)

    def _fixed_rows(self, f):
        lo, hi = racemod.FIXED_HZ_RANGE
        self.v_hz = ValueControl(f, 0, "Physics rate", lo, hi, 1, "%.0f", racemod.FIXED_HZ_DEFAULT,
                                 "per second (Hz)", VALUE_TIPS["hz"], self._changed)

    def _vfov_default(self):
        fov = self.v_fov.value() if hasattr(self, "v_fov") else panini.DEFAULTS["fov"]
        lo_f, hi_f = panini.LIMITS["fov"]
        fov = min(max(fov if fov is not None else panini.DEFAULTS["fov"], lo_f), hi_f)
        lo, hi = panini.vfov_range(fov)
        return min(max(panini.DEFAULTS["vfov"], lo), hi)

    def _fov_changed(self):
        if not hasattr(self, "v_vfov"):
            return
        fov = self.v_fov.value()
        lo_f, hi_f = panini.LIMITS["fov"]
        if fov is not None and lo_f <= fov <= hi_f:
            self.v_vfov.set_range(*panini.vfov_range(fov))
        self._changed()

    CS_NAMES = {"01": "Galant S500", "02": "Clio NSX", "03": "Rover H1200", "04": "Cosmo R200",
                "05": "Thunder-1960", "06": "Accord Z8", "07": "Alpha GRX8", "08": "Uber Atom-2000",
                "01P": "Galant police", "03P": "Rover police"}
    CS_CHOICES = [f"E{k:02d}" for k in range(1, 9)] + ["random"]

    def _carsound_rows(self, f):
        """One dropdown + a play button per car model (2 columns of 5)."""
        for i, slot in enumerate(racemod.CAR_SOUND_SLOTS):
            r, c = i % 5, (i // 5) * 3
            ttk.Label(f, text=self.CS_NAMES[slot], style="Small.TLabel").grid(
                row=r, column=c, sticky="e", padx=(24 if c else 30, 4), pady=1)
            box = ttk.Combobox(f, values=self.CS_CHOICES, state="readonly", width=8)
            box.grid(row=r, column=c + 1, sticky="w", pady=1)
            box.bind("<<ComboboxSelected>>", lambda e: self._changed())
            Tip(box, f"The engine sound of every {self.CS_NAMES[slot]} (yours and the AI's). E01..E08 are the "
                     "game's 8 engine sounds; 'random' = the original random pick.")
            b = ttk.Button(f, text="\u25b6", width=3, command=lambda bx=box: self._play_engine(bx.get()))
            b.grid(row=r, column=c + 2, sticky="w", padx=(2, 0), pady=1)
            Tip(b, "Play this engine: idle, revving up, revving down (about 7 seconds). Click again to "
                   "restart; pick 'random' and click to stop.")
            self.cs_box[slot] = box

    def _play_engine(self, choice):
        import winsound
        if not choice.startswith("E"):
            winsound.PlaySound(None, 0)
            return
        path = os.path.join(HERE, "Engine sounds", f"{choice} - preview (idle, rev up, rev down).wav")
        if not os.path.exists(path):
            self.say(f"no preview for {choice} - run engine_previews.py once to make them", "bad")
            return
        winsound.PlaySound(path, winsound.SND_FILENAME | winsound.SND_ASYNC)

    def _cs_values(self):
        return {slot: (self.CS_CHOICES.index(b.get()) if b.get().startswith("E") else -1)
                for slot, b in self.cs_box.items()}

    def _values(self):
        return {"fov": self.v_fov, "vfov": self.v_vfov, "scale": self.v_scale, "chase": self.v_chase,
                "arrow": self.v_arrow, "hz": self.v_hz, **self.v_extra}

    # ---------- sharpness calculator (Settings tab, under the extras)
    def _build_calc(self, parent):
        cf = ttk.LabelFrame(parent, text="Sharpness calculator (Panini)")
        cf.pack(fill="x", padx=8, pady=3)
        top = ttk.Frame(cf)
        top.pack(fill="x", padx=6, pady=(3, 0))
        ttk.Label(top, text="Your screen:").pack(side="left")
        sw, sh = self.winfo_screenwidth(), self.winfo_screenheight()
        res = [f"{sw} x {sh} (this screen)"] + [f"{w} x {h}" for w, h in (
            (1280, 720), (1366, 768), (1600, 900), (1920, 1080), (2560, 1440), (3840, 2160)) if (w, h) != (sw, sh)]
        self.calc_res = ttk.Combobox(top, values=res, width=24)
        self.calc_res.set(res[0])
        self.calc_res.pack(side="left", padx=4)
        self.calc_res.bind("<<ComboboxSelected>>", lambda e: self._update_calc())
        self.calc_res.bind("<KeyRelease>", lambda e: self._update_calc())
        Tip(self.calc_res, "The resolution the game runs at. Pick one or type it like 1920 x 1080. Only used "
                           "for these numbers - it doesn't change the game.")
        self.calc_lines = []
        tips = ("How big the image is that the game draws before bending it, and what that costs. Bigger = "
                "sharper but more work for the graphics card and more video memory.",
                "The middle of the screen is where you look most. The lens enlarges the middle of the drawn "
                "image; if it's enlarged more than the supersampling makes up for, the middle looks soft "
                "(like playing at a lower resolution). 1:1 or less = pin-sharp.",
                "At the far left and right the lens squeezes a lot of the drawn image into each screen pixel. "
                "The smoothing filter reads up to 8 points per pixel; if a pixel covers more than 8 drawn "
                "pixels, fine details at the edges can shimmer a little when you move.",
                "The lens's shape (2026-11-14, the 'sad car' fix): up-and-down lines AND lines across your view "
                "stay straight in the middle - your own car's bumper and lights too. From 30 degrees to the side "
                "the lens fades to plain Panini (evening fix: buildings at the edges no longer fill the screen "
                "top to bottom), so near the far sides lines bend a little and things look wider.")
        for t in tips:
            lb = ttk.Label(cf, text="", wraplength=820, justify="left")
            lb.pack(fill="x", padx=6, pady=1)
            Tip(lb, t)
            self.calc_lines.append(lb)
        bf = ttk.Frame(cf)
        bf.pack(fill="x", padx=6, pady=(2, 4))
        self.calc_ss_btn = ttk.Button(bf, text="", command=self._calc_use_ss)
        self.calc_ss_btn.pack(side="left")
        Tip(self.calc_ss_btn, "Sets the supersampling so the middle is pin-sharp with your current width and "
                              "height. Costs graphics card power: check your FPS after applying.")
        self.calc_v_btn = ttk.Button(bf, text="", command=self._calc_use_vfov)
        self.calc_v_btn.pack(side="left", padx=6)
        Tip(self.calc_v_btn, "Keeps your supersampling (no extra GPU cost) and instead picks the height that "
                             "makes the middle pin-sharp. A taller view shows more sky and road, and the lens "
                             "enlarges the middle less.")
        ttk.Label(bf, text="(the buttons only fill in the values - press Apply to use them)",
                  style="Small.TLabel").pack(side="left", padx=6)
        self._calc_ss = self._calc_vfov = None

    def _screen(self):
        import re
        m = re.search(r"(\d{3,5})\s*[x*]\s*(\d{3,5})", self.calc_res.get())
        return (int(m.group(1)), int(m.group(2))) if m else (self.winfo_screenwidth(), self.winfo_screenheight())

    def _update_calc(self):
        import math
        if not hasattr(self, "calc_lines"):
            return
        fov, vfov, ss = self.v_fov.value(), self.v_vfov.value(), self.v_scale.value()
        w, h = self._screen()
        self._calc_ss = self._calc_vfov = None
        try:
            ratio = panini.centre_ratio(fov, vfov)
            p = panini.params(fov, panini.d_for_vertical(fov, vfov))
            squeeze = panini.edge_squeeze(p)
        except (ValueError, TypeError, ZeroDivisionError):
            for lb in self.calc_lines:
                lb.configure(text="")
            self.calc_lines[0].configure(text="Fix the Panini width / height values first.")
            for b in (self.calc_ss_btn, self.calc_v_btn):
                b.configure(text="-")
                b.state(["disabled"])
            return
        rw, rh = round(w * ss), round(h * ss)
        vram = rw * rh * 8 / 2 ** 20
        self.calc_lines[0].configure(
            text=f"Drawn image: {rw} x {rh} ({ss:.2f}x your screen) - {ss * ss:.1f}x the pixels of native, "
                 f"about {vram:.0f} MB of video memory." + ("  Above 16384 px: too big for the graphics card, "
                                                           "the game would fall back to no supersampling."
                                                           if max(rw, rh) > 16384 else ""))
        up = ratio / ss
        if up > 1.005:
            mid = (f"Middle of the screen: enlarged {up:.2f}x - soft, it looks like {w / up:.0f} x {h / up:.0f} "
                   f"in the middle. Pin-sharp needs {ratio:.2f}x supersampling at this width and height.")
        else:
            mid = (f"Middle of the screen: PIN-SHARP ({1 / up:.2f} drawn pixels per screen pixel; 1:1 needs "
                   f"{ratio:.2f}x). Supersampling above that only makes it smoother.")
        self.calc_lines[1].configure(text=mid)
        edge = squeeze * ss
        self.calc_lines[2].configure(
            text=f"Far left/right edges: {edge:.1f} drawn pixels squeezed into each screen pixel - "
                 + ("clean (the filter covers up to 8)." if edge <= 8.05 else
                    "more than the filter's 8 reads: tiny details at the edges may shimmer a little."))
        mid_az = math.radians(min(60.0, fov / 2))
        straight = panini.PANINI_SQUEEZE == "hard"
        edge_h = 2 * math.degrees(math.atan(panini.vfactor(0.5, p) * math.tan(p["phi"]) / (16 / 9)
                                            * math.cos(p["phi"])))
        self.calc_lines[3].configure(
            text="Lens shape: " + (f"straight up-and-down AND across lines in the middle, fading to plain Panini "
                                   f"from {panini.PANINI_EDGE_FROM:g} deg out (the far edge shows {edge_h:.0f} deg "
                                   f"of height)" if straight else
                                   "straight up-and-down lines; lines across your view bend a little")
                 + f". On the eye line things look {panini.eye_line_wide(mid_az, p):.2f}x wider than tall at "
                   f"{math.degrees(mid_az):.0f} deg to the side and {panini.eye_line_wide(p['phi'], p):.2f}x at the far "
                   f"edge (plain Panini: {panini.eye_line_wide(p['phi'], p, 0.0):.2f}x).")
        lo, hi = panini.LIMITS["scale"]
        need = math.ceil(ratio * 20 - 1e-9) / 20                       # up to the slider's 0.05 steps
        if up > 1.005 and need <= hi:
            self._calc_ss = need
            self.calc_ss_btn.configure(text=f"Pin-sharp: set supersampling to {need:.2f}x")
        elif up > 1.005:
            self.calc_ss_btn.configure(text=f"Pin-sharp would need {ratio:.2f}x (max {hi:g}x)")
        else:
            self.calc_ss_btn.configure(text="Middle already pin-sharp")
        vlo, vhi = panini.vfov_range(fov)
        v = panini.vfov_for_ratio(fov, ss)
        if up <= 1.005:
            self.calc_v_btn.configure(text="Height is fine")
        elif v is not None:
            v = min(max(math.ceil(v * 2 - 1e-9) / 2, vlo), vhi)        # up to the slider's 0.5 steps
            self._calc_vfov = v
            self.calc_v_btn.configure(text=f"Or keep {ss:.2f}x: set the height to {v:.1f} deg")
        else:
            self.calc_v_btn.configure(text="No height gives a pin-sharp middle at this supersampling")
        self.calc_ss_btn.state(["!disabled"] if self._calc_ss else ["disabled"])
        self.calc_v_btn.state(["!disabled"] if self._calc_vfov else ["disabled"])

    def _calc_use_ss(self):
        if self._calc_ss:
            self.v_scale.set(self._calc_ss)
            self._changed()

    def _calc_use_vfov(self):
        if self._calc_vfov:
            self.v_vfov.set(self._calc_vfov)
            self._changed()

    # ---------- pictures ("What it looks like" tab)
    def _build_pictures(self, tab):
        W, H = 440, 248
        self.pic = {}
        for col, (key, title, tip) in enumerate((
                ("stock", "Stock lens (113 deg wide, a bit stretched)",
                 "A simple street as the original game shows it: 113 degrees wide, and the whole "
                 "picture is stretched about 18% sideways (a mistake in the original game's maths)."),
                ("yours", "Your lens",
                 "The same street with your settings. With Panini on you see much wider, and "
                 "up-and-down lines (building edges, lamp posts) and lines across your view (your car's "
                 "bumper, a crossing road) stay straight. Lines running away from you bend a little near "
                 "the far sides - that's the price of seeing so wide without stretched edges."))):
            f = ttk.Frame(tab)
            f.grid(row=0, column=col, padx=6, pady=(6, 2), sticky="n")
            lbl = ttk.Label(f, text=title, font=("Segoe UI", 9, "bold"))
            lbl.pack(anchor="w")
            c = tk.Canvas(f, width=W, height=H, background="#1d2430", highlightthickness=0)
            c.pack()
            self.pic[key] = (c, lbl)
            Tip(c, tip)
        f = ttk.Frame(tab)
        f.grid(row=1, column=0, padx=6, pady=(4, 6), sticky="n")
        ttk.Label(f, text="Distances around you (top view)", font=("Segoe UI", 9, "bold")).pack(anchor="w")
        self.dist = tk.Canvas(f, width=W, height=292, background="#fbfbfb", highlightthickness=0)
        self.dist.pack()
        Tip(self.dist, "Seen from above, you are the dot at the bottom. Each ring is how far something "
                       "reaches. The scale shrinks further out so near and far both fit. Colours = with "
                       "'Traffic Behavior' on; grey = the original game.")
        f = ttk.Frame(tab)
        f.grid(row=1, column=1, padx=6, pady=(4, 6), sticky="n")
        ttk.Label(f, text="Physics steps vs frames (0.1 s of play)",
                  font=("Segoe UI", 9, "bold")).pack(anchor="w")
        self.steps = tk.Canvas(f, width=W, height=292, background="#fbfbfb", highlightthickness=0)
        self.steps.pack()
        Tip(self.steps, "Each grey line is a frame drawn on screen; each dot is one physics "
                        "calculation. With a fixed rate the blue dots stay evenly spaced whatever the "
                        "FPS, so cars behave the same at 20 or 144 FPS. In the original game (red) "
                        "there is one step per frame, and at low FPS each step is huge - that's when "
                        "cars went through each other.")

    def draw_pictures(self):
        self._redraw_due = False
        self._update_calc()
        try:
            self._draw_lens("stock", None)
            c, lbl = self.pic["yours"]
            if not self.check["panini"].get():
                lbl.configure(text="Your lens: Panini is off = the stock lens")
                self._draw_lens("yours", None)
            else:
                fov, vfov = self.v_fov.value(), self.v_vfov.value()
                try:
                    d = panini.d_for_vertical(fov, vfov)
                    panini.params(fov, d)
                    lbl.configure(text=f"Your lens: Panini {fov:.0f} deg wide, {vfov:.1f} tall")
                    self._draw_lens("yours", (fov, d))
                except (ValueError, TypeError):
                    c.delete("all")
                    lbl.configure(text="Your lens: (fix the Width / Height values)")
            self._draw_distances()
            self._draw_steps()
            if self.dark.get():
                for c in (self.dist, self.steps):
                    self._darken_canvas(c)
        except tk.TclError:
            pass

    def _darken_canvas(self, c):
        """Swap the chart's light-mode greys/black for dark-mode ones (the colours of the data stay)."""
        for item in c.find_all():
            kind = c.type(item)
            for opt in ("fill", "outline"):
                try:
                    v = c.itemcget(item, opt)
                except tk.TclError:
                    continue
                if kind == "text" and opt == "fill" and v in ("", "black", "#000000", "SystemButtonText",
                                                              "SystemWindowText"):
                    c.itemconfigure(item, fill=CANVAS_DARK["black"])
                elif v in CANVAS_DARK:
                    c.itemconfigure(item, **{opt: CANVAS_DARK[v]})

    def _toggle_dark(self):
        p = load_prefs()
        p["dark"] = bool(self.dark.get())
        save_prefs(p)
        self.apply_theme()
        self.draw_pictures()

    def apply_theme(self):
        """Light = the Windows 'vista' look as before; dark = the 'clam' theme recoloured."""
        global GHOST, INK, BAD_BG, OK_BG
        dark = bool(self.dark.get())
        T = self.T = THEMES["dark" if dark else "light"]
        st = ttk.Style(self)
        try:
            st.theme_use("clam" if dark else "vista")
        except tk.TclError:
            pass
        if dark:
            bg, fg, panel, border, field = T["bg"], T["fg"], T["panel"], T["border"], T["field"]
            st.configure(".", background=bg, foreground=fg, fieldbackground=field, bordercolor=border,
                         lightcolor=panel, darkcolor=bg, troughcolor=T["trough"], focuscolor=T["accent"],
                         selectbackground=T["accent"], selectforeground="#ffffff", insertcolor=fg)
            st.map(".", foreground=[("disabled", "#6c717a")])
            st.configure("TFrame", background=bg)
            st.configure("TLabel", background=bg, foreground=fg)
            st.configure("TLabelframe", background=bg, bordercolor=border)
            st.configure("TLabelframe.Label", background=bg, foreground=fg)
            st.configure("TNotebook", background=bg, bordercolor=border)
            st.configure("TNotebook.Tab", background=panel, foreground=fg, bordercolor=border, padding=(10, 3))
            st.map("TNotebook.Tab", background=[("selected", "#353a44")], foreground=[("selected", "#ffffff")])
            st.configure("TButton", background=panel, foreground=fg, bordercolor=border, padding=(8, 3))
            st.map("TButton", background=[("disabled", bg), ("pressed", "#2f6bd0"), ("active", "#353a44")],
                   foreground=[("disabled", "#6c717a")])
            for w in ("TCheckbutton", "TRadiobutton"):
                st.configure(w, background=bg, foreground=fg, indicatorbackground=field,
                             indicatorforeground=fg, upperbordercolor=border, lowerbordercolor=border)
                st.map(w, background=[("active", bg)], indicatorbackground=[("selected", T["accent"]),
                                                                           ("active", "#353a44")])
            st.configure("TCombobox", fieldbackground=field, background=panel, foreground=fg,
                         arrowcolor=fg, bordercolor=border)
            st.map("TCombobox", fieldbackground=[("readonly", field)], foreground=[("readonly", fg)],
                   selectbackground=[("readonly", field)], selectforeground=[("readonly", fg)])
            self.option_add("*TCombobox*Listbox.background", field)
            self.option_add("*TCombobox*Listbox.foreground", fg)
            st.configure("Horizontal.TScale", background=T["accent"], troughcolor=T["trough"], bordercolor=border)
            for sb in ("TScrollbar", "Vertical.TScrollbar"):
                st.configure(sb, background="#3a3f48", troughcolor=T["log_bg"], arrowcolor=fg, bordercolor=border,
                             lightcolor="#3a3f48", darkcolor="#3a3f48", gripcount=0)
                st.map(sb, background=[("active", "#4a505b"), ("disabled", panel)])
        st.configure("Title.TLabel", font=("Segoe UI", 14, "bold"), foreground=T["fg"])
        st.configure("Name.TCheckbutton", font=("Segoe UI", 10, "bold"))
        st.configure("Small.TLabel", font=("Segoe UI", 9), foreground=T["small"])
        st.configure("Apply.TButton", font=("Segoe UI", 10, "bold"))
        root_bg = T["bg"] or ttk.Style(self).lookup("TFrame", "background") or "SystemButtonFace"
        self.configure(background=root_bg)
        GHOST, INK, BAD_BG, OK_BG = T["ghost"], T["ink"], T["bad_bg"], T["field"]
        TIP_COLOURS[:] = [T["tip_bg"], T["tip_fg"]]
        self.game_lbl.configure(background=root_bg)
        self.dirty_lbl.theme(T)
        if self.running is not None:
            self.game_lbl.configure(fg=T["bad"] if self.running else T["good"])
        self.log.configure(background=T["log_bg"], foreground=T["log_fg"], insertbackground=T["log_fg"])
        self.log.tag_configure("bad", foreground=T["bad"])
        self.log.tag_configure("good", foreground=T["good"])
        for c in (self.dist, self.steps):
            c.configure(background=T["canvas"])
        for c, _ in self._scrollers:
            c.configure(background=root_bg)
        for ctl in self._values().values():
            ctl.entry.configure(insertbackground=INK, disabledbackground=OK_BG)
            if ctl.ghost:
                ctl.entry.configure(fg=GHOST, bg=OK_BG)
            else:
                ctl.entry.configure(fg=INK, bg=OK_BG if ctl.valid() or not ctl.var.get().strip() else BAD_BG)

    def _scene(self):
        """A simple street, in metres (camera 1.4 m up, looking down the road = +z): ground layer
        (road, sidewalks, centre dashes) and solid things (building fronts and end walls with floor
        lines, lamp posts, one building across the road far ahead)."""
        g = -1.4
        ground = [([(-3.5, g, 1), (-3.5, g, 300), (3.5, g, 300), (3.5, g, 1)], "#4b5059"),
                  ([(-7.5, g, 1), (-7.5, g, 300), (-3.5, g, 300), (-3.5, g, 1)], "#7c828c"),
                  ([(3.5, g, 1), (3.5, g, 300), (7.5, g, 300), (7.5, g, 1)], "#7c828c")]
        for k in range(1, 45):
            z = k * 6.0
            ground.append(([(-0.12, g, z), (-0.12, g, z + 3), (0.12, g, z + 3), (0.12, g, z)], "#eeeeee"))
        solid = []                                     # (depth, kind, points, colour)
        pal = ["#c9a878", "#b98d6a", "#a9b3bf", "#d6c59e", "#9fa98f"]
        dark = ["#8f7652", "#83624a", "#77808a", "#9a8c6f", "#707863"]
        for side in (-7.5, 7.5):
            out = side + (12 if side > 0 else -12)
            for i, z0 in enumerate(range(2, 170, 17)):
                top = g + 9 + (i * 7 % 3) * 4 + (2 if side > 0 else 0)
                z1 = z0 + 14
                col = (i + (1 if side > 0 else 0)) % len(pal)
                solid.append((z0, "quad", [(side, g, z0), (side, top, z0), (out, top, z0), (out, g, z0)], dark[col]))
                face = [(side, g, z0), (side, top, z0), (side, top, z1), (side, g, z1)]
                floors = [[(side, g + fl * 3.2, z0), (side, g + fl * 3.2, z1)]
                          for fl in range(1, int((top - g) // 3.2))]
                solid.append((z0 + 7, "bld", (face, floors), pal[col]))
        far = 175.0
        solid.append((far, "bld", ([(-16, g, far), (-16, 26, far), (16, 26, far), (16, g, far)],
                                   [[(-16, g + y, far), (16, g + y, far)] for y in range(3, 27, 4)]),
                      "#a9b3bf"))
        for z in (12.0, 34.0, 60.0, 95.0):
            for side in (-5.6, 5.6):
                solid.append((z, "lamp", [(side, g, z), (side, g + 6, z)], "#d7dde5"))
        solid.sort(key=lambda s: -s[0])
        return ground, solid

    def _draw_lens(self, key, pan):
        import math
        c, _ = self.pic[key]
        c.delete("all")
        W, H = int(c.cget("width")), int(c.cget("height"))
        if pan is None:                       # stock: straight-line lens 113 x 90 deg, stretched to 16:9
            th, tv = 1.5111, 1.0

            def proj(x, y, z):
                z = max(z, 0.3)
                return W / 2 + (x / z) / th * W / 2, H / 2 - (y / z) / tv * H / 2
        else:
            fov, d = pan
            pp = panini.params(fov, d)
            sc = (W / 2) / pp["xe"]

            def proj(x, y, z):                     # the installed lens (squeeze + edge blend): panini.project
                X, Y = panini.project(x, y, max(z, 0.05), pp)
                return W / 2 + X * sc, H / 2 - Y * sc

        def outline(pts, n=16):
            out = []
            for i in range(len(pts)):
                a, b = pts[i], pts[(i + 1) % len(pts)]
                for k in range(n):
                    t = k / n
                    out.extend(proj(*(a[j] + (b[j] - a[j]) * t for j in range(3))))
            return out

        def line(a, b, n=24):
            out = []
            for k in range(n + 1):
                t = k / n
                out.extend(proj(*(a[j] + (b[j] - a[j]) * t for j in range(3))))
            return out
        for i in range(12):                                             # sky, then ground
            t = i / 11
            colr = "#%02x%02x%02x" % (int(28 + 70 * t), int(44 + 80 * t), int(74 + 100 * t))
            c.create_rectangle(0, H / 2 * i / 12, W, H / 2 * (i + 1) / 12 + 1, fill=colr, outline="")
        c.create_rectangle(0, H / 2, W, H, fill="#35412f", outline="")
        ground, solid = self._scene()
        for pts, colr in ground:
            c.create_polygon(*outline(pts), fill=colr, outline="")
        for depth, kind, data, colr in solid:
            if kind == "quad":
                c.create_polygon(*outline(data), fill=colr, outline="")
            elif kind == "bld":
                face, floors = data
                c.create_polygon(*outline(face), fill=colr, outline="#5a4a36")
                for a, b in floors:
                    c.create_line(*line(a, b), fill="#6d5c45")
            else:
                a, b = data
                c.create_line(*line(a, b, 6), fill=colr, width=2)
                x, y = proj(*b)
                c.create_oval(x - 4, y - 4, x + 4, y + 4, fill="#fff3b0", outline="")

    def _draw_distances(self):
        import math
        c = self.dist
        c.delete("all")
        W, H = int(c.cget("width")), int(c.cget("height"))
        cx, cy, R = 138, H - 22, 128
        r = lambda m: R * math.sqrt(m / 1600.0)
        for m in (100, 250, 500, 1000, 1600):
            c.create_arc(cx - r(m), cy - r(m), cx + r(m), cy + r(m), start=0, extent=180,
                         style="arc", outline="#e3e3e3")
            c.create_text(cx + r(m), cy + 10, text=f"{m}", fill="#9a9a9a", font=("Segoe UI", 7))
        view_on = self.check["view"].get()
        ours = [("View distance", 1600, None, "#2f6fd6"), ("Fog", 1200, 1600, "#9aa8bd"),
                ("Streetlights, loose objects, billboards (fade)", 800, 1000, "#e0a100"),
                ("Collision: cars, buildings, trees, rocks", 250, None, "#d23c3c"),
                ("Collision: loose objects, lamps", 160, None, "#f07b3f"),
                ("Traffic fades in / is removed", 140, 160, "#2e9e4f")]
        stock = [(600, None), (300, 600), (64, 80), (20, None), (20, None), (39, 60)]
        rows = []
        for (name, a, b, colr), (sa, sb) in zip(ours, stock):
            if view_on:
                self._ring(c, cx, cy, r, a, b, colr)
                rows.append((name, a, b, sa, sb, colr))
            else:
                self._ring(c, cx, cy, r, sa, sb, "#8a8a8a")
                rows.append((name, sa, sb, None, None, "#8a8a8a"))
        c.create_oval(cx - 4, cy - 4, cx + 4, cy + 4, fill="#111111")
        c.create_text(cx, cy + 12, text="you", font=("Segoe UI", 8))
        x0, y = cx + R + 14, 8
        c.create_text(x0, y, anchor="nw", font=("Segoe UI", 8, "bold"),
                      text="'Traffic Behavior' ON" if view_on else "'Traffic Behavior' OFF (stock)")
        y += 18
        fmt = lambda a, b: f"{a:g}" if b is None else f"{a:g}-{b:g}"
        for name, a, b, sa, sb, colr in rows:
            c.create_rectangle(x0, y + 3, x0 + 9, y + 12, fill=colr, outline="")
            tid = c.create_text(x0 + 14, y, anchor="nw", width=W - x0 - 16, font=("Segoe UI", 8),
                                text=f"{name}: {fmt(a, b)} m" + (f"  (stock {fmt(sa, sb)})" if sa is not None else ""))
            y = c.bbox(tid)[3] + 6

    def _ring(self, c, cx, cy, r, a, b, colr):
        if b is None:
            c.create_arc(cx - r(a), cy - r(a), cx + r(a), cy + r(a), start=0, extent=180, style="arc",
                         outline=colr, width=2)
        else:
            mid = (r(a) + r(b)) / 2
            c.create_arc(cx - mid, cy - mid, cx + mid, cy + mid, start=0, extent=180, style="arc",
                         outline=colr, width=max(2, int(r(b) - r(a))))

    def _draw_steps(self):
        c = self.steps
        c.delete("all")
        W = int(c.cget("width"))
        ad = self.check["adaptive"].get()
        hz = self.v_hz.value() if (self.check["fixedstep"].get() or ad) else None
        ad = ad and bool(hz)
        x0, x1, span = 64, W - 10, 100.0
        xs = lambda ms: x0 + (x1 - x0) * ms / span
        c.create_text(8, 8, anchor="nw", font=("Segoe UI", 8, "bold"),
                      text=(f"Follows FPS, floor {hz:g} Hz: 1 step per frame above it" if ad else
                            f"Fixed rate {hz:g} Hz: one physics step every {1000 / hz:.1f} ms"
                            if hz else "Fixed rate OFF: one step per frame, as long as the frame (stock)"))
        y = 40
        for fps in (20, 60, 120, 144):
            frame = 1000.0 / fps
            c.create_text(8, y + 8, anchor="w", text=f"{fps} FPS", font=("Segoe UI", 8, "bold"))
            t = 0.0
            while t <= span + 1e-6:
                c.create_line(xs(t), y - 6, xs(t), y + 22, fill="#bdbdbd")
                t += frame
            follow = ad and fps >= hz
            step = 1000.0 / hz if (hz and not follow) else frame
            t = step
            while t <= span + 1e-6:
                c.create_oval(xs(t) - 3, y + 5, xs(t) + 3, y + 11, outline="",
                              fill="#2e9e4f" if follow else "#2f6fd6" if hz else "#d23c3c")
                t += step
            if follow:
                txt = f"1 step per frame = {fps} Hz (follows your FPS)"
            elif hz:
                per = hz / fps
                if abs(per - round(per)) < 1e-6:
                    txt = f"{round(per)} step{'s' if round(per) != 1 else ''} per frame"
                elif per < 1:
                    txt = "0-1 steps per frame (some frames need none)"
                else:
                    txt = f"{int(per)}-{int(per) + 1} steps per frame"
            else:
                txt = f"1 step of {frame:.0f} ms per frame"
            c.create_text(x1, y + 24, anchor="ne", text=txt, fill="#555555", font=("Segoe UI", 8))
            y += 52

    # ---------- saved state <-> widgets
    def saved(self):
        s = racemod.load_state()
        pan = dict(panini.DEFAULTS)
        pan.update({k: v for k, v in (s.get("panini") or {}).items() if k in pan})
        race = s.get("race") or []
        chaos = any(n not in ("astarfix",) for n in race)
        return dict(extras=list(s.get("extras", [])), known=list(s.get("known_extras", [])), race=race,
                    chaos=chaos, fix=not chaos and "astarfix" in race,
                    chaos_race=s.get("chaos_race") or racemod.LEVELS[7][1],
                    hz=float(s.get("fixedstep_hz", racemod.FIXED_HZ_DEFAULT)), panini=pan,
                    vals={n: float(s.get(v[0], v[5])) for n, v in racemod.VALUED.items() if n in VALUE_ROWS},
                    carsounds={k: int((s.get("carsounds") or {}).get(k, d))
                               for k, d in racemod.CARSOUNDS_DEFAULT.items()})

    def _level_of(self, names):
        for n, (nm, lv) in racemod.LEVELS.items():
            if list(lv) == list(names):
                return n
        return None

    def load_saved(self, fresh=False):
        """the saved settings into the widgets; fresh (the panel opening) also ticks DEFAULT_ON extras that no Apply
        has seen yet - Undo / reload (fresh False) show the saved settings exactly"""
        sv = self.saved()
        self._loading = True
        for name, v in self.check.items():
            v.set(name in sv["extras"])
        self._ticks = {n for n in sv["extras"] if n in self.check}
        # a NEW extra that should start ticked (player's choice when it was built): ticked until an Apply has seen it,
        # then the saved ticks rule (unticked once = stays unticked). It shows as "changed, not applied yet".
        for name in DEFAULT_ON if fresh else ():
            if name in self.check and name not in sv["known"] and name not in sv["extras"]:
                self.check[name].set(True)
        self.race_mode.set("chaos" if sv["chaos"] else "fix" if sv["fix"] else "stock")
        chosen = sv["race"] if sv["chaos"] else sv["chaos_race"]
        lv = self._level_of(chosen)
        if lv is not None:
            self.custom_chaos = None
            self.level_box.configure(values=self.levels)
            self.level_box.set(self.levels[lv - 1])
        else:
            self.custom_chaos = "your remembered mix: " + ", ".join(chosen)
            self.level_box.configure(values=[self.custom_chaos] + self.levels)
            self.level_box.set(self.custom_chaos)
        p = sv["panini"]
        self.v_fov.set(p["fov"])
        self.v_vfov.set_range(*panini.vfov_range(p["fov"]))
        self.v_vfov.set(p["vfov"])
        self.v_scale.set(p["scale"])
        self.v_chase.set(p["chase"])
        self.v_arrow.set(p["arrow"])
        self.v_hz.set(sv["hz"])
        for n, ctl in self.v_extra.items():
            ctl.set(sv["vals"][n])
        for slot, box in self.cs_box.items():
            v = sv["carsounds"][slot]
            box.set(self.CS_CHOICES[v] if 0 <= v <= 7 else "random")
        self._loading = False
        self._changed()
        self.draw_pictures()

    def config(self, dry=False):
        if self.race_mode.get() in ("stock", "fix"):
            race = self.race_mode.get()
        else:
            sel = self.level_box.get()
            race = "chaos" if (self.custom_chaos and sel == self.custom_chaos) \
                else f"level:{sel.split(' ')[0]}"
        return {"extras": [n for n in racemod.EXTRAS if self.check[n].get()], "race": race,
                "fixedstep_hz": self.v_hz.value(),
                **{racemod.VALUED[n][0]: ctl.value() for n, ctl in self.v_extra.items()},
                "panini": {k: self._values()[k].value() for k in ("fov", "vfov", "scale", "chase", "arrow")},
                "carsounds": self._cs_values(),
                "dry_run": dry}

    def _changed(self):
        if self._loading or not hasattr(self, "v_hz"):
            return
        if not getattr(self, "_redraw_due", False):
            self._redraw_due = True
            self.after(60, self.draw_pictures)
        self._links()
        sv = self.saved()
        c = self.config()
        diffs = []
        # each changed row by its own label (player 2026-11-13: "extras" alone said nothing), in panel order
        order = {n: k for k, n in enumerate(racemod.EXTRAS)}
        flips = [f"{EXTRA[n][0] if n in EXTRA else n} {'on' if n in c['extras'] else 'off'}"
                 for n in sorted(set(c["extras"]) ^ set(sv["extras"]), key=lambda n: order.get(n, 1 << 30))]
        diffs += flips                       # all of them (player 11-28: the list wraps down, no "more" cap)
        mode_saved = "chaos" if sv["chaos"] else "fix" if sv["fix"] else "stock"
        if (c["race"] if c["race"] in ("stock", "fix") else "chaos") != mode_saved:
            diffs.append("race routes")
        elif c["race"].startswith("level:") and sv["chaos"]:
            if list(racemod.LEVELS[int(c["race"][6:])][1]) != list(sv["race"]):
                diffs.append("chaos level")
        if c["fixedstep_hz"] is None or abs(c["fixedstep_hz"] - sv["hz"]) > 1e-6:
            diffs.append("physics rate")
        for n, ctl in self.v_extra.items():
            v = ctl.value()
            if v is None or abs(v - sv["vals"][n]) > 1e-6:
                diffs.append(VALUE_ROWS[n][0].lower())
        if any(c["panini"][k] is None or abs(c["panini"][k] - float(sv["panini"][k])) > 1e-6
               for k in sv["panini"]):
            diffs.append("Panini values")
        if c["carsounds"] != sv["carsounds"]:
            diffs.append("engine sounds")
        self.dirty_lbl.set_items(diffs)
        self._dirty_full = self.dirty_lbl.cget("text")

    def _links(self):
        """Keep the ticks the way Apply would build them, so what you see is what you get: ticking an
        extra ticks what it needs, unticking a needed one unticks what needs it, of two extras that
        change the same code the one you just ticked wins, and an extra replaced by a newer ticked one
        is unticked and greyed out."""
        now = {n for n, v in self.check.items() if v.get()}
        new, gone = now - self._ticks, self._ticks - now
        for a, others in racemod.CONFLICTS.items():
            for b in others:
                if a in new:
                    now.discard(b)
                elif b in new:
                    now.discard(a)
        add = set(new)
        while add:
            add = {d for n in add for d in racemod.REQUIRES.get(n, ()) if d in self.check and d not in now}
            now |= add
        drop = set(gone)
        while drop:
            drop = {n for n, deps in racemod.REQUIRES.items() if n in now and any(d in drop for d in deps)}
            now -= drop
        for newer, olds in racemod.SUPERSEDES.items():
            for o in olds:
                if o in self.cbs:
                    if newer in now:
                        now.discard(o)
                    self.cbs[o].state(["disabled"] if newer in now else ["!disabled"])
        for n, v in self.check.items():
            if v.get() != (n in now):
                v.set(n in now)
        self._ticks = now

    # ---------- installed status
    def refresh_installed(self):
        try:
            buf = open(racemod.GAME, "rb").read()
            st = racemod.state(buf)
            sha = racemod.hashlib.sha256(buf).hexdigest()[:16]
            mt = datetime.datetime.fromtimestamp(os.path.getmtime(racemod.GAME)).strftime("%Y-%m-%d %H:%M")
            self.exe_lbl.configure(text=f"installed game.exe: {sha}...  {len(buf):,} bytes, "
                                        f"written {mt}")
            for name, lbl in self.inst.items():
                s = st.get(name, "?")
                lbl.configure(text={"on": "installed: on", "off": "installed: off"}.get(
                    s, "installed: other values"))
        except OSError as e:
            self.exe_lbl.configure(text=f"cannot read game.exe: {e}")

    def _watch_game(self):
        while True:
            self.q.put(("game", game_running()))
            try:
                self.q.put(("rt_status", realtime.status_line(racemod.GAME)))
            except Exception as e:      # never let the status line stop the game watcher
                self.q.put(("rt_status", f"(status unavailable: {e})"))
            threading.Event().wait(2.0)

    # ---------- the Real-Time tab (2026-11-28)
    def _build_realtime(self, page):
        pad = dict(padx=8, pady=3)
        ttk.Label(page, style="Small.TLabel", wraplength=900, justify="left",
                  text="Things that happen in the RUNNING game, right when you press them - no Apply, nothing saved, "
                       "game.exe is not changed. They only touch your own car, the way the game itself does it."
                  ).pack(fill="x", padx=12, pady=4)
        box = ttk.LabelFrame(page, text="Your car")
        box.pack(fill="x", **pad)
        self.rt_btn = ttk.Button(box, text="Repair my car", command=self._repair_car)
        self.rt_btn.grid(row=0, column=0, sticky="w", padx=6, pady=4)
        Tip(self.rt_btn, "Repairs your car completely, as the Workshop does - free, and it works in the middle of a "
                         "race.\n\n"
                         "The game itself does the repair (its own Workshop repair: a short shower of sparks, about "
                         "1 second): the dents come out of the body, the tyres and the engine are as new - a blown or "
                         "limping engine runs again - and the car gets its full power back.\n\n"
                         "Only while you are driving normally (not in a menu, not busted). Your steering and pedals "
                         "keep working during the sparks.")
        self.rt_status = ttk.Label(box, text="checking the game...")
        self.rt_status.grid(row=0, column=1, sticky="w", padx=12)
        Tip(self.rt_status, "Read from the running game every 2 seconds: your car's damage as the game counts it "
                            "(body, tyres and engine together; the Workshop's repair bill grows with it).")
        self.rt_log = ttk.Label(box, text="", style="Small.TLabel", wraplength=860, justify="left")
        self.rt_log.grid(row=1, column=0, columnspan=2, sticky="w", padx=6, pady=(0, 4))

    def _repair_car(self):
        if getattr(self, "_rt_busy", False):
            return
        self._rt_busy = True
        self.rt_btn.configure(state="disabled")
        self.rt_log.configure(text="Repairing...")

        def work():
            lines = []
            ok = False
            try:
                ok = realtime.repair_player(racemod.GAME, say=lines.append)
            except Exception as e:
                lines.append(f"Repair failed: {e}")
            self.q.put(("rt_done", (ok, " ".join(lines))))
        threading.Thread(target=work, daemon=True).start()

    def _tick(self):
        blocked = self.running is not False or self.busy
        self.apply_btn.configure(state="disabled" if blocked else "normal")
        self.after(400, self._tick)

    # ---------- running racemod
    def say(self, text, tag=None):
        self.log.configure(state="normal")
        self.log.insert("end", text + "\n", tag or ())
        self.log.see("end")
        self.log.configure(state="disabled")

    def _pump(self):
        try:
            while True:
                kind, val = self.q.get_nowait()
                if kind == "game":
                    if val != self.running:
                        self.running = val
                        self.game_lbl.configure(
                            text="GAME IS RUNNING - close it to apply" if val else "Game closed - ready",
                            fg=self.T["bad"] if val else self.T["good"])
                elif kind == "line":
                    self.say(*val)
                elif kind == "done":
                    self._finished(*val)
                elif kind == "rt_status":
                    if hasattr(self, "rt_status"):
                        self.rt_status.configure(text=val)
                elif kind == "rt_done":
                    self._rt_busy = False
                    self.rt_btn.configure(state="normal")
                    self.rt_log.configure(text=val[1])
                    self.say(f"[Real-Time] {val[1]}")
        except queue.Empty:
            pass
        self.after(50, self._pump)

    def world_apply(self):
        if self.running:
            messagebox.showwarning("Close the game first", "The game or the World Editor is running. Close it first.")
            return
        self.run_racemod(["apply"], "apply world edits", script="worldlayer.py")

    def world_restore(self):
        if self.running:
            messagebox.showwarning("Close the game first", "The game or the World Editor is running. Close it first.")
            return
        if messagebox.askyesno("Restore the original world?",
                               "This puts the ORIGINAL map back in the game AND in the World Editor: your applied "
                               "routes, roads, buildings, objects and ground paint leave both.\nLines drawn in the Map "
                               "Editor since the first Apply go too.\nA backup of both is made first (backups folder)."
                               "\n\nContinue?"):
            self.run_racemod(["restore"], "restore original world", script="worldlayer.py")

    def run_racemod(self, args, label, after=None, script="racemod.py"):
        if self.busy:
            return
        self.busy = True
        self.say(f"\n=== {label}  ({datetime.datetime.now():%H:%M:%S})")
        env = dict(os.environ, PYTHONIOENCODING="utf-8")

        def work():
            patched = notes = 0
            rc = 1
            with open(LOGFILE, "a", encoding="utf-8") as lg:
                lg.write(f"\n=== {label} {datetime.datetime.now()}  {script} {' '.join(args)}\n")
                try:
                    p = subprocess.Popen([PY, "-u", os.path.join(HERE, script)] + args, cwd=HERE,
                                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=env,
                                         creationflags=NOWIN)
                except OSError as e:
                    self.q.put(("line", (f"could not start python: {e}", "bad")))
                    self.q.put(("done", (1, label, after)))
                    return
                for raw in p.stdout:
                    line = raw.decode("utf-8", "replace").rstrip()
                    lg.write(line + "\n")
                    if line.startswith("  patched 0x") and args[0] != "show":
                        patched += 1
                        continue
                    if line.startswith("note: '"):
                        notes += 1
                        continue
                    bad = any(w in line for w in ("REFUSED", "ABORT", "FAILED", "Traceback", "rror", "NOT RIGHT"))
                    good = any(w in line for w in ("verification: OK", "IDENTICAL", "settings saved", "DONE:"))
                    self.q.put(("line", (line, "bad" if bad else "good" if good else None)))
                rc = p.wait()
            if patched or notes:
                self.q.put(("line", (f"({patched} patch entries, {notes} parts added automatically "
                                     f"because other parts need them - full list in crpanel.log)", None)))
            self.q.put(("done", (rc, label, after)))

        threading.Thread(target=work, daemon=True).start()

    def _finished(self, rc, label, after):
        self.busy = False
        self.say(f"=== {label}: {'done' if rc == 0 else f'FAILED (exit code {rc})'}",
                 "good" if rc == 0 else "bad")
        if after and rc == 0:
            after()

    def _reload(self):
        global panini, racemod
        panini = importlib.reload(panini)
        racemod = importlib.reload(racemod)
        self.load_saved()
        self.refresh_installed()

    def run_setup(self, dry):
        bad = [c.lbl.cget("text") for c in self._values().values() if not c.valid()]
        if bad:
            messagebox.showerror("Check the values",
                                 "These boxes hold something that isn't a number in range (the "
                                 "tyre-mark and blood pools: steps of 64):\n\n- "
                                 + "\n- ".join(bad) + "\n\nEmpty a box to use its default.")
            return
        if not dry and self.running:
            messagebox.showwarning("Close the game first",
                                   "City Racing is running. Close the game, then press Apply again.")
            return
        with open(CFG, "w") as f:
            json.dump(self.config(dry), f, indent=2)
        self.run_racemod(["setup", CFG], "preview (nothing written)" if dry else "apply",
                         after=None if dry else self._reload)

    def restore(self):
        if self.running:
            messagebox.showwarning("Close the game first", "City Racing is running. Close it first.")
            return
        if not messagebox.askyesno(
                "Restore the stock game?",
                "This puts game.exe back to the ORIGINAL game: every extra off, stock race routes.\n"
                "Your values (physics rate, Panini) stay remembered for next time.\n\nContinue?"):
            return
        self.run_racemod(["restore"], "restore stock game", after=self._reload)

    def start_exe(self, path, what):
        """Start a copy of the game straight from its exe: no console window (the .bat files leave one open
        because Windows Terminal is set to keep windows after they end). Refuses while Apply is writing
        game.exe, or when that copy already runs."""
        if self.busy:
            self.say(f"{what}: wait until the panel has finished.", "bad")
            return
        if game_running(path):
            self.say(f"{what} is already running.", "bad")
            return
        try:
            subprocess.Popen([path], cwd=os.path.dirname(path))
            self.say(f"started {what}", "good")
        except OSError as e:
            messagebox.showerror("Could not start", f"{what}: {e}")

    def launch(self, script):
        exe = PYW if os.path.exists(PYW) else PY
        try:
            subprocess.Popen([exe, os.path.join(HERE, script)], cwd=HERE)
            self.say(f"launched {script}")
        except OSError as e:
            messagebox.showerror("Could not launch", f"{script}: {e}")

    def report_callback_exception(self, exc, val, tb):
        import traceback
        text = "".join(traceback.format_exception(exc, val, tb))
        with open(LOGFILE, "a", encoding="utf-8") as lg:
            lg.write(text)
        self.say(text, "bad")


def dpi_aware():
    """Crisp text on a scaled laptop screen (125 %/150 %) instead of a blurry stretched window."""
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(1)
    except Exception:
        try:
            ctypes.windll.user32.SetProcessDPIAware()
        except Exception:
            pass


if __name__ == "__main__":
    dpi_aware()
    Panel().mainloop()
