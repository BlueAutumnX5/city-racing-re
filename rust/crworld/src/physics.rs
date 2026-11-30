//! The land the PHYSICS sees (player 2026-11-19: "If we change the terrain (raise or lower or anything else), the traffic
//! still uses the old ghost terrain"). At load the game copies AltitudeMap into a second array for Bullet (0x00430850: malloc
//! 600 x 600 f32, ROWS REVERSED - physics row k = map row 599 - k, columns as they are) and builds btHeightfieldTerrainShape
//! on it (ctor 0x00525b10: width +0x30, length +0x34, max height +0x38, data +0x44, float flag +0x48). Wheels, traffic,
//! people, objects and the editor's camera (GetExactAltitude 0x0042b9c0 casts a ray) all use that copy; the editor's tools
//! write the map at HEIGHTS and the land mesh. Every such write ends in roadtool::refresh_terrain, which calls sync() + wake().
//! City Racing RE builds the copy from the saved map at every start, so this is an editor-session matter only.

use super::*;

/// the terrain's btHeightfieldTerrainShape (0x00430954 stores it)
const SHAPE_AT: u32 = MAP + 0x0128_C4E4;
/// the terrain's rigid body (0x00430b6b)
const BODY_AT: u32 = MAP + 0x0128_C4E8;
/// btHeightfieldTerrainShape's vtable (written by its ctor at 0x00525b66)
const SHAPE_VTABLE: u32 = 0x0058_0C10;
const SH_WIDTH: u32 = 0x30;
const SH_LENGTH: u32 = 0x34;
const SH_DATA: u32 = 0x44;
const SH_FLOAT: u32 = 0x48;
const SIDE: usize = 600;
/// the dynamics world (0x00430b77 adds the terrain body to it): collision objects count +8, array +0x10
const WORLD_AT: u32 = 0x0261_0028;
const OBJECTS_MAX: u32 = 20_000;
/// btCollisionObject: world transform origin +0x34, collision flags +0xac (1 static, 2 kinematic), activation state +0xb8
const CO_ORIGIN: u32 = 0x34;
const CO_FLAGS: u32 = 0xAC;
const CO_STATE: u32 = 0xB8;
const ISLAND_SLEEPING: u32 = 2;
const WANTS_DEACTIVATION: u32 = 3;
/// btCollisionObject::activate(bool force), thiscall, ret 4 (0x0051ce60): ACTIVE_TAG + deactivation time 0, unless the
/// object is static / kinematic or its state forbids it
const ACTIVATE: usize = 0x0051_CE60;
/// a body this far outside the changed land still wakes (a car's half length, and its wheels' reach)
const WAKE_MARGIN_M: f32 = 8.0;
/// at the first look the two copies may differ in this many samples at most, or the layout is not what we think
const START_DIFF_MAX: u32 = 3_600;

type Activate = extern "thiscall" fn(u32, u8);

/// for tests and probes (exported): [state 0 unchecked / 1 in step / 2 refused, samples that differed at the first look,
/// samples synced, bodies woken]
#[no_mangle]
pub static mut CW_PHYS: [u32; 4] = [0; 4];

fn rd(a: u32) -> u32 {
    unsafe { (a as usize as *const u32).read_unaligned() }
}

/// the physics copy's index of map sample i (the game's own copy loop, 0x004308a0..0x004308f7)
pub fn phys_index(i: usize) -> usize {
    let (r, c) = (i / SIDE, i % SIDE);
    (SIDE - 1 - r) * SIDE + c
}

/// the physics copy, if the shape is exactly what the game built
fn data() -> Option<*mut f32> {
    let s = rd(SHAPE_AT);
    if s == 0 || rd(s) != SHAPE_VTABLE || rd(s + SH_WIDTH) != SIDE as u32 || rd(s + SH_LENGTH) != SIDE as u32 {
        return None;
    }
    if unsafe { *((s + SH_FLOAT) as usize as *const u8) } != 1 {
        return None;
    }
    let d = rd(s + SH_DATA);
    (d != 0).then_some(d as usize as *mut f32)
}

/// the first look, once the map is loaded: both copies must hold the same land (they come from the same file). Returns false
/// while the map is not there yet. Refused = never written to (the editor says so once).
pub fn check() -> Option<bool> {
    let st = unsafe { &mut *core::ptr::addr_of_mut!(CW_PHYS) };
    if st[0] != 0 {
        return Some(st[0] == 1);
    }
    if rd(SHAPE_AT) == 0 {
        return None; // not built yet
    }
    let Some(d) = data() else {
        st[0] = 2;
        return Some(false);
    };
    let h = unsafe { core::slice::from_raw_parts(HEIGHTS as usize as *const f32, SIDE * SIDE) };
    let p = unsafe { core::slice::from_raw_parts(d as *const f32, SIDE * SIDE) };
    let diff = (0..SIDE * SIDE).filter(|&i| p[phys_index(i)].to_bits() != h[i].to_bits()).count() as u32;
    st[1] = diff;
    st[0] = if diff <= START_DIFF_MAX { 1 } else { 2 };
    Some(st[0] == 1)
}

/// the physics copy follows these map samples (u32 indices r * 600 + c)
pub fn sync(cells: &[u32]) {
    if check() != Some(true) {
        return;
    }
    let Some(d) = data() else { return };
    let h = unsafe { core::slice::from_raw_parts(HEIGHTS as usize as *const f32, SIDE * SIDE) };
    let mut n = 0u32;
    for &i in cells {
        let i = i as usize;
        if i < SIDE * SIDE {
            unsafe { d.add(phys_index(i)).write_unaligned(h[i]) };
            n += 1;
        }
    }
    unsafe { CW_PHYS[2] = CW_PHYS[2].wrapping_add(n) };
}

/// sleeping bodies on or beside the changed land wake up, so a parked car settles on the new ground (Bullet leaves a body that
/// sat still for 2 s asleep until something touches it). Only bodies the game itself would wake; the terrain body must be in the
/// world's list, or nothing is touched.
pub fn wake(cells: &[u32]) {
    if check() != Some(true) || cells.is_empty() {
        return;
    }
    let (mut x0, mut z0, mut x1, mut z1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &i in cells {
        let (r, c) = (i as usize / SIDE, i as usize % SIDE);
        let (x, z) = (4.0 * c as f32 - 1200.0, 1200.0 - 4.0 * r as f32);
        x0 = x0.min(x);
        z0 = z0.min(z);
        x1 = x1.max(x);
        z1 = z1.max(z);
    }
    let (x0, z0, x1, z1) = (x0 - WAKE_MARGIN_M, z0 - WAKE_MARGIN_M, x1 + WAKE_MARGIN_M, z1 + WAKE_MARGIN_M);
    let w = rd(WORLD_AT);
    if w == 0 {
        return;
    }
    let (n, arr) = (rd(w + 8), rd(w + 0x10));
    if arr == 0 || n > OBJECTS_MAX {
        return;
    }
    let land = rd(BODY_AT);
    if land == 0 || !(0..n).any(|k| rd(arr + 4 * k) == land) {
        return;
    }
    let f: Activate = unsafe { transmute(ACTIVATE) };
    let mut woke = 0u32;
    for k in 0..n {
        let o = rd(arr + 4 * k);
        if o == 0 || o == land || rd(o + CO_FLAGS) & 3 != 0 || !matches!(rd(o + CO_STATE), ISLAND_SLEEPING | WANTS_DEACTIVATION) {
            continue;
        }
        let p = (o + CO_ORIGIN) as usize as *const f32;
        let (x, z) = unsafe { (p.read_unaligned(), p.add(2).read_unaligned()) };
        if x >= x0 && x <= x1 && z >= z0 && z <= z1 {
            f(o, 0);
            woke += 1;
        }
    }
    unsafe { CW_PHYS[3] = CW_PHYS[3].wrapping_add(woke) };
}

#[cfg(test)]
mod tests {
    use super::phys_index;

    #[test]
    fn the_physics_copy_is_the_map_upside_down_row_by_row() {
        // the game's loop: destination row 0 = map row 599, columns unchanged
        assert_eq!(phys_index(0), 599 * 600);
        assert_eq!(phys_index(599), 599 * 600 + 599);
        assert_eq!(phys_index(599 * 600), 0);
        assert_eq!(phys_index(1 * 600 + 7), 598 * 600 + 7);
        // every sample has its own place
        let mut seen = vec![false; 600 * 600];
        for i in 0..600 * 600 {
            let j = phys_index(i);
            assert!(!seen[j]);
            seen[j] = true;
            assert_eq!(phys_index(j), i, "the mapping is its own inverse");
        }
    }
}
