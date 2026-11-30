"""World Editor GUI rework (player 2026-11-13 modal: EDITOR LAYOUT + AMBER; "make images like road images for Road
button, the undo arrow for undo button"): top toolbar with icons, right inspector, bottom status bar, F1 help, F2 hide.
Neutral grey panels, one amber accent."""
import re

SRC = "D:\\Projects Overflow\\City Racing Work\\rust\\crworld\\src\\"


def load(name):
    b = open(SRC + name, "rb").read().decode("utf-8")
    return b, ("\r\n" if "\r\n" in b else "\n"), b.replace("\r\n", "\n")


def save(name, t, nl):
    open(SRC + name, "wb").write(t.replace("\n", nl).encode("utf-8"))
    print(name, "done")


def rep(t, a, c, n=1):
    assert t.count(a) == n, (a[:80], t.count(a))
    return t.replace(a, c)


# ---------------------------------------------------------------- lib.rs
_, nl, t = load("lib.rs")
t = rep(t, "pub mod grid;\n", "pub mod grid;\npub mod icons;\n")
save("lib.rs", t, nl)

# ---------------------------------------------------------------- ui.rs
_, nl, t = load("ui.rs")
t = rep(t, """//! The look is City Racing's own (Data/Interface: InfoBar, RequestBar, the race offer with its Decline / Accept! buttons, the
//! speedometer): dark oxblood panels with a lighter rim, dark grey inset buttons with orange-red labels, olive-gold rings.""",
"""//! The look (player 2026-11-13: "make it feels better on the eyes ... like people making World Editor"; modal: an editor
//! layout, amber accent): calm dark grey panels, light grey text, grey hints, and ONE accent - the amber of the game's
//! speedometer ring - for the active tool and switched-on settings. Buttons can carry a pixel-art icon (icons.rs).""")
t = rep(t, "    pub act: Act,\n    pub on: bool,\n}\n", "    pub act: Act,\n    pub on: bool,\n    /// icons.rs picture drawn before the label (0 = none)\n    pub icon: u8,\n}\n")
t = rep(t, "pub const GAP: f32 = 3.0;\n", "pub const GAP: f32 = 3.0;\n/// an icon's size in HUD units (icons.rs: 11 x 11 cells)\npub const ICON: f32 = 11.0;\n")
s = t.index("/// colours, 0xAARRGGBB, picked from the game's interface pictures")
e = t.index("/// lays buttons out left to right")
t = t[:s] + """/// colours, 0xAARRGGBB (2026-11-13): neutral dark grey, light grey text, amber accent
pub mod look {
    pub const PANEL: u32 = 0xE020_232A; // dark grey, ~88 % opaque
    pub const PANEL_TOP: u32 = 0xE026_2A31;
    pub const RIM_LIGHT: u32 = 0xFF34_3943; // a hairline of light along the top
    pub const RIM_DARK: u32 = 0xFF0D_0F12;
    pub const RIM_SIDE: u32 = 0xFF14_161A; // the border
    pub const TITLE: u32 = 0xFFE8_B04A; // amber: the accent (the speedometer's ring)
    pub const BTN: u32 = 0xFF2B_2F37;
    pub const BTN_HOVER: u32 = 0xFF3A_404A;
    pub const BTN_ON: u32 = 0xFF4A_3A1E; // dark amber, lit
    pub const EDGE: u32 = 0xFF3A_3F48;
    pub const EDGE_HOVER: u32 = 0xFF6A_717C;
    pub const EDGE_ON: u32 = 0xFFE8_B04A;
    pub const LABEL: u32 = 0xFFDA_DDE3;
    pub const LABEL_ON: u32 = 0xFFFF_E2A8;
    pub const TEXT: u32 = 0xFFDA_DDE3; // body text
    pub const TEXT_HI: u32 = 0xFFF2_F4F7; // what to do now
    pub const HINT: u32 = 0xFF8E_96A0; // background facts, key lists
}

""" + t[e:]
t = rep(t, "        self.out.push(Button { x: self.x, y: self.y, w, h: BTN_H, label: label.to_string(), act, on });\n        self.x += w + GAP;\n        self.used = true;\n    }\n",
        "        self.out.push(Button { x: self.x, y: self.y, w, h: BTN_H, label: label.to_string(), act, on, icon: 0 });\n        self.x += w + GAP;\n        self.used = true;\n    }\n\n"
        "    /// a button with an icon (and a label, or none: an icon-only toolbar button)\n"
        "    pub fn push_icon(&mut self, icon: u8, label: &str, act: Act, on: bool) {\n"
        "        let w = PAD + ICON + if label.is_empty() { PAD - 1.0 } else { 3.0 + (self.measure)(label) + PAD };\n"
        "        if self.used && self.x + w > self.right {\n"
        "            self.newline();\n"
        "        }\n"
        "        self.out.push(Button { x: self.x, y: self.y, w, h: BTN_H, label: label.to_string(), act, on, icon });\n"
        "        self.x += w + GAP;\n"
        "        self.used = true;\n"
        "    }\n\n"
        "    /// a little space between groups of buttons on one row\n"
        "    pub fn gap(&mut self, w: f32) {\n"
        "        if self.used {\n"
        "            self.x += w;\n"
        "        }\n"
        "    }\n")
save("ui.rs", t, nl)

# ---------------------------------------------------------------- the tools' own sections: text(...); y += line; -> para
def convert(t):
    out, k, n = [], 0, 0
    while True:
        i = t.find("text(", k)
        if i < 0:
            out.append(t[k:])
            break
        if i > 0 and (t[i - 1].isalnum() or t[i - 1] in "_."):
            out.append(t[k:i + 5])
            k = i + 5
            continue
        depth, j = 0, i + 4
        while True:
            c = t[j]
            if c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
                if depth == 0:
                    break
            elif c == '"':
                j += 1
                while t[j] != '"':
                    j += 2 if t[j] == "\\" else 1
            j += 1
        inner = t[i + 5:j]
        rest = t[j + 1:]
        m = re.match(r";\n(\s*)y \+= (line|L);\n", rest)
        args, d, cur, q = [], 0, "", False
        p = 0
        while p < len(inner):
            c = inner[p]
            if q:
                cur += c
                if c == "\\":
                    cur += inner[p + 1]
                    p += 1
                elif c == '"':
                    q = False
            elif c == '"':
                q = True
                cur += c
            elif c in "([{":
                d += 1
                cur += c
            elif c in ")]}":
                d -= 1
                cur += c
            elif c == "," and d == 0:
                args.append(cur.strip())
                cur = ""
            else:
                cur += c
            p += 1
        if cur.strip():
            args.append(cur.strip())
        if m and len(args) == 5 and args[0] == "hud" and args[2] == "y":
            out.append(t[k:i] + f"y = para(hud, {args[1]}, y, {args[3]}, {args[4]}, {m.group(2)});\n")
            k = j + 1 + m.end()
            n += 1
        else:
            out.append(t[k:j + 1])
            k = j + 1
    return "".join(out), n


for name in ["objtool.rs", "bridgetool.rs", "grasstool.rs", "terraintool.rs", "texpaint.rs"]:
    _, nl, t = load(name)
    t, n = convert(t)
    print(" ", name, n, "lines -> para")
    save(name, t, nl)

# ---------------------------------------------------------------- game.rs
_, nl, t = load("game.rs")
t = rep(t, "const VK_F1: u32 = 0x70;\n", "const VK_F1: u32 = 0x70;\nconst VK_F2: u32 = 0x71;\n")
t = rep(t, "    panel_box: (f32, f32, f32, f32),\n", "    /// what the panels cover (toolbar, inspector, status bar, help): nothing under them is painted or picked\n    panel_box: Vec<(f32, f32, f32, f32)>,\n    /// F1: the help window\n    help: bool,\n")
t = rep(t, "        panel_box: (0.0, 0.0, 0.0, 0.0),\n", "        panel_box: Vec::new(),\n        help: false,\n")
t = rep(t, """        let (x, y, w, h) = self.panel_box;
        ux >= x && ux < x + w && uy >= y && uy < y + h""",
        """        self.panel_box.iter().any(|&(x, y, w, h)| ux >= x && ux < x + w && uy >= y && uy < y + h)""")
t = rep(t, "        VK_F1 if !repeat => e.panel = !e.panel,\n",
        "        VK_F1 if !repeat => e.help = !e.help,\n        VK_F2 if !repeat => e.panel = !e.panel,\n")
t = rep(t, """fn height(x: f32, z: f32) -> f32 {""", """/// the right edge the inspector's text wraps at (cw_draw2d sets it every frame)
static mut PANEL_RIGHT: f32 = 800.0;

/// a paragraph in the inspector: wrapped on spaces at PANEL_RIGHT, in the calm panel colours (the tools' old yellow /
/// white / grey become body text / bright / hint; warnings keep their own); returns the y under it
fn para(hud: u32, x: f32, y: f32, s: &str, col: u32, line: f32) -> f32 {
    let col = match col {
        YELLOW => look::TEXT,
        WHITE => look::TEXT_HI,
        GREY => look::HINT,
        c => c,
    };
    let right = unsafe { PANEL_RIGHT };
    let mut y = y;
    let mut cur = String::new();
    for word in s.split(' ') {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if !cur.trim().is_empty() && x + text_w(hud, &cand) > right {
            text(hud, x, y, cur.trim_end(), col);
            y += line;
            cur = word.to_string();
        } else {
            cur = cand;
        }
    }
    text(hud, x, y, cur.trim(), col);
    y + line
}

/// what an icon-only button does, for the status bar while the mouse is on it
fn act_name(a: Act) -> String {
    match a {
        Act::Undo => "Undo   Ctrl+Z".into(),
        Act::Redo => "Redo   Ctrl+Y".into(),
        Act::Save => "Save   Ctrl+S".into(),
        Act::Key(0x4D) => "Mouse look   M  (or hold the right mouse button)".into(),
        Act::Key(VK_INSERT) => "Show the AI routes   Insert".into(),
        Act::Key(VK_F1) => "Help   F1".into(),
        Act::Key(VK_F2) => "Hide the editor   F2".into(),
        _ => String::new(),
    }
}

fn height(x: f32, z: f32) -> f32 {""")

s = t.index("    if !e.panel {\n        let mut f = Flow::new(4.0, 4.0, 300.0, &measure);")
e_ = t.index("    e.panel_box = (left, 0.0, PANEL_W, y + 4.0);\n    publish_buttons(&e.buttons);\n}\n") + len("    e.panel_box = (left, 0.0, PANEL_W, y + 4.0);\n    publish_buttons(&e.buttons);\n}\n")
old = t[s:e_]
# keep the tools' section and the stats block from the old body, converted to wrapping paragraphs
a = old.index("    if e.tool == Tool::Objects {")
b_ = old.index("    let mut f = Flow::new(x, y + 1.0, right, &measure);")
middle, nm = convert(old[a:b_])
middle = middle.replace("""            let ai = if e.r.with_line { "L: AI line on" } else { "L: AI line OFF, road only" };
                let on_water = if e.r.solid_on_water { "O: solid on the water" } else { "O: follows the ground under water" };
                y = para(hud, x, y, &format!("{ai}    {on_water}"), YELLOW, L);""", """            let ai = if e.r.with_line { "L: AI line on" } else { "L: AI line OFF, road only" };
                let on_water = if e.r.solid_on_water { "O: solid on the water" } else { "O: follows the ground under water" };
                y = para(hud, x, y, ai, YELLOW, L);
                y = para(hud, x, y, on_water, YELLOW, L);""")
print("  game.rs tool section:", nm, "lines -> para")
# a lone "y += L;" left after paragraphs only added blank lines: keep them (spacing between groups)
new = """    if !e.panel {
        let mut f = Flow::new(4.0, 4.0, 300.0, &measure);
        f.push_icon(crate::icons::HIDE, "World Editor  F2", Act::ShowPanel, false);
        let b = f.out[0].clone();
        draw_button(hud, &b, b.contains(ux, uy));
        e.panel_box = vec![(b.x, b.y, b.w, b.h)];
        e.buttons = f.out;
        publish_buttons(&e.buttons);
        return;
    }
    use crate::icons;
    const L: f32 = 11.0;
    const INSP_W: f32 = 236.0;
    const STATUS_H: f32 = 15.0;
    // the game's own stats (H) fill the top left corner: the toolbar starts beside them
    let left = if e.var(V_SHOW) != 0 { 116.0 } else { 0.0 };
    let mut bs: Vec<Button> = Vec::new();
    let mut boxes: Vec<(f32, f32, f32, f32)> = Vec::new();

    // ---- toolbar: Undo Redo Save | the nine tools | mouse look, AI routes, help, hide
    let mut tb = Flow::new(left + 4.0, 3.0, 796.0, &measure);
    tb.push_icon(icons::UNDO, "", Act::Undo, false);
    tb.push_icon(icons::REDO, "", Act::Redo, false);
    tb.push_icon(icons::SAVE, "", Act::Save, e.unsaved());
    tb.gap(8.0);
    for (n, t, name, ic) in [(1u8, Tool::Road, "1 Road", icons::ROAD), (2, Tool::Walk, "2 Walkway", icons::WALK),
                             (3, Tool::Erase, "3 Erase", icons::ERASE), (4, Tool::Objects, "4 Objects", icons::OBJECTS),
                             (5, Tool::Ground, "5 Ground", icons::GROUND), (6, Tool::Bridge, "6 Bridge", icons::BRIDGE),
                             (7, Tool::Grass, "7 Grass", icons::GRASS), (8, Tool::Terrain, "8 Terrain", icons::TERRAIN),
                             (9, Tool::Path, "9 AI path", icons::PATH)] {
        tb.push_icon(ic, name, Act::Tool(n), e.tool == t);
    }
    tb.gap(8.0);
    tb.push_icon(icons::LOOK, "", Act::Key(0x4D), e.look_lock);
    tb.push_icon(icons::ROUTES, "", Act::Key(VK_INSERT), e.routes_on);
    tb.push_icon(icons::HELP, "", Act::Key(VK_F1), e.help);
    tb.push_icon(icons::HIDE, "", Act::Key(VK_F2), false);
    let bar_h = tb.bottom() + 1.0;
    panel_frame(left, 0.0, 800.0 - left, bar_h);
    boxes.push((left, 0.0, 800.0 - left, bar_h));
    bs.extend(tb.out);

    // ---- inspector (right): the tool's name, what to do, its settings
    let ix = 800.0 - INSP_W;
    let iy = bar_h + 2.0;
    let x = ix + 6.0;
    let right = 800.0 - 6.0;
    unsafe { PANEL_RIGHT = right };
    // as tall as it came out last frame: the lines and buttons decide that below
    let last_h = e.panel_box.get(1).map_or(60.0, |b| b.3);
    panel_frame(ix, iy, INSP_W, last_h.max(40.0));
    let mut y = iy + 5.0;
    let title = match e.tool {
        Tool::Road => "ROAD",
        Tool::Walk => "WALKWAY",
        Tool::Erase => "ERASE",
        Tool::Objects => "OBJECTS",
        Tool::Ground => "GROUND PAINT",
        Tool::Bridge => "BRIDGE",
        Tool::Grass => "GRASS",
        Tool::Terrain => "TERRAIN",
        Tool::Path => "AI PATH",
    };
    text(hud, x, y, title, look::TITLE);
    y += L + 4.0;
""" + middle + """    let plain_line = e.tool == Tool::Road && e.r.surface.line_only();
    if plain_line {
        y = para(hud, x, y, &format!("[ ] lanes {:.1} m", lane_metres(e.lane)), YELLOW, L);
    }
    let mut f = Flow::new(x, y + 2.0, right, &measure);
    e.options(&mut f);
    y = f.bottom() + 2.0;
    bs.extend(f.out);
    boxes.push((ix, iy, INSP_W, y + 3.0 - iy));

    // ---- status bar: a message, what the button under the mouse does, or the camera keys; saved or not on the right
    let sy = 600.0 - STATUS_H;
    panel_frame(0.0, sy, 800.0, STATUS_H);
    boxes.push((0.0, sy, 800.0, STATUS_H));
    let saved = if e.unsaved() {
        let mut parts = Vec::new();
        if !e.changed.is_empty() {
            parts.push(format!("{} line cells", e.changed.len()));
        }
        if !e.o.dirty.is_empty() {
            parts.push("objects".to_string());
        }
        if e.r.unsaved() {
            parts.push("roads".to_string());
        }
        if e.b.unsaved() {
            parts.push("bridges".to_string());
        }
        if e.gr.unsaved() {
            parts.push("grass".to_string());
        }
        if e.g.unsaved() {
            parts.push("paint".to_string());
        }
        format!("NOT SAVED: {}", parts.join(", "))
    } else {
        "all saved".to_string()
    };
    let sw = text_w(hud, &saved);
    text(hud, 794.0 - sw, sy + 2.0, &saved, if e.unsaved() { look::TITLE } else { look::HINT });
    let hover = bs.iter().find(|b| b.contains(ux, uy) && b.label.is_empty()).map(|b| act_name(b.act));
    let (msg, col) = if e.frame.wrapping_sub(e.msg_frame) < MSG_FRAMES {
        (e.msg.clone(), e.msg_col)
    } else if let Some(h) = hover {
        (h, look::TEXT_HI)
    } else {
        ("Right mouse or M: look    W A S D E Q: fly    Shift: fast    F1: help".to_string(), look::HINT)
    };
    text(hud, 6.0, sy + 2.0, &msg, col);

    // ---- F1: help
    if e.help {
        let lines = [
            "Hold the right mouse button or press M: look around",
            "W A S D: fly    E / Q: up / down    Shift: fast",
            "1 - 9: the tools    Ctrl+Z: undo    Ctrl+Y: redo    Ctrl+S: save",
            "T: time of day    H: the game's stats    Insert: show the AI routes",
            "Each tool's keys are written on its buttons, on the right",
            "F1: close this help    F2: hide the whole editor",
        ];
        let hw = 430.0;
        let hh = 22.0 + lines.len() as f32 * L + 6.0;
        let (hx, hy) = (((800.0 - INSP_W) - hw) / 2.0, 170.0);
        panel_frame(hx, hy, hw, hh);
        text(hud, hx + 8.0, hy + 6.0, "HELP", look::TITLE);
        for (k, l) in lines.iter().enumerate() {
            text(hud, hx + 8.0, hy + 22.0 + k as f32 * L, l, look::TEXT);
        }
        boxes.push((hx, hy, hw, hh));
    }
    for b in &bs {
        draw_button(hud, b, b.contains(ux, uy));
    }
    e.buttons = bs;
    e.panel_box = boxes;
    publish_buttons(&e.buttons);
}
"""
t = t[:s] + new + t[e_:]

t = rep(t, """/// the editor's panel, framed like the game's own bars: oxblood body, lighter top band, light rim above, dark below
fn panel_frame(x: f32, y: f32, w: f32, h: f32) {
    rect2(x, y, w, h, look::RIM_SIDE);
    rect2(x + 1.0, y + 1.0, w - 2.0, h - 2.0, look::PANEL);
    rect2(x + 1.0, y + 1.0, w - 2.0, 18.0, look::PANEL_TOP);
    rect2(x + 1.0, y + 1.0, w - 2.0, 1.0, look::RIM_LIGHT);
    rect2(x + 1.0, y + h - 2.0, w - 2.0, 1.0, look::RIM_DARK);
}""", """/// a panel (2026-11-13): flat dark grey with a thin border and a hairline of light along its top
fn panel_frame(x: f32, y: f32, w: f32, h: f32) {
    rect2(x, y, w, h, look::RIM_SIDE);
    rect2(x + 1.0, y + 1.0, w - 2.0, h - 2.0, look::PANEL);
    rect2(x + 1.0, y + 1.0, w - 2.0, 1.0, look::RIM_LIGHT);
}""")
t = rep(t, """/// a button like the race offer's Decline / Accept!: dark inset, olive edge, orange label; lit oxblood with a gold ring when on
fn draw_button(hud: u32, b: &Button, hover: bool) {
    let (fill, edge, label) = if b.on {
        (look::BTN_ON, look::EDGE_ON, look::LABEL_ON)
    } else if hover {
        (look::BTN_HOVER, look::EDGE_HOVER, look::LABEL)
    } else {
        (look::BTN, look::EDGE, look::LABEL)
    };
    rect2(b.x, b.y, b.w, b.h, edge);
    rect2(b.x + 1.0, b.y + 1.0, b.w - 2.0, b.h - 2.0, fill);
    rect2(b.x + 1.0, b.y + 1.0, b.w - 2.0, 1.0, 0x30FF_FFFF);
    text(hud, b.x + ui::PAD, b.y + 3.0, &b.label, label); // the player: labels sat too close to the top edge
}""", """/// a button (2026-11-13): grey, lighter under the mouse, dark amber with an amber ring when on; its icon (icons.rs) drawn
/// as filled runs in the label's colour (amber when on), then the label
fn draw_button(hud: u32, b: &Button, hover: bool) {
    let (fill, edge, label) = if b.on {
        (look::BTN_ON, look::EDGE_ON, look::LABEL_ON)
    } else if hover {
        (look::BTN_HOVER, look::EDGE_HOVER, look::TEXT_HI)
    } else {
        (look::BTN, look::EDGE, look::LABEL)
    };
    rect2(b.x, b.y, b.w, b.h, edge);
    rect2(b.x + 1.0, b.y + 1.0, b.w - 2.0, b.h - 2.0, fill);
    let mut tx = b.x + ui::PAD;
    if b.icon != 0 {
        let (ix, iy) = (b.x + ui::PAD - 1.0, b.y + ((b.h - ui::ICON) / 2.0).floor());
        let ic = if b.on { look::TITLE } else { label };
        for (cx, cy, w) in crate::icons::runs(b.icon) {
            rect2(ix + cx as f32, iy + cy as f32, w as f32, 1.0, ic);
        }
        tx = ix + ui::ICON + 3.0;
    }
    if !b.label.is_empty() {
        text(hud, tx, b.y + 3.0, &b.label, label); // the player: labels sat too close to the top edge
    }
}""")
save("game.rs", t, nl)
