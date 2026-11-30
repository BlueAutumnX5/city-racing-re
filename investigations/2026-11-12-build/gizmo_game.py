"""Gizmo package, part 3: game.rs input wiring (field keys, twist on the right button, raw mouse while twisting, wheel,
cursor hidden while twisting, Alt-Tab ends a twist)."""
import io
p = r"D:\Projects Overflow\City Racing Work\rust\crworld\src\game.rs"
t = io.open(p, encoding="utf-8", newline="").read()
crlf = "\r\n" in t
t = t.replace("\r\n", "\n")


def rep(a, b, n=1):
    global t
    assert t.count(a) == n, (a[:80], t.count(a))
    t = t.replace(a, b)


rep("use crate::pak;\n", "use crate::gizmo;\nuse crate::pak;\n")
rep("const WM_RBUTTONUP: u32 = 0x205;\n", "const WM_RBUTTONUP: u32 = 0x205;\nconst WM_MOUSEWHEEL: u32 = 0x20A;\n")

# every key goes to a number field being typed
rep("""fn key(e: &mut Ed, vk: u32, lp: u32) -> u32 {
    let repeat = lp & 0x4000_0000 != 0;
""", """fn key(e: &mut Ed, vk: u32, lp: u32) -> u32 {
    let repeat = lp & 0x4000_0000 != 0;
    if e.tool == Tool::Objects && e.obj_field_active() && e.obj_field_key(vk) {
        return 1;
    }
""")

# raw mouse: the counts, for the look or for a twist
rep("""    let (dx, dy) = (word(RAW_HEADER + 12) as i32, word(RAW_HEADER + 16) as i32);
    e.set_var(V_MX, (e.var(V_MX) as i32).wrapping_add(dx) as u32);
    e.set_var(V_MY, (e.var(V_MY) as i32).wrapping_add(dy) as u32);
}
""", """    let (dx, dy) = (word(RAW_HEADER + 12) as i32, word(RAW_HEADER + 16) as i32);
    if e.var(V_LOOK) != 0 {
        e.set_var(V_MX, (e.var(V_MX) as i32).wrapping_add(dx) as u32);
        e.set_var(V_MY, (e.var(V_MY) as i32).wrapping_add(dy) as u32);
    } else if e.obj_twisting() {
        e.obj_twist_add(dx, dy);
    }
}
""")
rep("""        WM_INPUT => {
            if e.var(V_LOOK) != 0 {
                raw_mouse(e, lp);
            }
            0
        }
""", """        WM_INPUT => {
            if e.var(V_LOOK) != 0 || e.obj_twisting() {
                raw_mouse(e, lp);
            }
            0
        }
        WM_MOUSEWHEEL => {
            if e.tool == Tool::Objects && e.var(V_LOOK) == 0 {
                e.obj_wheel(((wp >> 16) as i16 as i32) / 120);
                return 1;
            }
            0
        }
""")
# the arrow hides while twisting, as while looking
rep("show_arrow(e.var(V_LOOK) == 0);", "show_arrow(e.var(V_LOOK) == 0 && !e.obj_twisting());", 2)

# right button: a twist when an object is carried, else the look as before
rep("""        WM_RBUTTONDOWN => {
            unsafe {
                GetCursorPos(&mut e.look_from); // the hidden cursor wanders during a look: it goes back here
                e.look_tick = GetTickCount();
                SetCapture(hwnd);
            }
            e.set_var(V_WARP, 1);
""", """        WM_RBUTTONDOWN => {
            unsafe {
                GetCursorPos(&mut e.look_from); // the hidden cursor wanders during a look: it goes back here
                e.look_tick = GetTickCount();
                SetCapture(hwnd);
            }
            // tool 4 carrying a new or copied object: hold right and move the mouse to twist it (the gravity gun)
            if e.tool == Tool::Objects && e.var(V_LOOK) == 0 && e.obj_twist_start() {
                show_arrow(false);
                return 1;
            }
            e.set_var(V_WARP, 1);
""")
rep("""        WM_RBUTTONUP => {
            let quick = unsafe { GetTickCount().wrapping_sub(e.look_tick) < RIGHT_CLICK_MS };
""", """        WM_RBUTTONUP => {
            let quick = unsafe { GetTickCount().wrapping_sub(e.look_tick) < RIGHT_CLICK_MS };
            if e.obj_twisting() {
                let moved = e.obj_twist_end();
                unsafe {
                    ReleaseCapture();
                    SetCursorPos(e.look_from.x, e.look_from.y);
                }
                show_arrow(true);
                if !moved && quick {
                    e.obj_cancel(); // a quick right click still drops what is carried
                }
                return 1;
            }
""")
rep("""        WM_ACTIVATEAPP if wp == 0 => {
            // Alt-Tab: let go of everything a button was holding
            e.look_lock = false;
""", """        WM_ACTIVATEAPP if wp == 0 => {
            // Alt-Tab: let go of everything a button was holding
            e.look_lock = false;
            if e.obj_twisting() {
                e.obj_twist_end();
                unsafe {
                    ReleaseCapture();
                    SetCursorPos(e.look_from.x, e.look_from.y);
                }
            }
""")

if crlf:
    t = t.replace("\n", "\r\n")
io.open(p, "w", encoding="utf-8", newline="").write(t)
print("game.rs wired")
