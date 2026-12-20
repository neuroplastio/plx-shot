//! The controller: one process beside each plxd, with the renderer warm,
//! that answers `plx shot`.

use plx::{Controller, Error, ErrorKind, Request};

use crate::message::{Ask, Shot};
use crate::shot::Shooter;
use crate::spool::Spool;

/// Serves the plxd that started this process, until that ends it.
pub fn run(plx: Controller) -> Result<(), Error> {
    let mut shooter = Shooter::new();
    let mut spool = Spool::default();
    plx.serve(|request| {
        spool.sweep();
        shoot(request, &mut shooter, &mut spool)
    })
}

/// Takes the picture a request asks for.
fn shoot(
    request: &mut Request,
    shooter: &mut Shooter,
    spool: &mut Spool,
) -> Result<Vec<u8>, String> {
    let ask = Ask::decode(request.payload()).ok_or(OTHER)?;
    let frame = request
        .read_frame(ask.pane.as_deref())
        .map_err(|e| refusal(e.kind(), &e.to_string()))?;
    let picture = shooter.shoot(
        frame.cols.into(),
        frame.rows.into(),
        &frame.bytes,
        ask.scale,
    )?;
    let file = spool.put(&picture.png()?)?;
    let pane = frame.pane;
    Ok(Shot { pane, file }.encode())
}

/// For an ask of a `plx shot` that isn't this one's.
const OTHER: &str =
    "the plx-shot that plx runs is another version: run plx daemon restart, which keeps your panes";

/// What a person can do about a pane that can't be read, or what plx said.
fn refusal(kind: ErrorKind, said: &str) -> String {
    match kind {
        ErrorKind::NotGranted => {
            "plx-shot may not read panes yet: plx plugin allow shot panes.read".into()
        }
        ErrorKind::NoPane => "not run in a pane: name the pane to shoot".into(),
        ErrorKind::OtherNode => "the pane is on another machine; shoot it there".into(),
        _ => said.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_says_what_to_do() {
        for (kind, want) in [
            (ErrorKind::NotGranted, "plx plugin allow shot panes.read"),
            (ErrorKind::NoPane, "name the pane"),
            (ErrorKind::OtherNode, "another machine"),
            (ErrorKind::NotFound, "what plx said"),
        ] {
            let got = refusal(kind, "what plx said");
            assert!(got.contains(want), "{kind:?}: {got}");
        }
    }
}
