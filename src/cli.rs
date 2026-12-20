//! `plx shot`: asks the controller for a picture and saves it.

use std::fs;
use std::path::PathBuf;

use plx::{AskError, Client, Reason};

use crate::message::{Ask, Shot};
use crate::shot::{MAX_SCALE, MIN_SCALE};
use crate::spool;

const USAGE: &str = "\
Saves a picture of a pane as a PNG, and prints the file's name.

    plx shot [<pane>] [-o file.png] [--scale S]

<pane> is a pane's id or name, the one this runs in when left out. From a
pane, that is one it can read: itself, its sidecars, its child pods.

-o, --output  the file to write (default <pane id>.png)
--scale       how large: 1 by default, 0.5 to 4
--version     which plx-shot this is
";

/// What the build calls itself (scripts/release), or what a build of one's own
/// does.
const VERSION: &str = match option_env!("PLX_SHOT_VERSION") {
    Some(v) => v,
    None => "from source",
};

pub fn run(plx: &mut Client, args: &[String]) -> Result<(), String> {
    let mut pane = None;
    let mut out = None;
    let mut scale = 1.0;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let (flag, joined) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with('-') => (f, Some(v.to_string())),
            _ => (arg.as_str(), None),
        };
        let mut value = || {
            joined
                .clone()
                .or_else(|| args.next().cloned())
                .ok_or(format!("{flag} needs a value"))
        };
        match flag {
            "-h" | "--help" | "help" => {
                print!("{USAGE}");
                return Ok(());
            }
            "--version" => {
                println!("plx-shot {VERSION} · hotty {}", hotty::VERSION);
                return Ok(());
            }
            "-o" | "--output" => out = Some(PathBuf::from(value()?)),
            "--scale" => {
                let s = value()?;
                scale = s
                    .parse()
                    .ok()
                    .filter(|s| (MIN_SCALE..=MAX_SCALE).contains(s))
                    .ok_or(format!("--scale {s}: not from {MIN_SCALE} to {MAX_SCALE}"))?;
            }
            _ if flag.starts_with('-') => return Err(format!("no flag {flag} (plx shot --help)")),
            _ if pane.is_some() => return Err(format!("one pane at a time, not {arg} too")),
            _ => pane = Some(arg.clone()),
        }
    }

    let ask = Ask {
        pane: pane.filter(|p| !p.is_empty()),
        scale,
    };
    let answer = plx.ask(ask.encode()).map_err(unanswered)?;
    let shot = Shot::decode(&answer.reply).ok_or("an answer that makes no sense")?;
    let out = match out {
        Some(out) => out,
        None => named(&shot.pane)?,
    };
    let png = spool::take(&shot.file)?;
    fs::write(&out, png).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("{}", out.display());
    Ok(())
}

/// The file a picture of `pane` goes to, here.
fn named(pane: &str) -> Result<PathBuf, String> {
    if pane.is_empty() || pane.contains(|c: char| c == '/' || c.is_control()) {
        return Err(format!(
            "no file can be named after the pane {pane:?}: use -o"
        ));
    }
    Ok(format!("{pane}.png").into())
}

/// Why there is no picture. Nothing is asked again: that is the person's to do.
fn unanswered(why: AskError) -> String {
    match why {
        AskError::NotDelivered {
            why: Reason::NoController,
            ..
        } => "plx isn't running plx-shot: after installing or updating it, run plx daemon restart, which keeps your panes".into(),
        AskError::NotDelivered {
            why: Reason::NotStarted(_),
            ..
        } => format!("{why} (run it as plx shot)"),
        _ => why.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_named_after_its_pane() {
        assert_eq!(named("p-1").unwrap(), PathBuf::from("p-1.png"));
        for pane in ["", "/p", "../p", "p\n"] {
            assert!(named(pane).is_err(), "{pane:?}");
        }
    }
}
