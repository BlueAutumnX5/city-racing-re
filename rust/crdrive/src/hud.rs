//! HUD widescreen fix (player 2026-11-01: "the in-game GUI is still stretched").
//! The game lays its 2D interface out on a virtual 800x600 canvas and scales x by width/800 but y by
//! height/600 (renderer 0x0255d7f0: +0x42004 / +0x42014), so on a 16:9 screen every HUD piece is 33 % too
//! wide and the round speedometer is an oval. While the driving HUD draws (racemod `hudfix` wraps the call
//! to 0x00467eb0), each pre-transformed batch (one quad, one needle, one text string) is narrowed to the
//! height scale and pinned to the edge it was designed against: virtual x < 800/3 -> the left edge, > 1600/3
//! -> the right edge, else the centre. Every piece of one HUD group (dial, needles, digits, gear box) lands
//! in the same zone, so they share one map and stay lined up. Full-width pieces are left alone.

/// virtual canvas width the game designs for
pub const VIRTUAL_W: f32 = 800.0;

/// where a batch is pinned: x' = a + (x - a) * k
pub fn anchor(centre_virtual: f32, w: f32) -> f32 {
    if centre_virtual < VIRTUAL_W / 3.0 {
        0.0
    } else if centre_virtual > 2.0 * VIRTUAL_W / 3.0 {
        w
    } else {
        w * 0.5
    }
}

/// Narrow the x of `n` vertices (`stride` bytes each, x = the first float) in place. sx / sy = the game's
/// x / y scales, w = screen width in pixels. Nothing happens on a 4:3 (or taller) screen or for a batch
/// that spans (almost) the whole width.
pub fn unstretch(v: &mut [u8], n: usize, stride: usize, sx: f32, sy: f32, w: f32) {
    if sx <= 0.0 || sy <= 0.0 || w <= 0.0 || n == 0 || stride < 4 || n * stride > v.len() {
        return;
    }
    let k = sy / sx;
    if k >= 0.999 {
        return;
    }
    let x = |v: &[u8], i: usize| f32::from_le_bytes([v[i * stride], v[i * stride + 1], v[i * stride + 2],
                                                     v[i * stride + 3]]);
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for i in 0..n {
        let xi = x(v, i);
        lo = lo.min(xi);
        hi = hi.max(xi);
    }
    if hi - lo >= 0.9 * w {
        return;
    }
    let a = anchor((lo + hi) * 0.5 / sx, w);
    for i in 0..n {
        let nx = a + (x(v, i) - a) * k;
        v[i * stride..i * stride + 4].copy_from_slice(&nx.to_le_bytes());
    }
}

/// vertices used by a DrawPrimitiveUP call
pub fn prim_verts(prim: u32, count: u32) -> usize {
    let c = count as usize;
    match prim {
        1 => c,     // point list
        2 => 2 * c, // line list
        3 => c + 1, // line strip
        4 => 3 * c, // triangle list
        5 | 6 => c + 2, // strip / fan
        _ => 0,
    }
}

// ---- rpm dial (racemod `rpmdial`, player 2026-11-01): one speedometer face per car (dial_faces.py paints
// Main_0X.dds: olive arc, red zone redline..dial max, numbers x1000 rpm), swapped in by cr_hud_begin, and the
// small needle (the tachometer) turned to rpm / dial max over the arc's 270 degrees.

/// (redline, dial max) rpm per model 1..=8 (index 0 = an unknown car); the same numbers as dial_faces.py and
/// engine_curves.py (player 2026-11-01: Alpha 10000/11000, dial max Rover 6500, Cosmo 8500, Thunder 5500,
/// Uber 9500)
pub const DIAL: [(f32, f32); 9] = [(6000.0, 7000.0), (5000.0, 6000.0), (7000.0, 8000.0), (5500.0, 6500.0),
                                   (7500.0, 8500.0), (4800.0, 5500.0), (8000.0, 9000.0), (10000.0, 11000.0),
                                   (8500.0, 9500.0)];
/// the arc's sweep (radians): 270 degrees from bottom-left over the top
pub const ARC: f32 = 4.712_389;

/// small-needle angle for revs r (1.0 = redline) on model `model`'s face: 0 rpm at the arc's start, the dial
/// max at its end (an over-rev stops there)
pub fn dial_angle(model: usize, r: f32) -> f32 {
    let (red, dial) = DIAL[if model < DIAL.len() { model } else { 0 }];
    (r * red / dial).clamp(0.0, 1.0) * ARC
}

/// the face's file, NUL-terminated: Data/Interface/HUD/SpeedBar/Main_0X.dds
pub fn face_name(model: usize, out: &mut [u8; 48]) {
    let s = b"Data/Interface/HUD/SpeedBar/Main_00.dds";
    out[..s.len()].copy_from_slice(s);
    out[33] = b'0' + (model / 10 % 10) as u8;
    out[34] = b'0' + (model % 10) as u8;
    out[s.len()] = 0;
}

// ---- shift-light bar (racemod `shiftbar`, Milestone 3 #13, player 2026-11-06: "the shift lights visible at the top
// middle of the screen, just like the racing arrow", "in the HUD's aesthetics"): a bar painted in the speedometer's
// style (shiftbar_paint.py: 512 x 256 texture embedded in the DLL, rows of 64: 0 frame + dark LEDs, 1 lit, 2 flash),
// drawn by cr_hud_end after the driving HUD. LEDs light with the SHOWN revs (the tachometer's) towards the shift point;
// when ShiftLight says so (the same moment the needle blinks red) a manual / F1 box flashes them all, an automatic just
// stays full.

pub const LEDS: usize = 10;
/// the first LED lights at this share of the top's revs, the last one at the top
pub const LED_FROM: f32 = 0.60;
/// where the LEDs are full: manual / F1 near the limiter (their best shift is the limiter in every gear), automatics
/// as before (they shift themselves)
pub const LED_TOP_MANUAL: f32 = 0.97;
pub const LED_TOP_AUTO: f32 = 0.88;

// ---- when the shift light flashes (player 2026-11-07: "the red blinking one is happen too early"; options modal:
// "Smart, per gear. But can you make the first gear at 90 percent?"). The real drive code pulls harder in the lower
// gear right up to the limiter in every gear (tests print_shift_points: crossings 0.99-0.995), so the light only has
// to warn in time: it flashes when, at the needle's present climb, the limiter is SHIFT_LEAD away. That is ~0.88 in
// 1st but ~0.98 in 5th (print_shift_warning: the old fixed 0.88 flashed ~5 s early in 5th). 1st gear (and reverse)
// flashes at FIRST_AT; every other gear between FLASH_MIN and FLASH_MAX.

/// seconds of warning before the limiter: a reaction plus the key press
pub const SHIFT_LEAD: f32 = 0.25;
/// 1st gear and reverse: fixed (player's choice)
pub const FIRST_AT: f32 = 0.90;
/// other gears: never earlier than this ...
pub const FLASH_MIN: f32 = 0.90;
/// ... and always from here, however slowly the revs climb
pub const FLASH_MAX: f32 = 0.98;
/// once flashing, it keeps flashing until the revs fall this far under where it started (the limiter's bounce)
pub const FLASH_HOLD: f32 = 0.04;
/// the rev climb is smoothed over about this long (s): short, a fresh gear's climb builds fast (an F1 shift is 0.1 s)
pub const RATE_TAU: f32 = 0.05;

#[derive(Clone, Copy, Debug)]
pub struct ShiftLight {
    pub on: bool,
    /// revs where it started flashing
    pub at: f32,
    /// smoothed climb, revs / s
    pub rate: f32,
    prev: f32,
    gear: i32,
}

impl ShiftLight {
    pub const NEW: ShiftLight = ShiftLight { on: false, at: 0.0, rate: 0.0, prev: -1.0, gear: 0 };

    /// one frame: the needle's revs (1.0 = redline), the gear (-1 R, 0 N, 1..), the frame time; true = flash
    pub fn update(&mut self, tach: f32, gear: i32, dt: f32) -> bool {
        if dt > 0.0 && self.prev >= 0.0 && gear == self.gear {
            // falling revs (the shift's own drop, a lift) are no climb: they would hold the estimate back just as a
            // fresh gear starts pulling
            let inst = ((tach - self.prev) / dt).max(0.0);
            self.rate += (inst - self.rate) * (dt / RATE_TAU).min(1.0);
        } else if gear != self.gear {
            self.rate = 0.0; // a new gear: its own climb, the drop of the shift is not one
            self.on = false;
        }
        self.prev = tach;
        self.gear = gear;
        if self.on {
            if tach < self.at - FLASH_HOLD {
                self.on = false;
            }
            return self.on;
        }
        let go = if gear == 1 || gear == -1 {
            tach >= FIRST_AT
        } else {
            tach >= FLASH_MAX || (tach >= FLASH_MIN && self.rate > 0.0 && (1.0 - tach) <= SHIFT_LEAD * self.rate)
        };
        if go {
            self.on = true;
            self.at = tach;
        }
        self.on
    }
}
/// the texture (shiftbar_paint.py): LED centres at LED_X0 + i x LED_STEP texels
pub const TEX_W: f32 = 512.0;
pub const TEX_H: f32 = 256.0;
pub const TEX_ROW: f32 = 64.0;
pub const LED_X0: f32 = 58.0;
pub const LED_STEP: f32 = 44.0;

/// which row of the texture each LED shows: 0 dark (the frame's own), 1 lit, 2 flash. `top` = full;
/// `flashing` (ShiftLight, manual / F1 only) = all flash, on in the blink's `phase_on` half
pub fn led_rows(tach: f32, top: f32, flashing: bool, phase_on: bool) -> [u8; LEDS] {
    let mut out = [0u8; LEDS];
    if flashing {
        return if phase_on { [2; LEDS] } else { out };
    }
    let from = LED_FROM * top;
    for (i, r) in out.iter_mut().enumerate() {
        if tach >= from + (top - from) * i as f32 / (LEDS - 1) as f32 {
            *r = 1;
        }
    }
    out
}

/// a screen coordinate on a whole pixel (no_std has no f32::round; screen coordinates are >= 0)
fn px(v: f32) -> f32 {
    (v + 0.5) as i32 as f32
}

/// the bar on a w x h screen: (x0, y0, x1, y1) pixels, centred at the top, sized by the HEIGHT (the same look on
/// 4:3 and 16:9), the texture's 8:1 row kept
pub fn bar_rect(w: f32, h: f32) -> [f32; 4] {
    let (bw, bh) = (0.34 * h, 0.0425 * h);
    let (x0, y0) = (px(0.5 * (w - bw)), px(0.012 * h));
    [x0, y0, x0 + px(bw), y0 + px(bh)]
}

/// quads to draw: the frame, then each LED that is not dark: (screen rect, texture rect 0..1); returns the count
pub fn bar_quads(bar: [f32; 4], rows: &[u8; LEDS], out: &mut [[[f32; 4]; 2]; LEDS + 1]) -> usize {
    let (bw, bh) = (bar[2] - bar[0], bar[3] - bar[1]);
    let v = |row: u8| [(row as f32 * TEX_ROW + 0.5) / TEX_H, ((row as f32 + 1.0) * TEX_ROW - 0.5) / TEX_H];
    let v0 = v(0);
    out[0] = [bar, [0.0, v0[0], 1.0, v0[1]]];
    let mut n = 1;
    for (i, &r) in rows.iter().enumerate() {
        if r != 0 {
            let cx = LED_X0 + i as f32 * LED_STEP;
            let (t0, t1) = (cx - 0.5 * LED_STEP, cx + 0.5 * LED_STEP);
            let vr = v(r);
            out[n] = [[bar[0] + bw * t0 / TEX_W, bar[1], bar[0] + bw * t1 / TEX_W, bar[1] + bh],
                      [t0 / TEX_W, vr[0], t1 / TEX_W, vr[1]]];
            n += 1;
        }
    }
    n
}
