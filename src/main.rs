//! plx-shot: `plx shot`, a picture of a pane.

mod cli;
mod controller;
mod message;
mod paint;
mod shot;
mod spool;
mod sprites;
mod text;
mod vt;

use std::process::ExitCode;

use plx::{Plugin, Scope};

fn main() -> ExitCode {
    Plugin::new("neuroplastio/shot")
        .title("Shot")
        .summary("Save a picture of a pane: plx shot")
        .description(
            "Saves a PNG of a pane, its cells and its program's HOTTY surfaces, with nothing on the screen read.",
        )
        .icon("camera")
        .scope(Scope::PanesRead)
        .controller(controller::run)
        .run(|mut plx| {
            let args: Vec<String> = std::env::args().skip(1).collect();
            let done = match args.first().map(String::as_str) {
                Some("render") => render(&args[1..]),
                _ => cli::run(&mut plx, &args),
            };
            match done {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("plx shot: {e}");
                    ExitCode::FAILURE
                }
            }
        })
}

/// `render <frame> <cols> <rows> <out.png> [scale]`: a frame file's picture.
fn render(args: &[String]) -> Result<(), String> {
    let [frame, cols, rows, out, rest @ ..] = args else {
        return Err("usage: plx-shot render <frame> <cols> <rows> <out.png> [scale]".into());
    };
    let number = |s: &String| s.parse::<usize>().map_err(|e| format!("{s}: {e}"));
    let scale = match rest.first() {
        Some(s) => s.parse::<f32>().map_err(|e| format!("{s}: {e}"))?,
        None => 1.0,
    };
    let bytes = std::fs::read(frame).map_err(|e| format!("{frame}: {e}"))?;
    let picture = shot::Shooter::new().shoot(number(cols)?, number(rows)?, &bytes, scale)?;
    std::fs::write(out, picture.png()?).map_err(|e| format!("{out}: {e}"))
}
