"""Panel (player 2026-11-12): 'Start the game' + 'Start World Editor' buttons that start game.exe directly (no console)."""
import io
p = r"D:\Projects Overflow\City Racing Work\crpanel.py"
t = io.open(p, encoding="utf-8", newline="").read()
crlf = "\r\n" in t
t = t.replace("\r\n", "\n")


def rep(a, b):
    global t
    assert t.count(a) == 1, (a[:80], t.count(a))
    t = t.replace(a, b)


rep('''def game_running():
    """True when THIS install's game.exe runs''', '''EDITOR_EXE = r"D:\Projects Overflow\City Racing Editor\game.exe"     # the World Editor's own copy of the game


def game_running(path=None):
    """True when THIS install's game.exe (or the game.exe at `path`) runs''')
rep("        want = os.path.normcase(os.path.abspath(racemod.GAME))\n",
    "        want = os.path.normcase(os.path.abspath(path or racemod.GAME))\n")

rep('''    def launch(self, script):''', '''    def start_exe(self, path, what):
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

    def launch(self, script):''')

rep('''        for text, cmd, tip in (
                ("Car Tuner", lambda: self.launch("cartuner.py"),''', '''        for text, cmd, tip in (
                ("Start the game", lambda: self.start_exe(racemod.GAME, "the game"),
                 "Starts City Racing RE with everything applied, the same as its desktop shortcut."),
                ("Car Tuner", lambda: self.launch("cartuner.py"),''')
rep('''                ("Open World Editor", lambda: os.startfile(os.path.join(HERE, "World Editor.bat")),''',
    '''                ("Start World Editor", lambda: self.start_exe(EDITOR_EXE, "the World Editor"),''')

if crlf:
    t = t.replace("\n", "\r\n")
io.open(p, "w", encoding="utf-8", newline="").write(t)
print("start buttons done")
