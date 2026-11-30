# paint cut-back at slanted junctions: Tee carries both roads' directions, one radius rule (junction::paint_back)
SRC = r"D:\Projects Overflow\City Racing Work\rust\crworld\src"

def edit(name, pairs):
    p = SRC + "\\" + name
    t = open(p, encoding="utf-8", newline="").read()
    crlf = "\r\n" in t
    t = t.replace("\r\n", "\n")
    for a, b in pairs:
        n = t.count(a)
        if n != 1:
            raise SystemExit(f"{name}: {n} matches for {a[:70]!r}")
        t = t.replace(a, b)
    if crlf:
        t = t.replace("\n", "\r\n")
    open(p, "w", encoding="utf-8", newline="").write(t)
    print(name, "ok")

edit("roadmesh.rs", [
("""    /// the junction centre: this stroke's paint is cut back from there
    pub clip_at: (f32, f32),
    pub r_white: f32,
    pub r_yellow: f32,
}""",
"""    /// the junction centre: this stroke's paint is cut back from there (crate::junction::paint_back)
    pub clip_at: (f32, f32),
    /// the half width of the road met, and which way it runs there (None: not known)
    pub hw_cross: f32,
    pub cross: Option<(f32, f32)>,
    /// which way this stroke runs at the junction
    pub along: Option<(f32, f32)>,
}"""),
("""            o.3.clip_disc(t.clip_at.0, t.clip_at.1, t.r_white, t.r_yellow);""",
"""            o.3.clip_with(t.clip_at.0, t.clip_at.1, &|tri| crate::junction::paint_back(t.clip_at, t.along, t.cross, t.hw_cross, tri));"""),
])

edit("junction.rs", [
# Meet::Tee carries the other road's direction
("""    /// on another road of this half width
    Tee { hw: f32 },""",
"""    /// on another road of this half width, running this way there
    Tee { hw: f32, dir: Option<(f32, f32)> },"""),
("""        return Meet::Tee { hw: field.half_width(p.0, p.1, yref) };""",
"""        return Meet::Tee { hw: field.half_width(p.0, p.1, yref), dir: field.direction(p.0, p.1, yref) };"""),
# Cut carries both directions
("""    /// the crossed road's half width
    pub hw: f32,
    /// metres along the line
    pub along: f32,
}""",
"""    /// the crossed road's half width
    pub hw: f32,
    /// metres along the line
    pub along: f32,
    /// which way the crossed road runs, and the line
    pub dir: Option<(f32, f32)>,
    pub line_dir: (f32, f32),
}"""),
("""                        out.push(Cut { at, hw, along });""",
"""                        out.push(Cut { at, hw, along, dir: Some(perp((cc.grad.0 / gl, cc.grad.1 / gl))), line_dir: d });"""),
# lay: the tee closure and the centres
("""    let tee = |at: (f32, f32), hw: f32| Tee { reach: 0.0, clip_at: at, r_white: hw + WHITE_BACK_M, r_yellow: hw + YELLOW_BACK_M };""",
"""    let tee = |at: (f32, f32), hw: f32, cross: Option<(f32, f32)>, along: (f32, f32)| Tee { reach: 0.0, clip_at: at, hw_cross: hw, cross, along: Some(along) };"""),
("""    let mut centres: Vec<(f32, f32)> = Vec::new();""",
"""    // (junction centre, which way the road met runs there, which way the new road runs)
    let mut centres: Vec<((f32, f32), Option<(f32, f32)>, (f32, f32))> = Vec::new();"""),
("""            corner(meshes, e, hw_new, &mut lead, p0, (-leave0.0, -leave0.1));
            start_end = End::Tee(tee(p0, e.hw));
            centres.push(p0);""",
"""            corner(meshes, e, hw_new, &mut lead, p0, (-leave0.0, -leave0.1));
            start_end = End::Tee(tee(p0, e.hw, Some(e.dir), leave0));
            centres.push((p0, Some(e.dir), leave0));"""),
("""        Meet::Tee { hw } => {
            start_end = End::Tee(tee(p0, *hw));
            centres.push(p0);""",
"""        Meet::Tee { hw, dir } => {
            start_end = End::Tee(tee(p0, *hw, *dir, leave0));
            centres.push((p0, *dir, leave0));"""),
("""            corner(meshes, e, hw_new, &mut tail, p1, into1);
            end_end = End::Tee(tee(p1, e.hw));
            centres.push(p1);""",
"""            corner(meshes, e, hw_new, &mut tail, p1, into1);
            end_end = End::Tee(tee(p1, e.hw, Some(e.dir), into1));
            centres.push((p1, Some(e.dir), into1));"""),
("""        Meet::Tee { hw } => {
            end_end = End::Tee(tee(p1, *hw));
            centres.push(p1);""",
"""        Meet::Tee { hw, dir } => {
            end_end = End::Tee(tee(p1, *hw, *dir, into1));
            centres.push((p1, *dir, into1));"""),
("""    for c in &plan.cuts {
        centres.push(c.at);
    }""",
"""    for c in &plan.cuts {
        centres.push((c.at, c.dir, c.line_dir));
    }"""),
("""    for &c in &centres {
        cut_paint(meshes, c, &|t| hw_new + if roadmesh::white_paint(t) { WHITE_BACK_M } else { YELLOW_BACK_M }, &mut cut);
    }""",
"""    for &(c, dir_o, along) in &centres {
        cut_paint(meshes, c, &|t| paint_back(c, dir_o, Some(along), hw_new, t), &mut cut);
    }"""),
("""        ends.start = if first { start_end.clone() } else { End::Tee(tee(piece[0], plan.cuts[k - 1].hw)) };
        ends.end = if last { end_end.clone() } else { End::Tee(tee(*piece.last().unwrap(), plan.cuts[k].hw)) };""",
"""        ends.start = if first { start_end.clone() } else { End::Tee(tee(piece[0], plan.cuts[k - 1].hw, plan.cuts[k - 1].dir, plan.cuts[k - 1].line_dir)) };
        ends.end = if last { end_end.clone() } else { End::Tee(tee(*piece.last().unwrap(), plan.cuts[k].hw, plan.cuts[k].dir, plan.cuts[k].line_dir)) };"""),
# Fix junctions: the same rule
("""    let radius = |t: &[Vtx; 3]| {
        let back = if roadmesh::white_paint(t) { WHITE_BACK_M } else { YELLOW_BACK_M };
        let e = [(0, 1), (1, 2), (2, 0)].iter().map(|&(a, b)| (t[b].p[0] - t[a].p[0], t[b].p[2] - t[a].p[2])).max_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1))).unwrap();
        let d = unit(e.0, e.1);
        match d_o {
            Some(o) if dot(d, d_e).abs() >= dot(d, o).abs() => hw_o + back,
            Some(_) => hw_e + back,
            None => hw_e.max(hw_o) + back,
        }
    };""",
"""    let radius = |t: &[Vtx; 3]| {
        let e = [(0, 1), (1, 2), (2, 0)].iter().map(|&(a, b)| (t[b].p[0] - t[a].p[0], t[b].p[2] - t[a].p[2])).max_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1))).unwrap();
        let d = unit(e.0, e.1);
        match d_o {
            // paint running with the placed end's road stops past the other road, and the other way round
            Some(o) if dot(d, d_e).abs() >= dot(d, o).abs() => paint_back(at, Some(d_e), Some(o), hw_o, t),
            Some(o) => paint_back(at, Some(o), Some(d_e), hw_e, t),
            None => paint_back(at, None, None, hw_e.max(hw_o), t),
        }
    };"""),
# the rule itself, after cut_paint
("""fn split_style(style: Style, f0: f32, f1: f32, first: bool, last: bool) -> Style {""",
"""/// How far from a junction centre a triangle of lane paint must stop: past the edge of the road it meets (half width `hw_cross`)
/// by WHITE_BACK_M for a white line, YELLOW_BACK_M for the yellow one, as on the shipped map. `own` is the way the paint's road
/// runs, `cross` the way the road it meets runs (either sense). Square on (or either one not known) that is hw_cross + 4 / + 7 from
/// the centre; at a slant a line beside the crown crosses the other road's edge further out, so it stops at
/// (hw_cross + back + s cos) / sin from the centre, s its distance from its own crown (both sides alike, the slant at most 30 deg
/// counted, so a radius is never more than about twice the square one).
pub fn paint_back(c: (f32, f32), own: Option<(f32, f32)>, cross: Option<(f32, f32)>, hw_cross: f32, t: &[Vtx; 3]) -> f32 {
    let back = if roadmesh::white_paint(t) { WHITE_BACK_M } else { YELLOW_BACK_M };
    let square = hw_cross + back;
    let (Some(o), Some(x)) = (own, cross) else { return square };
    let (o, x) = (unit(o.0, o.1), unit(x.0, x.1));
    let sin = dot(o, perp(x)).abs().max(0.5);
    let cos = dot(o, x).abs().min(0.866_025_4);
    let g = ((t[0].p[0] + t[1].p[0] + t[2].p[0]) / 3.0, (t[0].p[2] + t[1].p[2] + t[2].p[2]) / 3.0);
    let s = dot((g.0 - c.0, g.1 - c.1), perp(o)).abs().min(hw_cross.max(roadmesh::WIDTH_MAX * 0.5));
    ((hw_cross + back + s * cos) / sin).max(square)
}

fn split_style(style: Style, f0: f32, f1: f32, first: bool, last: bool) -> Style {"""),
])
