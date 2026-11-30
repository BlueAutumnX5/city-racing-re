use csv::{ReaderBuilder, StringRecord};
use std::collections::HashMap;
use std::error::Error;
use std::path::Path;

const SLOW_FPS: f64 = 25.0;
const SETTLE_ROWS: usize = 2;
const BUSY_PERCENT: f64 = 80.0;
const IDLE_PERCENT: f64 = 40.0;

#[derive(Clone, Debug)]
struct Row {
    time: String,
    fps: f64,
    vehicles: f64,
    top_thread_pct: f64,
    gpu_rtx: f64,
    gpu_intel: f64,
    paused: f64,
    front: f64,
    settling: bool,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("crdiag: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [command, path] if command == "stutter-summary" => {
            println!("{}", summarize_file(path)?);
            Ok(())
        }
        _ => {
            println!(
                "City Racing Rust diagnostics\n\nusage:\n  crdiag stutter-summary <perflog.csv>"
            );
            Ok(())
        }
    }
}

fn summarize_file(path: impl AsRef<Path>) -> Result<String, Box<dyn Error>> {
    let mut reader = ReaderBuilder::new().flexible(true).from_path(path)?;
    let headers = reader.headers()?.clone();
    let columns: HashMap<&str, usize> = headers
        .iter()
        .enumerate()
        .map(|(i, name)| (name, i))
        .collect();
    let names = [
        "time",
        "fps",
        "vehicles",
        "top_thread_pct",
        "gpu_rtx",
        "gpu_intel",
        "paused",
        "front",
    ];
    let indexes: HashMap<&str, usize> = names
        .iter()
        .map(|name| {
            columns
                .get(name)
                .copied()
                .map(|index| (*name, index))
                .ok_or_else(|| {
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("CSV header is missing required column {name:?}"),
                    )
                })
        })
        .collect::<Result<_, _>>()?;

    let mut rows = Vec::new();
    for record in reader.records() {
        let Ok(record) = record else {
            continue;
        };
        if let Some(row) = parse_row(&record, &indexes) {
            rows.push(row);
        }
    }
    Ok(summarize(&mut rows))
}

fn parse_row(record: &StringRecord, indexes: &HashMap<&str, usize>) -> Option<Row> {
    let number = |column: &str| -> Option<f64> {
        record
            .get(*indexes.get(column)?)
            .and_then(|value| value.parse().ok())
    };
    Some(Row {
        time: record.get(*indexes.get("time")?)?.to_owned(),
        fps: number("fps")?,
        vehicles: number("vehicles")?,
        top_thread_pct: number("top_thread_pct")?,
        gpu_rtx: number("gpu_rtx")?,
        gpu_intel: number("gpu_intel")?,
        paused: number("paused")?,
        front: number("front")?,
        settling: false,
    })
}

fn summarize(rows: &mut [Row]) -> String {
    let mut away: isize = -99;
    for (i, row) in rows.iter_mut().enumerate() {
        let is_away = row.paused != 0.0 || row.front == 0.0;
        if is_away {
            away = i as isize;
        }
        row.settling = !is_away && (i as isize - away) <= SETTLE_ROWS as isize;
    }

    let settling: Vec<&Row> = rows.iter().filter(|row| row.settling).collect();
    let play: Vec<&Row> = rows
        .iter()
        .filter(|row| row.paused == 0.0 && row.front != 0.0 && !row.settling)
        .collect();
    let drops: Vec<&Row> = play
        .iter()
        .copied()
        .filter(|row| row.fps < SLOW_FPS)
        .collect();
    let background: Vec<&Row> = rows
        .iter()
        .filter(|row| row.paused == 0.0 && row.front == 0.0 && row.fps < SLOW_FPS)
        .collect();
    let paused_sum: f64 = rows.iter().map(|row| row.paused).sum();
    let background_seconds = rows
        .iter()
        .filter(|row| row.paused == 0.0 && row.front == 0.0)
        .count();

    let mut output = vec![format!(
        "{} s logged: {} s driving in front, {:.0} s paused, {} s with the game in the background, {} s settling after a pause / window switch (not counted)",
        rows.len(),
        play.len(),
        paused_sum,
        background_seconds,
        settling.len()
    )];
    if !play.is_empty() {
        let mut fps: Vec<f64> = play.iter().map(|row| row.fps).collect();
        fps.sort_by(f64::total_cmp);
        output.push(format!(
            "FPS while driving: median {:.0}, lowest {:.0}",
            fps[fps.len() / 2],
            fps[0]
        ));
    }
    if drops.is_empty() {
        output.push(format!(
            "\nNO DROPS: the FPS never went under {:.0} while you drove with the game in front.",
            SLOW_FPS
        ));
    } else {
        append_drop_summary(&mut output, &drops, &play);
    }
    if !background.is_empty() {
        output.push(format!(
            "\n{} s under {:.0} FPS with the game in the BACKGROUND: that is Windows power throttling (EcoQoS), not the game - see the powercfg command from 2026-11-01.",
            background.len(),
            SLOW_FPS
        ));
    }
    output.join("\n")
}

fn append_drop_summary(output: &mut Vec<String>, drops: &[&Row], play: &[&Row]) {
    let busy = drops
        .iter()
        .filter(|row| row.top_thread_pct >= BUSY_PERCENT)
        .count();
    let idle = drops
        .iter()
        .filter(|row| row.top_thread_pct < IDLE_PERCENT)
        .count();
    output.push(format!(
        "\n{} s under {:.0} FPS while driving in front:",
        drops.len(),
        SLOW_FPS
    ));
    output.push(format!(
        "  {busy:4} s CPU-BOUND - the main thread maxed out (too much work per frame)"
    ));
    output.push(format!(
        "  {idle:4} s WAITING  - the main thread mostly idle (driver / iGPU / Windows stall)"
    ));
    output.push(format!("  {:4} s in between", drops.len() - busy - idle));

    let drops_len = drops.len() as f64;
    let cars_d = drops.iter().map(|row| row.vehicles).sum::<f64>() / drops_len;
    let ok: Vec<&&Row> = play.iter().filter(|row| row.fps >= SLOW_FPS).collect();
    let cars_ok = average(ok.iter().map(|row| row.vehicles));
    output.push(format!(
        "  cars around you: {:.0} during drops vs {:.0} otherwise",
        cars_d, cars_ok
    ));
    for (key, name) in [("gpu_rtx", "RTX 3050"), ("gpu_intel", "Intel iGPU")] {
        let during = average(drops.iter().map(|row| gpu_value(row, key)));
        let otherwise = average(ok.iter().map(|row| gpu_value(row, key)));
        output.push(format!(
            "  {name} 3D load: {:.0} % during drops vs {:.0} % otherwise",
            during, otherwise
        ));
    }
    let spans = drop_spans(play);
    let mut when = spans
        .iter()
        .take(20)
        .map(|(start, end)| {
            if start == end {
                start.clone()
            } else {
                format!("{start}-{end}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    if spans.len() > 20 {
        when.push_str(" ...");
    }
    output.push(format!("  when: {when}"));
}

fn gpu_value(row: &Row, key: &str) -> f64 {
    match key {
        "gpu_rtx" => row.gpu_rtx,
        _ => row.gpu_intel,
    }
}

fn average(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, count) = values.fold((0.0, 0usize), |(sum, count), value| {
        (sum + value, count + 1)
    });
    if count == 0 {
        0.0
    } else {
        sum / count as f64
    }
}

fn drop_spans(play: &[&Row]) -> Vec<(String, String)> {
    let mut spans = Vec::new();
    let mut start = None;
    let mut previous: Option<Row> = None;
    for row in play {
        let low = row.fps < SLOW_FPS;
        if low && start.is_none() {
            start = Some((*row).clone());
        }
        if !low {
            if let Some(begin) = start.take() {
                if let Some(end) = previous.as_ref() {
                    spans.push((begin.time, end.time.clone()));
                }
            }
        }
        previous = Some((*row).clone());
    }
    if let (Some(begin), Some(end)) = (start, previous) {
        spans.push((begin.time, end.time));
    }
    spans
}
