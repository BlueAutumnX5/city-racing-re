//! Tool 9, AI PATH (player 2026-11-08: "DO NOT AUTO CONNECT THAT FRICKING YELLOW LINE THAT CONNECTS BETWEEN RED BOXES!
//! ... I want it so I create manually myself, both! I can connect the yellow line from 1 red box to other, or remove it.
//! I can add 1 red boxes anywhere I want"; options modal: "Chain + manual links").
//! The red boxes are traffic route cells (kind 3), the yellow lines their links, kept by the game exactly as saved
//! (racemod / viewerpatch `keeplinks`). Nothing here ever links by itself:
//!   click ground       a box, linked to the selected one (so a path is click, click, click); it becomes the selected
//!   Shift+click        a box with no link (a new chain)
//!   click a box        select it
//!   Ctrl+click a box   link it to the selected one, or take their link away
//!   Del                delete the selected box and its links        Esc   select nothing
//!   F                  Fill gaps (player 2026-11-12 "Both": clicks stay manual, plus this button): every long link of the
//!                      selected chain, or within 250 m of the aim with nothing selected, gets a box in each empty cell along
//!                      it, as the Roads tool draws, so the stock pathfinder (A* 0x42d260, touching boxes only) can start new
//!                      traffic there. One undo step. Other lines' boxes are passed beside, never linked; another level is skipped
//!   R, [ ]             what a new box's +0x22 says: match the road (default) / dirt / city, and its lanes
//! Levels (inv_bridge): picking, and the cells a box may take, know heights. A box never goes on or beside a box more than
//! LEVEL_M above or below, so a deck line never joins the street under it.
use super::*;

/// a click this close to a box's point picks it
const PICK_BOX_M: f32 = 3.0;
/// Fill gaps with nothing selected: long links with a box this close to the aim
const FILL_REACH_M: f32 = 250.0;
/// H on: open ends this close to the camera get a ring, nearest first
const OPEN_RING_M: f32 = 400.0;
const OPEN_RINGS: usize = 64;

/// tool 9's surface for new boxes (inv_tool9 choice C: both, Match the default), as the Roads tool's line-only modes
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PathMat {
    /// the road under it (a bridge deck: city asphalt), else city: today's behaviour
    Match,
    Dirt,
    City,
}

impl PathMat {
    pub fn next(self) -> Self {
        match self {
            PathMat::Match => PathMat::Dirt,
            PathMat::Dirt => PathMat::City,
            PathMat::City => PathMat::Match,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            PathMat::Match => "match the road",
            PathMat::Dirt => "dirt",
            PathMat::City => "city",
        }
    }
}

/// a ring at a box's own height, so a box under a deck shows under it
fn ring_y(c: (f32, f32), y: f32, radius: f32, col: u32) {
    const SIDES: usize = 20;
    let at = |i: usize| {
        let t = i as f32 / SIDES as f32 * core::f32::consts::TAU;
        v3(c.0 + t.cos() * radius, y + 0.9, c.1 + t.sin() * radius)
    };
    let mut p = at(0);
    for i in 1..=SIDES {
        let q = at(i);
        line3(p, q, col);
        p = q;
    }
}

impl Ed {
    /// the red box under the cursor ON ITS LEVEL: the one on the cell under it, else the nearest within PICK_BOX_M. On a deck
    /// never the street's box under it
    pub(super) fn box_under(&self) -> Option<usize> {
        let p = self.hit?;
        let g = grid();
        let (lo, hi) = level_band(p);
        let (c, r) = cell_of(p.x, p.z);
        if let Some(i) = index(c, r) {
            let y = g.point(i).1;
            if g.kind(i) == KIND_ROAD && y >= lo - LEVEL_M && y <= hi + LEVEL_M {
                return Some(i);
            }
        }
        g.nearest_band(KIND_ROAD, p.x, p.z, lo, hi, PICK_BOX_M)
    }

    fn path_keep(&mut self, e: Edit) {
        self.note(&e, false);
        self.undo.push(Step::Route(e));
        self.redo.clear();
    }

    /// +0x22 of a new box at p
    fn path_lane(&mut self, p: V3) -> u8 {
        match self.pm {
            PathMat::Dirt | PathMat::City => self.plane,
            // a deck is asphalt (never the byte of the street under it); lanes that fit every shipped deck
            PathMat::Match if bridgetool::deck_y(p.x, p.z).is_some() => LANE_CITY_MIN,
            // the road under it if there is one (as a matching AI line takes them), else a city road's
            PathMat::Match => match self.road_mix((p.x, p.z)) {
                Some(mix) => lane_value(mix, self.r.width()),
                None => LANE_ROAD,
            },
        }
    }

    pub(super) fn path_click(&mut self) {
        let shift = unsafe { GetKeyState(0x10) } < 0;
        let ctrl = unsafe { GetKeyState(VK_CONTROL) } < 0;
        let Some(p) = self.hit else { return };
        let g = grid();
        if let Some(b) = self.box_under() {
            match self.sel {
                Some(s) if ctrl && s != b && g.kind(s) == KIND_ROAD => match g.toggle_link(s, b) {
                    Ok((e, on)) => {
                        self.path_keep(e);
                        let far = g.plan_distance(s, b);
                        let s = match (on, touching(s, b)) {
                            (true, true) => "Linked: yellow line added".to_string(),
                            (true, false) => format!("Linked over {far:.0} m: F Fill gaps puts boxes along it so new traffic can start there"),
                            (false, _) => "Link taken away".to_string(),
                        };
                        self.say(s, GREEN);
                    }
                    Err(why) => self.say(format!("Not linked: {why}"), ORANGE),
                },
                _ => {
                    self.sel = Some(b);
                    let n = g.links_of(b).len();
                    self.say(format!("Box selected ({n} link{}): click ground = new box linked to it, Ctrl+click a box = \
                                      link / unlink, F fills its chain's gaps, Del deletes", if n == 1 { "" } else { "s" }), YELLOW);
                }
            }
            return;
        }
        if ctrl {
            return; // Ctrl+click on bare ground: nothing to link to
        }
        let (c, r) = cell_of(p.x, p.z);
        let Some(i) = index(c, r) else { return };
        let from = if shift { None } else { self.sel.filter(|&s| g.kind(s) == KIND_ROAD) };
        let lane = self.path_lane(p);
        match g.add_node(i, p.x, line_y(p.x, p.z), p.z, lane, from) {
            Ok((e, linked)) => {
                self.path_keep(e);
                self.sel = Some(i);
                let (mut s, mut col) = match (from, linked) {
                    (None, _) => ("Box placed, no link (Shift+click / nothing selected)".to_string(), GREEN),
                    (Some(_), true) => ("Box placed, linked to the selected one".to_string(), GREEN),
                    (Some(_), false) => ("Box placed but NOT linked: the selected box has four links already (the game's limit)".to_string(), ORANGE),
                };
                if let (Some(f), true) = (from, linked) {
                    if !touching(f, i) {
                        s += &format!(" ({:.0} m: F fills the gap)", g.plan_distance(f, i));
                    }
                }
                if let Some(d) = g.other_level_beside(i) {
                    s += &format!(". It touches a box {d:.0} m above or below: the stock pathfinder joins levels there");
                    col = ORANGE;
                }
                self.say(s, col);
            }
            Err(why) => self.say(format!("No box: {why}"), ORANGE),
        }
    }

    pub(super) fn path_delete(&mut self) {
        let Some(s) = self.sel.take() else {
            self.say("Select a box first (click it)".into(), GREY);
            return;
        };
        let e = grid().delete_node(s);
        if e.changes.is_empty() {
            return;
        }
        self.path_keep(e);
        self.say("Box deleted with its links".into(), GREEN);
    }

    /// Esc: select nothing. True = it did something
    pub(super) fn path_escape(&mut self) -> bool {
        if self.sel.take().is_some() {
            self.say("Nothing selected: the next box starts a new chain".into(), GREY);
            return true;
        }
        false
    }

    /// F: every long link of the selected box's chain (nothing selected: within FILL_REACH_M of the aim) becomes touching boxes
    pub(super) fn path_fill(&mut self) {
        let g = grid();
        let (links, whom) = match self.sel.filter(|&s| g.kind(s) == KIND_ROAD) {
            Some(s) => (g.long_links(&g.chain_of(s)), "the selected box's chain"),
            None => {
                let c = self.hit.unwrap_or(self.view.eye);
                (g.long_links_near(c.x, c.z, FILL_REACH_M), "250 m round the aim")
            }
        };
        if links.is_empty() {
            self.say(format!("Nothing to fill: every link in {whom} joins touching boxes"), GREY);
            return;
        }
        let (pm, plane) = (self.pm, self.plane);
        // Match: the road mesh under the new box on its own level (as a drawn line's cells read it), else the material of the
        // nearer end of the link, so a filled chain off the roads stays what its ends are. Dirt / City: the chosen lanes
        let mut lane = |x: f32, y: f32, z: f32, end: u8| match pm {
            PathMat::Match => match self.road_under(x, z, y) {
                Some((mask, half)) if bridgetool::deck_y(x, z).is_none() => lane_value(mask, half * 2.0),
                _ => end,
            },
            _ => plane,
        };
        let (e, r) = g.fill_gaps(&links, &mut lane, &mut |x, z| line_y(x, z));
        if !e.changes.is_empty() {
            self.path_keep(e);
        }
        if r.gaps == 0 && r.skipped == 0 {
            self.say(format!("Nothing to fill in {whom}: its long links only pass beside other lines' boxes (A* steps across those)"), GREY);
            return;
        }
        let plural = |n: u32| if n == 1 { "" } else { "s" };
        let mut s = format!("Filled {} gap{} with {} box{} (one undo)", r.gaps, plural(r.gaps), r.boxes, if r.boxes == 1 { "" } else { "es" });
        if r.bridged > 0 {
            s += &format!(", passed {} box{} of other lines (not linked)", r.bridged, if r.bridged == 1 { "" } else { "es" });
        }
        let col = if r.skipped > 0 {
            s += &format!(", skipped {} cell{} on another level or the map edge: {} link{} stay long", r.skipped, plural(r.skipped), r.left, plural(r.left));
            ORANGE
        } else {
            GREEN
        };
        self.say(s, col);
    }

    /// R: match the road / dirt / city for new boxes, lanes as the Roads tool's line-only modes start them
    pub(super) fn path_material(&mut self) {
        self.pm = self.pm.next();
        match self.pm {
            PathMat::Dirt => self.plane = lane_value(0, self.r.dirt_w),
            PathMat::City => self.plane = lane_value(255, self.r.asphalt_w),
            PathMat::Match => {}
        }
        let s = match self.pm {
            PathMat::Match => "New boxes match the road under them (a deck: city), else city".to_string(),
            _ => format!("New boxes: {}, lanes {:.1} m from the centre line    [ ] change", self.pm.name(), lane_metres(self.plane)),
        };
        self.say(s, YELLOW);
    }

    /// [ ]: the lanes of new boxes in the Dirt / City modes, inside that material's range
    pub(super) fn path_lanes(&mut self, up: bool) {
        if self.pm == PathMat::Match {
            self.say("Match the road: the lanes come from the road. R picks dirt or city to set them".into(), GREY);
            return;
        }
        let (lo, hi) = if self.pm == PathMat::Dirt { (0, LANE_DIRT_MAX) } else { (LANE_CITY_MIN, 100) };
        self.plane = if up { self.plane.saturating_add(5) } else { self.plane.saturating_sub(5) }.clamp(lo, hi);
        self.say(format!("New boxes: lanes {:.1} m from the centre line, {}", lane_metres(self.plane), surface_word(self.plane)), YELLOW);
    }

    /// the button: shipped pavement cells under bridge decks that a deck line overwrote (now plain road surface) get their
    /// factory records back, the walks relink. One undo step
    pub(super) fn path_restore_under(&mut self) {
        let factory = match factory_routes(std::path::Path::new(FACTORY_DATA)) {
            Ok(f) => f,
            Err(s) => {
                self.say(format!("Not restored: {s}"), RED);
                return;
            }
        };
        let (e, n, refused) = grid().restore_under(&factory, &mut |x, y, z| bridgetool::deck_y(x, z).is_some_and(|d| d > y + 1.0));
        let more = if refused > 0 { format!(", {refused} left out (a pavement cell there would get a fifth neighbour)") } else { String::new() };
        if n == 0 {
            self.say(format!("Nothing to restore: no shipped pavement under a bridge is missing{more}"), GREY);
            return;
        }
        self.path_keep(e);
        self.say(format!("Restored {n} shipped pavement cell{} under bridges{more}. Ctrl+Z takes them away again", if n == 1 { "" } else { "s" }), GREEN);
    }

    /// H on: a ring on every open end near the camera (a box with one link or none: cars turn back, races fail)
    pub(super) fn draw_open_ends(&self) {
        let Some((_, _, s)) = &self.stats else { return };
        let g = grid();
        let eye = self.view.eye;
        let mut near: Vec<(f32, usize)> = s
            .open_ends
            .iter()
            .filter(|&&i| g.kind(i) == KIND_ROAD)
            .map(|&i| {
                let (x, _, z) = g.point(i);
                ((x - eye.x).hypot(z - eye.z), i)
            })
            .filter(|&(d, _)| d <= OPEN_RING_M)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for &(_, i) in near.iter().take(OPEN_RINGS) {
            let (x, y, z) = g.point(i);
            ring_y((x, z), y, 3.2, ORANGE);
            ring_y((x, z), y, 3.6, ORANGE);
        }
    }

    pub(super) fn path_draw3d(&self) {
        let g = grid();
        let under = self.box_under();
        if let Some(s) = self.sel.filter(|&s| g.kind(s) == KIND_ROAD) {
            let (x, y, z) = g.point(s);
            ring_y((x, z), y, 2.6, WHITE);
            ring_y((x, z), y, 2.2, WHITE);
            // where the next link would go: to the box under the cursor (Ctrl+click) or a new box on the ground
            if let Some(p) = self.hit {
                if under != Some(s) {
                    let to = match under {
                        Some(b) => {
                            let (bx, by, bz) = g.point(b);
                            v3(bx, by + 0.4, bz)
                        }
                        None => v3(p.x, p.y + 0.4, p.z),
                    };
                    line3(v3(x, y + 0.4, z), to, if under.is_some() { ORANGE } else { YELLOW });
                }
            }
        }
        if let Some(b) = under {
            let (x, y, z) = g.point(b);
            ring_y((x, z), y, 1.8, ORANGE);
        }
    }
}
