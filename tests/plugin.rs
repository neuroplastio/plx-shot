//! plx-shot as a person and as plx run it, without plx.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A directory for one test, which plx-shot runs in with nothing of ours in
/// its environment.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }

    fn shot(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_plx-shot"))
            .args(args)
            .env_clear()
            .envs(env.iter().copied())
            .current_dir(&self.0)
            .output()
            .unwrap()
    }

    fn files(&self) -> usize {
        fs::read_dir(&self.0).unwrap().count()
    }
}

fn text(b: &[u8]) -> &str {
    std::str::from_utf8(b).unwrap()
}

#[test]
fn help_version_and_render_need_no_plx() {
    let dir = Dir::new("offline");
    let cli = ("PLX_ENTRYPOINT", "cli");
    for (args, says) in [
        (&["--help"][..], "plx shot [<pane>]"),
        (&["--version"], "plx-shot "),
    ] {
        for env in [&[][..], &[cli]] {
            let out = dir.shot(args, env);
            assert!(out.status.success() && text(&out.stdout).contains(says));
        }
    }
    let cells = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cells.vt");
    let out = dir.shot(&["render", cells, "72", "18", "cells.png"], &[]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        fs::read(dir.0.join("cells.png"))
            .unwrap()
            .starts_with(b"\x89PNG")
    );
}

#[test]
fn wrong_arguments_ask_for_nothing() {
    let dir = Dir::new("arguments");
    for (args, says) in [
        (&["--scale", "5"][..], "not from 0.5 to 4"),
        (&["--scale=NaN"], "not from 0.5 to 4"),
        (&["-o"], "-o needs a value"),
        (&["--wide"], "no flag --wide"),
        (&["a", "b"], "one pane at a time"),
    ] {
        let out = dir.shot(args, &[("PLX_BIN", "/nonexistent/plx")]);
        let said = text(&out.stderr);
        assert!(!out.status.success() && said.contains(says), "{said}");
    }
}

#[test]
fn a_request_is_made_once() {
    let dir = Dir::new("once");
    let out = dir.shot(&["p-1"], &[]);
    let said = text(&out.stderr);
    assert!(
        !out.status.success() && said.contains("run it as plx shot"),
        "{said}"
    );

    let plx = dir.0.join("plx");
    fs::write(&plx, "#!/bin/sh\necho \"$@\" >>asked\n").unwrap();
    fs::set_permissions(&plx, fs::Permissions::from_mode(0o700)).unwrap();
    let out = dir.shot(&["p-1"], &[("PLX_BIN", plx.to_str().unwrap())]);
    let said = text(&out.stderr);
    assert!(
        !out.status.success() && said.starts_with("plx shot: "),
        "{said}"
    );
    assert_eq!(
        fs::read_to_string(dir.0.join("asked"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    assert_eq!(dir.files(), 2, "only the stand-in and its log");
}

#[test]
fn the_manifest_says_what_it_is() {
    let dir = Dir::new("manifest");
    let out = dir.shot(&[], &[("PLX_ENTRYPOINT", "manifest")]);
    assert!(out.status.success());
    // What a release declares (plx.plugin.json) is what the binary says.
    let declared: serde_json::Value =
        serde_json::from_str(include_str!("../plx.plugin.json")).unwrap();
    let says = |key: &str, list: bool, values: &[serde_json::Value]| {
        let mut part = Vec::new();
        rmp::encode::write_str(&mut part, key).unwrap();
        if list {
            rmp::encode::write_array_len(&mut part, values.len() as u32).unwrap();
        }
        for value in values {
            rmp::encode::write_str(&mut part, value.as_str().unwrap()).unwrap();
        }
        assert!(out.stdout.windows(part.len()).any(|w| w == part), "{key}");
    };
    for key in ["id", "title", "summary", "icon", "api"] {
        says(key, false, std::slice::from_ref(&declared[key]));
    }
    says("scopes", true, declared["scopes"].as_array().unwrap());
    let out = dir.shot(&[], &[("PLX_ENTRYPOINT", "controller")]);
    let said = text(&out.stderr);
    assert!(
        !out.status.success() && said.contains("can't start"),
        "{said}"
    );
}
