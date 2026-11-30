p = r"D:\Projects Overflow\City Racing Work\rust\crworld\src\junction.rs"
t = open(p, encoding="utf-8", newline="").read()
a = """                        if new {
                            // the new road's lines: clear of the old road (crown z = -60) by its half width + 4 / + 7
                            assert!((v.p[2] + 60.0).abs() >= hw_o + back - 0.05, "{deg} deg: new paint {:.2} m from the old crown", (v.p[2] + 60.0).abs());
                        } else if dot(r, away) > 0.0 {
                            // the old road's lines on the new road's side: clear of the new road's crown line
                            assert!(dot(r, perp(away)).abs() >= hw_n + back - 0.05, "{deg} deg: old paint {:.2} m from the new crown", dot(r, perp(away)).abs());
                        }"""
b = """                        // every line stops at least half width + 4 / + 7 from the centre, and at least a metre past the other road's
                        // edge, whatever the slant (square on, a line beside the crown ends about 2.6 m past it)
                        let (hw, off) = if new { (hw_o, (v.p[2] + 60.0).abs()) } else { (hw_n, dot(r, perp(away)).abs()) };
                        assert!(r.0.hypot(r.1) >= hw + back - 0.05, "{deg} deg: paint {:.2} m from the centre", r.0.hypot(r.1));
                        if new || dot(r, away) > 0.0 {
                            assert!(off >= hw + 1.0, "{deg} deg ({}): paint {off:.2} m from the other crown", if new { "new" } else { "old" });
                        }"""
assert t.count(a) == 1
t = t.replace(a, b)
open(p, "w", encoding="utf-8", newline="").write(t)
