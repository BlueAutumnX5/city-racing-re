//! Clickable buttons for the World Editor, in the game's 800 x 600 HUD space. Pure layout and hit testing; game.rs draws them with the
//! game's own rectangle and font. Hotkeys keep working: most buttons simply press the key they stand for.
//!
//! The look (player 2026-11-13: "make it feels better on the eyes ... like people making World Editor"; modal: an editor
//! layout, amber accent): calm dark grey panels, light grey text, grey hints, and ONE accent - the amber of the game's
//! speedometer ring - for the active tool and switched-on settings. Buttons can carry a pixel-art icon (icons.rs).

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Tool(u8),
    Key(u32),
    Shape(usize),
    Edge(usize),
    Erase(usize),
    Undo,
    Redo,
    Save,
    Cancel,
    ShowPanel,
    /// tool 9: put the shipped pavement under bridges back from the factory map (one undo step)
    RestoreUnder,
    /// tool 4: edit one of the object's number fields (0-2 position, 3-5 heading pitch roll, 6-8 size %)
    Field(usize),
    /// a SLIDER's bar (player 2026-11-19: the settings stepped with [ ] , . K L get a slider too, any value)
    Slider(Knob),
    /// tool 1: shipped lane paint put back (player 2026-11-19, modal "Both buttons"): false = 250 m round the aim, true = the map
    RestoreLines(bool),
    /// tool 1: every road laid on its land again (floating road surfaces): false = 250 m round the aim, true = the map
    RepairHeights(bool),
}

/// a setting with a slider in the panel; game.rs knows each one's value, range and setter
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Knob {
    RoadWidth,
    WalkWidth,
    Lanes,
    EraseSize,
    GroundBrush,
    Grip,
    NatureBrush,
    Density,
    TerrainSize,
    TerrainStrength,
    /// road bed (tool 1 Flatten, tool 8 Level road): how far the bed blends into the land beside the road
    BedFade,
    /// road bed: about the length of the bumps smoothed away along the road
    BedAlong,
    /// tool 1 stripe types: the stripe's width
    StripeWidth,
    /// tool 5 road brush: how much asphalt the look brush paints (0 dirt .. 100 asphalt)
    LookAmount,
    /// tool 5 road brush: the opacity the opacity brush paints
    OpacityAmount,
    /// tool 5 road brush: how strong the chosen tint is painted
    TintAmount,
}

/// a slider row's height (label + value line, then the bar)
pub const SLIDER_H: f32 = 19.0;

/// where along a bar x falls, 0..1
pub fn slider_at(x: f32, bar_x: f32, bar_w: f32) -> f32 {
    ((x - bar_x) / bar_w.max(1.0)).clamp(0.0, 1.0)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub label: String,
    pub act: Act,
    pub on: bool,
    /// icons.rs picture drawn before the label (0 = none)
    pub icon: u8,
}

impl Button {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

pub const BTN_H: f32 = 15.0;
pub const PAD: f32 = 5.0;
pub const GAP: f32 = 3.0;
/// an icon's size in HUD units (icons.rs: 11 x 11 cells)
pub const ICON: f32 = 11.0;

/// colours, 0xAARRGGBB (2026-11-13): neutral dark grey, light grey text, amber accent
pub mod look {
    pub const PANEL: u32 = 0xE020_232A; // dark grey, ~88 % opaque
    pub const PANEL_TOP: u32 = 0xE026_2A31;
    pub const RIM_LIGHT: u32 = 0xFF34_3943; // a hairline of light along the top
    pub const RIM_DARK: u32 = 0xFF0D_0F12;
    pub const RIM_SIDE: u32 = 0xFF14_161A; // the border
    pub const TITLE: u32 = 0xFFE8_B04A; // amber: the accent (the speedometer's ring)
    pub const BTN: u32 = 0xFF2B_2F37;
    pub const BTN_HOVER: u32 = 0xFF3A_404A;
    pub const BTN_ON: u32 = 0xFF4A_3A1E; // dark amber, lit
    pub const EDGE: u32 = 0xFF3A_3F48;
    pub const EDGE_HOVER: u32 = 0xFF6A_717C;
    pub const EDGE_ON: u32 = 0xFFE8_B04A;
    pub const LABEL: u32 = 0xFFDA_DDE3;
    pub const LABEL_ON: u32 = 0xFFFF_E2A8;
    pub const TEXT: u32 = 0xFFDA_DDE3; // body text
    pub const TEXT_HI: u32 = 0xFFF2_F4F7; // what to do now
    pub const HINT: u32 = 0xFF8E_96A0; // background facts, key lists
}

/// lays buttons out left to right, wrapping at `right`
pub struct Flow<'a> {
    pub x0: f32,
    pub right: f32,
    pub x: f32,
    pub y: f32,
    measure: &'a dyn Fn(&str) -> f32,
    pub out: Vec<Button>,
    used: bool,
}

impl<'a> Flow<'a> {
    pub fn new(x0: f32, y: f32, right: f32, measure: &'a dyn Fn(&str) -> f32) -> Self {
        Flow { x0, right, x: x0, y, measure, out: Vec::new(), used: false }
    }

    pub fn push(&mut self, label: &str, act: Act, on: bool) {
        let w = (self.measure)(label) + PAD * 2.0;
        if self.used && self.x + w > self.right {
            self.newline();
        }
        self.out.push(Button { x: self.x, y: self.y, w, h: BTN_H, label: label.to_string(), act, on, icon: 0 });
        self.x += w + GAP;
        self.used = true;
    }

    /// a button with an icon (and a label, or none: an icon-only toolbar button)
    pub fn push_icon(&mut self, icon: u8, label: &str, act: Act, on: bool) {
        let w = PAD + ICON + if label.is_empty() { PAD - 1.0 } else { 3.0 + (self.measure)(label) + PAD };
        if self.used && self.x + w > self.right {
            self.newline();
        }
        self.out.push(Button { x: self.x, y: self.y, w, h: BTN_H, label: label.to_string(), act, on, icon });
        self.x += w + GAP;
        self.used = true;
    }

    /// a little space between groups of buttons on one row
    pub fn gap(&mut self, w: f32) {
        if self.used {
            self.x += w;
        }
    }

    /// the next button starts a new row
    pub fn newline(&mut self) {
        if self.used {
            self.x = self.x0;
            self.y += BTN_H + GAP;
            self.used = false;
        }
    }

    /// where text can go under the buttons
    pub fn bottom(&self) -> f32 {
        if self.used {
            self.y + BTN_H + GAP
        } else {
            self.y
        }
    }
}

/// a number per action, for the button table tests read (game.rs CW_UI)
pub fn code(a: Act) -> f32 {
    (match a {
        Act::Undo => 1,
        Act::Redo => 2,
        Act::Save => 3,
        Act::Cancel => 4,
        Act::ShowPanel => 5,
        Act::RestoreUnder => 6,
        Act::RestoreLines(whole) => 7 + whole as u32,
        Act::RepairHeights(whole) => 9 + whole as u32,
        Act::Tool(n) => 100 + n as u32,
        Act::Shape(i) => 200 + i as u32,
        Act::Edge(i) => 300 + i as u32,
        Act::Erase(i) => 400 + i as u32,
        Act::Key(vk) => 1000 + vk,
        Act::Field(i) => 500 + i as u32,
        Act::Slider(k) => 600 + k as u32,
    }) as f32
}

pub fn hit(bs: &[Button], x: f32, y: f32) -> Option<Act> {
    bs.iter().find(|b| b.contains(x, y)).map(|b| b.act)
}

/// window pixels to the HUD's 800 x 600
pub fn to_hud(mx: i32, my: i32, w: f32, h: f32) -> (f32, f32) {
    (mx as f32 * 800.0 / w.max(1.0), my as f32 * 600.0 / h.max(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn four(s: &str) -> f32 {
        s.len() as f32 * 4.0
    }

    #[test]
    fn buttons_flow_and_wrap_inside_the_panel() {
        let mut f = Flow::new(10.0, 20.0, 100.0, &four);
        f.push("Raise", Act::Shape(0), true); // 20 + 10 = 30
        f.push("Lower", Act::Shape(1), false);
        f.push("Smooth", Act::Shape(2), false); // would end at 10 + 33 + 33 + 34 > 100: wraps
        assert_eq!(f.out[0].x, 10.0);
        assert_eq!(f.out[1].x, 43.0);
        assert_eq!(f.out[2].x, 10.0);
        assert_eq!(f.out[2].y, 20.0 + BTN_H + GAP);
        assert!(f.out.iter().all(|b| b.x + b.w <= 100.0));
        assert_eq!(f.bottom(), 20.0 + 2.0 * (BTN_H + GAP));
        f.newline();
        f.newline(); // twice is once
        assert_eq!(f.bottom(), 20.0 + 2.0 * (BTN_H + GAP));
    }

    #[test]
    fn a_click_finds_its_button_and_the_gaps_find_none() {
        let mut f = Flow::new(0.0, 0.0, 800.0, &four);
        f.push("Undo", Act::Undo, false);
        f.push("Redo", Act::Redo, false);
        let b = &f.out;
        assert_eq!(hit(b, 2.0, 2.0), Some(Act::Undo));
        assert_eq!(hit(b, b[1].x + 1.0, 5.0), Some(Act::Redo));
        assert_eq!(hit(b, b[0].w + 1.0, 5.0), None); // the gap
        assert_eq!(hit(b, 2.0, BTN_H + 1.0), None);
    }

    #[test]
    fn a_slider_maps_the_whole_bar_and_clamps_past_its_ends() {
        assert_eq!(slider_at(10.0, 10.0, 100.0), 0.0);
        assert_eq!(slider_at(60.0, 10.0, 100.0), 0.5);
        assert_eq!(slider_at(110.0, 10.0, 100.0), 1.0);
        assert_eq!(slider_at(-50.0, 10.0, 100.0), 0.0);
        assert_eq!(slider_at(500.0, 10.0, 100.0), 1.0);
        assert_eq!(slider_at(5.0, 0.0, 0.0), 1.0); // a zero-width bar never divides by zero
    }

    #[test]
    fn window_pixels_map_to_the_hud() {
        assert_eq!(to_hud(960, 540, 1920.0, 1080.0), (400.0, 300.0));
        assert_eq!(to_hud(0, 0, 1920.0, 1080.0), (0.0, 0.0));
    }

    #[test]
    fn a_label_too_wide_for_a_row_still_gets_one() {
        let mut f = Flow::new(0.0, 0.0, 20.0, &four);
        f.push("Very long label", Act::Save, false);
        assert_eq!(f.out.len(), 1);
        assert_eq!(f.out[0].y, 0.0);
    }
}
