PAIRS = [
("""        // following there and back: a placed road is laid again exactly as it was built, a shipped one comes back within float noise
        let there = roads_follow(&o.2, &change(&a, &b, DRY, &none)).1;
        assert_eq!(roads_follow(&there, &change(&b, &a, DRY, &none)).1, o.2);
        let there = roads_follow(&base, &change(&a, &b, DRY, &none)).1;
        let back = roads_follow(&there, &change(&b, &a, DRY, &none)).1;
        assert!(back.v.iter().zip(&base.v).all(|(x, y)| (x.p[1] - y.p[1]).abs() < 1e-4));""",
"""        // following there and back: a placed road (seated when it was placed, as add_road does) is laid and seated again exactly as
        // it was; a shipped one comes back within float noise (before seating: the seat only ever lifts)
        let mut placed = o.2.clone();
        placed.seat(&|x, z| land_at(&a, x, z), SEAT_CLEAR, 0.0);
        let there = roads_follow(&placed, &change(&a, &b, DRY, &none)).1;
        assert_eq!(roads_follow(&there, &change(&b, &a, DRY, &none)).1, placed);
        let there = roads_follow(&base, &change(&a, &b, DRY, &none)).0;
        let back = roads_follow(&there, &change(&b, &a, DRY, &none)).0;
        assert!(back.v.iter().zip(&base.v).all(|(x, y)| (x.p[1] - y.p[1]).abs() < 1e-4));"""),
("""        // the first 10 parts (row by row) that carry all three meshes
        for (xx, zz) in (0..400).map(|k| (k % 20, k / 20)) {""",
"""        // the first 10 parts that carry all three meshes, row by row from the middle of the map (the city)
        for (xx, zz) in (180..580).map(|k| ((k % 400) % 20, (k % 400) / 20)) {"""),
]
