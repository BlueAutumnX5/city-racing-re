//! crdrive.dll - City Racing drivetrain, loaded into game.exe (32-bit) by racemod's `drivetrain` extra.
//! racemod's asm "doors" at the hook sites call these `extern "C"` exports; the DLL links against nothing
//! (no CRT, no imports) and reads/writes the game's memory at fixed addresses (game.exe has no ASLR).
#![cfg_attr(all(not(test), target_arch = "x86"), no_std)]

pub mod buzz;
pub mod drive;
pub mod echo;
pub mod hairpin;
#[cfg(test)]
mod hairpin_tests;
pub mod horn;
pub mod horn_table;
pub mod hud;
pub mod lamps;
pub mod model;
pub mod racer;
pub mod police;
#[cfg(test)]
mod police_tests;
pub mod recorder;
#[cfg(test)]
mod recorder_tests;
pub mod raygrid;
pub mod reverb;
pub mod sirens;
#[cfg(test)]
mod reverb_tests;
pub mod traffic;
pub mod walls;
#[cfg(test)]
mod walls_tests;
pub mod water;

use drive::{Input, State};
use model::{Kind, MODELS};
#[cfg(all(not(test), target_arch = "x86"))]
use core::ffi::c_void;

// ---- game.exe addresses (see memory city-racing-drivetrain / racemod.py) ----
const PLAYER: u32 = 0x012D_0C88; // player's car pointer
const FRAME_DT: u32 = 0x012D_04A8; // frame time, s
const SHIFT_HELD: u32 = 0x012D_0C0C; // the game's own "Shift is down" flag
const RUNNING: u32 = 0x0059_0448; // 1 = playing (not paused)
const SETTINGS: u32 = 0x0270_6300; // written by racemod: b"CRDV", power (f32 0..1), AI gearboxes (u32 1 = on)
const SETTINGS_MAGIC: u32 = u32::from_le_bytes(*b"CRDV");
// car struct
const C_PATH: u32 = 0x8c8; // the car's .obj path, copied in by the constructor (the save writes it)
const C_V: u32 = 0x7f70;
const C_VD: u32 = 0x7f74;
const C_FWD_Y: u32 = 0x24; // the car's forward unit vector (+0x20 x, +0x24 y = sin pitch, +0x28 z), live-checked 11-01 // design speed = Fmax x 0.06: the AI's target speed (and crash damage's scale)
const C_ACCEL: u32 = 0x7f78;
const C_ACCEL_BASE: u32 = 0x7f7c; // the .obj value, before upgrades and damage
const C_F: u32 = 0x7f80;
const C_FMAX: u32 = 0x7f84;
const C_FBASE: u32 = 0x7f88;
const C_THROTTLE: u32 = 0x7f8c;
const C_BRAKE: u32 = 0x7f90;
const C_PEDAL: u32 = 0x7f94;
const C_FRONT_DRIVEN: u32 = 0x7fb0;
const C_REAR_DRIVEN: u32 = 0x7fb4;
const C_ENGINE_DMG: u32 = 0x7fd8; // 0..1: > 0.25 the engine smokes (0x00434a08); crashes add, repairs clear it
const C_UPGRADE: u32 = 0x7fdc;
const C_TRANS: u32 = 0x7fe0;
const C_VEHICLE: u32 = 0x8024;
const C_ROLE: u32 = 0xc8c; // 0 player, 1 racer, 2 police, 3 traffic (drive::ROLE_*)
// Bullet btRaycastVehicle / btWheelInfo
const BT_WHEELS: u32 = 0xa4;
const BT_WHEEL_SIZE: u32 = 0x118;
const BT_IN_CONTACT: u32 = 0x54;

// turn signals (racemod `blinkers`, lamps.rs)
const C_RIGHT: u32 = 0x00; // the car's matrix: right (+0x00), up (+0x10), forward (+0x20), position (+0x30)
const C_FWD: u32 = 0x20;
const C_POS: u32 = 0x30;
const C_MODEL: u32 = 0x8a4; // the model: lamp point counts +0x390 + type x 4, arrays +0x3d0 + type x 4 (vec3)
const M_LAMP_N: u32 = 0x390;
const M_LAMP_P: u32 = 0x3d0;
const LAMP_ADDON: u32 = 3; // the amber "addon" lamps of GEFFECT_DIRECTLIGHTS
const LAMP_TAIL: u32 = 2; // the tail lamps
const DL_ADDON_N: u32 = 0xe4; // the DirectLights object's addon set (+0xdc): its lamp count
const C_ROUTE: u32 = 0x1ecc; // the car's route: 12-byte points (x, y, z)
const C_ROUTE_N: u32 = 0x7f44;
const C_ROUTE_I: u32 = 0x7f48; // the point it drives to (0x0043f602 / 0x0043ca1f advance it)
const ROUTE_MAX: u32 = 2048;
const ROUTE_GRID: u32 = 0x0148_a580; // GlobalRoute at run time: 600 x 600 x 48 bytes, kind = the first dword
const ROUTE_REC: u32 = 48;
const LOOK_PTS: usize = 48; // route points copied per decision (45 m at ~4 m a point, + margin)

const VK_ESCAPE: u32 = 0x1b;
const VK_X: u32 = 0x58;
const VK_Z: u32 = 0x5a;
const VK_Q: u32 = 0x51;
const VK_E: u32 = 0x45;
const VK_W: u32 = 0x57;
const VK_H: u32 = 0x48;
const VK_F9: u32 = 0x78; // the debug recorder's MARK

pub const VERSION: u32 = 1;

#[inline]
fn rf(a: u32) -> f32 {
    unsafe { core::ptr::read_volatile(a as usize as *const f32) }
}
#[inline]
fn ru(a: u32) -> u32 {
    unsafe { core::ptr::read_volatile(a as usize as *const u32) }
}
#[inline]
fn rb(a: u32) -> u8 {
    unsafe { core::ptr::read_volatile(a as usize as *const u8) }
}
#[inline]
fn wf(a: u32, v: f32) {
    unsafe { core::ptr::write_volatile(a as usize as *mut f32, v) }
}
#[inline]
fn wu(a: u32, v: u32) {
    unsafe { core::ptr::write_volatile(a as usize as *mut u32, v) }
}

#[derive(Clone, Copy)]
struct Slot {
    car: u32,
    /// its body's centre at the last cr_drive: a jump means the game put the car back (reset / respawn)
    pos: [f32; 3],
    veh: u32, // its Bullet vehicle (+0x8024), as last seen by cr_drive: cr_wheel_air finds the car by it
    /// driven axles as cr_drive last read them from the LIVE car (bit 0 front, bit 1 rear), and when (now_ms):
    /// cr_wheel_air uses only these. The game never says a car is gone, so a slot can outlive its car, and a new
    /// car's Bullet vehicle can sit at the old one's address: reading the old car crashed in a race (2026-11-07,
    /// crdrive.dll +0x6d81 = cr_wheel_air reading car + 0x7fb0 of a freed car).
    driven: u8,
    seen: u32,
    model: u8,
    police: bool,
    st: State,
}

const SLOTS: usize = 256;
struct Globals {
    slots: [Slot; SLOTS],
    next: usize,
    up: u32,
    dn: u32,
    tach: f32,
    blink: f32,
    tach_color: u32,
    /// when the shift light flashes (hud::ShiftLight), and whether it does this frame
    light: hud::ShiftLight,
    flashing: bool,
    text: [u8; 8],
}

static mut G: Globals = Globals {
    slots: [Slot { car: 0, pos: [0.0; 3], veh: 0, driven: 0, seen: 0, model: 0, police: false,
                   st: drive::BLANK };
            SLOTS],
    next: 0,
    up: 0,
    dn: 0,
    tach: 0.15,
    blink: 0.0,
    tach_color: TACH_COLOR,
    light: hud::ShiftLight::NEW,
    flashing: false,
    text: [0; 8],
};

#[allow(static_mut_refs)]
fn g() -> &'static mut Globals {
    unsafe { &mut *core::ptr::addr_of_mut!(G) }
}

fn find(car: u32) -> Option<usize> {
    g().slots.iter().position(|s| s.car == car && car != 0)
}

fn ai_enabled() -> bool {
    ru(SETTINGS) == SETTINGS_MAGIC && ru(SETTINGS + 8) == 1
}

/// racemod `rpmdial`: per-car speedometer faces + the needle on their rpm scale (settings +12)
fn rpm_dial_enabled() -> bool {
    ru(SETTINGS) == SETTINGS_MAGIC && ru(SETTINGS + 12) == 1
}

/// racemod `hydrolock`: a running engine whose intake goes under water locks (settings +28)
fn hydrolock_enabled() -> bool {
    ru(SETTINGS) == SETTINGS_MAGIC && ru(SETTINGS + 28) == 1
}

/// racemod `shiftbar`: the LED shift-light bar at the top centre (settings +24)
fn shift_bar_enabled() -> bool {
    ru(SETTINGS) == SETTINGS_MAGIC && ru(SETTINGS + 24) == 1
}

/// realistic gearing (settings +16, model::MODE_*): 50/50 unless the panel says otherwise
fn realism_mode() -> u32 {
    if ru(SETTINGS) == SETTINGS_MAGIC { ru(SETTINGS + 16) } else { model::MODE_OFF }
}

/// the player's car model 1..=8 (0 = not known)
fn player_model() -> usize {
    find(ru(PLAYER)).map(|i| g().slots[i].model as usize).unwrap_or(0)
}

fn power() -> f32 {
    if ru(SETTINGS) == SETTINGS_MAGIC { rf(SETTINGS + 4).clamp(0.0, 1.0) } else { 1.0 }
}

/// driven wheels touching the ground / driven wheels (1.0 if unknown)
fn contact(car: u32) -> f32 {
    let veh = ru(car + C_VEHICLE);
    if veh == 0 {
        return 1.0;
    }
    let wheels = ru(veh + BT_WHEELS);
    if wheels == 0 {
        return 1.0;
    }
    let (mut driven, mut touching) = (0u32, 0u32);
    for (axle, flag) in [(0u32, C_FRONT_DRIVEN), (2, C_REAR_DRIVEN)] {
        if ru(car + flag) != 0 {
            for w in axle..axle + 2 {
                driven += 1;
                touching += (rb(wheels + w * BT_WHEEL_SIZE + BT_IN_CONTACT) != 0) as u32;
            }
        }
    }
    if driven == 0 { 1.0 } else { touching as f32 / driven as f32 }
}

// ------------------------------------------------------------------ exports

#[no_mangle]
pub extern "C" fn cr_version() -> u32 {
    VERSION
}

/// door at the car loader 0x00436620: this car is being (re)built from `path`
///
/// # Safety
/// `path` is null or points to a readable string (only its first 64 bytes, up to a 0, are read).
#[no_mangle]
pub unsafe extern "C" fn cr_car_init(car: u32, path: *const u8) {
    let mut len = 0usize;
    if !path.is_null() {
        while len < 64 && unsafe { *path.add(len) } != 0 {
            len += 1;
        }
    }
    let bytes = if path.is_null() { &[][..] } else { unsafe { core::slice::from_raw_parts(path, len) } };
    let (model, police) = model::model_from_path(bytes);
    let gl = g();
    let i = match find(car) {
        Some(i) => i,
        None => match gl.slots.iter().position(|s| s.car == 0) {
            Some(i) => i,
            None => {
                // every slot used (the game never tells us a car is gone): reuse the next one round
                // the table - but never the player's car, or it would fall back to "unknown" mid-drive
                let player = ru(PLAYER);
                loop {
                    gl.next = (gl.next + 1) % SLOTS;
                    if gl.slots[gl.next].car != player || player == 0 {
                        break gl.next;
                    }
                }
            }
        },
    };
    let mut st = drive::new_state(&MODELS[model as usize]);
    // every car its own driver: seed from the car's address and the clock (a respawn at the same address
    // gets someone new)
    st.rng = (car ^ ru(FRAME_DT).rotate_left(16)).wrapping_mul(0x9E37_79B1) | 1;
    gl.slots[i] = Slot { car, pos: [0.0; 3], veh: 0, driven: 0, seen: 0, model, police, st };
}

/// model of a car (0 = unknown) - for tools/tests
#[no_mangle]
pub extern "C" fn cr_car_model(car: u32) -> u32 {
    find(car).map(|i| g().slots[i].model as u32 | (g().slots[i].police as u32) << 8).unwrap_or(0)
}

/// for tools/tests: out[0..6] = gear, selector, wheel revs, engine revs, shift time left, model (-1 = no car)
///
/// # Safety
/// `out` is null or points to 6 writable floats.
#[no_mangle]
pub unsafe extern "C" fn cr_debug(car: u32, out: *mut f32) {
    let v = match find(car) {
        Some(i) => {
            let s = g().slots[i];
            [s.st.gear as f32, s.st.sel as f32, s.st.rpm, s.st.eng, s.st.shift_t, s.model as f32]
        }
        None => [-1.0; 6],
    };
    if !out.is_null() {
        for (k, x) in v.iter().enumerate() {
            unsafe { *out.add(k) = *x };
        }
    }
}

/// door at 0x00434844 (the drive function, every car, every step). Returns 1 with *out = the applied
/// drive force when this gearbox drives the car, 0 = run the stock code.
///
/// # Safety
/// `car` is 0 or a live car object of the game; `out` is null or points to a writable float.
#[no_mangle]
pub unsafe extern "C" fn cr_drive(car: u32, out: *mut f32) -> i32 {
    if car == 0 {
        return 0;
    }
    let player = car == ru(PLAYER);
    #[cfg(all(not(test), target_arch = "x86"))]
    if player {
        recorder::glue::tick(); // the debug recorder's heartbeat (off: one settings read)
    }
    put_back_check(car);
    if let Some(i) = find(car) {
        drive::limp_repaired(&mut g().slots[i].st, rf(car + C_ENGINE_DMG));
        // a hydrolocked or blown engine drives nothing - the AI's reverse is the stock code below, which knew nothing
        // of it: sunk traffic "stuck" on the sea bed reversed along the shore at full power (player 2026-11-08)
        if !player && ai_enabled() && drive::dead(&g().slots[i].st) {
            let s = &mut g().slots[i];
            drive::dead_tick(&MODELS[s.model as usize], &mut s.st, rf(FRAME_DT));
            if !out.is_null() {
                unsafe { *out = 0.0 };
            }
            return 1;
        }
    }
    if !player && (!ai_enabled() || rf(car + C_F) < 0.0) {
        // AI: stock unless AI gearboxes are on; its reversing always stays stock - and while the stock code
        // drives it, its engine does not turn its wheels in the air (they spin down freely)
        if let Some(i) = find(car) {
            g().slots[i].st.vrev = 0.0;
            // the stock code drives it (reversing): keep the last speed fresh, so the first forward frame after it is
            // not taken for a sudden drop of the reading (drive::glitch_hold)
            g().slots[i].st.vprev = rf(car + C_V).abs();
            g().slots[i].st.glitch_t = 0.0;
        }
        return 0;
    }
    // AI braking stays stock too, but its driver keeps working the gears (downshifts, 1st at a stop)
    let stock_brake = !player && rf(car + C_PEDAL) > 0.0;
    let gl = g();
    let i = match find(car) {
        Some(i) => i,
        None => {
            // a car we lost track of: its model from the path the game keeps in the car itself
            unsafe { cr_car_init(car, (car + C_PATH) as *const u8) };
            match find(car) { Some(i) => i, None => return 0 }
        }
    };
    let veh = ru(car + C_VEHICLE);
    if veh != 0 {
        // a vehicle belongs to one car: a slot left by a removed car must not keep this address
        for (k, s) in gl.slots.iter_mut().enumerate() {
            if k != i && s.veh == veh {
                s.veh = 0;
            }
        }
    }
    let slot = &mut gl.slots[i];
    slot.veh = veh;
    slot.driven = (ru(car + C_FRONT_DRIVEN) != 0) as u8 | ((ru(car + C_REAR_DRIVEN) != 0) as u8) << 1;
    slot.seen = now_ms();
    let m = &MODELS[slot.model as usize];
    let (s_top, mut punch) = model::real_scale(slot.model as usize, rf(car + C_FBASE), slot.police, realism_mode());
    if ru(SETTINGS) == SETTINGS_MAGIC && rf(SETTINGS + 20) > 0.0 {
        punch = rf(SETTINGS + 20); // tools only (calibration in the simulator); 0 in the game
    }
    let role = if player { 0 } else { ru(car + C_ROLE) as u8 };
    if (role == drive::ROLE_RACER || role == drive::ROLE_POLICE) && s_top != 1.0 {
        // racers and police aim for the new top speed (the AI target 0x0043f113 = Vd x (1 - 0.75 |curve|)),
        // or they would lift at the stock one. Side effect: crash damage scales with max(Vd, 120) of both cars
        // (0x0043a497..), so their crashes hit up to ~1.8x harder. Traffic keeps its stock cruising target.
        wf(car + C_VD, rf(car + C_FMAX) * 0.06 * s_top);
    }
    if player {
        slot.st.up += core::mem::take(&mut gl.up);
        slot.st.dn += core::mem::take(&mut gl.dn);
    }
    let inp = Input {
        v: rf(car + C_V),
        accel: drive::launch_accel(rf(car + C_ACCEL), rf(car + C_ACCEL_BASE),
                                   (ru(car + C_TRANS) as i32).clamp(0, 3)),
        f: rf(car + C_F),
        fmax: rf(car + C_FMAX),
        fbase: rf(car + C_FBASE),
        throttle: rf(car + C_THROTTLE),
        pedal: rf(car + C_PEDAL),
        upgrade: ru(car + C_UPGRADE) as i32,
        trans: (ru(car + C_TRANS) as i32).clamp(0, 3),
        kc: contact(car),
        clutch: player && ru(SHIFT_HELD) != 0,
        dt: rf(FRAME_DT),
        power: power(),
        ai: !player,
        role,
        s_top,
        punch,
        slope: rf(car + C_FWD_Y),
    };
    if stock_brake {
        drive::ai_braking(m, &inp, &mut slot.st);
        return 0;
    }
    let o = drive::step(m, &inp, &mut slot.st);
    blown_engine(car, &mut slot.st);
    if player {
        wf(car + C_F, o.f); // instant throttle; an AI car's F (its throttle ramp) is never touched
        if let Some(b) = o.brake {
            wf(car + C_BRAKE, b);
        }
    }
    if !out.is_null() {
        unsafe { *out = o.force };
    }
    1
}

/// an engine over-revved to death (drive::wear): the game's engine damage goes to full, so it pours smoke like a
/// wrecked one; once the workshop (or anything) repairs it, the engine runs again, as new
fn blown_engine(car: u32, st: &mut State) {
    if !st.blown {
        return;
    }
    if st.dmg_set && rf(car + C_ENGINE_DMG) < 0.999 {
        st.blown = false;
        st.dmg_set = false;
        st.wear = 0.0;
        return;
    }
    wf(car + C_ENGINE_DMG, 1.0);
    st.dmg_set = true;
}

/// racemod DT_HUD + 0x14 (1.0 as shipped): whenever cr_sound changes the load, the sound door (cave at 0x00434d5a)
/// caps the VOLUME load at this - the game's engine volume is 70 + 30 x min(load, cap) (0x00434de8, 0..100)
const SOUND_CAP: u32 = 0x0270_6444;

/// door at 0x00434d5a (engine sound, cars near the camera): the pitch load to use - and, through SOUND_CAP, how loud
#[no_mangle]
pub extern "C" fn cr_sound(car: u32, load: f32) -> f32 {
    if car == ru(PLAYER) {
        horn::tick(); // the held horn follows the car, tops its ring up, hears H let go
    }
    let door = ru(SETTINGS) == SETTINGS_MAGIC; // the drivetrain door (and its cap) is in game.exe
    if door {
        wf(SOUND_CAP, 1.0);
    }
    if car != ru(PLAYER) && !ai_enabled() {
        return load;
    }
    let Some(i) = find(car) else { return load };
    let (m, s) = (&MODELS[g().slots[i].model as usize], &g().slots[i].st);
    let ours = drive::sound_load(m, s);
    let k = drive::engine_loudness(m, s);
    if k >= 1.0 || !door {
        return ours;
    }
    // a dead engine: the volume it would have x k (cap <= ours, so the door's minss takes it); the door caps only
    // when the load changed - one ulp off the game's when they happen to match
    wf(SOUND_CAP, ((70.0 + 30.0 * ours.min(1.0)) * k - 70.0) / 30.0);
    if ours.to_bits() == load.to_bits() { f32::from_bits(ours.to_bits() ^ 1) } else { ours }
}

/// door after the game's engine-sound update (racemod `echoes`, 0x0046e709): the echo voices for this frame
#[cfg(all(not(test), target_arch = "x86"))]
#[no_mangle]
pub extern "C" fn cr_echo_frame(mgr: u32) {
    echo::frame(mgr);
    sirens::glue::frame(mgr); // racemod `sirens` (off = nothing; its switch is SETTINGS +80)
}

/// door at the police chase brain's siren request (racemod `sirens`, 0x0043d5c0 instead of PlayHorn 0x0046d3f0): this
/// car wants its OWN siren (sirens.rs). Answers 0 = no horn handle, so the brain asks again next frame
#[cfg(all(not(test), target_arch = "x86"))]
#[no_mangle]
pub extern "C" fn cr_siren(car: u32) -> u32 {
    sirens::glue::ask(car);
    0
}

/// tools (rust\sirentest): siren slot `idx` as DirectSound holds it - see sirens::glue::debug
#[cfg(all(not(test), target_arch = "x86"))]
#[no_mangle]
pub extern "C" fn cr_siren_debug(idx: u32, out: *mut f32) {
    sirens::glue::debug(idx, out);
}

/// door in the game's "pause all sounds" (racemod `echoes`, 0x0046c458): the echo voices stop too
#[cfg(all(not(test), target_arch = "x86"))]
#[no_mangle]
pub extern "C" fn cr_echo_pause() {
    echo::pause();
    sirens::glue::pause();
}

/// tools: what echo voice set `idx` (the engine table's entry) plays - see echo::debug
#[cfg(all(not(test), target_arch = "x86"))]
#[no_mangle]
pub extern "C" fn cr_echo_debug(idx: u32, out: *mut f32) {
    echo::debug(idx, out);
}

/// tools: all 80 engine voices' echo state at once (a live test calls it through a remote thread: one argument,
/// stdcall); returns how many play echo voices
#[cfg(all(not(test), target_arch = "x86"))]
#[no_mangle]
pub extern "system" fn cr_echo_probe(out: *mut f32) -> u32 {
    echo::probe(out)
}

/// racemod `racerchase` (2026-11-22, police chase racers / traffic): op 1 blame(a = car, b = 1 pedestrian / 2 ram),
/// op 2 before an AI car's brain (a = car), op 3 the chase brain is about to run (a = cop) -> 0 stock / 1 skip / the
/// target car, op 4 does this chasing cop chase the player (a = cop) -> 1 / 0. See police.rs.
#[cfg(all(not(test), target_arch = "x86"))]
#[no_mangle]
pub extern "C" fn cr_police(op: u32, a: u32, b: u32) -> u32 {
    police::entry(op, a, b)
}

/// tools (2026-11-22): the echo worker threads - out[0] = 0 not tried yet / 1 running / 2 off, out[1] = jobs they
/// finished; Stage 1 (real walls): out[2] = walls snapshot 0 none / 1 in use / 2 off for good, out[3] buildings placed
/// as meshes, out[4] meshes kept, out[5] mirroring faces, out[6] workers running. The caller gives 7 dwords.
#[cfg(all(not(test), target_arch = "x86"))]
#[no_mangle]
pub extern "C" fn cr_echo_worker(out: *mut u32) {
    let (state, jobs) = echo::worker_info();
    let (tri, inst, meshes, faces, workers) = echo::tri_info();
    unsafe {
        *out = state;
        *out.add(1) = jobs;
        *out.add(2) = tri;
        *out.add(3) = inst;
        *out.add(4) = meshes;
        *out.add(5) = faces;
        *out.add(6) = workers;
    }
}

/// H: your car's horn, held as long as H is (horn.rs; each model its own shipped horn); the game's one-shot honk
/// if the held horn cannot play
fn honk() {
    let car = ru(PLAYER);
    let model = find(car).map_or(0, |i| g().slots[i].model as u32);
    if car != 0 && !horn::press(model) {
        horn::honk(car);
    }
}

/// door at 0x0045677e (window procedure keydown): X / Z shift, Q / E / W lamps, H horn (auto-repeat ignored, not
/// while paused)
/// racemod `rechud`: the developer overlay's end 0x00402e5d (only while the overlay shows) hands over its `this` (the
/// HUD) - the debug recorder's on-screen line, the last event under the stats
#[no_mangle]
pub extern "C" fn cr_overlay(_hud: u32) {
    #[cfg(all(not(test), target_arch = "x86"))]
    recorder::glue::overlay(_hud);
}

#[no_mangle]
pub extern "C" fn cr_key(vk: u32, lparam: u32) {
    if vk == VK_ESCAPE {
        buzz::off(); // the pause menu: no buzzer over it
        horn::off(); // ... nor a held horn
    }
    #[cfg(all(not(test), target_arch = "x86"))]
    if vk == VK_F9 && lparam & 0x4000_0000 == 0 {
        recorder::glue::mark(); // the debug recorder: the player marks this moment (also while paused)
    }
    if ru(RUNNING) == 0 || lparam & 0x4000_0000 != 0 {
        return;
    }
    match vk {
        VK_X => g().up += 1,
        VK_Z => g().dn += 1,
        VK_Q => lamp_g().sw.turn(-1, now_ms()),
        VK_E => lamp_g().sw.turn(1, now_ms()),
        VK_W => lamp_g().sw.toggle_hazard(now_ms()),
        VK_H => honk(),
        _ => {}
    }
}

// ------------------------------------------------------------------ wheels in the air (racemod `airwheels`)

const BT_SPIN: u32 = 0xf0; // btWheelInfo m_deltaRotation: radians per physics step
const BT_RADIUS: u32 = 0xd4;

/// door in Bullet's wheel loop 0x00539cb6, for a wheel in the AIR (every car's): a DRIVEN wheel of a car whose
/// engine is connected (in gear, clutch out) turns at the engine's speed - writes its per-step rotation and
/// returns 1; 0 = the asm lets it spin down freely (half every 3 s). `vehicle` = the btRaycastVehicle,
/// `wheel` = 0..3 (0 / 1 front, 2 / 3 rear), `info` = its btWheelInfo, `dt` = this physics step.
#[no_mangle]
pub extern "C" fn cr_wheel_air(vehicle: u32, wheel: u32, info: u32, dt: f32) -> u32 {
    if vehicle == 0 || wheel > 3 || !(dt > 0.0) {
        return 0;
    }
    let gl = g();
    let Some(i) = air_slot(vehicle, now_ms()) else { return 0 };
    // never through the slot's car pointer (it may be freed): the axles cr_drive saw on the live car
    if gl.slots[i].driven & if wheel < 2 { 1 } else { 2 } == 0 {
        return 0;
    }
    let Some(kmh) = drive::air_wheel_kmh(&gl.slots[i].st) else { return 0 };
    let r = rf(info + BT_RADIUS);
    if !(r > 0.05) {
        return 0;
    }
    wf(info + BT_SPIN, kmh / 3.6 / r * dt);
    1
}

/// the slot driving `vehicle` right now: cr_drive saw it within AIR_FRESH_MS (a removed car's slot goes quiet)
fn air_slot(vehicle: u32, now: u32) -> Option<usize> {
    g().slots.iter().position(|s| s.car != 0 && s.veh == vehicle && now.wrapping_sub(s.seen) < AIR_FRESH_MS)
}
const AIR_FRESH_MS: u32 = 500;

// ------------------------------------------------------------------ water (racemod `water`, water.rs)
const WATER_ALT: u32 = 0x012D_0DF4; // Max altitude (80); the sea = this x [WATER_K] (the `waterlevel` slider sets K)
const WATER_K: u32 = 0x0056_82C8;
const C_BODY: u32 = 0xc0c; // the car's btRigidBody
const RB_COM: u32 = 0x34; // world transform origin = the centre of mass
const RB_BASIS: u32 = 0x4; // world rotation, 3 rows of 16 bytes (Bullet m_el)
const RB_INV_INERTIA: u32 = 0xe8; // world inverse inertia, 3 rows of 16 bytes
const RB_LIN_VEL: u32 = 0x118;
const RB_ANG_VEL: u32 = 0x128;
const RB_INV_MASS: u32 = 0x138;
const BT_NUM_WHEELS: u32 = 0x9c;
const BT_SUSP_LEN: u32 = 0x20;
const BT_HARD_POINT: u32 = 0x24;
const BT_DIR: u32 = 0x34;
const BT_REST_LEN: u32 = 0xcc; // suspension rest length: Bullet leaves a wheel that touches nothing at exactly this
const WATER_SLOTS: usize = 128;
/// cr_water calls so far: a slot's age in GAME frames, not wall-clock time (player 2026-11-08: "If I alt tab it, the
/// cars float back to the top" - a 3 s wall-clock forget wiped every car's flood while the game was paused). A slot is
/// only taken over when the table is full (the stalest) or by put_back_check (a car put back / respawned is dry).
static mut WATER_TICK: u32 = 0;

#[derive(Clone, Copy)]
struct WaterSlot {
    car: u32,
    seen: u32,
    flood: [f32; 4],
    /// the body's velocities as this left them last frame (added mass), when it changed them
    prev: Option<(water::V3, water::V3)>,
}

static mut WATER: [WaterSlot; WATER_SLOTS] =
    [WaterSlot { car: 0, seen: 0, flood: [0.0; 4], prev: None }; WATER_SLOTS];

/// tools (live tests, called through a remote thread): bit 0 drowned, bits 1..11 water swallowed x 1000, bits 12..21
/// revs x 500, bits 22..31 cabin flood x 1000 (0 = no such car)
#[no_mangle]
pub extern "system" fn cr_engine_state(car: u32) -> u32 {
    let Some(i) = find(car) else { return 0 };
    let st = g().slots[i].st;
    let cab = unsafe { &*core::ptr::addr_of!(WATER) }.iter().find(|s| s.car == car).map_or(0.0, |s| s.flood[1]);
    let q = |x: f32, k: f32, max: u32| ((x.max(0.0) * k) as u32).min(max);
    st.drowned as u32 | q(st.ingest, 1000.0, 0x7ff) << 1 | q(st.eng, 500.0, 0x3ff) << 12 | q(cab, 1000.0, 0x3ff) << 22
}

/// a car the game just put back somewhere else (its reset key, a race reset, a respawn at the same address): more
/// than PUT_BACK_M in one drive step, which no driving does (300 km/h at 20 fps is 4.2 m a FRAME, the drive step
/// runs every physics step): the engine runs again and the car is dry (player 2026-11-07: "even the racers")
const PUT_BACK_M: f32 = 3.0;

pub fn teleported(a: [f32; 3], b: [f32; 3], limit: f32) -> bool {
    let (x, y, z) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    x * x + y * y + z * z > limit * limit
}

fn put_back_check(car: u32) {
    let body = ru(car + C_BODY);
    let Some(i) = find(car) else { return };
    if body == 0 {
        return;
    }
    let now = rv3(body + RB_COM);
    let gl = g();
    let was = gl.slots[i].pos;
    gl.slots[i].pos = now;
    if was != [0.0; 3] && teleported(was, now, PUT_BACK_M) {
        let idle = MODELS[gl.slots[i].model as usize].idle;
        drive::reset_engine_water(&mut gl.slots[i].st, idle);
        if drive::limp_after_reset(&mut gl.slots[i].st, idle) {
            wf(car + C_ENGINE_DMG, drive::LIMP_DAMAGE); // still smoking (the game smokes above 0.25)
        }
        let t = unsafe { &mut *core::ptr::addr_of_mut!(WATER) };
        for s in t.iter_mut().filter(|s| s.car == car) {
            s.flood = [0.0; 4];
            s.prev = None;
        }
    }
}

/// this car's flood state (the car is the one the game hands in now: alive); a fresh one for a new car
fn water_slot(car: u32) -> &'static mut WaterSlot {
    let t = unsafe { &mut *core::ptr::addr_of_mut!(WATER) };
    let now = unsafe {
        WATER_TICK = WATER_TICK.wrapping_add(1);
        WATER_TICK
    };
    let i = match t.iter().position(|s| s.car == car) {
        Some(i) => i,
        None => {
            // the stalest slot (never seen ones first)
            let mut best = 0;
            for (k, s) in t.iter().enumerate() {
                if s.car == 0 || now.wrapping_sub(s.seen) > now.wrapping_sub(t[best].seen) {
                    best = k;
                    if s.car == 0 {
                        break;
                    }
                }
            }
            t[best] = WaterSlot { car, seen: now, flood: [0.0; 4], prev: None };
            best
        }
    };
    t[i].seen = now;
    &mut t[i]
}

fn rv3(a: u32) -> water::V3 {
    [rf(a), rf(a + 4), rf(a + 8)]
}
fn wv3(a: u32, v: water::V3) {
    wf(a, v[0]);
    wf(a + 4, v[1]);
    wf(a + 8, v[2]);
}

/// door at 0x00439732 (the car update, once per drawn frame, every car, after its wheel loop): the water on this
/// car's body this frame, in place of the stock 10 %-a-frame drag + per-frame lift (racemod `water`)
#[no_mangle]
pub extern "C" fn cr_water(car: u32) {
    if car == 0 {
        return;
    }
    let (body, veh) = (ru(car + C_BODY), ru(car + C_VEHICLE));
    if body == 0 || veh == 0 || ru(veh + BT_NUM_WHEELS) < 4 {
        return;
    }
    let dt = rf(FRAME_DT).clamp(0.0, 0.1);
    let water = rf(WATER_ALT) * rf(WATER_K);
    let wl = ru(veh + BT_WHEELS);
    if wl == 0 {
        return;
    }
    let mut wh = water::Wheels { hp: [[0.0; 3]; 4], tyre_y: [0.0; 4], floating: true };
    for i in 0..4u32 {
        let w = wl + i * BT_WHEEL_SIZE;
        let hp = rv3(w + BT_HARD_POINT);
        let susp = rf(w + BT_SUSP_LEN);
        wh.floating &= susp >= rf(w + BT_REST_LEN) - 0.001;
        let reach = susp + rf(w + BT_RADIUS);
        wh.hp[i as usize] = hp;
        wh.tyre_y[i as usize] = hp[1] + rf(w + BT_DIR + 4) * reach;
    }
    // per car: its model's sink time (water::SINK_K) and its crash damage
    let model = find(car).map_or(0, |i| g().slots[i].model as usize).min(water::SINK_K.len() - 1);
    let b = water::Body {
        leak: (1.0 + water::LEAK_DAMAGE * rf(car + C_ENGINE_DMG).clamp(0.0, 1.0)) / water::SINK_K[model],
        // the body's local y in world: the second column of its rotation (rows of 16 bytes from +0x4)
        up: [rf(body + RB_BASIS + 4), rf(body + RB_BASIS + 0x14), rf(body + RB_BASIS + 0x24)],
        com: rv3(body + RB_COM),
        v: rv3(body + RB_LIN_VEL),
        w: rv3(body + RB_ANG_VEL),
        inv_mass: rf(body + RB_INV_MASS),
        inv_inertia: [rv3(body + RB_INV_INERTIA), rv3(body + RB_INV_INERTIA + 16), rv3(body + RB_INV_INERTIA + 32)],
    };
    // hydrolock: the intake over the front axle
    if hydrolock_enabled() {
        if let Some(i) = find(car) {
            let intake = (wh.hp[0][1] + wh.hp[1][1]) * 0.5 + drive::INTAKE_ABOVE_HP;
            drive::hydro_step(&mut g().slots[i].st, water > intake, dt);
        }
    }
    let slot = water_slot(car);
    slot.prev = match water::frame(&b, &wh, water, &mut slot.flood, dt, slot.prev) {
        Some((v, w)) => {
            wv3(body + RB_LIN_VEL, v);
            wv3(body + RB_ANG_VEL, w);
            Some((v, w))
        }
        None => None,
    };
}

// ------------------------------------------------------------------ smart traffic (racemod `smarttraffic`, traffic.rs)
// The door at 0x0043cc08 (state 2, TRAFFIC cars only) calls cr_traffic(car, list, count) instead of the stock "something
// ahead?" check 0x00434170 and branches on the answer (traffic::Out): 0 the stock path, 1 "something ahead" (stuck
// timer zeroed, honk if slow), 2 handled (stuck timer zeroed, no honk). Design: investigations\2026-11-14-traffic.

const TR_SLOTS: usize = 256;
/// nothing farther than this is a neighbour (m): a 200 km/h car DODGE_HORIZON s out, + NEAR
const TR_FAR: f32 = 270.0;
const C_AIM: u32 = 0x1e90; // the point state 2 steers at
const C_OBSTACLE: u32 = 0x1eb8; // the stock check's "something ahead" flag (the kinematic speed code 0x004342f0 reads it)
const C_HANDBRAKE: u32 = 0x7f98;
const C_STEER: u32 = 0x7fa0;
const C_PHYSICS: u32 = 0x8040; // 1 = a Bullet car (near the camera); else kinematic
const C_POS_A18: u32 = 0xa18;
const M_SIZE_PTR: u32 = 0x2cc; // model + 0x2cc -> 3 floats: width, height, length (0x00441c20)
const CL_LIST_VA: u32 = 0x0271_1000 + 0x15_3000; // racemod carlimit's list (.crhl): non-empty only with carlimit
const RAYCASTER: u32 = 0x0261_002C; // the game's btDefaultVehicleRaycaster* (game object + 0x2828c)
const RAYCASTER_VT: u32 = 0x0056_9110;

#[derive(Clone, Copy)]
struct TrafficSlot {
    car: u32,
    seen: u32,
    /// the clock (ms) of its last decision: a car not deciding for a second (wrecked, parked by the game, gone) is
    /// no longer read as traffic by the others (traffic::Wait.known)
    ms: u32,
    mem: traffic::Mem,
}

static mut TRAFFIC: [TrafficSlot; TR_SLOTS] = [TrafficSlot { car: 0, seen: 0, ms: 0, mem: traffic::Mem::new() }; TR_SLOTS];
static mut TRAFFIC_TICK: u32 = 0;
static mut TR_NB: [traffic::Car; traffic::MAX_NB] = [traffic::Car::EMPTY; traffic::MAX_NB];

fn traffic_slot_find(car: u32) -> Option<usize> {
    let t = unsafe { &*core::ptr::addr_of!(TRAFFIC) };
    t.iter().position(|s| s.car == car)
}

/// the DRIVE LOG table (racemod TD_TABLE, .crhl zero tail; re-tools/drivelog.py reads it, read-only): per traffic
/// slot 32 bytes - car, ms clock, flags (bit 0 moving over for a fast car, 1 bracing, 2 going round, 3 holding,
/// 4 escaping, 5 a racer; bits 8.. Mem.why), sideways target (m), gap (m), the fast car acted on, its time to me (s),
/// where it passes (m, + = right). The player's idea 2026-11-16: "a profile where you will know when I am pressing
/// gas/brake/left/right, and the vehicle speed, and the traffic reactions"
const TD_TABLE: u32 = 0x0271_1000 + 0x15_3600;

/// a racer's / traffic car's decision as flags (the drive log, the debug recorder's AI lines): 1 dodge, 2 brace,
/// 4 around, 8 hold, 16 escape, 32 racer, why << 8
fn td_flags(mem: &traffic::Mem, racer: bool) -> u32 {
    let mut flags = (mem.why as u32) << 8;
    if mem.dodging {
        flags |= 1;
    }
    if mem.brace > 0.0 {
        flags |= 2;
    }
    if mem.around {
        flags |= 4;
    }
    if mem.holding {
        flags |= 8;
    }
    if mem.escape.left > 0.0 {
        flags |= 16;
    }
    if racer {
        flags |= 32;
    }
    if mem.yield_fast {
        flags |= 64; // 2026-11-28: staying put for a fast car (too slow to move aside)
    }
    // 2026-11-29 (bits 16.. : the why sits in 8..15): turning around, passing a dead queue, backing out of someone's way,
    // rocking out (an escape that went nowhere)
    if mem.turn.active() {
        flags |= 128;
    }
    if mem.pass_head != 0 {
        flags |= 1 << 16;
    }
    if mem.escape.left > 0.0 && mem.knot_for != 0 {
        flags |= 1 << 17;
    }
    if mem.esc_fail > 0 {
        flags |= 1 << 18;
    }
    flags
}

fn td_write(car: u32, mem: &traffic::Mem, racer: bool) {
    let i = match traffic_slot_find(car) {
        Some(i) => i,
        None => return,
    };
    if i >= TR_SLOTS {
        return;
    }
    let e = TD_TABLE + 32 * i as u32;
    let flags = td_flags(mem, racer);
    let ms = ((ru(0x7FFE_0320) as u64 * ru(0x7FFE_0004) as u64) >> 24) as u32;
    wu(e, car);
    wu(e + 4, ms);
    wu(e + 8, flags);
    wf(e + 12, mem.offset);
    wf(e + 16, if mem.gap < 9999.0 { mem.gap } else { 9999.0 });
    wu(e + 20, mem.threat);
    wf(e + 24, mem.threat_t);
    wf(e + 28, mem.threat_lat);
}

fn traffic_slot(car: u32) -> &'static mut TrafficSlot {
    let t = unsafe { &mut *core::ptr::addr_of_mut!(TRAFFIC) };
    let now = unsafe {
        TRAFFIC_TICK = TRAFFIC_TICK.wrapping_add(1);
        TRAFFIC_TICK
    };
    let i = match t.iter().position(|s| s.car == car) {
        Some(i) => i,
        None => {
            let mut best = 0;
            for (k, s) in t.iter().enumerate() {
                if s.car == 0 || now.wrapping_sub(s.seen) > now.wrapping_sub(t[best].seen) {
                    best = k;
                    if s.car == 0 {
                        break;
                    }
                }
            }
            t[best] = TrafficSlot { car, seen: now, ms: 0, mem: traffic::Mem::new() };
            best
        }
    };
    t[i].seen = now;
    &mut t[i]
}

/// a game car as traffic::Car (x, z)
fn traffic_car(c: u32) -> traffic::Car {
    let pos = [rf(c + C_POS_A18), rf(c + C_POS_A18 + 8)];
    let f = [rf(c + C_FWD), rf(c + C_FWD + 8)];
    let fl = water::libm_sqrt(f[0] * f[0] + f[1] * f[1]);
    let fwd = if fl > 1e-4 { [f[0] / fl, f[1] / fl] } else { [0.0, 1.0] };
    let physics = ru(c + C_PHYSICS) == 1;
    let body = ru(c + C_BODY);
    let vel = if physics && body != 0 {
        [rf(body + RB_LIN_VEL), rf(body + RB_LIN_VEL + 8)]
    } else {
        let v = rf(c + C_V) / 3.6;
        [fwd[0] * v, fwd[1] * v]
    };
    let model = ru(c + C_MODEL);
    let sz = if model != 0 { ru(model + M_SIZE_PTR) } else { 0 };
    let (w, l) = if sz != 0 { (rf(sz), rf(sz + 8)) } else { (1.8, 4.2) };
    let half_wid = if w > 0.8 && w < 6.0 { w * 0.5 } else { 0.9 };
    let half_len = if l > 1.6 && l < 20.0 { l * 0.5 } else { 2.1 };
    let role = (ru(c + C_ROLE) & 0xff) as u8;
    let mut car = traffic::Car { id: c, pos, fwd, vel, half_len, half_wid, role, physics, y: rf(c + C_POS_A18 + 4),
                                 ..Default::default() };
    if physics && body != 0 {
        car.yaw = rf(body + RB_ANG_VEL + 4); // + = turning right (w x forward points right)
    }
    if let Some(i) = traffic_slot_find(c) {
        let m = unsafe { &(*core::ptr::addr_of!(TRAFFIC))[i].mem };
        car.waiting_for = m.waiting_for;
        car.holding = m.holding;
        car.waited = m.wait_t;
        car.why = m.why;
    }
    if role == traffic::ROLE_TRAFFIC || role == traffic::ROLE_RACER {
        // the route ahead: from the point state 2 (traffic) / state 3 (racers) drives to
        let n = ru(c + C_ROUTE_N).min(ROUTE_MAX);
        let cur = ru(c + C_ROUTE_I);
        // the points before path[1]: the one passed (cur - 1) and the current target (cur), which path skips
        let mut k = 0;
        for j in [cur.wrapping_sub(1), cur] {
            if j < n {
                let p = c + C_ROUTE + j * 12;
                car.prev[k] = [rf(p), rf(p + 8)];
                k += 1;
            }
        }
        car.prev_n = k as u8;
        let mut i = cur + 1;
        car.path[0] = pos;
        let mut k = 1;
        while i < n && k < traffic::MAX_PTS {
            let p = c + C_ROUTE + i * 12;
            car.path[k] = [rf(p), rf(p + 8)];
            k += 1;
            i += 1;
        }
        if k < 2 {
            car.path[1] = [rf(c + C_AIM), rf(c + C_AIM + 8)];
            k = 2;
        }
        car.path_n = k;
        // 2026-11-29: a traffic car turning round does not follow its route - the others predict it by its motion
        if let Some(i) = traffic_slot_find(c) {
            if unsafe { (*core::ptr::addr_of!(TRAFFIC))[i].mem.turn.active() } {
                car.path_n = 0;
                car.prev_n = 0;
            }
        }
    }
    car
}

/// rays through the game's own wheel raycaster (castRay 0x00538400), at the car's body height; car bodies and ground
/// (a mostly upward normal) are not obstacles here (cars are predicted)
struct GameRays {
    rc: u32,
    y: f32,
    list: u32,
    count: u32,
}

#[cfg(all(not(test), target_arch = "x86"))]
type CastRay = unsafe extern "thiscall" fn(u32, *const [f32; 4], *const [f32; 4], *mut [f32; 12]) -> u32;

/// the game's height map (map object 0x012d0ce0 + 0x215c: 600 x 600 f32, x = -1200 + 4 col, z = 1200 - 4 row),
/// bilinear, as the wheels and echo.rs read it; None outside the map
fn map_ground(x: f32, z: f32) -> Option<f32> {
    const HEIGHTS: u32 = 0x012D_0CE0 + 0x215C;
    let fx = (x + 1200.0) * 0.25;
    let fz = (1200.0 - z) * 0.25;
    if !(fx >= 0.0 && fx < 599.0 && fz >= 0.0 && fz < 599.0) {
        return None;
    }
    let (c, r) = (fx as u32, fz as u32);
    let (u, v) = (fx - c as f32, fz - r as f32);
    let at = |rr: u32, cc: u32| rf(HEIGHTS + 4 * (rr * 600 + cc));
    let a = at(r, c) * (1.0 - u) + at(r, c + 1) * u;
    let b = at(r + 1, c) * (1.0 - u) + at(r + 1, c + 1) * u;
    Some(a * (1.0 - v) + b * v)
}

impl traffic::Rays for GameRays {
    fn ground(&mut self, x: f32, z: f32) -> Option<f32> {
        if self.rc == 0 {
            return None; // no raycaster yet = no map yet
        }
        map_ground(x, z)
    }

    fn cast(&mut self, from: traffic::V2, to: traffic::V2) -> Option<f32> {
        if self.rc == 0 {
            return None;
        }
        #[cfg(all(not(test), target_arch = "x86"))]
        {
            let a = [from[0], self.y, from[1], 0.0];
            let b = [to[0], self.y, to[1], 0.0];
            let mut res = [0f32; 12];
            let f: CastRay = unsafe { core::mem::transmute(ru(ru(self.rc) + 4) as usize) };
            let hit = unsafe { f(self.rc, &a, &b, &mut res) };
            if hit == 0 {
                return None;
            }
            if res[5] > 0.7 {
                return None; // the ground
            }
            for k in 0..self.count {
                let c = ru(self.list + k * 4);
                if c != 0 && ru(c + C_BODY) == hit {
                    return None; // a car: predicted, not a wall
                }
            }
            let (dx, dz) = (to[0] - from[0], to[1] - from[1]);
            return Some(res[8].clamp(0.0, 1.0) * water::libm_sqrt(dx * dx + dz * dz));
        }
        #[allow(unreachable_code)]
        {
            let _ = (from, to, self.y, self.list, self.count);
            None
        }
    }
}

/// the neighbours of `car` into TR_NB: the nearest MAX_NB by traffic::near_key (fast racer / police / player cars count
/// nearer). A static buffer: 20 cars on the stack would need __chkstk, which a CRT-free DLL does not have; the game
/// calls this from its one game thread
fn neighbours(car: u32, me: &traffic::Car, list: u32, count: u32, racer_view: bool) -> usize {
    let nb = unsafe { &mut *core::ptr::addr_of_mut!(TR_NB) };
    let mut nd = [f32::MAX; traffic::MAX_NB];
    let mut n = 0usize;
    for k in 0..count {
        let c = ru(list + k * 4);
        if c == 0 || c == car {
            continue;
        }
        let (dx, dz) = (rf(c + C_POS_A18) - me.pos[0], rf(c + C_POS_A18 + 8) - me.pos[1]);
        let d2 = dx * dx + dz * dz;
        if d2 > TR_FAR * TR_FAR {
            continue;
        }
        let its_v = {
            let v = rf(c + C_V) / 3.6;
            if v < 0.0 { -v } else { v }
        };
        let mut key = traffic::near_key(water::libm_sqrt(d2), (ru(c + C_ROLE) & 0xff) as u8, its_v);
        if racer_view {
            // a racer sees as far ahead as it plans (racer.rs racer_key)
            key = racer::racer_key([dx, dz], me.fwd, me.vfwd(), its_v, key);
        }
        if key > traffic::NEAR {
            continue;
        }
        let d2 = key * key;
        // keep the nearest: insert sorted, drop the farthest
        let mut j = if n < traffic::MAX_NB { n } else { traffic::MAX_NB - 1 };
        if n == traffic::MAX_NB && d2 >= nd[j] {
            continue;
        }
        while j > 0 && nd[j - 1] > d2 {
            nd[j] = nd[j - 1];
            nb[j] = nb[j - 1];
            j -= 1;
        }
        nd[j] = d2;
        nb[j] = traffic_car(c);
        if n < traffic::MAX_NB {
            n += 1;
        }
    }
    n
}

/// rays for `car` through the game's raycaster at its body's centre of mass + 0.15 m (~0.55 m over the road: over the
/// 0.2 m kerbs, at pole / wall / board height); +0xa18 may be nearer the ground
fn car_rays(car: u32, me: &traffic::Car, list: u32, count: u32) -> GameRays {
    let rc = ru(RAYCASTER);
    let body = ru(car + C_BODY);
    let ray_y = if body != 0 { rf(body + RB_COM + 4) + 0.15 } else { rf(car + C_POS_A18 + 4) + 0.5 };
    GameRays { rc: if me.physics && rc != 0 && ru(rc) == RAYCASTER_VT { rc } else { 0 }, y: ray_y, list, count }
}

/// Aware racers (racemod `smartracers`, racer.rs): the door at 0x0043f217 in the racer brain (state 3, 0x0043ea60)
/// calls this after the brain wrote throttle / pedal / steering, for RACERS ([car+0xc8c] == 1) only; `mode` 1 = Reckless,
/// 2 = Aware (Blind = the extra off: no door at all). Writes the controls back; returns 0
#[no_mangle]
pub extern "C" fn cr_racer(car: u32, list: u32, count: u32, mode: u32) -> i32 {
    if car == 0 || ru(car + C_ROLE) != traffic::ROLE_RACER as u32 || mode == 0 {
        return 0;
    }
    let dt = rf(FRAME_DT).clamp(0.0, 0.1);
    let list = if ru(CL_LIST_VA) != 0 { CL_LIST_VA } else { list };
    let count = count.min(TR_SLOTS as u32);
    let me = traffic_car(car);
    let n = neighbours(car, &me, list, count, true);
    let nb = unsafe { &*core::ptr::addr_of!(TR_NB) };
    let stock = traffic::Ctrl { throttle: rf(car + C_THROTTLE), pedal: rf(car + C_PEDAL), steer: rf(car + C_STEER),
                                handbrake: ru(car + C_HANDBRAKE) != 0 };
    let mut rays = car_rays(car, &me, list, count);
    let mut mem = traffic_slot(car).mem;
    let c = racer::decide_racer(&me, &mut mem, &nb[..n], stock, dt, &mut rays, mode.min(2) as u8);
    traffic_slot(car).mem = mem;
    #[cfg(all(not(test), target_arch = "x86"))]
    td_write(car, &mem, true);
    #[cfg(all(not(test), target_arch = "x86"))]
    recorder::glue::ai(car, true, td_flags(&mem, true));
    wf(car + C_THROTTLE, c.throttle);
    wf(car + C_PEDAL, c.pedal);
    wf(car + C_STEER, c.steer);
    wu(car + C_HANDBRAKE, c.handbrake as u32);
    0
}

// ------------------------------------------------------------------ AI follows hairpins (racemod `hairpins`, hairpin.rs)

/// the brains' local direction to their aim (x, y, z: the car's frame, y zeroed, unit): speed and steering read it
const C_LDIR: u32 = 0x7f4c;
/// 0x00432760 (thiscall on the map 0x012d0ce0): route out, &count, &start, &far point, 3, 3, 20 cells -> 1 / 0
const BUILD_ROUTE: u32 = 0x0043_2760;
const MAP_OBJ: u32 = 0x012D_0CE0;
const HP_NEW_MAX: usize = 512;
static mut HP_NEW: [[f32; 3]; HP_NEW_MAX] = [[0.0; 3]; HP_NEW_MAX];
/// early renewals that did not join (car, count, first point's x bits): not tried again for that route (the builder
/// clears a 720 KB table each call; the stock renewal still comes at its own time)
const HP_FAIL_N: usize = 64;
static mut HP_FAIL: [(u32, u32, u32); HP_FAIL_N] = [(0, 0, 0); HP_FAIL_N];
static mut HP_FAIL_NEXT: usize = 0;

#[cfg(all(not(test), target_arch = "x86"))]
type BuildRoute = unsafe extern "thiscall" fn(u32, *mut [f32; 3], *mut u32, *const [f32; 3], *const [f32; 3], u32, u32,
                                               u32) -> u32;

/// door at 0x0043f181 in the racer brain (state 3): it has set the speed from its aim (+0x7f4c local direction, x and
/// z) and is about to steer by the same direction. Where the straight line to that aim would cut the inside of the
/// route (hairpin::racer_trim), the direction is rewritten toward a nearer place on the route (+ the brain's own
/// sideways offset), and the speed becomes the stricter of the brain's, the near aim's and the braking plan for the
/// tight bends ahead (hairpin::plan_speed / racer_speed): it brakes no later than before and steers round the bend.
/// Returns 1 when it rewrote anything, 0 = the brain's own
#[no_mangle]
pub extern "C" fn cr_hp_racer(car: u32) -> i32 {
    if car == 0 {
        return 0;
    }
    let cnt = ru(car + C_ROUTE_N).min(ROUTE_MAX);
    let tgt = ru(car + C_ROUTE_I);
    if cnt < 3 || tgt >= cnt {
        return 0;
    }
    // the route from 4 points behind `target` (the plan's tight() looks back 4) to the plan's end
    const BACK: u32 = hairpin::HP_AIM_PTS as u32;
    const W: usize = hairpin::HP_AIM_PTS + hairpin::HP_PLAN_PTS + 3;
    let start = tgt.saturating_sub(BACK);
    let m = ((cnt - start) as usize).min(W);
    let mut pts = [[0f32; 2]; W];
    for (i, p) in pts.iter_mut().enumerate().take(m) {
        let a = car + C_ROUTE + 12 * (start + i as u32);
        *p = [rf(a), rf(a + 8)];
    }
    let lt = (tgt - start) as usize;
    let pos = [rf(car + C_POS), rf(car + C_POS + 8)];
    let aim = [rf(car + C_AIM), rf(car + C_AIM + 8)];
    let (x0, z0) = (rf(car + C_LDIR), rf(car + C_LDIR + 8)); // the brain's own (its speed came from these)
    let (mut x, mut z) = (x0, z0);
    let trim = hairpin::racer_trim(pos, &pts[..m], lt, aim);
    if let Some((ia, k, t)) = trim {
        // 3-D, as 0x00408db0 does it: (lerp(route[k - 1], route[k], t) + the brain's offset aim - route[ia]) - the
        // car, into the car's frame
        let r = |i: usize, o: u32| rf(car + C_ROUTE + 12 * (start + i as u32) + o);
        let mut d = [0f32; 3];
        for (j, dj) in d.iter_mut().enumerate() {
            let o = 4 * j as u32;
            let p = r(k - 1, o) + (r(k, o) - r(k - 1, o)) * t;
            *dj = p + rf(car + C_AIM + o) - r(ia, o) - rf(car + C_POS + o);
        }
        let row = |b: u32| d[0] * rf(car + b) + d[1] * rf(car + b + 4) + d[2] * rf(car + b + 8);
        let (lx, lz) = (row(C_RIGHT), row(C_FWD));
        let l = water::libm_sqrt(lx * lx + lz * lz);
        if l > 1e-4 {
            x = lx / l;
            z = lz / l;
            wf(car + C_LDIR, x);
            wf(car + C_LDIR + 4, 0.0);
            wf(car + C_LDIR + 8, z);
        }
    }
    let top = rf(car + C_VD);
    let v = rf(car + C_V);
    let vt0 = hairpin::racer_target(x0, z0, top);
    let vt = vt0.min(hairpin::racer_target(x, z, top));
    let plan = hairpin::plan_speed(pos, &pts[..m], lt);
    let slower = vt < vt0 || matches!(plan, Some(p) if p < vt0 || v > p);
    if slower {
        let (thr, ped) = hairpin::racer_speed(v, vt, plan);
        wf(car + C_THROTTLE, thr);
        wf(car + C_PEDAL, ped);
    }
    (trim.is_some() || slower) as i32
}

/// door at 0x0043c762 in the traffic brain (state 2), before the stock "route used up?" test (count - 2 <= target ->
/// a new route from route[count - 2] toward a point 100 m straight ahead, replacing the old one): HP_EARLY points
/// before the end, the same new route is asked for now and APPENDED (hairpin::merge_route), so the next turn is known
/// early. Any failure leaves the route as it is (the stock renewal follows at its time). Returns 1 when it joined
#[no_mangle]
pub extern "C" fn cr_hp_traffic(car: u32) -> i32 {
    if car == 0 {
        return 0;
    }
    let cnt = ru(car + C_ROUTE_N);
    let tgt = ru(car + C_ROUTE_I);
    if cnt > ROUTE_MAX || !hairpin::traffic_early(cnt as usize, tgt as usize) {
        return 0;
    }
    let first = ru(car + C_ROUTE);
    let fails = unsafe { &mut *core::ptr::addr_of_mut!(HP_FAIL) };
    if fails.iter().any(|&f| f == (car, cnt, first)) {
        return 0;
    }
    let pt = |i: u32| -> [f32; 3] {
        let a = car + C_ROUTE + 12 * i;
        [rf(a), rf(a + 4), rf(a + 8)]
    };
    // exactly the stock renewal's start and far point (0x0043c7e9 .. 0x0043c8b6)
    let s = pt(cnt - 2);
    let e = pt(cnt - 1);
    let dv = [e[0] - s[0], e[1] - s[1], e[2] - s[2]];
    let dl = water::libm_sqrt(dv[0] * dv[0] + dv[1] * dv[1] + dv[2] * dv[2]);
    let k = if dl != 0.0 { 100.0 / dl } else { 0.0 };
    let far = [s[0] + dv[0] * k, s[1] + dv[1] * k, s[2] + dv[2] * k];
    let mut n: u32 = 0;
    let new = unsafe { &mut *core::ptr::addr_of_mut!(HP_NEW) };
    #[cfg(all(not(test), target_arch = "x86"))]
    unsafe {
        let build: BuildRoute = core::mem::transmute(BUILD_ROUTE as usize);
        build(MAP_OBJ, new.as_mut_ptr(), &mut n, &s, &far, 3, 3, 20);
    }
    #[cfg(not(all(not(test), target_arch = "x86")))]
    let _ = (BUILD_ROUTE, MAP_OBJ, &s, &far);
    let n = (n as usize).min(HP_NEW_MAX);
    let route = unsafe { core::slice::from_raw_parts_mut((car + C_ROUTE) as usize as *mut [f32; 3], ROUTE_MAX as usize) };
    match hairpin::merge_route(route, cnt as usize, tgt as usize, &new[..n]) {
        Some((c, t)) => {
            wu(car + C_ROUTE_N, c as u32);
            wu(car + C_ROUTE_I, t as u32);
            1
        }
        None => {
            let i = unsafe { HP_FAIL_NEXT };
            fails[i % HP_FAIL_N] = (car, cnt, first);
            unsafe { HP_FAIL_NEXT = (i + 1) % HP_FAIL_N };
            0
        }
    }
}

// ------------------------------------------------------------------ faster raycast (racemod `fastrays`, raygrid.rs)

/// Bullet 2.6x btCollisionWorld::rayTest (thiscall world; from, to, result, mask; ret 0x10): loops over EVERY object
const RAYTEST: u32 = 0x0051_E8F0;
/// the bytes of the game's ClosestRayResultCallback that a ray fills (addSingleResult 0x00410850 writes only +4 the
/// fraction, +8 the object, +0x2c.. the normal, +0x3c.. the point)
const FR_CB_DWORDS: usize = 0x48 / 4;
/// the stats the door hands over (dwords; racemod FR_STATS): rays served, fallbacks, rebuilds, checked rays,
/// MISMATCHES, candidate sum, candidate max, objects, live, always, cycles original (lo, hi), cycles fast (lo, hi),
/// the last mismatch's objects (original, fast)
const FRS_RAYS: u32 = 0;
const FRS_FALLBACK: u32 = 1;
const FRS_REBUILDS: u32 = 2;
const FRS_CHECKED: u32 = 3;
const FRS_MISMATCH: u32 = 4;
const FRS_CAND: u32 = 5;
const FRS_CAND_MAX: u32 = 6;
const FRS_OBJ: u32 = 7;
const FRS_LIVE: u32 = 8;
const FRS_ALWAYS: u32 = 9;
const FRS_CYC_ORIG: u32 = 10;
const FRS_CYC_FAST: u32 = 12;
const FRS_BAD_ORIG: u32 = 14;
const FRS_BAD_FAST: u32 = 15;
/// (2026-11-16, live objects in a grid for WHEEL rays) wheel rays served with the live grid, their objects handed to
/// the original (sum), every other ray
const FRS_WHEEL: u32 = 16;
const FRS_WCAND: u32 = 17;
const FRS_OTHER: u32 = 18;
/// btRaycastVehicle::rayCast's castRay call returns here (0x00538af8 `call eax`, ecx = [vehicle+0x78] the raycaster,
/// 3 args): a WHEEL ray. Those run only inside a physics step, in updateVehicles, AFTER integrateTransforms - nothing
/// moves again until the next step, whose start bumps the step counter (the door's vtable slot)
const VEH_CAST_RET: u32 = 0x0053_8AFA;

/// what the grid was built from: the step counter, the list (count, array, fingerprint)
#[derive(Clone, Copy)]
struct FrKey {
    built: bool,
    gen: u32,
    n: u32,
    arr: u32,
    hash: u32,
    n_fixed: usize,
}
static mut FR_KEY: FrKey = FrKey { built: false, gen: 0, n: 0, arr: 0, hash: 0, n_fixed: 0 };
static mut FR_GRID: raygrid::Grid = raygrid::Grid::EMPTY;
static mut FR_QUIET: [raygrid::Quiet; raygrid::MAX_OBJ] = [(0, [0.0; 4]); raygrid::MAX_OBJ];
/// live objects (tested on every ray), then merged with the grid's always list: FR_FIXED
static mut FR_LIVE: [u16; raygrid::MAX_OBJ] = [0; raygrid::MAX_OBJ];
static mut FR_FIXED: [u16; raygrid::MAX_OBJ] = [0; raygrid::MAX_OBJ];
static mut FR_CAND: [u16; raygrid::MAX_OBJ] = [0; raygrid::MAX_OBJ];
static mut FR_LIST: [u16; raygrid::MAX_OBJ] = [0; raygrid::MAX_OBJ];
/// the fake world the original runs on: +8 count, +0x10 the object array (FR_PTRS)
static mut FR_WORLD: [u32; 8] = [0; 8];
static mut FR_PTRS: [u32; raygrid::MAX_OBJ] = [0; raygrid::MAX_OBJ];
/// check mode: the copy of the result the fast path fills
static mut FR_CB: [u32; FR_CB_DWORDS] = [0; FR_CB_DWORDS];
/// the live objects' grid (WHEEL rays only, built with the quiet one: at the first ray after a step began = after its
/// integrate), their boxes, live objects with no box (no proxy / shape: tested on every wheel ray), and the wheel
/// rays' fixed list (those + both grids' always lists)
static mut FR_LGRID: raygrid::Grid = raygrid::Grid::EMPTY;
static mut FR_LBOX: [raygrid::Quiet; raygrid::MAX_OBJ] = [(0, [0.0; 4]); raygrid::MAX_OBJ];
static mut FR_ODD: [u16; raygrid::MAX_OBJ] = [0; raygrid::MAX_OBJ];
static mut FR_WFIXED: [u16; raygrid::MAX_OBJ] = [0; raygrid::MAX_OBJ];
static mut FR_TMP: [u16; raygrid::MAX_OBJ] = [0; raygrid::MAX_OBJ];
static mut FR_LCAND: [u16; raygrid::MAX_OBJ] = [0; raygrid::MAX_OBJ];
static mut FR_N_WFIXED: usize = 0;

fn fr_add(stats: u32, k: u32, v: u32) {
    if stats != 0 {
        wu(stats + 4 * k, ru(stats + 4 * k).wrapping_add(v));
    }
}

fn fr_set(stats: u32, k: u32, v: u32) {
    if stats != 0 {
        wu(stats + 4 * k, v);
    }
}

fn fr_add64(stats: u32, k: u32, v: u64) {
    if stats != 0 {
        let a = ((ru(stats + 4 * k + 4) as u64) << 32 | ru(stats + 4 * k) as u64).wrapping_add(v);
        wu(stats + 4 * k, a as u32);
        wu(stats + 4 * k + 4, (a >> 32) as u32);
    }
}

#[cfg(all(not(test), target_arch = "x86"))]
type RayTestFn = unsafe extern "thiscall" fn(u32, u32, u32, u32, u32);
#[cfg(all(not(test), target_arch = "x86"))]
type GetAabbFn = unsafe extern "thiscall" fn(u32, u32, *mut [f32; 4], *mut [f32; 4]);

/// (re)build the grid from the world's list: QUIET = static (flags +0xac bit 0) or asleep (activation +0xb8 == 2,
/// ISLAND_SLEEPING) - they cannot move until a physics step wakes them, and the door's step counter rebuilds then;
/// everything else is LIVE and goes to the original on every ray
#[cfg(all(not(test), target_arch = "x86"))]
fn fr_rebuild(arr: u32, n: u32) -> bool {
    let quiet = unsafe { &mut *core::ptr::addr_of_mut!(FR_QUIET) };
    let live = unsafe { &mut *core::ptr::addr_of_mut!(FR_LIVE) };
    let grid = unsafe { &mut *core::ptr::addr_of_mut!(FR_GRID) };
    let fixed = unsafe { &mut *core::ptr::addr_of_mut!(FR_FIXED) };
    let key = unsafe { &mut *core::ptr::addr_of_mut!(FR_KEY) };
    let lbox = unsafe { &mut *core::ptr::addr_of_mut!(FR_LBOX) };
    let odd = unsafe { &mut *core::ptr::addr_of_mut!(FR_ODD) };
    let lgrid = unsafe { &mut *core::ptr::addr_of_mut!(FR_LGRID) };
    let (mut nq, mut nl, mut nb, mut no) = (0usize, 0usize, 0usize, 0usize);
    for i in 0..n {
        let o = ru(arr + 4 * i);
        let sh = if o != 0 && ru(o + 0xa4) != 0 { ru(o + 0xa8) } else { 0 };
        if sh == 0 {
            // no proxy / shape: never in a grid (the original decides what it does with it)
            live[nl] = i as u16;
            nl += 1;
            odd[no] = i as u16;
            no += 1;
            continue;
        }
        let (mut lo, mut hi) = ([0f32; 4], [0f32; 4]);
        let f: GetAabbFn = unsafe { core::mem::transmute(ru(ru(sh) + 4) as usize) };
        unsafe { f(sh, o + 4, &mut lo, &mut hi) };
        let b = [
            if lo[0] < hi[0] { lo[0] } else { hi[0] },
            if lo[2] < hi[2] { lo[2] } else { hi[2] },
            if lo[0] > hi[0] { lo[0] } else { hi[0] },
            if lo[2] > hi[2] { lo[2] } else { hi[2] },
        ];
        if ru(o + 0xac) & 1 != 0 || ru(o + 0xb8) == 2 {
            quiet[nq] = (i as u16, b);
            nq += 1;
        } else {
            live[nl] = i as u16;
            nl += 1;
            lbox[nb] = (i as u16, b);
            nb += 1;
        }
    }
    grid.build(&quiet[..nq]);
    if !grid.ok {
        return false;
    }
    key.n_fixed = match raygrid::merge(&live[..nl], grid.always(), fixed) {
        Some(k) => k,
        None => return false,
    };
    // wheel rays: the live grid; its odd / big ones + the quiet grid's always list are tested every wheel ray
    let wfixed = unsafe { &mut *core::ptr::addr_of_mut!(FR_WFIXED) };
    let tmp = unsafe { &mut *core::ptr::addr_of_mut!(FR_TMP) };
    lgrid.build(&lbox[..nb]);
    let nw = if lgrid.ok {
        raygrid::merge(&odd[..no], lgrid.always(), tmp)
            .and_then(|k| raygrid::merge(&tmp[..k], grid.always(), wfixed))
    } else {
        None
    };
    match nw {
        Some(k) => unsafe { FR_N_WFIXED = k },
        None => lgrid.ok = false, // wheel rays fall back to all live objects (still exact)
    }
    true
}

/// the fast path: the original rayTest on the objects this ray may touch, in list order. false = not possible now
/// (the caller runs the original on the whole world)
#[cfg(all(not(test), target_arch = "x86"))]
fn fr_fast(world: u32, from: u32, to: u32, cb: u32, mask: u32, gen: u32, stats: u32, wheel: bool) -> bool {
    let n = ru(world + 8);
    let arr = ru(world + 0x10);
    if n == 0 || n as usize > raygrid::MAX_OBJ || arr == 0 {
        return false;
    }
    let mut h: u32 = 0x811C_9DC5 ^ n;
    for i in 0..n {
        h = (h ^ ru(arr + 4 * i)).wrapping_mul(0x0100_0193);
    }
    let key = unsafe { &mut *core::ptr::addr_of_mut!(FR_KEY) };
    if !key.built || key.gen != gen || key.n != n || key.arr != arr || key.hash != h {
        key.built = false;
        fr_add(stats, FRS_REBUILDS, 1);
        if !fr_rebuild(arr, n) {
            return false;
        }
        *key = FrKey { built: true, gen, n, arr, hash: h, n_fixed: key.n_fixed };
        let grid = unsafe { &*core::ptr::addr_of!(FR_GRID) };
        fr_set(stats, FRS_OBJ, n);
        fr_set(stats, FRS_ALWAYS, grid.n_always as u32);
        fr_set(stats, FRS_LIVE, (key.n_fixed - grid.n_always) as u32);
    }
    let grid = unsafe { &mut *core::ptr::addr_of_mut!(FR_GRID) };
    let cand = unsafe { &mut *core::ptr::addr_of_mut!(FR_CAND) };
    let list = unsafe { &mut *core::ptr::addr_of_mut!(FR_LIST) };
    let fixed = unsafe { &*core::ptr::addr_of!(FR_FIXED) };
    let (a, b) = ([rf(from), rf(from + 8)], [rf(to), rf(to + 8)]);
    let k = match grid.query(a, b, cand) {
        Some(k) => k,
        None => return false,
    };
    let lgrid = unsafe { &mut *core::ptr::addr_of_mut!(FR_LGRID) };
    // a WHEEL ray (inside the step, after integrate; the grids were built after this step began): live objects from
    // their grid too. Any other ray: every live object
    let m = if wheel && lgrid.ok {
        let lcand = unsafe { &mut *core::ptr::addr_of_mut!(FR_LCAND) };
        let tmp = unsafe { &mut *core::ptr::addr_of_mut!(FR_TMP) };
        let wfixed = unsafe { &*core::ptr::addr_of!(FR_WFIXED) };
        let kl = match lgrid.query(a, b, lcand) {
            Some(kl) => kl,
            None => return false,
        };
        let kt = match raygrid::merge(&cand[..k], &lcand[..kl], tmp) {
            Some(kt) => kt,
            None => return false,
        };
        match raygrid::merge(unsafe { &wfixed[..FR_N_WFIXED] }, &tmp[..kt], list) {
            Some(m) => {
                fr_add(stats, FRS_WHEEL, 1);
                fr_add(stats, FRS_WCAND, m as u32);
                m
            }
            None => return false,
        }
    } else {
        fr_add(stats, FRS_OTHER, 1);
        match raygrid::merge(&fixed[..key.n_fixed], &cand[..k], list) {
            Some(m) => m,
            None => return false,
        }
    };
    let ptrs = unsafe { &mut *core::ptr::addr_of_mut!(FR_PTRS) };
    for j in 0..m {
        ptrs[j] = ru(arr + 4 * list[j] as u32);
    }
    let fake = unsafe { &mut *core::ptr::addr_of_mut!(FR_WORLD) };
    fake[2] = m as u32;
    fake[4] = ptrs.as_ptr() as usize as u32;
    let orig: RayTestFn = unsafe { core::mem::transmute(RAYTEST as usize) };
    unsafe { orig(fake.as_ptr() as usize as u32, from, to, cb, mask) };
    fr_add(stats, FRS_RAYS, 1);
    fr_add(stats, FRS_CAND, m as u32);
    if stats != 0 && m as u32 > ru(stats + 4 * FRS_CAND_MAX) {
        fr_set(stats, FRS_CAND_MAX, m as u32);
    }
    true
}

/// the fastrays door (racemod `fastrays`): castRay 0x00538400's call of rayTest at 0x00538489 comes here instead
/// (thiscall world -> cdecl). `gen` = the physics step counter (the door counts internalSingleStepSimulation),
/// `mode` 1 = fast, 2 = CHECK (the original answers, the fast path runs on a copy and every difference is counted),
/// `stats` = the counters (FRS_*). Always fills the game's result exactly as the original would.
#[no_mangle]
pub extern "C" fn cr_raytest(world: u32, from: u32, to: u32, cb: u32, mask: u32, gen: u32, mode: u32, stats: u32,
                             caller: u32) -> i32 {
    #[cfg(all(not(test), target_arch = "x86"))]
    {
        // castRay's own caller ([door esp + 0x70]): the vehicle's wheel-ray site?
        let wheel = caller == VEH_CAST_RET;
        let orig: RayTestFn = unsafe { core::mem::transmute(RAYTEST as usize) };
        if mode == 2 {
            let copy = unsafe { &mut *core::ptr::addr_of_mut!(FR_CB) };
            for k in 0..FR_CB_DWORDS {
                copy[k] = ru(cb + 4 * k as u32);
            }
            let t0 = unsafe { core::arch::x86::_rdtsc() };
            unsafe { orig(world, from, to, cb, mask) };
            let t1 = unsafe { core::arch::x86::_rdtsc() };
            let ok = fr_fast(world, from, to, copy.as_mut_ptr() as usize as u32, mask, gen, stats, wheel);
            let t2 = unsafe { core::arch::x86::_rdtsc() };
            if ok {
                fr_add(stats, FRS_CHECKED, 1);
                fr_add64(stats, FRS_CYC_ORIG, t1.wrapping_sub(t0));
                fr_add64(stats, FRS_CYC_FAST, t2.wrapping_sub(t1));
                let mut same = true;
                for k in 1..FR_CB_DWORDS {
                    if copy[k] != ru(cb + 4 * k as u32) {
                        same = false;
                    }
                }
                if !same {
                    fr_add(stats, FRS_MISMATCH, 1);
                    fr_set(stats, FRS_BAD_ORIG, ru(cb + 8));
                    fr_set(stats, FRS_BAD_FAST, copy[2]);
                }
            } else {
                fr_add(stats, FRS_FALLBACK, 1);
            }
            return 0;
        }
        if !fr_fast(world, from, to, cb, mask, gen, stats, wheel) {
            fr_add(stats, FRS_FALLBACK, 1);
            unsafe { orig(world, from, to, cb, mask) };
        }
        return 0;
    }
    #[allow(unreachable_code)]
    {
        let _ = (world, from, to, cb, mask, gen, mode, stats, caller);
        let _ = (FRS_WHEEL, FRS_WCAND, FRS_OTHER, VEH_CAST_RET);
        let _ = (fr_add as fn(u32, u32, u32), fr_set as fn(u32, u32, u32), fr_add64 as fn(u32, u32, u64));
        let _ = (FRS_RAYS, FRS_FALLBACK, FRS_REBUILDS, FRS_CHECKED, FRS_MISMATCH, FRS_CAND, FRS_CAND_MAX, FRS_OBJ,
                 FRS_LIVE, FRS_ALWAYS, FRS_CYC_ORIG, FRS_CYC_FAST, FRS_BAD_ORIG, FRS_BAD_FAST, RAYTEST);
        0
    }
}

#[no_mangle]
pub extern "C" fn cr_traffic(car: u32, list: u32, count: u32) -> i32 {
    if car == 0 || ru(car + C_ROLE) != traffic::ROLE_TRAFFIC as u32 {
        return traffic::Out::Stock as i32;
    }
    let dt = rf(FRAME_DT).clamp(0.0, 0.1);
    // the car list: carlimit's (if it holds cars) or the manager's own
    let list = if ru(CL_LIST_VA) != 0 { CL_LIST_VA } else { list };
    let count = count.min(TR_SLOTS as u32);
    let me = traffic_car(car);
    let n = neighbours(car, &me, list, count, false);
    let nb = unsafe { &*core::ptr::addr_of!(TR_NB) };
    let stock = traffic::Ctrl { throttle: rf(car + C_THROTTLE), pedal: rf(car + C_PEDAL), steer: rf(car + C_STEER),
                                handbrake: ru(car + C_HANDBRAKE) != 0 };
    let mut rays = car_rays(car, &me, list, count);
    // what the others know about car X (2026-11-29: whom it waits for, why, how long stuck, moving): from its slot, only
    // while it still decides as traffic (a wreck keeps its last memory - it must not read as "moving" for ever). Only
    // cr_traffic stamps `ms`: a racer's slot (cr_racer shares the table) goes stale within a second. No read of the car
    // itself: a slot's address may be a car the game has let go of
    let now = now_ms();
    let waits = |id: u32| -> traffic::Wait {
        match traffic_slot_find(id) {
            Some(i) => {
                let s = unsafe { &(*core::ptr::addr_of!(TRAFFIC))[i] };
                if now.wrapping_sub(s.ms) > 1000 {
                    return traffic::Wait::default();
                }
                traffic::Wait { for_id: s.mem.waiting_for, why: s.mem.why, stuck: s.mem.stuck_t,
                                moving: s.mem.v_last > 0.5 || s.mem.v_last < -0.5, known: true }
            }
            None => traffic::Wait::default(),
        }
    };
    let slot = traffic_slot(car);
    let mut mem = slot.mem;
    let (c, out) = traffic::decide(&me, &mut mem, &nb[..n], stock, dt, &mut rays, &waits);
    // F (2026-11-29): turned around - the game's own route renewal (0x0043c660: a used-up route is built again from the
    // car's place toward 100 m along its heading) makes the new route on the next frame
    if mem.reroute {
        mem.reroute = false;
        wu(car + C_ROUTE_N, 0);
        wu(car + C_ROUTE_I, 0);
    }
    let s = traffic_slot(car);
    s.mem = mem;
    s.ms = now;
    #[cfg(all(not(test), target_arch = "x86"))]
    td_write(car, &mem, false);
    #[cfg(all(not(test), target_arch = "x86"))]
    recorder::glue::ai(car, false, td_flags(&mem, false));
    wf(car + C_THROTTLE, c.throttle);
    wf(car + C_PEDAL, c.pedal);
    wf(car + C_STEER, c.steer);
    wu(car + C_HANDBRAKE, c.handbrake as u32);
    wu(car + C_OBSTACLE, (c.handbrake || mem.holding) as u32);
    out as i32
}

// ------------------------------------------------------------------ turn signals (racemod `blinkers`)

/// GetTickCount without importing it (KUSER_SHARED_DATA, as buzz.rs)
#[cfg(windows)]
fn now_ms() -> u32 {
    ((ru(0x7FFE_0320) as u64 * ru(0x7FFE_0004) as u64) >> 24) as u32
}

#[cfg(not(windows))]
fn now_ms() -> u32 {
    100_000
}

#[derive(Clone, Copy)]
struct LampSlot {
    car: u32,
    b: lamps::Blinker,
}

const LAMP_SLOTS: usize = 256; // 128 until 2026-11-13: racemod carlimit allows up to 256 cars
struct LampGlobals {
    slots: [LampSlot; LAMP_SLOTS],
    next: usize,
    sw: lamps::Switches,
}

static mut LAMPS: LampGlobals = LampGlobals {
    slots: [LampSlot { car: 0, b: lamps::Blinker { side: 0, start: 0, last: 0 } }; LAMP_SLOTS],
    next: 0,
    sw: lamps::Switches { side: 0, side_start: 0, hazard: false, hazard_start: 0 },
};

#[allow(static_mut_refs)]
fn lamp_g() -> &'static mut LampGlobals {
    unsafe { &mut *core::ptr::addr_of_mut!(LAMPS) }
}

/// the slot of `car` (a new or the oldest-taken one if it has none)
fn lamp_slot(car: u32) -> &'static mut LampSlot {
    let l = lamp_g();
    let i = match l.slots.iter().position(|s| s.car == car) {
        Some(i) => i,
        None => {
            let i = l.next;
            l.next = (l.next + 1) % LAMP_SLOTS;
            l.slots[i] = LampSlot { car, b: lamps::Blinker::default() };
            i
        }
    };
    &mut l.slots[i]
}

fn unit_xz(x: f32, z: f32) -> [f32; 2] {
    let l = lamps::sqrt(x * x + z * z);
    if l > 1e-6 { [x / l, z / l] } else { [0.0, 1.0] }
}

/// door at 0x004155bd (the DirectLights draw, before its amber set 0x00414080): which amber lamps of this
/// car are FULL now (bit j = lamp j; the door draws the others dim). `obj` = the car's DirectLights object.
#[no_mangle]
pub extern "C" fn cr_lamps(obj: u32) -> u32 {
    let car = ru(obj);
    if car == 0 {
        return 0;
    }
    let model = ru(car + C_MODEL);
    if model == 0 {
        return 0;
    }
    let n = (ru(model + M_LAMP_N + 4 * LAMP_ADDON) as usize).min(ru(obj + DL_ADDON_N) as usize).min(32);
    let p = ru(model + M_LAMP_P + 4 * LAMP_ADDON);
    if n == 0 || p == 0 {
        return 0;
    }
    let mut xs = [0f32; 32];
    for (j, x) in xs.iter_mut().enumerate().take(n) {
        *x = rf(p + 12 * j as u32);
    }
    let now = now_ms();
    let (left, right) = if car == ru(PLAYER) {
        lamp_g().sw.lit(now)
    } else {
        let want = ai_signal(car, lamp_slot(car).b.side);
        let b = &mut lamp_slot(car).b;
        let side = b.update(want, now);
        let on = side != 0 && lamps::phase_on(b.start, now);
        (on && side < 0, on && side > 0)
    };
    let gear = find(car).map(|i| g().slots[i].st.gear);
    let rev = if lamps::reversing(gear, rf(car + C_V), car == ru(PLAYER)) { lamps::REVERSING } else { 0 };
    if rev != 0 {
        rev_points(car, model);
    }
    lamps::lamp_mask(&xs[..n], left, right) | rev
}

/// where racemod's reverse pass reads this car's lamp positions (.crhl +0x1C3F8, blinkers' REV_PTS)
const REV_PTS_SLOT: u32 = 0x0272_D3F8;
static mut REV_BUF: [[f32; 3]; 8] = [[0.0; 3]; 8];

/// this reversing car's reverse-lamp points (lamps::rev_point per tail lamp), for the white draw that follows
fn rev_points(car: u32, model: u32) {
    let n = (ru(model + M_LAMP_N + 4 * LAMP_TAIL) as usize).min(8);
    let p = ru(model + M_LAMP_P + 4 * LAMP_TAIL);
    if n == 0 || p == 0 {
        wu(REV_PTS_SLOT, 0);
        return;
    }
    let m = find(car).map(|i| g().slots[i].model as usize).unwrap_or(0);
    let buf = unsafe { &mut *core::ptr::addr_of_mut!(REV_BUF) };
    for (j, b) in buf.iter_mut().enumerate().take(n) {
        let a = p + 12 * j as u32;
        *b = lamps::rev_point(m, [rf(a), rf(a + 4), rf(a + 8)]);
    }
    wu(REV_PTS_SLOT, buf.as_ptr() as u32);
}

/// the side an AI car should signal now, from its own route (lamps::decide)
fn ai_signal(car: u32, cur: i8) -> i8 {
    let cnt = ru(car + C_ROUTE_N).min(ROUTE_MAX);
    let idx = ru(car + C_ROUTE_I);
    if cnt < 3 || idx >= cnt {
        return 0;
    }
    let start = idx.saturating_sub(1); // decide() may look one point back (the bend's start - 1)
    let mut pts = [[0f32; 2]; LOOK_PTS];
    let m = ((cnt - start) as usize).min(LOOK_PTS);
    for (i, pt) in pts.iter_mut().enumerate().take(m) {
        let a = car + C_ROUTE + 12 * (start + i as u32);
        *pt = [rf(a), rf(a + 8)];
    }
    let pos = [rf(car + C_POS), rf(car + C_POS + 8)];
    let fwd = unit_xz(rf(car + C_FWD), rf(car + C_FWD + 8));
    let right = unit_xz(rf(car + C_RIGHT), rf(car + C_RIGHT + 8));
    let kind = |cell: usize| rb(ROUTE_GRID + ROUTE_REC * cell as u32);
    lamps::decide(&kind, &pts[..m], (idx - start) as usize, pos, fwd, right, rf(car + C_V).abs() / 3.6, cur)
}

/// door at 0x00468265 (speedometer): the gear text for the player's car, or null
#[no_mangle]
pub extern "C" fn cr_hud_text() -> *const u8 {
    let car = ru(PLAYER);
    let gl = g();
    match find(car) {
        Some(i) => {
            let s = gl.slots[i];
            drive::gear_text(&MODELS[s.model as usize], &s.st, rf(car + C_V), &mut gl.text);
            gl.text.as_ptr()
        }
        None => core::ptr::null(),
    }
}

// 15 /s smoothed a limiter bounce away; a real needle follows a few hundred rpm at 5-15 Hz (player 2026-11-02)
const TACH_RATE: f32 = 30.0;
const TACH_BLINK: f32 = 0.125;
const TACH_COLOR: u32 = 0xFF80_8000;
const TACH_COLOR_SHIFT: u32 = 0xFFFF_2020;
const TACH_FULL: f32 = 0.8 * 4.712_389; // redline = 0.8 x 270 deg (where the stock needle stopped)

/// door at 0x00468036 (the small needle): its angle; also sets the colour cr_tach_color returns
#[no_mangle]
pub extern "C" fn cr_tach() -> f32 {
    let car = ru(PLAYER);
    let gl = g();
    let (target, idle, manual_light, buzzing, gear) = match find(car) {
        Some(i) => {
            let s = gl.slots[i];
            let m = &MODELS[s.model as usize];
            (drive::shown_rpm(&s.st), m.idle, m.kind != Kind::Auto, drive::buzzing(m, &s.st), s.st.gear)
        }
        None => (0.15, 0.15, true, false, 0),
    };
    buzz::update(buzzing && ru(RUNNING) != 0);
    horn::tick(); // also from the HUD (a car out of the engine-sound range still has its HUD)
    let dt = rf(FRAME_DT);
    let target = if find(car).is_some_and(|i| drive::dead(&gl.slots[i].st)) { 0.0 } else { target.max(idle) };
    gl.tach += (target - gl.tach) * (dt * TACH_RATE).min(1.0);
    gl.tach_color = TACH_COLOR;
    // per gear: the limiter hud::SHIFT_LEAD away at the present climb, 1st gear at 90 % (player 2026-11-07)
    let flash = gl.light.update(gl.tach, gear, dt);
    gl.flashing = manual_light && flash;
    if gl.flashing {
        gl.blink += dt;
        if gl.blink >= TACH_BLINK {
            gl.blink -= TACH_BLINK;
        }
        if gl.blink < TACH_BLINK / 2.0 {
            gl.tach_color = TACH_COLOR_SHIFT;
        }
    } else {
        gl.blink = 0.0;
    }
    if rpm_dial_enabled() {
        return hud::dial_angle(player_model(), gl.tach); // on the car's own face: rpm / dial max
    }
    gl.tach.clamp(0.0, 1.1) * TACH_FULL
}

/// tools (32-bit test harness): play (1) / stop (0) the buzzer on the harness's own IDirectSound8; returns the
/// playing buffer or 0
#[no_mangle]
pub extern "C" fn cr_buzz_test(ds: u32, on: u32) -> u32 {
    buzz::selftest(ds, on)
}

#[no_mangle]
pub extern "C" fn cr_tach_color() -> u32 {
    g().tach_color
}

// ------------------------------------------------------------------ HUD widescreen fix (racemod `hudfix`)
// racemod points the Direct3D draw calls of the 2D helpers the driving HUD uses (rect 0x0045c7d0, quads
// 0x0045c910 / 0x0045ca50, 0x0040cb90 / 0x0040da90 / 0x0040e0e0 / 0x0040e850, text 0x0046ff10 and the
// speedometer itself) at cr_dpup / cr_dipup, and wraps the HUD call 0x00467eb0 in cr_hud_begin / cr_hud_end.
// Outside that window (menus, shops: mouse-driven) every call goes straight through.
const SCR_W: u32 = 0x0259_F7EC; // renderer +0x41ffc: screen width, px
const SCR_SX: u32 = 0x0259_F7F4; // +0x42004: x scale = width / 800
const SCR_SY: u32 = 0x0259_F804; // +0x42014: y scale = height / 600
const D3D_DRAW_UP: u32 = 0x14c; // IDirect3DDevice9 vtable: DrawPrimitiveUP
const D3D_DRAW_INDEXED_UP: u32 = 0x150; // DrawIndexedPrimitiveUP
const D3D_GET_FVF: u32 = 0x168; // GetFVF
const HUD_BUF_LEN: usize = 0x10000;

static mut HUD_ON: bool = false;
static mut HUD_BUF: [u8; HUD_BUF_LEN] = [0; HUD_BUF_LEN];

type DrawUp = extern "system" fn(u32, u32, u32, *const u8, u32) -> i32;
type DrawIndexedUp = extern "system" fn(u32, u32, u32, u32, u32, *const u8, u32, *const u8, u32) -> i32;
type GetFvf = extern "system" fn(u32, *mut u32) -> i32;

/// the device's own method (vtable slot `off`)
fn d3d_method(dev: u32, off: u32) -> usize {
    ru(ru(dev) + off) as usize
}

/// pre-transformed (XYZRHW) vertices = 2D
fn screen_space(dev: u32) -> bool {
    let get: GetFvf = unsafe { core::mem::transmute(d3d_method(dev, D3D_GET_FVF)) };
    let mut fvf = 0u32;
    get(dev, &mut fvf) >= 0 && fvf & 0x00e == 0x004
}

/// the vertices un-stretched in HUD_BUF, or None = draw them as they are
fn hud_copy(dev: u32, data: *const u8, n: usize, stride: u32) -> Option<*const u8> {
    let len = n * stride as usize;
    if !unsafe { HUD_ON } || data.is_null() || len == 0 || len > HUD_BUF_LEN || !screen_space(dev) {
        return None;
    }
    let buf = unsafe { &mut *core::ptr::addr_of_mut!(HUD_BUF) };
    unsafe { core::ptr::copy_nonoverlapping(data, buf.as_mut_ptr(), len) };
    hud::unstretch(&mut buf[..len], n, stride as usize, rf(SCR_SX), rf(SCR_SY), rf(SCR_W));
    Some(buf.as_ptr())
}

/// door around the driving HUD (0x00467eb0, thiscall: `hud` = its object, which the door passes on)
#[no_mangle]
pub extern "C" fn cr_hud_begin(hud: u32) {
    unsafe { HUD_ON = true };
    if hud != 0 {
        dial_face(hud);
    }
}

// The HUD loads Main.dds through the texture manager into HUD +0x9d7c and copies that slot into the dial
// sprite (HUD +0x9d84) at +0x70 once (0x0045cc3e); the rect helper draws with whatever that field holds.
const HUD_MAIN_TEX: u32 = 0x9d7c;
const HUD_DIAL_TEX: u32 = 0x9d84 + 0x70;

/// the dial shows the player's car's own face (rpm scale + red zone) when `rpmdial` is on, else stock
fn dial_face(hud: u32) {
    let stock = ru(hud + HUD_MAIN_TEX);
    let model = player_model();
    let face = if rpm_dial_enabled() && (1..=8).contains(&model) { face_slot(model) } else { -1 };
    wu(hud + HUD_DIAL_TEX, if face >= 0 { face as u32 } else { stock });
}

static mut FACE_MISSING: [bool; 9] = [false; 9];

/// the face texture's slot, looked up by name every frame (so a level reload can never leave a stale slot)
/// and loaded through the game's own texture manager when missing; -1 = not available (file not there)
#[cfg(all(not(test), target_arch = "x86"))]
fn face_slot(model: usize) -> i32 {
    const TEXMGR: u32 = 0x0255_D7F0;
    // lookup works on the NAME TABLE at +0x27c (0x0040ad15: lea edi,[esi+0x27c]; mov ecx,edi; call 0x00410140);
    // called on TEXMGR itself it searched the wrong memory and never found the face (2026-11-01 bug)
    const TEX_NAMES: u32 = TEXMGR + 0x27c;
    const TEX_LOOKUP: u32 = 0x0041_0140; // thiscall (name) -> slot or -1 (already loaded?)
    const TEX_ACQUIRE: u32 = 0x0040_AD00; // thiscall (name, 1, 1) -> slot (how the HUD loads Main.dds)
    type Lookup = extern "thiscall" fn(u32, *const u8) -> i32;
    type Acquire = extern "thiscall" fn(u32, *const u8, u32, u32) -> i32;
    let missing = unsafe { &mut *core::ptr::addr_of_mut!(FACE_MISSING) };
    if missing[model] {
        return -1;
    }
    let mut name = [0u8; 48];
    hud::face_name(model, &mut name);
    let lookup: Lookup = unsafe { core::mem::transmute(TEX_LOOKUP as usize) };
    let slot = lookup(TEX_NAMES, name.as_ptr());
    if slot >= 0 {
        return slot;
    }
    let acquire: Acquire = unsafe { core::mem::transmute(TEX_ACQUIRE as usize) };
    acquire(TEXMGR, name.as_ptr(), 1, 1);
    let slot = lookup(TEX_NAMES, name.as_ptr());
    if slot < 0 {
        missing[model] = true; // never hit the disk again for a face that is not installed
    }
    slot
}

#[cfg(any(test, not(target_arch = "x86")))]
fn face_slot(_model: usize) -> i32 {
    let _ = unsafe { &*core::ptr::addr_of!(FACE_MISSING) };
    -1
}

#[no_mangle]
pub extern "C" fn cr_hud_end() {
    unsafe { HUD_ON = false };
    let dev = unsafe { core::mem::take(&mut *core::ptr::addr_of_mut!(HUD_DEV)) };
    if dev != 0 && shift_bar_enabled() {
        let gl = g();
        let manual = find(ru(PLAYER)).is_some_and(|i| MODELS[gl.slots[i].model as usize].kind != Kind::Auto);
        let top = if manual { hud::LED_TOP_MANUAL } else { hud::LED_TOP_AUTO };
        let rows = hud::led_rows(gl.tach, top, manual && gl.flashing, gl.tach_color == TACH_COLOR_SHIFT);
        let mut quads = [[[0f32; 4]; 2]; hud::LEDS + 1];
        let n = hud::bar_quads(hud::bar_rect(rf(SCR_W), rf(SCR_SY) * 600.0), &rows, &mut quads);
        draw_shift_bar(dev, &quads[..n]);
    }
}

/// the device the driving HUD drew with this frame (cr_dpup / cr_dipup inside the HUD window)
static mut HUD_DEV: u32 = 0;

/// the bar's texture: painted by shiftbar_paint.py (512 x 256 A8R8G8B8), uploaded once per device (MANAGED: it
/// survives a device reset / alt-tab)
pub static SHIFTBAR_TEX: &[u8; 512 * 256 * 4] = include_bytes!("shiftbar.bgra");
#[cfg(all(not(test), target_arch = "x86"))]
static mut BAR_DEV: u32 = 0;
#[cfg(all(not(test), target_arch = "x86"))]
static mut BAR_TEX: u32 = 0;

/// the bar's texture on this device (0 = could not be made: no bar this frame)
#[cfg(all(not(test), target_arch = "x86"))]
fn bar_texture(dev: u32) -> u32 {
    const D3D_CREATE_TEX: u32 = 0x5c;
    const TEX_LOCK: u32 = 0x4c; // IDirect3DTexture9::LockRect
    const TEX_UNLOCK: u32 = 0x50;
    type Create = extern "system" fn(u32, u32, u32, u32, u32, u32, u32, *mut u32, u32) -> i32;
    type Lock = extern "system" fn(u32, u32, *mut [u32; 2], *const u8, u32) -> i32;
    type Unlock = extern "system" fn(u32, u32) -> i32;
    if unsafe { BAR_DEV } == dev && unsafe { BAR_TEX } != 0 {
        return unsafe { BAR_TEX };
    }
    let create: Create = unsafe { core::mem::transmute(d3d_method(dev, D3D_CREATE_TEX)) };
    let mut tex = 0u32;
    if create(dev, 512, 256, 1, 0, 21, 1, &mut tex, 0) < 0 || tex == 0 {
        return 0; // A8R8G8B8, D3DPOOL_MANAGED
    }
    let lock: Lock = unsafe { core::mem::transmute(ru(ru(tex) + TEX_LOCK) as usize) };
    let unlock: Unlock = unsafe { core::mem::transmute(ru(ru(tex) + TEX_UNLOCK) as usize) };
    let mut lr = [0u32; 2]; // pitch, bits
    if lock(tex, 0, &mut lr, core::ptr::null(), 0) < 0 {
        return 0;
    }
    for y in 0..256usize {
        let src = &SHIFTBAR_TEX[y * 512 * 4..(y + 1) * 512 * 4];
        let dst = (lr[1] as usize + y * lr[0] as usize) as *mut u8;
        unsafe { core::ptr::copy_nonoverlapping(src.as_ptr(), dst, 512 * 4) };
    }
    unlock(tex, 0);
    unsafe {
        BAR_DEV = dev;
        BAR_TEX = tex;
    }
    tex
}

/// the bar's textured screen-space quads after the HUD, every state it touches put back
#[cfg(all(not(test), target_arch = "x86"))]
fn draw_shift_bar(dev: u32, quads: &[[[f32; 4]; 2]]) {
    // IDirect3DDevice9 vtable offsets (slot x 4)
    const D3D_SET_RS: u32 = 0xe4; // SetRenderState
    const D3D_GET_RS: u32 = 0xe8;
    const D3D_GET_TEX: u32 = 0x100;
    const D3D_SET_TEX: u32 = 0x104;
    const D3D_GET_TSS: u32 = 0x108;
    const D3D_SET_TSS: u32 = 0x10c;
    const D3D_GET_SS: u32 = 0x110; // GetSamplerState
    const D3D_SET_SS: u32 = 0x114;
    const D3D_SET_FVF: u32 = 0x164;
    const D3D_GET_VS: u32 = 0x174;
    const D3D_GET_PS: u32 = 0x1b0;
    type GetU = extern "system" fn(u32, u32, *mut u32) -> i32;
    type SetU = extern "system" fn(u32, u32, u32) -> i32;
    type GetTss = extern "system" fn(u32, u32, u32, *mut u32) -> i32;
    type SetTss = extern "system" fn(u32, u32, u32, u32) -> i32;
    type GetPtr = extern "system" fn(u32, *mut u32) -> i32;
    type SetPtr = extern "system" fn(u32, u32) -> i32;
    type Release = extern "system" fn(u32) -> u32;
    let m = |off: u32| d3d_method(dev, off);
    let release = |obj: u32| {
        if obj != 0 {
            let r: Release = unsafe { core::mem::transmute(ru(ru(obj) + 8) as usize) };
            r(obj);
        }
    };
    // shaders bound (not the HUD's fixed-function state): leave the frame alone
    let get_ptr = |off: u32| {
        let f: GetPtr = unsafe { core::mem::transmute(m(off)) };
        let mut p = 0u32;
        if f(dev, &mut p) < 0 { u32::MAX } else { p }
    };
    let (vs, ps) = (get_ptr(D3D_GET_VS), get_ptr(D3D_GET_PS));
    if vs != 0 || ps != 0 {
        if vs != u32::MAX { release(vs) }
        if ps != u32::MAX { release(ps) }
        return;
    }
    let tex = bar_texture(dev);
    if tex == 0 {
        return;
    }
    let get_rs: GetU = unsafe { core::mem::transmute(m(D3D_GET_RS)) };
    let set_rs: SetU = unsafe { core::mem::transmute(m(D3D_SET_RS)) };
    let get_tss: GetTss = unsafe { core::mem::transmute(m(D3D_GET_TSS)) };
    let set_tss: SetTss = unsafe { core::mem::transmute(m(D3D_SET_TSS)) };
    let get_ss: GetTss = unsafe { core::mem::transmute(m(D3D_GET_SS)) };
    let set_ss: SetTss = unsafe { core::mem::transmute(m(D3D_SET_SS)) };
    let get_tex: GetU = unsafe { core::mem::transmute(m(D3D_GET_TEX)) };
    let set_tex: SetU = unsafe { core::mem::transmute(m(D3D_SET_TEX)) };
    let get_fvf: GetFvf = unsafe { core::mem::transmute(m(D3D_GET_FVF)) };
    let set_fvf: SetPtr = unsafe { core::mem::transmute(m(D3D_SET_FVF)) };
    let draw: DrawUp = unsafe { core::mem::transmute(m(D3D_DRAW_UP)) };
    // render states: z, alpha test, culling, blending (D3DRS_*)
    const RS: [(u32, u32); 6] = [(7, 0), (15, 0), (22, 1), (27, 1), (19, 5), (20, 6)];
    // stage 0: colour and alpha straight from the texture (D3DTSS_COLOROP / ARG1, ALPHAOP / ARG1); stage 1 off
    const TSS: [(u32, u32, u32); 5] = [(0, 1, 2), (0, 2, 2), (0, 4, 2), (0, 5, 2), (1, 1, 1)];
    // sampler 0: bilinear, no mips, clamped (D3DSAMP_MAGFILTER, MINFILTER, MIPFILTER, ADDRESSU, ADDRESSV)
    const SS: [(u32, u32); 5] = [(5, 2), (6, 2), (7, 0), (1, 3), (2, 3)];
    let mut rs_old = [0u32; 6];
    let mut tss_old = [0u32; 5];
    let mut ss_old = [0u32; 5];
    let mut fvf_old = 0u32;
    let mut tex_old = 0u32;
    for (k, &(st, v)) in RS.iter().enumerate() {
        get_rs(dev, st, &mut rs_old[k]);
        set_rs(dev, st, v);
    }
    for (k, &(stage, ty, v)) in TSS.iter().enumerate() {
        get_tss(dev, stage, ty, &mut tss_old[k]);
        set_tss(dev, stage, ty, v);
    }
    for (k, &(ty, v)) in SS.iter().enumerate() {
        get_ss(dev, 0, ty, &mut ss_old[k]);
        set_ss(dev, 0, ty, v);
    }
    get_fvf(dev, &mut fvf_old);
    get_tex(dev, 0, &mut tex_old);
    set_tex(dev, 0, tex);
    set_fvf(dev, 0x104); // XYZRHW | TEX1
    // 6 vertices a quad: x, y, z, rhw, u, v
    let mut v = [[0f32; 6]; 6 * (hud::LEDS + 1)];
    for (q, quad) in quads.iter().enumerate() {
        let ([x0, y0, x1, y1], [u0, v0, u1, v1]) = (quad[0], quad[1]);
        let c = |x: f32, y: f32, u: f32, w: f32| [x - 0.5, y - 0.5, 0.0, 1.0, u, w];
        let (a, b, cc, d) = (c(x0, y0, u0, v0), c(x1, y0, u1, v0), c(x1, y1, u1, v1), c(x0, y1, u0, v1));
        v[6 * q..6 * q + 6].copy_from_slice(&[a, b, cc, a, cc, d]);
    }
    draw(dev, 4, 2 * quads.len() as u32, v.as_ptr() as *const u8, 24);
    set_fvf(dev, fvf_old);
    set_tex(dev, 0, tex_old);
    release(tex_old); // GetTexture added a reference
    for (k, &(ty, _)) in SS.iter().enumerate().rev() {
        set_ss(dev, 0, ty, ss_old[k]);
    }
    for (k, &(stage, ty, _)) in TSS.iter().enumerate().rev() {
        set_tss(dev, stage, ty, tss_old[k]);
    }
    for (k, &(st, _)) in RS.iter().enumerate().rev() {
        set_rs(dev, st, rs_old[k]);
    }
}

#[cfg(any(test, not(target_arch = "x86")))]
fn draw_shift_bar(_dev: u32, _quads: &[[[f32; 4]; 2]]) {}

/// IDirect3DDevice9::DrawPrimitiveUP, same stdcall signature (the patched sites call it like the method)
#[no_mangle]
pub extern "system" fn cr_dpup(dev: u32, prim: u32, count: u32, data: *const u8, stride: u32) -> i32 {
    buzz::watchdog(); // the 2D helpers draw menus too: the buzzer stops once the HUD no longer asks for it
    echo::watchdog(); // ... and the echo voices once the game's sound frame stopped (menus, loading)
    horn::watchdog(); // ... and a held horn once nothing ticks it
    if unsafe { HUD_ON } {
        unsafe { HUD_DEV = dev };
    }
    let real: DrawUp = unsafe { core::mem::transmute(d3d_method(dev, D3D_DRAW_UP)) };
    let data = hud_copy(dev, data, hud::prim_verts(prim, count), stride).unwrap_or(data);
    real(dev, prim, count, data, stride)
}

/// IDirect3DDevice9::DrawIndexedPrimitiveUP (the game's text: one call per string)
#[no_mangle]
#[allow(clippy::too_many_arguments)] // the Direct3D method's own signature
pub extern "system" fn cr_dipup(dev: u32, prim: u32, min_index: u32, verts: u32, count: u32, index: *const u8,
                                index_fmt: u32, data: *const u8, stride: u32) -> i32 {
    buzz::watchdog();
    echo::watchdog();
    horn::watchdog();
    if unsafe { HUD_ON } {
        unsafe { HUD_DEV = dev };
    }
    let real: DrawIndexedUp = unsafe { core::mem::transmute(d3d_method(dev, D3D_DRAW_INDEXED_UP)) };
    let n = (min_index + verts) as usize;
    let data = hud_copy(dev, data, n, stride).unwrap_or(data);
    real(dev, prim, min_index, verts, count, index, index_fmt, data, stride)
}

// ------------------------------------------------------------------ no_std DLL plumbing

#[cfg(all(not(test), target_arch = "x86"))]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

#[cfg(all(not(test), target_os = "windows", target_arch = "x86"))]
#[no_mangle]
pub extern "system" fn _DllMainCRTStartup(_module: *mut u8, reason: u32, _reserved: *mut u8) -> i32 {
    if reason == 0 {
        // DLL_PROCESS_DETACH: the game quit cleanly (a crash never gets here) - the debug recorder's EXIT line
        recorder::glue::exit();
    }
    1
}

#[cfg(all(not(test), target_os = "windows", target_arch = "x86"))]
#[no_mangle]
pub static _fltused: i32 = 0;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod traffic_tests;
#[cfg(test)]
mod echo_proto;
#[cfg(test)]
mod echo_worker_tests;
#[cfg(test)]
mod echo_scene_tests;

// The C runtime is not linked: the few memory helpers rustc may still emit. Written with volatile
// accesses so the optimiser cannot turn them back into calls to themselves. Same contract as C's:
// the pointers cover `n` bytes (memcpy: not overlapping).
#[cfg(all(not(test), target_arch = "x86"))]
#[no_mangle]
#[allow(clippy::missing_safety_doc)]
pub unsafe extern "C" fn memcpy(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    let (d, s) = (d as *mut u8, s as *const u8);
    for k in 0..n {
        core::ptr::write_volatile(d.add(k), core::ptr::read_volatile(s.add(k)));
    }
    d as *mut c_void
}

#[cfg(all(not(test), target_arch = "x86"))]
#[no_mangle]
#[allow(clippy::missing_safety_doc)]
pub unsafe extern "C" fn memmove(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    let (d, s) = (d as *mut u8, s as *const u8);
    if (d as usize) < (s as usize) {
        for k in 0..n {
            core::ptr::write_volatile(d.add(k), core::ptr::read_volatile(s.add(k)));
        }
    } else {
        for k in (0..n).rev() {
            core::ptr::write_volatile(d.add(k), core::ptr::read_volatile(s.add(k)));
        }
    }
    d as *mut c_void
}

#[cfg(all(not(test), target_arch = "x86"))]
#[no_mangle]
#[allow(clippy::missing_safety_doc)]
pub unsafe extern "C" fn memset(d: *mut c_void, c: i32, n: usize) -> *mut c_void {
    let p = d as *mut u8;
    for k in 0..n {
        core::ptr::write_volatile(p.add(k), c as u8);
    }
    d
}

#[cfg(all(not(test), target_arch = "x86"))]
#[no_mangle]
#[allow(clippy::missing_safety_doc)]
pub unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    let (a, b) = (a as *const u8, b as *const u8);
    for k in 0..n {
        let (x, y) = (core::ptr::read_volatile(a.add(k)), core::ptr::read_volatile(b.add(k)));
        if x != y {
            return x as i32 - y as i32;
        }
    }
    0
}

#[cfg(test)]
mod layout_print {
    /// tools: the 32-bit layout of the slots (a read-only look at the running game's crdrive memory)
    #[test]
    #[ignore]
    fn print_slot_layout() {
        use core::mem::{offset_of, size_of};
        println!("LAYOUT slot {} car {} model {} police {} st {} | state blown {} drowned {} limp {} wear {} gear {} \
                  eng {} dmg_set {} ingest {} | globals slots {}",
                 size_of::<super::Slot>(), offset_of!(super::Slot, car), offset_of!(super::Slot, model),
                 offset_of!(super::Slot, police), offset_of!(super::Slot, st), offset_of!(crate::drive::State, blown),
                 offset_of!(crate::drive::State, drowned), offset_of!(crate::drive::State, limp),
                 offset_of!(crate::drive::State, wear), offset_of!(crate::drive::State, gear),
                 offset_of!(crate::drive::State, eng), offset_of!(crate::drive::State, dmg_set),
                 offset_of!(crate::drive::State, ingest), offset_of!(super::Globals, slots));
    }
}
