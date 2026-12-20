//! What `plx shot` and its controller say to each other, a msgpack map each
//! way. plx carries them unread. Both are plx-shot, though the controller can
//! be an older one that still runs, so neither reads what it doesn't know.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use rmp::{decode, encode};

/// What `plx shot` asks for.
#[derive(Debug, PartialEq)]
pub struct Ask {
    /// The pane's id or name, or none for the one `plx shot` runs in.
    pub pane: Option<String>,
    pub scale: f32,
}

/// What the controller answers.
#[derive(Debug, PartialEq)]
pub struct Shot {
    /// The pane's id.
    pub pane: String,
    /// Where the picture waits, in the controller's spool.
    pub file: PathBuf,
}

impl Ask {
    pub fn encode(&self) -> Vec<u8> {
        let mut b = Vec::new();
        map(&mut b, 1 + u32::from(self.pane.is_some()));
        if let Some(pane) = &self.pane {
            str(&mut b, "pane");
            str(&mut b, pane);
        }
        str(&mut b, "scale");
        encode::write_f64(&mut b, self.scale.into()).expect(MEMORY);
        b
    }

    /// None for what is no `Ask`.
    pub fn decode(b: &[u8]) -> Option<Ask> {
        let (mut pane, mut scale) = (None, None);
        fields(b, |key, b| match key {
            "pane" => once(&mut pane, read_str(b)?.to_string()),
            "scale" => once(&mut scale, decode::read_f64(b).ok()? as f32),
            _ => None,
        })?;
        Some(Ask {
            pane,
            scale: scale?,
        })
    }
}

impl Shot {
    pub fn encode(&self) -> Vec<u8> {
        let mut b = Vec::new();
        map(&mut b, 2);
        str(&mut b, "pane");
        str(&mut b, &self.pane);
        str(&mut b, "file");
        encode::write_bin(&mut b, self.file.as_os_str().as_bytes()).expect(MEMORY);
        b
    }

    /// None for what is no `Shot`.
    pub fn decode(b: &[u8]) -> Option<Shot> {
        let (mut pane, mut file) = (None, None);
        fields(b, |key, b| match key {
            "pane" => once(&mut pane, read_str(b)?.to_string()),
            "file" => {
                let n = decode::read_bin_len(b).ok()? as usize;
                let (path, rest) = b.split_at_checked(n)?;
                *b = rest;
                once(&mut file, OsStr::from_bytes(path).into())
            }
            _ => None,
        })?;
        Some(Shot {
            pane: pane?,
            file: file?,
        })
    }
}

const MEMORY: &str = "memory takes every write";

fn map(b: &mut Vec<u8>, n: u32) {
    encode::write_map_len(b, n).expect(MEMORY);
}

fn str(b: &mut Vec<u8>, s: &str) {
    encode::write_str(b, s).expect(MEMORY);
}

fn read_str<'a>(b: &mut &'a [u8]) -> Option<&'a str> {
    let (s, rest) = decode::read_str_from_slice(*b).ok()?;
    *b = rest;
    Some(s)
}

/// Sets a field, or is none when it has been set: a map has each key once.
fn once<T>(field: &mut Option<T>, value: T) -> Option<()> {
    field.replace(value).is_none().then_some(())
}

/// Reads all of `b` as one map, each value by `each`.
fn fields(mut b: &[u8], mut each: impl FnMut(&str, &mut &[u8]) -> Option<()>) -> Option<()> {
    for _ in 0..decode::read_map_len(&mut b).ok()? {
        let key = read_str(&mut b)?;
        each(key, &mut b)?;
    }
    b.is_empty().then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_reads_what_the_other_wrote() {
        for pane in [None, Some("build é".to_string())] {
            let ask = Ask { pane, scale: 1.5 };
            assert_eq!(Ask::decode(&ask.encode()), Some(ask));
        }
        let shot = Shot {
            pane: "p-1".into(),
            file: OsStr::from_bytes(b"/run/\xff/1.png").into(),
        };
        assert_eq!(Shot::decode(&shot.encode()), Some(shot));
    }

    #[test]
    fn anything_else_is_neither() {
        let ask = Ask {
            pane: Some("p-1".into()),
            scale: 1.0,
        }
        .encode();
        for n in 0..ask.len() {
            assert_eq!(Ask::decode(&ask[..n]), None, "{n} bytes");
        }
        for b in [
            &b"p-1"[..],
            b"\x80",
            b"\x81\xa5scale\xa1x",
            b"\x81\xa5other\x01",
            // A name of 4 GiB, and a map of 4 billion.
            b"\x81\xa4pane\xdb\xff\xff\xff\xff",
            b"\xdf\xff\xff\xff\xff",
            &[&ask[..], b"\xc0"].concat(),
        ] {
            assert_eq!(Ask::decode(b), None, "{b:x?}");
            assert_eq!(Shot::decode(b), None, "{b:x?}");
        }
        assert_eq!(Shot::decode(b"\x81\xa4file\xc6\xff\xff\xff\xff/"), None);

        // A field twice, each time as it may be.
        let scale = b"\xa5scale\xcb\x3f\xf0\0\0\0\0\0\0";
        assert!(Ask::decode(&[b"\x81", &scale[..]].concat()).is_some());
        let (pane, file) = (&b"\xa4pane\xa1p"[..], &b"\xa4file\xc4\x01/"[..]);
        assert!(Shot::decode(&[b"\x82", pane, file].concat()).is_some());
        for twice in [
            [b"\x82", &scale[..], scale].concat(),
            [b"\x83", &scale[..], pane, pane].concat(),
            [b"\x83", pane, file, pane].concat(),
            [b"\x83", pane, file, file].concat(),
        ] {
            assert_eq!(Ask::decode(&twice), None, "{twice:x?}");
            assert_eq!(Shot::decode(&twice), None, "{twice:x?}");
        }
    }
}
