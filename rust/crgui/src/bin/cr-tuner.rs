use crcar::{install_overrides, read_roster, Vehicle, TUNABLES};
use crpaths::Paths;
use egui_macroquad::egui;
use macroquad::prelude::*;
use std::collections::BTreeMap;
use std::path::Path;

const PRESETS: [&str; 6] = ["stock", "police", "fast", "op", "flip", "insane"];

struct CarRow {
    vehicle: Vehicle,
    edits: Vec<String>,
}

#[derive(Clone, Copy)]
enum Action {
    Reload,
    Clear,
    Apply,
    Restore,
}

struct Tuner {
    paths: Paths,
    rows: Vec<CarRow>,
    status: String,
    preset: String,
    all_cars: bool,
    confirm_restore: bool,
}

impl Tuner {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let paths = Paths::resolve(root);
        let mut app = Self {
            paths,
            rows: Vec::new(),
            status: String::from("Reading factory and installed car data…"),
            preset: PRESETS[0].to_owned(),
            all_cars: false,
            confirm_restore: false,
        };
        app.load_roster();
        app
    }

    fn load_roster(&mut self) {
        match read_roster(&self.paths.stock_data) {
            Ok(factory) => {
                self.rows = factory
                    .into_iter()
                    .map(|vehicle| CarRow {
                        edits: vec![String::new(); TUNABLES.len()],
                        vehicle,
                    })
                    .collect();
            }
            Err(error) => {
                self.status = format!("Could not read factory vehicle data: {error}");
                return;
            }
        }

        match read_roster(&self.paths.live_data) {
            Ok(installed) => {
                for row in &mut self.rows {
                    if let Some(current) = installed
                        .iter()
                        .find(|car| car.archive_name == row.vehicle.archive_name)
                    {
                        for (i, value) in current.values.iter().enumerate() {
                            let factory = row.vehicle.values.get(i).and_then(Option::as_deref);
                            if value.as_deref().is_some_and(|v| Some(v) != factory) {
                                row.edits[i] = value.clone().unwrap_or_default();
                            }
                        }
                    }
                }
                self.status = format!(
                    "Loaded {} factory vehicles; differing installed values are shown as overrides.",
                    self.rows.len()
                );
            }
            Err(error) => {
                self.status = format!(
                    "Loaded factory vehicle data; could not read installed data at {}: {error}",
                    self.paths.live_data.display()
                );
            }
        }
    }

    fn clear(&mut self) {
        for row in &mut self.rows {
            row.edits.fill(String::new());
        }
        self.status = "Cleared all overrides. Nothing is written until Apply.".into();
    }

    fn fill_preset(&mut self) {
        let preset = self.preset.as_str();
        for row in &mut self.rows {
            if !self.all_cars && row.vehicle.archive_name.ends_with("/Police.obj") {
                continue;
            }
            for (i, field) in TUNABLES.iter().enumerate() {
                row.edits[i] = preset_value(preset, field).unwrap_or_default().to_owned();
            }
        }
        self.status = format!(
            "Filled '{preset}' for {} cars. Nothing is written until Apply.",
            if self.all_cars { "all" } else { "player" }
        );
        self.preset = PRESETS[0].to_owned();
    }

    fn apply(&mut self) {
        let mut overrides = BTreeMap::<String, BTreeMap<String, String>>::new();
        let mut invalid = Vec::new();
        for row in &self.rows {
            let mut fields = BTreeMap::new();
            for (i, field) in TUNABLES.iter().enumerate() {
                let value = row.edits[i].trim();
                if !value.is_empty() && !number_like(value) {
                    invalid.push(format!(
                        "{}  {field} = '{value}'",
                        row.vehicle.archive_name.replace("Data/Vehicles/", "")
                    ));
                }
                fields.insert((*field).to_owned(), value.to_owned());
            }
            overrides.insert(row.vehicle.archive_name.clone(), fields);
        }
        if !invalid.is_empty() {
            self.status = format!(
                "Invalid numeric values (showing up to 6): {}",
                invalid
                    .iter()
                    .take(6)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("; ")
            );
            return;
        }

        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let layer = root.join("mods").join("World edits").join("objects");
        self.status = "Applying car stats and retaining World Editor object overlays…".into();
        match install_overrides(
            &self.paths.stock_data,
            &self.paths.live_data,
            &layer,
            &overrides,
        ) {
            Ok(report) => {
                self.status = format!(
                    "Applied {} field(s); Objects.hdr {} bytes, Objects.pak {} bytes.",
                    report.field_changes, report.header_bytes, report.payload_bytes
                );
                self.load_roster_after_apply();
            }
            Err(error) => self.status = format!("Apply failed: {error}"),
        }
    }

    fn load_roster_after_apply(&mut self) {
        match read_roster(&self.paths.live_data) {
            Ok(installed) => {
                for row in &mut self.rows {
                    if let Some(current) = installed
                        .iter()
                        .find(|car| car.archive_name == row.vehicle.archive_name)
                    {
                        for (i, value) in current.values.iter().enumerate() {
                            let factory = row.vehicle.values.get(i).and_then(Option::as_deref);
                            row.edits[i] = value
                                .as_deref()
                                .filter(|v| Some(*v) != factory)
                                .unwrap_or_default()
                                .to_owned();
                        }
                    }
                }
                self.status.push_str(" — read-back verified.");
            }
            Err(error) => self
                .status
                .push_str(&format!(" — applied, but UI read-back failed: {error}")),
        }
    }

    fn restore(&mut self) {
        let empty = BTreeMap::<String, BTreeMap<String, String>>::new();
        self.clear();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let layer = root.join("mods").join("World edits").join("objects");
        match install_overrides(
            &self.paths.stock_data,
            &self.paths.live_data,
            &layer,
            &empty,
        ) {
            Ok(report) => {
                self.status = format!(
                    "Restored factory car values; Objects.hdr {} bytes, Objects.pak {} bytes. Index verified.",
                    report.header_bytes, report.payload_bytes
                );
            }
            Err(error) => self.status = format!("Stock restore failed: {error}"),
        }
    }

    fn awd_fix_status(&self) -> &'static str {
        let Ok(bytes) = std::fs::read(&self.paths.game_exe) else {
            return "AWD fix state: unknown (game.exe could not be read).";
        };
        let at = 0x33D1D;
        let Some(window) = bytes.get(at..at + 9) else {
            return "AWD fix state: unknown (game.exe is shorter than expected).";
        };
        if window.first() == Some(&0xE9) {
            "AWD fix is ON: AWD uses the same engine power as 2-wheel drive."
        } else if window == [0x83, 0xBE, 0xB0, 0x7F, 0, 0, 0, 0x74, 0x39] {
            "AWD fix is OFF: the original game gives AWD cars double engine power."
        } else {
            "AWD fix state: unknown (game.exe does not match the known signatures)."
        }
    }

    fn ui(&mut self, ctx: &egui::Context) {
        let mut action = None;
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button("Reload current")
                    .on_hover_text(
                        "Discard unsaved edits and re-read the installed Objects archive.",
                    )
                    .clicked()
                {
                    action = Some(Action::Reload);
                }
                if ui
                    .button("Clear all overrides")
                    .on_hover_text("Blank cells use the factory value. Nothing is written yet.")
                    .clicked()
                {
                    action = Some(Action::Clear);
                }
                ui.separator();
                ui.label("Preset for");
                egui::ComboBox::from_id_salt("scope")
                    .selected_text(if self.all_cars {
                        "all cars"
                    } else {
                        "player cars"
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.all_cars, false, "player cars");
                        ui.selectable_value(&mut self.all_cars, true, "all cars");
                    });
                egui::ComboBox::from_id_salt("preset")
                    .selected_text(&self.preset)
                    .show_ui(ui, |ui| {
                        for preset in PRESETS {
                            ui.selectable_value(&mut self.preset, preset.to_owned(), preset);
                        }
                    });
                if ui.button("Fill preset").clicked() {
                    self.fill_preset();
                }
                ui.separator();
                if ui.button("APPLY to game").clicked() {
                    action = Some(Action::Apply);
                }
                if ui.button("Restore stock & save").clicked() {
                    self.confirm_restore = true;
                }
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.label("Grey hint = factory value; blank keeps that value. Yellow cell text indicates an override. Close the game before applying.");
            ui.label(self.awd_fix_status());
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                egui::Grid::new("car-grid").striped(true).min_col_width(46.0).show(ui, |ui| {
                    ui.strong("Car");
                    ui.strong("Model");
                    for field in TUNABLES {
                        let header = short_field(field);
                        ui.label(header).on_hover_text(field);
                    }
                    ui.end_row();

                    for row in &mut self.rows {
                        let short = row.vehicle.archive_name
                            .strip_prefix("Data/Vehicles/").unwrap_or(&row.vehicle.archive_name)
                            .strip_suffix(".obj").unwrap_or(&row.vehicle.archive_name);
                        let color = if short.ends_with("Police") { egui::Color32::LIGHT_RED } else { egui::Color32::LIGHT_BLUE };
                        ui.colored_label(color, short);
                        ui.label(&row.vehicle.model);
                        for i in 0..TUNABLES.len() {
                            let factory = row.vehicle.values.get(i).and_then(Option::as_deref).unwrap_or("");
                            let has_override = !row.edits[i].trim().is_empty();
                            let mut edit = egui::TextEdit::singleline(&mut row.edits[i])
                                .desired_width(62.0)
                                .hint_text(factory);
                            if has_override {
                                edit = edit.text_color(egui::Color32::from_rgb(75, 55, 0));
                            }
                            ui.add(edit).on_hover_text(format!("{}\nFactory: {}\nBlank keeps factory value.", TUNABLES[i], factory));
                        }
                        ui.end_row();
                    }
                });
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.label(&self.status);
        });

        if self.confirm_restore {
            egui::Window::new("Restore factory stats?")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("This rebuilds Objects.hdr and Objects.pak from the factory backup, then reapplies the World Editor object layer.");
                    ui.horizontal(|ui| {
                        if ui.button("Restore now").clicked() {
                            self.confirm_restore = false;
                            action = Some(Action::Restore);
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm_restore = false;
                        }
                    });
                });
        }

        match action {
            Some(Action::Reload) => self.load_roster(),
            Some(Action::Clear) => self.clear(),
            Some(Action::Apply) => self.apply(),
            Some(Action::Restore) => self.restore(),
            None => {}
        }
    }
}

fn short_field(field: &str) -> &str {
    match field {
        "Base Health" => "Health",
        "Base Weight (kg)" => "Weight",
        "Base Engine Force" => "Force",
        "Base Acceleration" => "Accel",
        "Base Steering" => "Steer",
        "Front Tyre Driving" => "F.Drv",
        "Rear  Tyre Driving" => "R.Drv",
        "Front Tyre Friction" => "F.Fric",
        "Rear  Tyre Friction" => "R.Fric",
        "Front Tyre Rolling" => "F.Roll",
        "Rear  Tyre Rolling" => "R.Roll",
        "Suspension Stiffness" => "Susp K",
        "Suspension Damping" => "Susp D",
        _ => field,
    }
}

fn preset_value(preset: &str, field: &str) -> Option<&'static str> {
    match (preset, field) {
        ("police", "Base Engine Force") => Some("2500"),
        ("police", "Base Acceleration") => Some("2.5"),
        ("police", "Base Steering") => Some("2.5"),
        ("police", "Front Tyre Friction") => Some("2.5"),
        ("police", "Rear  Tyre Friction") => Some("2.5"),
        ("fast", "Base Weight (kg)") => Some("1200"),
        ("fast", "Base Engine Force") => Some("6000"),
        ("fast", "Base Acceleration") => Some("5.0"),
        ("fast", "Base Steering") => Some("2.0"),
        ("fast", "Front Tyre Driving" | "Rear  Tyre Driving") => Some("1"),
        ("fast", "Front Tyre Friction" | "Rear  Tyre Friction") => Some("2.5"),
        ("fast", "Suspension Stiffness") => Some("60.f"),
        ("fast", "Suspension Damping") => Some("2.0"),
        ("op", "Base Weight (kg)") => Some("900"),
        ("op", "Base Engine Force") => Some("6000"),
        ("op", "Base Acceleration") => Some("5.0"),
        ("op", "Base Steering") => Some("3.0"),
        ("op", "Front Tyre Driving" | "Rear  Tyre Driving") => Some("1"),
        ("op", "Front Tyre Friction" | "Rear  Tyre Friction") => Some("4.0"),
        ("op", "Suspension Stiffness") => Some("45.f"),
        ("op", "Suspension Damping") => Some("1.5"),
        ("flip", "Base Weight (kg)") => Some("600"),
        ("flip", "Base Engine Force") => Some("8000"),
        ("flip", "Base Acceleration") => Some("6.0"),
        ("flip", "Base Steering") => Some("5.0"),
        ("flip", "Front Tyre Driving" | "Rear  Tyre Driving") => Some("1"),
        ("flip", "Front Tyre Friction" | "Rear  Tyre Friction") => Some("7.0"),
        ("flip", "Suspension Stiffness") => Some("15.f"),
        ("flip", "Suspension Damping") => Some("0.2"),
        ("insane", "Base Weight (kg)") => Some("500"),
        ("insane", "Base Engine Force") => Some("25000"),
        ("insane", "Base Acceleration") => Some("12.0"),
        ("insane", "Base Steering") => Some("6.0"),
        ("insane", "Front Tyre Driving" | "Rear  Tyre Driving") => Some("1"),
        ("insane", "Front Tyre Friction" | "Rear  Tyre Friction") => Some("8.0"),
        ("insane", "Front Tyre Rolling" | "Rear  Tyre Rolling") => Some("2.0"),
        ("insane", "Suspension Stiffness") => Some("80.f"),
        ("insane", "Suspension Damping") => Some("3.0"),
        _ => None,
    }
}

fn number_like(value: &str) -> bool {
    let value = value.strip_suffix('f').unwrap_or(value);
    let value = value.strip_prefix('-').unwrap_or(value);
    if value.is_empty() || value.matches('.').count() > 1 {
        return false;
    }
    let (integer, fraction) = value.split_once('.').unwrap_or((value, ""));
    !integer.is_empty()
        && integer.bytes().all(|b| b.is_ascii_digit())
        && fraction.bytes().all(|b| b.is_ascii_digit())
}

#[macroquad::main("City Racing - Car Tuner")]
async fn main() {
    let mut app = Tuner::new();
    loop {
        clear_background(Color::from_rgba(248, 249, 250, 255));
        egui_macroquad::ui(|ctx| app.ui(ctx));
        egui_macroquad::draw();
        next_frame().await;
    }
}
