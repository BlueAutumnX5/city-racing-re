r"""patch_cut_chain.py (2026-11-20): cut_road works on the road's CHAIN of pieces (the editor stores a road as one small strip per
4 m row pair; consecutive ones meet at the same points with the same v), not one strip."""
p = r"D:\Projects Overflow\City Racing Work\rust\crworld\src\junction.rs"
s = open(p, encoding="utf-8").read()
start = s.index("/// the road's v (and its way, height) at a point on one strip\nfn on_strip(")
end_marker = "        return Err(\"nothing of the road lay between the cuts\".into());\n    }\n    Ok(done)\n}\n"
end = s.index(end_marker, start) + len(end_marker)
new = r'''/// one piece of a road: its mesh, its strip, and the v it runs from and to
#[derive(Clone, Copy, Debug, PartialEq)]
struct Piece {
    key: Key,
    comp: u32,
    lo: f32,
    hi: f32,
}

/// the road a strip belongs to: the strip, then the strips that go on from its ends (the editor keeps one small strip per row
/// pair of a road, and each next one starts at the same points with the same v where the last one stops; across a map part's
/// border too), up and down v, as far as `reach` in v. A strip that only touches at a point with another v, or meets with its
/// v running the other way (two roads from one spot), is another road.
fn road_chain(meshes: &BTreeMap<Key, Mesh>, key: Key, comp: u32, reach: f32) -> Vec<Piece> {
    let mut topos: BTreeMap<Key, Topo> = BTreeMap::new();
    let mut piece_of = |meshes: &BTreeMap<Key, Mesh>, topos: &mut BTreeMap<Key, Topo>, key: Key, comp: u32| -> Option<Piece> {
        let m = meshes.get(&key)?;
        let tp = topos.entry(key).or_insert_with(|| topo(m));
        let (lo, hi) = (0..m.t.len()).filter(|&k| tp.comp[k] == comp).flat_map(|k| m.t[k]).map(|i| m.v[i as usize].uv0[1]).fold((f32::MAX, f32::MIN), |r, v| (r.0.min(v), r.1.max(v)));
        (lo <= hi).then_some(Piece { key, comp, lo, hi })
    };
    let Some(first) = piece_of(meshes, &mut topos, key, comp) else { return Vec::new() };
    let mut out = vec![first];
    for up in [true, false] {
        let mut cur = first;
        for _ in 0..4096 {
            if (if up { cur.hi - first.hi } else { first.lo - cur.lo }) > reach {
                break;
            }
            let joint = if up { cur.hi } else { cur.lo };
            let m = &meshes[&cur.key];
            let tp = topos.entry(cur.key).or_insert_with(|| topo(m)).clone();
            let row: Vec<[f32; 3]> = (0..m.v.len()).filter(|&i| tp.vtri[i] != u32::MAX && tp.comp[tp.vtri[i] as usize] == cur.comp && (m.v[i].uv0[1] - joint).abs() < 1e-4).map(|i| m.v[i].p).collect();
            let Some(&r0) = row.first() else { break };
            let mut next: Option<Piece> = None;
            'find: for part in parts_in((r0[0] - 1.0, r0[2] - 1.0, r0[0] + 1.0, r0[2] + 1.0)) {
                let k2 = (part, ROADS);
                let Some(m2) = meshes.get(&k2) else { continue };
                let tp2 = topos.entry(k2).or_insert_with(|| topo(m2)).clone();
                for (i, w) in m2.v.iter().enumerate() {
                    let t = tp2.vtri[i];
                    if t == u32::MAX || (w.uv0[1] - joint).abs() > 1e-4 {
                        continue;
                    }
                    let c2 = tp2.comp[t as usize];
                    if out.iter().any(|q| q.key == k2 && q.comp == c2) || !row.iter().any(|p| (p[0] - w.p[0]).abs() < 0.02 && (p[2] - w.p[2]).abs() < 0.02 && (p[1] - w.p[1]).abs() < 0.5) {
                        continue;
                    }
                    let Some(q) = piece_of(meshes, &mut topos, k2, c2) else { continue };
                    // it goes on the same way: starts where this one stops
                    if (if up { (q.lo - joint).abs() } else { (q.hi - joint).abs() }) < 1e-3 {
                        next = Some(q);
                        break 'find;
                    }
                }
            }
            let Some(q) = next else { break };
            out.push(q);
            cur = q;
        }
    }
    out
}

/// the road's v, its way and height at a point on any piece of the chain
fn on_chain(meshes: &BTreeMap<Key, Mesh>, chain: &[Piece], topos: &BTreeMap<Key, Topo>, x: f32, z: f32) -> Option<(f32, (f32, f32), f32)> {
    for q in chain {
        let m = &meshes[&q.key];
        let tp = &topos[&q.key];
        if let Some(r) = (0..m.t.len()).filter(|&k| tp.comp[k] == q.comp).find_map(|k| v_on(&tri3(m, k), x, z).map(|(v, d, y, _)| (v, d, y))) {
            return Some(r);
        }
    }
    None
}

/// Cut road: the piece of the road under `a` between the clicks `a` and `b` (x, y, z) goes. The road is the chain of strips it is
/// stored as (road_chain). Both cuts run across it along its v (straight across, whatever the curve); a cut inside a junction
/// (another road under it) moves along the road to where the other road ends, so the road met there keeps every byte; `b` off
/// this road: the piece goes on to the road's end. Its lane paint goes the same way (hard), the road's cut ends fade over
/// CUT_FADE_M. Nothing else changes.
pub fn cut_road(meshes: &mut BTreeMap<Key, Mesh>, a: (f32, f32, f32), b: (f32, f32, f32)) -> Result<CutDone, String> {
    let ha = road_at(meshes, a.0, a.1, a.2).ok_or("no road under the first cut")?;
    let reach = (dist((a.0, a.2), (b.0, b.2)) + 2.0 * CUT_SNAP_MAX_M) * roadmesh::V_PER_M * 4.0 + 1.0;
    let chain = road_chain(meshes, ha.key, ha.comp, reach);
    let topos: BTreeMap<Key, Topo> = chain.iter().map(|q| q.key).collect::<BTreeSet<_>>().into_iter().map(|k| (k, topo(&meshes[&k]))).collect();
    let hb = on_chain(meshes, &chain, &topos, b.0, b.2);
    let s = match hb {
        Some((vb, _, _)) => (vb - ha.v).signum(),
        None => dot((b.0 - a.0, b.2 - a.2), ha.dir).signum(),
    };
    if s == 0.0 {
        return Err("click the second cut further along the road".into());
    }
    let mut done = CutDone::default();
    // the other roads (everything but this road's chain), to see a junction
    let area = (a.0.min(b.0) - 80.0, a.2.min(b.2) - 80.0, a.0.max(b.0) + 80.0, a.2.max(b.2) + 80.0);
    let mine = |key: Key, k: usize| chain.iter().any(|q| q.key == key && topos[&key].comp[k] == q.comp);
    let others = Field::new(meshes, area, &|key, k| mine(key, k));
    // a cut inside a junction walks along the road (towards the other cut) to where the other roads end
    let snap = |p: (f32, f32), v: f32, y: f32, way: f32, done: &mut CutDone| -> (f32, (f32, f32)) {
        if others.alpha(p.0, p.1, y) < 0.5 {
            return (v, p);
        }
        let mut q = p;
        let mut run = 0.0;
        while run < CUT_SNAP_MAX_M {
            let Some((vq, dq, yq)) = on_chain(meshes, &chain, &topos, q.0, q.1) else { break };
            if others.alpha(q.0, q.1, yq) < 0.05 {
                done.snapped += 1;
                return (vq, q);
            }
            q = (q.0 + dq.0 * way * CUT_STEP_M, q.1 + dq.1 * way * CUT_STEP_M);
            run += CUT_STEP_M;
        }
        (v, p)
    };
    let (va, pa) = snap((a.0, a.2), ha.v, ha.y, s, &mut done);
    done.at.push(pa);
    let (lo, hi) = match hb {
        Some((vb, _, yb)) => {
            let (vb, pb) = snap((b.0, b.2), vb, yb, -s, &mut done);
            done.at.push(pb);
            if (vb - va) * s <= 0.0 {
                return Err("the piece between the cuts lies inside a junction: nothing to take".into());
            }
            (va.min(vb), va.max(vb))
        }
        None if s > 0.0 => (va, f32::INFINITY),
        None => (f32::NEG_INFINITY, va),
    };
    // each mesh once: its lane paint first (it reads the road's v under it), then the road's pieces in it
    let fade = CUT_FADE_M * roadmesh::V_PER_M;
    let keys: BTreeSet<Key> = chain.iter().filter(|q| q.hi > lo - fade && q.lo < hi + fade).map(|q| q.key).collect();
    for key in keys {
        let m = meshes[&key].clone();
        let tp = &topos[&key];
        let comps: BTreeSet<u32> = chain.iter().filter(|q| q.key == key && q.hi > lo - fade && q.lo < hi + fade).map(|q| q.comp).collect();
        if let Some(p) = meshes.get_mut(&(key.0, PAINT)) {
            let f: Vec<f32> = p.v.iter().map(|w| on_chain(&BTreeMap::from([(key, m.clone())]), &chain.iter().filter(|q| q.key == key).copied().collect::<Vec<_>>(), topos, w.p[0], w.p[2]).map_or(f32::NAN, |r| r.0)).collect();
            done.paint += p.cut_band(&|_| true, &f, lo, hi, 0.0);
        }
        let f: Vec<f32> = m.v.iter().map(|w| w.uv0[1]).collect();
        let road = meshes.get_mut(&key).unwrap();
        let n = road.cut_band(&|k| comps.contains(&tp.comp[k]), &f, lo, hi, fade);
        if n > 0 {
            done.strips += comps.len();
            done.tris += n;
        }
    }
    if done.tris == 0 {
        return Err("nothing of the road lay between the cuts".into());
    }
    Ok(done)
}
'''
s = s[:start] + new + s[end:]
open(p, "w", encoding="utf-8").write(s)
print("ok")
