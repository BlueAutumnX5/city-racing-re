import re
p = r"D:\Projects Overflow\City Racing Work\rust\crworld\src\junction.rs"
t = open(p, encoding="utf-8", newline="").read()
i = t.index("    fn at_a_slant_both_roads_lines_still_stop_past_the_other_roads_edge() {")
j = t.index("    #[test]\n    fn a_road_meeting_nothing_comes_out")
new = '''    fn at_a_slant_both_roads_lines_still_stop_past_the_other_roads_edge() {
        for deg in [90.0f32, 60.0, 40.0] {
            let mut m = world(&[(10.0, -60.0), (110.0, -10.0)]);
            put(&mut m, &[(0.0, -60.0), (120.0, -60.0)], Style::Asphalt, 17.0);
            let t = deg.to_radians();
            let away = (t.cos(), t.sin());
            let q = (P.0 + 45.0 * away.0, P.1 + 45.0 * away.1);
            let (plan, laid) = draw(&mut m, &[q, P], Style::Asphalt, 14.0);
            assert!(matches!(plan.end, Meet::Tee { .. }) && laid.tees == 1, "{deg}");
            let (hw_o, hw_n) = (8.5, 7.0);
            let mut seen = 0;
            for p in m.iter().filter(|(k, _)| k.1 == PAINT).map(|(_, p)| p) {
                for v in &p.v {
                    let r = (v.p[0] - P.0, v.p[2] - P.1);
                    // no line inside both roads (crossing stripes), counting a metre past each road's edge
                    let in_old = (v.p[2] + 60.0).abs() < hw_o + 1.0;
                    let in_new = dot(r, away) > -hw_o && dot(r, perp(away)).abs() < hw_n + 1.0;
                    assert!(!(in_old && in_new), "{deg} deg: paint at ({:.2}, {:.2}) lies on both roads", v.p[0], v.p[2]);
                    // and nothing nearer the centre than the square-on cut
                    assert!(r.0.hypot(r.1) >= hw_n + WHITE_BACK_M - 0.05, "{deg} deg: paint {:.2} m from the centre", r.0.hypot(r.1));
                    seen += 1;
                }
            }
            assert!(seen > 100);
        }
    }

'''
t = t[:i] + new + t[j:]
open(p, "w", encoding="utf-8", newline="").write(t)
