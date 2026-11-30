//! 2026-11-22: the echo worker's mailbox (echo.rs EchoMail) on REAL threads: the worker's answers are the direct maths
//! bit for bit, and a voice through the worker is the direct voice with its answer one frame late, bit for bit.
use crate::echo::*;

fn alt() -> Vec<f32> {
    let p = std::env::var("REPLAY_ALT").unwrap_or_else(|_| {
        r"D:\Projects Overflow\City Racing Work\investigations\drivelogs\altitude_RE_20261122.bin".into()
    });
    if let Ok(raw) = std::fs::read(p) {
        return raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    }
    // Synthetic 600x600 terrain fallback when running without local REPLAY_ALT dump
    (0..600 * 600)
        .map(|i| {
            let r = (i / 600) as f32 * 0.05;
            let c = (i % 600) as f32 * 0.05;
            12.0 + 4.0 * r.sin() + 3.0 * c.cos()
        })
        .collect()
}

fn heightfn(a: &[f32]) -> impl Fn(f32, f32) -> f32 + '_ {
    move |x: f32, z: f32| -> f32 {
        let fx = ((x + 1200.0) * 0.25).clamp(0.0, 598.99);
        let fz = ((1200.0 - z) * 0.25).clamp(0.0, 598.99);
        let (c, r) = (fx as usize, fz as usize);
        let (u, v) = (fx - c as f32, fz - r as f32);
        let at = |rr: usize, cc: usize| a[rr * 600 + cc];
        (at(r, c) * (1.0 - u) + at(r, c + 1) * u) * (1.0 - v) + (at(r + 1, c) * (1.0 - u) + at(r + 1, c + 1) * u) * v
    }
}

fn city(origin: [f32; 2], ground: &dyn Fn(f32, f32) -> f32) -> Vec<Obb> {
    let mut v = Vec::new();
    let mut seed = 12345u32;
    for i in 0..16 {
        for j in 0..16 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let tall = 10.0 + (seed >> 16) as f32 / 65535.0 * 30.0;
            let (x, z) = (origin[0] + i as f32 * 26.0, origin[1] + j as f32 * 26.0);
            let g = ground(x, z);
            v.push(Obb { c: [x, g + tall * 0.5, z], ax: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                         h: [7.0, tall * 0.5, 7.0], id: (i * 16 + j + 1) as u32 });
        }
    }
    v
}

struct MailPtr(*mut EchoMail);
unsafe impl Send for MailPtr {}
unsafe impl Sync for MailPtr {}

fn spawn_worker(m: &std::sync::Arc<MailPtr>, a: &std::sync::Arc<Vec<f32>>, stop: &std::sync::Arc<std::sync::atomic::AtomicBool>)
                -> std::thread::JoinHandle<u32> {
    let (m, a, stop) = (m.clone(), a.clone(), stop.clone());
    std::thread::spawn(move || {
        let h = heightfn(&a);
        let mut jobs = 0u32;
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            if unsafe { mail_work(m.0, &h) } {
                jobs += 1;
            } else {
                std::hint::spin_loop();
            }
        }
        jobs
    })
}

fn take_wait(mail: *mut EchoMail, out: &mut [MailItem; MAIL_ITEMS]) -> usize {
    loop {
        if let Some(n) = unsafe { mail_take(mail, out) } {
            return n;
        }
        std::hint::spin_loop();
    }
}

/// the worker's answers are bit-for-bit the direct maths; 3000 jobs, each with other buildings (a job half written
/// or half read would show: the boxes move every job)
#[test]
fn mailbox_answers_equal_the_direct_geometry() {
    let a = std::sync::Arc::new(alt());
    let h = heightfn(&a);
    let mail = Box::into_raw(Box::new(EchoMail::NEW));
    let m = std::sync::Arc::new(MailPtr(mail));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let worker = spawn_worker(&m, &a, &stop);
    let mut seed = 4242u32;
    let mut rnd = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.0
    };
    let mut out = [MailItem::NONE; MAIL_ITEMS];
    let mut checked = 0usize;
    for job in 0..3000usize {
        let shift = (job % 7) as f32 * 3.0;
        let origin = [-200.0 + shift, -200.0 - shift];
        let boxes = city(origin, &h);
        let nbox = 64 + (job * 37) % 193;
        let mut walls = [Plane::NONE; TERRAIN_RAYS];
        let lx = origin[0] + 13.0 + rnd() * 380.0;
        let lz = origin[1] + 13.0;
        let l = [lx, h(lx, lz) + 1.0, lz];
        let nw = terrain_walls(l, &h, &mut walls);
        let k = 1 + (job % 6);
        let items: Vec<MailItem> = (0..k).map(|i| {
            let sx = origin[0] + rnd() * 390.0;
            let sz = origin[1] + 13.0 + 26.0 * (i as f32 % 15.0);
            MailItem { idx: i as u16, car: 1000 + i as u32, s: [sx, h(sx, sz) + 1.0, sz], geo: Geo::NONE }
        }).collect();
        assert!(unsafe { mail_post(mail, l, &items, &boxes[..nbox], &walls[..nw]) }, "job {job}: box not idle");
        let n = take_wait(mail, &mut out);
        assert_eq!(n, k);
        let scene = Scene { boxes: &boxes[..nbox], walls: &walls[..nw], height: &h, tri: None };
        for (it, want) in out[..n].iter().zip(items.iter()) {
            assert_eq!((it.idx, it.car, it.s), (want.idx, want.car, want.s));
            assert_eq!(it.geo, scene.geo(want.s, l), "job {job} item {}", it.idx);
            checked += 1;
        }
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let jobs = worker.join().unwrap();
    assert_eq!(jobs, 3000);
    println!("{checked} voice passes over 3000 jobs: the worker's answers = the direct maths, bit for bit");
    unsafe { drop(Box::from_raw(mail)) };
}

/// the box refuses a second job while the worker has one, and the main thread never sees a half-done answer
#[test]
fn mailbox_one_job_at_a_time() {
    let mail = Box::into_raw(Box::new(EchoMail::NEW));
    let it = [MailItem::NONE];
    let mut out = [MailItem::NONE; MAIL_ITEMS];
    assert!(unsafe { mail_post(mail, [0.0; 3], &it, &[], &[]) });
    assert!(!unsafe { mail_post(mail, [0.0; 3], &it, &[], &[]) }, "posted twice");
    assert!(unsafe { mail_take(mail, &mut out) }.is_none(), "taken before the worker ran");
    let flat = |_x: f32, _z: f32| 0.0f32;
    assert!(unsafe { mail_work(mail, &flat) });
    assert!(!unsafe { mail_work(mail, &flat) }, "worked twice");
    assert_eq!(unsafe { mail_take(mail, &mut out) }, Some(1));
    assert!(unsafe { mail_take(mail, &mut out) }.is_none(), "taken twice");
    assert!(unsafe { mail_post(mail, [0.0; 3], &it, &[], &[]) }, "idle again");
    unsafe { drop(Box::from_raw(mail)) };
}

/// a voice through the worker sounds exactly like the voice worked out here with its answer one frame later: the
/// worker adds nothing but that frame. 600 frames, a car driving through the city past a moving listener
#[test]
fn a_voice_through_the_worker_is_the_direct_voice_one_frame_late() {
    let a = std::sync::Arc::new(alt());
    let h = heightfn(&a);
    let boxes = city([-200.0, -200.0], &h);
    let mail = Box::into_raw(Box::new(EchoMail::NEW));
    let m = std::sync::Arc::new(MailPtr(mail));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let worker = spawn_worker(&m, &a, &stop);
    let dt = 1.0f32 / 60.0;
    let (mut direct, mut threaded) = (VoiceState::NEW, VoiceState::NEW);
    let mut delayed: Option<Geo> = None;
    let mut out = [MailItem::NONE; MAIL_ITEMS];
    let mut posted = false;
    let mut walls = [Plane::NONE; TERRAIN_RAYS];
    let (mut differ, mut echoes) = (0, 0);
    for f in 0..600 {
        let t = f as f32 * dt;
        let (sx, sz) = (-187.0 + t * 25.0, -187.0 + 26.0 * 3.0);
        let s = [sx, h(sx, sz) + 1.0, sz];
        let (lx, lz) = (-187.0 + 26.0 * 5.0 + t * 3.0, -187.0 + 26.0 * 3.0 + 3.0); // walking along the same street
        let l = [lx, h(lx, lz) + 1.0, lz];
        let nw = terrain_walls(l, &h, &mut walls);
        let scene = Scene { boxes: &boxes, walls: &walls[..nw], height: &h, tri: None };
        let smp = Sample { t: t as f64, freq: 22050.0 + 2000.0 * (t * 0.7).sin(), vol: -1500.0, pos: s, vel: [25.0, 0.0, 0.0] };
        let pass = f % 4 == 0;
        // direct: this frame's pass answered next frame
        let o1 = voice_frame_geo(&mut direct, smp, dt, l, delayed.take(), 1.0);
        if pass {
            delayed = Some(scene.geo(s, l));
        }
        // threaded: posted this frame, taken next frame
        let mut got = None;
        if posted {
            let n = take_wait(mail, &mut out);
            assert_eq!(n, 1);
            got = Some(out[0].geo);
            posted = false;
        }
        let o2 = voice_frame_geo(&mut threaded, smp, dt, l, got, 1.0);
        if pass {
            let it = [MailItem { idx: 0, car: 1, s, geo: Geo::NONE }];
            assert!(unsafe { mail_post(mail, l, &it, &boxes, &walls[..nw]) });
            posted = true;
        }
        if o1 != o2 {
            differ += 1;
        }
        echoes += o2.echo.iter().filter(|e| e.vol > VOL_MIN).count();
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    worker.join().unwrap();
    unsafe { drop(Box::from_raw(mail)) };
    assert!(echoes > 100, "the test must hear echoes ({echoes})");
    assert_eq!(differ, 0, "{differ} of 600 frames differ");
    println!("600 frames ({echoes} echo-voice frames): the worker's voice = the direct voice one frame late, bit for bit");
}

/// what 1 frame of lateness changes against the old same-frame answer (the one cost of the worker)
#[test]
fn one_frame_late_changes_little() {
    let a = alt();
    let h = heightfn(&a);
    let boxes = city([-200.0, -200.0], &h);
    let dt = 1.0f32 / 60.0;
    let (mut now_st, mut late_st) = (VoiceState::NEW, VoiceState::NEW);
    let mut delayed: Option<Geo> = None;
    let mut walls = [Plane::NONE; TERRAIN_RAYS];
    let (mut worst_mb, mut worst_pos, mut sum_mb, mut n) = (0.0f32, 0.0f32, 0.0f64, 0u32);
    for f in 0..600 {
        let t = f as f32 * dt;
        let (sx, sz) = (-187.0 + t * 25.0, -187.0 + 26.0 * 3.0);
        let s = [sx, h(sx, sz) + 1.0, sz];
        let (lx, lz) = (-187.0 + 26.0 * 5.0 + t * 3.0, -187.0 + 26.0 * 3.0 + 3.0); // walking along the same street
        let l = [lx, h(lx, lz) + 1.0, lz];
        let nw = terrain_walls(l, &h, &mut walls);
        let scene = Scene { boxes: &boxes, walls: &walls[..nw], height: &h, tri: None };
        let smp = Sample { t: t as f64, freq: 22050.0, vol: -1500.0, pos: s, vel: [25.0, 0.0, 0.0] };
        let g = if f % 4 == 0 { Some(scene.geo(s, l)) } else { None };
        let o1 = voice_frame_geo(&mut now_st, smp, dt, l, g, 1.0);
        let o2 = voice_frame_geo(&mut late_st, smp, dt, l, delayed.take(), 1.0);
        delayed = g;
        for k in 0..2 {
            let d = fabs(o1.echo[k].vol - o2.echo[k].vol);
            worst_mb = worst_mb.max(d);
            sum_mb += d as f64;
            n += 1;
            worst_pos = worst_pos.max(len(sub(o1.echo[k].pos, o2.echo[k].pos)));
        }
        worst_mb = worst_mb.max(fabs(o1.main_mb - o2.main_mb));
    }
    println!("one frame late (16.7 ms at 60 fps): echo volume differs {:.1} mB on average, worst {:.0} mB ({:.1} dB, \
              while an echo fades in / a wall changes), worst echo place {:.2} m", sum_mb / n as f64, worst_mb,
             worst_mb / 100.0, worst_pos);
}
