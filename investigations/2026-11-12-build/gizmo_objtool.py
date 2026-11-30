"""Gizmo package, part 2: objtool.rs (pose up vector, gizmo drags, gravity-gun twist, wheel, number fields, scaled copies),
gizmo.rs (Default for Mode), ui.rs (Act::Field). Every replacement must match exactly once."""
import io
S = r"D:\Projects Overflow\City Racing Work\rust\crworld\src"


def patch(name, reps):
    p = S + "\\" + name
    t = io.open(p, encoding="utf-8", newline="").read()
    crlf = "\r\n" in t
    t = t.replace("\r\n", "\n")
    for a, b in reps:
        assert t.count(a) == 1, (name, a[:80], t.count(a))
        t = t.replace(a, b)
    if crlf:
        t = t.replace("\n", "\r\n")
    io.open(p, "w", encoding="utf-8", newline="").write(t)
    print(name, "ok", len(reps))


patch("gizmo.rs", [
    ("impl Mode {\n", "impl Default for Mode {\n    fn default() -> Self {\n        Mode::Move\n    }\n}\n\nimpl Mode {\n"),
])

patch("ui.rs", [
    ("    RestoreUnder,\n}\n", "    RestoreUnder,\n    /// tool 4: edit one of the object's number fields (0-2 position, 3-5 heading pitch roll, 6-8 size %)\n    Field(usize),\n}\n"),
    ("        Act::Key(vk) => 1000 + vk,\n", "        Act::Key(vk) => 1000 + vk,\n        Act::Field(i) => 500 + i as u32,\n"),
])

GIZMO_IMPL = r'''
// ---- the gizmo: Move / Rotate / Scale handles, the gravity-gun twist, the wheel, number fields ----------------------------------

const ROLL_HOOK: u32 = 0x0042_96E2; // the objup extra's jump: the loader then reads "Object up direction:"
const TWIST_DEG: f32 = 0.4; // per raw mouse count
const TWIST_SNAP: f32 = 15.0;
const TWIST_STILL: i32 = 4; // counts: less than this and a quick right click still cancels, as before
const ROT_SNAP: f32 = 15.0;
const ROT_SNAP_FINE: f32 = 5.0;
const MOVE_SNAP: f32 = 0.25;
const MOVE_SNAP_BIG: f32 = 1.0;
const VK_MENU: i32 = 0x12;
const FIELDS: [&str; 9] = ["X", "Y", "Z", "Heading", "Pitch", "Roll", "Size X", "Size Y", "Size Z"];

/// the running game reads an object's up line (the `objup` extra is in this exe): roll is saved, so it may be edited
pub fn roll_ok() -> bool {
    unsafe { *(ROLL_HOOK as usize as *const u8) == 0xE9 }
}

fn rolled(up: [f32; 3]) -> bool {
    up[0].abs() > 1e-4 || up[2].abs() > 1e-4 || (up[1] - 1.0).abs() > 1e-4
}

fn key_down(vk: i32) -> bool {
    unsafe { GetKeyState(vk) < 0 }
}

impl Pose {
    pub fn basis(&self) -> Basis {
        let f = v3(self.look[0] - self.pos[0], self.look[1] - self.pos[1], self.look[2] - self.pos[2]);
        Basis::of(f, v3(self.up[0], self.up[1], self.up[2]))
            .or_else(|| Basis::of(f, WORLD_UP))
            .unwrap_or(Basis { r: v3(1.0, 0.0, 0.0), u: WORLD_UP, f: v3(0.0, 0.0, 1.0) })
    }

    /// the same object turned to a frame. Its up is stored only when it really rolls: a pitched object keeps (0, 1, 0), which the
    /// game turns into exactly the same matrix, so nothing new is written for it
    fn with_basis(&self, b: &Basis) -> Pose {
        let p = self.pos;
        let roll = b.angles().2;
        let up = if roll.abs() < 0.01 { UP } else { [b.u.x, b.u.y, b.u.z] };
        Pose { pos: p, look: [p[0] + b.f.x * LOOK_M, p[1] + b.f.y * LOOK_M, p[2] + b.f.z * LOOK_M], up, part: self.part, raw: None }
    }
}

pub struct GDrag {
    id: usize,
    k: usize,
    from: Pose,
    item: Basis,
    axis: V3,
    c: V3,
    t0: f32,
    v0: Option<V3>,
    mx0: i32,
    scale0: [f32; 3],
    scale: [f32; 3],
    uniform: bool,
    applied: f32,
}

pub struct Twist {
    id: usize,
    from: Pose,
    cam_r: V3,
    dx: i32,
    dy: i32,
    moved: i32,
    applied: (f32, f32, f32),
}

impl Ed {
    /// the gizmo's axes on an object: its own, or the world's; scaling always works on the model's own axes
    fn gizmo_axes(&self, id: usize) -> Basis {
        let own = self.o.items[id].pose.basis();
        if self.o.mode == Mode::Scale || !self.o.world {
            own
        } else {
            Basis { r: v3(1.0, 0.0, 0.0), u: WORLD_UP, f: v3(0.0, 0.0, 1.0) }
        }
    }

    /// the object the gizmo is on: the selected one, when nothing is carried or twisted
    fn gizmo_target(&self) -> Option<usize> {
        if self.o.carry.is_some() || self.o.twist.is_some() {
            return None;
        }
        self.o.sel.filter(|&i| self.o.items[i].obj != 0 && self.o.items[i].alive)
    }

    fn gizmo_frame(&self, id: usize) -> (V3, Basis, f32) {
        let p = self.o.items[id].pose.pos;
        let c = v3(p[0], p[1], p[2]);
        let len = (c.sub(self.view.eye).dot(c.sub(self.view.eye))).sqrt() * gizmo::HANDLE_K;
        (c, self.gizmo_axes(id), len.max(0.5))
    }

    fn gizmo_lines(&self, id: usize) -> Vec<Vec<V3>> {
        let (c, b, len) = self.gizmo_frame(id);
        (0..3).map(|k| gizmo::handle(self.o.mode, c, &b, k, len)).collect()
    }

    /// a press on a handle starts a gizmo drag. True: it did.
    fn gizmo_press(&mut self) -> bool {
        let Some(id) = self.gizmo_target() else { return false };
        let lines: Vec<Vec<Option<(f32, f32)>>> =
            self.gizmo_lines(id).iter().map(|l| l.iter().map(|&p| self.view.project(p, self.w, self.h)).collect()).collect();
        let Some(k) = gizmo::pick((self.mx as f32, self.my as f32), &lines) else { return false };
        let (c, b, len) = self.gizmo_frame(id);
        let axis = b.axis(k);
        let eye = self.view.eye;
        let ray = self.view.ray(self.mx as f32, self.my as f32, self.w, self.h);
        let it = &self.o.items[id];
        let scale0 = gizmo::parse_scaled(&it.name).1.map(|v| v as f32 / 100.0);
        let t0 = gizmo::ray_axis(eye, ray, c, axis).unwrap_or(len);
        let v0 = gizmo::ray_plane(eye, ray, c, axis).map(|h| h.sub(c));
        self.o.gdrag = Some(GDrag {
            id,
            k,
            from: it.pose.clone(),
            item: it.pose.basis(),
            axis,
            c,
            t0: if self.o.mode == Mode::Scale { t0.max(len * 0.2) } else { t0 },
            v0,
            mx0: self.mx,
            scale0,
            scale: scale0,
            uniform: key_down(VK_SHIFT),
            applied: 0.0,
        });
        let s = match self.o.mode {
            Mode::Move => format!("Moving along {}", ["X", "Y", "Z"][k]),
            Mode::Rotate => format!("Turning round {}", ["X", "Y", "Z"][k]),
            Mode::Scale => if key_down(VK_SHIFT) { "Scaling evenly".to_string() } else { format!("Scaling {}", ["X", "Y", "Z"][k]) },
        };
        self.say(s, YELLOW);
        true
    }

    fn snapping(&self) -> bool {
        self.o.gsnap != key_down(VK_CONTROL)
    }

    /// a pose moved to `pos`, its turn and roll kept, in the part the point falls in
    fn shifted(&self, from: &Pose, pos: [f32; 3]) -> Pose {
        let look = [from.look[0] + pos[0] - from.pos[0], from.look[1] + pos[1] - from.pos[1], from.look[2] + pos[2] - from.pos[2]];
        let new = part_index(pos[0], pos[2]);
        Pose { pos, look, up: from.up, part: if self.o.locked.contains(&new) { from.part } else { new }, raw: None }
    }

    /// every frame of a gizmo drag
    fn gizmo_frame_drag(&mut self) {
        let Some(g) = &self.o.gdrag else { return };
        let eye = self.view.eye;
        let ray = self.view.ray(self.mx as f32, self.my as f32, self.w, self.h);
        let (id, from, axis, c) = (g.id, g.from.clone(), g.axis, g.c);
        match self.o.mode {
            Mode::Move => {
                let Some(t) = gizmo::ray_axis(eye, ray, c, axis) else { return };
                let mut d = t - g.t0;
                if self.snapping() {
                    d = gizmo::snap(d, if key_down(VK_SHIFT) { MOVE_SNAP_BIG } else { MOVE_SNAP });
                }
                if (d - g.applied).abs() < 0.01 {
                    return;
                }
                let pos = [from.pos[0] + axis.x * d, from.pos[1] + axis.y * d, from.pos[2] + axis.z * d];
                let p = self.shifted(&from, pos);
                if let Some(g) = &mut self.o.gdrag {
                    g.applied = d;
                }
                self.set_pose(id, p);
                self.say(format!("Moved {d:+.2} m along {}", ["X", "Y", "Z"][self.o.gdrag.as_ref().map_or(0, |g| g.k)]), YELLOW);
            }
            Mode::Rotate => {
                let ang = match (g.v0, gizmo::ray_plane(eye, ray, c, axis)) {
                    (Some(v0), Some(h)) if v0.dot(v0) > 1e-6 => gizmo::angle_round(v0, h.sub(c), axis),
                    // the ring seen edge on: the mouse's sideways travel turns it
                    _ => (self.mx - g.mx0) as f32 * TWIST_DEG,
                };
                let ang = if self.snapping() { gizmo::snap(ang, if key_down(VK_SHIFT) { ROT_SNAP_FINE } else { ROT_SNAP }) } else { ang };
                if (ang - g.applied).abs() < 0.2 {
                    return;
                }
                let mut b = g.item.rotated(axis, ang);
                let mut note = String::new();
                if !roll_ok() {
                    let lev = b.levelled();
                    if (lev.u.sub(b.u)).dot(lev.u.sub(b.u)) > 1e-4 {
                        note = " (roll needs the 'Object roll' extra: kept level)".into();
                    }
                    b = lev;
                }
                let p = from.with_basis(&b);
                if let Some(g) = &mut self.o.gdrag {
                    g.applied = ang;
                }
                self.set_pose(id, p);
                let (h, pi, r) = b.angles();
                self.say(format!("Turned {ang:+.1}: heading {h:.1}  pitch {pi:.1}  roll {r:.1}{note}"), YELLOW);
            }
            Mode::Scale => {
                let Some(t) = gizmo::ray_axis(eye, ray, c, axis) else { return };
                let mut k = (t / g.t0).clamp(0.05, 50.0);
                if self.snapping() {
                    k = gizmo::snap(k, gizmo::SCALE_STEP).max(gizmo::SCALE_STEP);
                }
                let (uniform, axis_k, scale0) = (g.uniform, g.k, g.scale0);
                let mut s = scale0;
                for (j, v) in s.iter_mut().enumerate() {
                    if uniform || j == axis_k {
                        *v = (*v * k).clamp(gizmo::SCALE_MIN, gizmo::SCALE_MAX);
                    }
                }
                if let Some(g) = &mut self.o.gdrag {
                    g.scale = s;
                }
                let p = gizmo::percents(s);
                self.say(format!("Size {} {} {} %  (let go to make it)", p[0], p[1], p[2]), YELLOW);
            }
        }
    }

    /// the end of a gizmo drag: one undo step
    fn gizmo_release(&mut self) {
        let Some(g) = self.o.gdrag.take() else { return };
        match self.o.mode {
            Mode::Move | Mode::Rotate => {
                let to = self.o.items[g.id].pose.clone();
                if to.pos != g.from.pos || to.look != g.from.look || to.up != g.from.up {
                    self.undo.push(Step::Obj(ObjOp::Moved { id: g.id, from: g.from, to, frame: self.frame.wrapping_sub(JOIN_FRAMES) }));
                    self.redo.clear();
                }
            }
            Mode::Scale => {
                if gizmo::percents(g.scale) != gizmo::percents(g.scale0) {
                    self.set_scale(g.id, g.scale);
                }
            }
        }
    }

    /// A scaled copy of a model, made once per size and reused: its meshes (the main one and every part) scaled, and a
    /// description pointing at them. They go into the archives and the game's file table like a stretched bridge.
    fn make_scaled(&mut self, base: &str, p: [u32; 3]) -> Result<String, String> {
        let name = gizmo::scaled_name(base, p);
        if p == [100, 100, 100] || bridgetool::record(bridgetool::TABLE_OBJECTS, &name).is_some() {
            return Ok(name);
        }
        let text = bridgetool::read_text(base).ok_or("no description of that model")?;
        let meshes = crate::bridge::meshes_of(&text);
        if meshes.is_empty() {
            return Err("the model has no mesh line".into());
        }
        let s = p.map(|v| v as f32 / 100.0);
        let mut made = Vec::new();
        for (i, m) in meshes.iter().enumerate() {
            let b = bridgetool::read_world(m)?;
            let o = gizmo::scale_mesh(&b, s).ok_or(format!("{m} has a mesh layout the scaler does not know"))?;
            made.push((gizmo::scaled_mesh(&name, i), o));
        }
        let mut desc = crate::bridge::describe(&text, &made[0].0).ok_or("no mesh line")?;
        if made.len() > 1 {
            let parts: Vec<String> = made[1..].iter().map(|m| m.0.clone()).collect();
            desc = crate::bridge::describe_parts(&desc, &parts).ok_or("the part lines did not match")?;
        }
        for (n, b) in &made {
            self.add_file(bridgetool::TABLE_WORLD, n, b)?;
        }
        self.add_file(bridgetool::TABLE_OBJECTS, &name, &desc)?;
        Ok(name)
    }

    /// give an object a new size (scale per model axis, 1 = as shipped): one undo step
    fn set_scale(&mut self, id: usize, s: [f32; 3]) -> bool {
        let old = self.o.items[id].name.clone();
        let (base, _) = gizmo::parse_scaled(&old);
        let p = gizmo::percents(s);
        let new = match self.make_scaled(&base, p) {
            Ok(n) => n,
            Err(e) => {
                self.say(format!("Not scaled: {e}"), RED);
                return false;
            }
        };
        if new == old {
            return true;
        }
        let pose = self.o.items[id].pose.clone();
        let to = Pose { raw: None, ..pose.clone() };
        self.o.items[id].name = new.clone();
        if !self.set_pose(id, to.clone()) {
            self.o.items[id].name = old;
            self.set_pose(id, pose);
            return false;
        }
        self.undo.push(Step::Obj(ObjOp::Restyled { id, from: (old, pose), to: (new, to) }));
        self.redo.clear();
        self.say(format!("Size {} {} {} %", p[0], p[1], p[2]), GREEN);
        true
    }

    // ---- gravity gun ----

    /// right button down while carrying a new or copied object: twist it with the mouse. True: a twist started.
    pub fn obj_twist_start(&mut self) -> bool {
        let Some(id) = self.o.carry else { return false };
        self.o.twist = Some(Twist { id, from: self.o.items[id].pose.clone(), cam_r: self.view.right, dx: 0, dy: 0, moved: 0, applied: (0.0, 0.0, 0.0) });
        self.say("Twisting: move the mouse (Shift or Alt: roll, Ctrl: 15 degree steps), let go to keep it".into(), YELLOW);
        true
    }

    pub fn obj_twisting(&self) -> bool {
        self.o.twist.is_some()
    }

    pub fn obj_twist_add(&mut self, dx: i32, dy: i32) {
        if let Some(t) = &mut self.o.twist {
            t.dx += dx;
            t.dy += dy;
            t.moved += dx.abs() + dy.abs();
        }
    }

    /// let go of the right button: true when the mouse really moved (else it was a quick click)
    pub fn obj_twist_end(&mut self) -> bool {
        self.twist_apply();
        let Some(t) = self.o.twist.take() else { return false };
        t.moved >= TWIST_STILL
    }

    fn twist_apply(&mut self) {
        let Some(t) = &self.o.twist else { return };
        let (id, from, cam_r) = (t.id, t.from.clone(), t.cam_r);
        let roll_mode = key_down(VK_SHIFT) || key_down(VK_MENU);
        let (mut yaw, mut pitch, mut roll) = if roll_mode { (0.0, t.dy as f32 * TWIST_DEG, -(t.dx as f32) * TWIST_DEG) } else { (t.dx as f32 * TWIST_DEG, t.dy as f32 * TWIST_DEG, 0.0) };
        if key_down(VK_CONTROL) {
            yaw = gizmo::snap(yaw, TWIST_SNAP);
            pitch = gizmo::snap(pitch, TWIST_SNAP);
            roll = gizmo::snap(roll, TWIST_SNAP);
        }
        let a = t.applied;
        if (yaw - a.0).abs() + (pitch - a.1).abs() + (roll - a.2).abs() < 0.3 {
            return;
        }
        let start = from.basis();
        // the camera's axes, as the gravity gun: sideways turns it round the world's up, up and down tips it towards you
        let mut b = start.rotated(WORLD_UP, yaw).rotated(cam_r, pitch);
        b = b.rotated(b.f, roll);
        if !roll_ok() {
            b = b.levelled();
        }
        // the carried object stays where the cursor left it while it is twisted
        let here = self.o.items[id].pose.clone();
        let p = Pose { pos: here.pos, part: here.part, ..from.with_basis(&b) };
        if let Some(t) = &mut self.o.twist {
            t.applied = (yaw, pitch, roll);
        }
        self.set_pose(id, p);
        let (h, pi, r) = b.angles();
        self.say(format!("Heading {h:.0}  pitch {pi:.0}  roll {r:.0}"), YELLOW);
    }

    // ---- wheel ----

    /// mouse wheel in tool 4: raise or lower the carried / selected object (Ctrl finer), Shift: size up or down 5 %
    pub fn obj_wheel(&mut self, notches: i32) {
        if !self.obj_ready() || notches == 0 {
            return;
        }
        let step = if key_down(VK_CONTROL) { LIFT_FINE } else { LIFT } * notches as f32;
        if self.o.carry.is_some() {
            self.o.carry_rise += step;
            let s = format!("{:+.2} m over the ground", self.o.carry_rise);
            self.say(s, YELLOW);
            return;
        }
        let Some(id) = self.gizmo_target() else { return };
        if key_down(VK_SHIFT) {
            let now = gizmo::parse_scaled(&self.o.items[id].name).1.map(|v| v as f32 / 100.0);
            let k = 1.0 + gizmo::SCALE_STEP * notches as f32;
            self.set_scale(id, now.map(|v| v * k));
            return;
        }
        let mut pos = self.o.items[id].pose.pos;
        pos[1] += step;
        let p = self.moved_pose(id, pos);
        self.nudge(id, p);
        let pos = self.o.items[id].pose.pos;
        let s = format!("{:.2} m above the ground", pos[1] - self.floor(id, pos[0], pos[2]));
        self.say(s, YELLOW);
    }

    // ---- number fields ----

    fn field_value(&self, id: usize, k: usize) -> f32 {
        let it = &self.o.items[id];
        match k {
            0..=2 => it.pose.pos[k],
            3..=5 => {
                let (h, p, r) = it.pose.basis().angles();
                [h, p, r][k - 3]
            }
            _ => gizmo::parse_scaled(&it.name).1[k - 6] as f32,
        }
    }

    /// the text on a field's button
    pub fn field_label(&self, k: usize) -> String {
        let name = FIELDS[k];
        if let Some((f, s)) = &self.o.field {
            if *f == k {
                return format!("{name} {s}_");
            }
        }
        match self.gizmo_target() {
            Some(id) => {
                let v = self.field_value(id, k);
                match k {
                    0..=2 => format!("{name} {v:.2}"),
                    3..=5 => format!("{name} {v:.1}"),
                    _ => format!("{name} {v:.0}%"),
                }
            }
            None => format!("{name} -"),
        }
    }

    pub fn obj_field_start(&mut self, k: usize) {
        if self.gizmo_target().is_none() {
            self.say("Select an object first".into(), ORANGE);
            return;
        }
        if k == 5 && !roll_ok() {
            self.say("Roll needs the 'Object roll' extra in this game (World Editor exe with objup)".into(), ORANGE);
            return;
        }
        self.o.field = Some((k, String::new()));
        self.say(format!("Type the {}, Enter sets it, Esc leaves it, Tab next field", FIELDS[k].to_ascii_lowercase()), YELLOW);
    }

    pub fn obj_field_active(&self) -> bool {
        self.o.field.is_some()
    }

    /// a key while a field is being typed: every key is the field's
    pub fn obj_field_key(&mut self, vk: u32) -> bool {
        let Some((k, mut s)) = self.o.field.take() else { return false };
        let ch = match vk {
            0x30..=0x39 => Some((b'0' + (vk - 0x30) as u8) as char),
            0x60..=0x69 => Some((b'0' + (vk - 0x60) as u8) as char),
            0xBD | 0x6D => Some('-'),
            0xBE | 0x6E => Some('.'),
            _ => None,
        };
        if let Some(c) = ch {
            if s.len() < 12 {
                s.push(c);
            }
            self.o.field = Some((k, s));
            return true;
        }
        match vk {
            0x08 => {
                s.pop();
                self.o.field = Some((k, s));
            }
            0x1B => self.say("Left as it was".into(), GREY),
            0x09 => {
                if !s.is_empty() {
                    self.field_apply(k, &s);
                }
                let next = (k + 1) % FIELDS.len();
                let next = if next == 5 && !roll_ok() { 6 } else { next };
                self.obj_field_start(next);
            }
            0x0D => {
                if !s.is_empty() {
                    self.field_apply(k, &s);
                }
            }
            _ => self.o.field = Some((k, s)),
        }
        true
    }

    fn field_apply(&mut self, k: usize, s: &str) {
        let Some(id) = self.gizmo_target() else { return };
        let Ok(v) = s.parse::<f32>() else {
            self.say(format!("'{s}' is not a number"), RED);
            return;
        };
        if !v.is_finite() {
            return;
        }
        match k {
            0..=2 => {
                let from = self.o.items[id].pose.clone();
                let mut pos = from.pos;
                pos[k] = if k == 1 { v } else { v.clamp(-1199.0, 1199.0) };
                let p = self.shifted(&from, pos);
                self.nudge(id, p);
            }
            3..=5 => {
                let pose = self.o.items[id].pose.clone();
                let (mut h, mut p, mut r) = pose.basis().angles();
                match k {
                    3 => h = v,
                    4 => p = v.clamp(-gizmo::PITCH_MAX, gizmo::PITCH_MAX),
                    _ => r = v,
                }
                let mut b = Basis::from_angles(h, p, r);
                if !roll_ok() {
                    b = b.levelled();
                }
                let to = pose.with_basis(&b);
                self.nudge(id, to);
            }
            _ => {
                let mut sc = gizmo::parse_scaled(&self.o.items[id].name).1.map(|v| v as f32 / 100.0);
                sc[k - 6] = (v / 100.0).clamp(gizmo::SCALE_MIN, gizmo::SCALE_MAX);
                self.set_scale(id, sc);
            }
        }
    }

    // ---- drawing ----

    fn gizmo_draw3d(&self) {
        let Some(id) = self.gizmo_target() else { return };
        let active = self.o.gdrag.as_ref().map(|g| g.k);
        let cols = [RED, GREEN, BLUE];
        for (k, l) in self.gizmo_lines(id).iter().enumerate() {
            let col = if active == Some(k) { YELLOW } else { cols[k] };
            for w in l.windows(2) {
                line3(w[0], w[1], col);
            }
            if self.o.mode == Mode::Scale {
                // a small box at the end of each scale axis
                let (_, b, len) = self.gizmo_frame(id);
                let e = *l.last().unwrap();
                let (p, q) = (b.axis((k + 1) % 3).mul(len * 0.05), b.axis((k + 2) % 3).mul(len * 0.05));
                for (a, c) in [(p, q), (q, p.mul(-1.0)), (p.mul(-1.0), q.mul(-1.0)), (q.mul(-1.0), p)] {
                    line3(e.add(a), e.add(c), col);
                }
            }
        }
        // a scale drag shows the box it will make
        if let Some(g) = &self.o.gdrag {
            if self.o.mode == Mode::Scale {
                let obj = self.o.items[id].obj;
                if let Some((a, b)) = bounds(obj) {
                    let k = [g.scale[0] / g.scale0[0], g.scale[1] / g.scale0[1], g.scale[2] / g.scale0[2]];
                    let m = frame_of(obj);
                    let c = |x: bool, y: bool, z: bool| {
                        m.to_world(v3(if x { b.x } else { a.x } * k[0], if y { b.y } else { a.y } * k[1], if z { b.z } else { a.z } * k[2]))
                    };
                    for &(x, z) in &[(false, false), (true, false), (true, true), (false, true)] {
                        line3(c(x, false, z), c(x, true, z), GREEN);
                        line3(c(x, false, z), c(!z, false, x), GREEN);
                        line3(c(x, true, z), c(!z, true, x), GREEN);
                    }
                }
            }
        }
    }
}
'''

patch("objtool.rs", [
    ("use crate::cam::{ray_box, Frame};\n", "use crate::cam::{ray_box, Frame};\nuse crate::gizmo::{self, Basis, Mode, WORLD_UP};\n"),
    ("pub struct Pose {\n    pos: [f32; 3],\n    look: [f32; 3],\n    part: usize,\n    raw: Option<String>,\n}\n",
     "pub struct Pose {\n    pos: [f32; 3],\n    look: [f32; 3],\n    /// the up the game builds the matrix with: (0, 1, 0) unless the object rolls\n    up: [f32; 3],\n    part: usize,\n    raw: Option<String>,\n}\n"),
    ("        Pose { pos, look, part, raw: None }\n", "        Pose { pos, look, up: UP, part, raw: None }\n"),
    ("        Entry { name: self.name.clone(), pos: self.pose.pos, look: self.pose.look, raw: self.pose.raw.clone() }\n",
     "        Entry { name: self.name.clone(), pos: self.pose.pos, look: self.pose.look, raw: self.pose.raw.clone(), up: rolled(self.pose.up).then_some(self.pose.up) }\n"),
    ("    Deleted(usize),\n}\n", "    Deleted(usize),\n    /// a new model (a scaled copy, or back to the base): (name, pose) before and after\n    Restyled { id: usize, from: (String, Pose), to: (String, Pose) },\n}\n"),
    ("    pal: usize,\n    last_ms: u32,\n}\n",
     "    pal: usize,\n    last_ms: u32,\n"
     "    pub mode: Mode,\n"
     "    pub world: bool,\n"
     "    pub gsnap: bool,\n"
     "    gdrag: Option<GDrag>,\n"
     "    twist: Option<Twist>,\n"
     "    field: Option<(usize, String)>,\n"
     "    carry_rise: f32,\n"
     "}\n"),
    ("                    let pose = Pose { pos: e.pos, look: e.look, part: i, raw: e.raw };\n",
     "                    let pose = Pose { pos: e.pos, look: e.look, up: e.up.unwrap_or(UP), part: i, raw: e.raw };\n"),
    ("        let obj = add(MGR, name.as_ptr(), it.pose.pos.as_ptr(), it.pose.look.as_ptr(), UP.as_ptr(), -1);\n",
     "        let obj = add(MGR, name.as_ptr(), it.pose.pos.as_ptr(), it.pose.look.as_ptr(), it.pose.up.as_ptr(), -1);\n"),
    ("        Pose { pos, look, part: if self.o.locked.contains(&new) { p.part } else { new }, raw: None }\n    }\n",
     "        Pose { pos, look, up: p.up, part: if self.o.locked.contains(&new) { p.part } else { new }, raw: None }\n    }\n"),
    # frame: twist freezes the carry; gizmo drag
    ("        if let Some(id) = self.o.carry {\n            self.o.hover = None;\n            self.follow(id, 0.0, 0.0, 0.0);\n            return;\n        }\n",
     "        if let Some(id) = self.o.carry {\n            self.o.hover = None;\n            if self.o.twist.is_some() {\n                self.twist_apply();\n            } else {\n                let rise = self.o.carry_rise;\n                self.follow(id, 0.0, 0.0, rise);\n            }\n            return;\n        }\n"
     "        if self.o.gdrag.is_some() {\n            self.o.hover = None;\n            self.gizmo_frame_drag();\n            return;\n        }\n"),
    # press: handles first
    ("        // the selected object stays selected when it is under the cursor: Tab may have reached it behind another one\n",
     "        if self.gizmo_press() {\n            return;\n        }\n"
     "        // the selected object stays selected when it is under the cursor: Tab may have reached it behind another one\n"),
    ("    pub fn obj_release(&mut self) {\n        let Some(d) = self.o.drag.take() else { return };\n",
     "    pub fn obj_release(&mut self) {\n        self.gizmo_release();\n        let Some(d) = self.o.drag.take() else { return };\n"),
    ("    pub fn obj_cancel(&mut self) -> bool {\n        self.obj_release();\n",
     "    pub fn obj_cancel(&mut self) -> bool {\n        self.o.field = None;\n        self.o.twist = None;\n        self.obj_release();\n"),
    ("    fn start_carry(&mut self, name: String, look: [f32; 3]) {\n",
     "    fn start_carry(&mut self, name: String, look: [f32; 3], up: [f32; 3]) {\n"),
    ("        let pose = Pose { pos, look: [pos[0] + look[0], pos[1] + look[1], pos[2] + look[2]], part, raw: None };\n",
     "        let pose = Pose { pos, look: [pos[0] + look[0], pos[1] + look[1], pos[2] + look[2]], up, part, raw: None };\n        self.o.carry_rise = 0.0;\n"),
    ("            self.say(\"Left click places it, right click or Esc cancels\".into(), YELLOW);\n",
     "            self.say(\"Left click places it. Hold right + move the mouse: twist it. Quick right click or Esc cancels. Wheel: up / down\".into(), YELLOW);\n"),
    ("                    self.start_carry(n, [0.0, 0.0, LOOK_M]);\n", "                    self.start_carry(n, [0.0, 0.0, LOOK_M], UP);\n"),
    # mode keys
    ("            0x4E if !repeat => {\n                self.obj_cancel();\n",
     "            0x47 | 0x52 | 0x42 if !repeat => {\n"
     "                self.o.mode = match vk {\n                    0x47 => Mode::Move,\n                    0x52 => Mode::Rotate,\n                    _ => Mode::Scale,\n                };\n"
     "                let s = match self.o.mode {\n"
     "                    Mode::Move => \"Move: drag an arrow (Ctrl snaps 0.25 m, Shift 1 m)\",\n"
     "                    Mode::Rotate => \"Rotate: drag a ring (Ctrl snaps 15 degrees, Shift 5)\",\n"
     "                    Mode::Scale => \"Scale: drag an axis end, Shift at the press scales evenly. Each new size saves a copy of the model\",\n"
     "                };\n"
     "                self.say(s.into(), YELLOW);\n                return true;\n            }\n"
     "            0x4C if !repeat => {\n                self.o.world = !self.o.world;\n"
     "                self.say(if self.o.world { \"Gizmo on the world's axes\" } else { \"Gizmo on the object's own axes\" }.into(), YELLOW);\n                return true;\n            }\n"
     "            0x50 if !repeat => {\n                self.o.gsnap = !self.o.gsnap;\n"
     "                self.say(if self.o.gsnap { \"Snapping on (Ctrl: free)\" } else { \"Snapping off (Ctrl: snap)\" }.into(), YELLOW);\n                return true;\n            }\n"
     "            0x47 | 0x52 | 0x42 | 0x4C | 0x50 => return true,\n"
     "            0x4E if !repeat => {\n                self.obj_cancel();\n"),
    ("                let look = [p.look[0] - p.pos[0], p.look[1] - p.pos[1], p.look[2] - p.pos[2]];\n                self.start_carry(name, look);\n",
     "                let look = [p.look[0] - p.pos[0], p.look[1] - p.pos[1], p.look[2] - p.pos[2]];\n                let up = p.up;\n                self.start_carry(name, look, up);\n"),
    # undo of a restyle
    ("            ObjOp::Added(id) | ObjOp::Deleted(id) => {\n                let bring_back",
     "            ObjOp::Restyled { id, from, to } => {\n                let (n, p) = if undo { from } else { to };\n                self.o.items[*id].name = n.clone();\n                self.set_pose(*id, p.clone());\n                self.o.sel = Some(*id);\n            }\n"
     "            ObjOp::Added(id) | ObjOp::Deleted(id) => {\n                let bring_back"),
    # draw + panel
    ("        if let Some(i) = self.o.carry {\n            box_of(i, GREEN);\n        }\n        z(RENDER, 1);\n",
     "        if let Some(i) = self.o.carry {\n            box_of(i, GREEN);\n        }\n        self.gizmo_draw3d();\n        z(RENDER, 1);\n"),
    ("        text(hud, x, y, \"Left: select, drag moves    Tab: next one here    Z X turn    PgUp PgDn raise    Home ground\", WHITE);\n",
     "        let roll = if roll_ok() { \"roll on\" } else { \"roll needs 'Object roll'\" };\n"
     "        text(hud, x, y, &format!(\"Gizmo: {}  G R B    {}  L    snap {}  P    {roll}\", self.o.mode.name(), if self.o.world { \"world axes\" } else { \"own axes\" }, if self.o.gsnap { \"on\" } else { \"off\" }), YELLOW);\n"
     "        y += line;\n"
     "        text(hud, x, y, \"Left: select, drag moves, drag a handle    Tab: next one here    Z X turn    PgUp PgDn / wheel raise    Home ground\", WHITE);\n"),
    ("        text(hud, x, y, \"C copy    Del delete    N place new    [ ] choose new    Shift: finer, or next folder\", WHITE);\n",
     "        text(hud, x, y, \"C copy    Del delete    N place new (hold right: twist)    [ ] choose new    Shift: finer / next folder / wheel sizes\", WHITE);\n"),
    ("    pub fn obj_panel(&self, hud: u32, x: f32, mut y: f32, line: f32) -> f32 {\n",
     GIZMO_IMPL.strip("\n").replace("\nimpl Ed {\n", "\n// (gizmo methods follow obj_panel)\n", 0) and
     "    pub fn obj_panel(&self, hud: u32, x: f32, mut y: f32, line: f32) -> f32 {\n"),
])

# the gizmo impl block goes at the end of the file
p = S + "\\objtool.rs"
t = io.open(p, encoding="utf-8", newline="").read()
crlf = "\r\n" in t
add = GIZMO_IMPL.replace("\n", "\r\n") if crlf else GIZMO_IMPL
io.open(p, "w", encoding="utf-8", newline="").write(t + add)
print("objtool.rs gizmo block appended")
