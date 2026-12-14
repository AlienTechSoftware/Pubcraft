//! Opening Microsoft Publisher's own `.pub` files.
//!
//! The format is not documented. What is known here was found by making files in Publisher, one
//! feature at a time, and looking at what each changed; `docs/pub-format.md` writes it down. The
//! drawing records are Office's, whose format Microsoft publishes ([MS-ODRAW]).
//!
//! A file holds streams: the `Contents` say which pages there are and which objects are on them, the
//! words are in [`quill`], and what shapes look like and where they are is in [`escher`].

mod build;
mod escher;
mod forms;
mod looks;
mod quill;
mod tagged;
mod words;

use craft_cfb::CompoundFile;

use crate::model::{Publication, Rgba};
use tagged::{Fields, index, sized, u16_at, u32_at};

/// Most of one stream that is read.
const MAX_STREAM: u64 = 1 << 30;
const MAX_CHUNKS: usize = 1 << 20;

/// The colours of the publication's scheme, which other colours name by their place.
#[derive(Clone, Copy, Debug)]
struct Colors([Rgba; 8]);

impl Default for Colors {
    fn default() -> Self {
        let mut c = [[0, 0, 0, 255]; 8];
        c[7] = [255; 4];
        Self(c)
    }
}

fn bgr(v: u32) -> Rgba {
    let [r, g, b, _] = v.to_le_bytes();
    [r, g, b, 255]
}

impl Colors {
    /// `None` for no colour.
    fn get(&self, v: u32) -> Option<Rgba> {
        match v >> 24 {
            0xff => None,
            0x08 => self.0.get(index(v & 0xff)).copied(),
            _ => Some(bgr(v)),
        }
    }
}

/// The `Contents` stream: numbered objects, each a block of values.
struct Contents<'a> {
    data: &'a [u8],
    /// What each object is and where it is.
    chunks: Vec<Option<(u32, usize)>>,
}

impl<'a> Contents<'a> {
    fn read(data: &'a [u8]) -> Option<Self> {
        let list = Fields::read(sized(data, index(u32_at(data, 0x1a)?))?);
        let chunks = list.blocks(3).iter().take(MAX_CHUNKS).map(|c| Some((c.num(2)?, index(c.num(4)?)))).collect();
        Some(Self { data, chunks })
    }

    fn kind(&self, n: u32) -> Option<u32> {
        self.chunks.get(index(n)).copied().flatten().map(|c| c.0)
    }

    fn fields(&self, n: u32) -> Fields<'a> {
        let at = self.chunks.get(index(n)).copied().flatten().map(|c| c.1);
        at.filter(|at| *at > 0).and_then(|at| sized(self.data, at)).map(Fields::read).unwrap_or_default()
    }

    fn first(&self, kind: u32) -> Option<u32> {
        self.chunks.iter().position(|c| c.is_some_and(|c| c.0 == kind)).and_then(|n| u32::try_from(n).ok())
    }
}

/// The publication in the bytes of a `.pub` file.
pub fn read(bytes: &[u8]) -> Result<Publication, String> {
    let damaged = || "The Publisher file is damaged and cannot be read.".to_owned();
    let file = CompoundFile::open(bytes).map_err(|_| damaged())?;
    if !file.has_stream("Contents") || !file.has_stream("Quill/QuillSub/CONTENTS") {
        return Err("This is not a Microsoft Publisher publication.".to_owned());
    }
    let stream = |path: &str| file.read_path_capped(path, MAX_STREAM).map_err(|_| damaged());
    let contents = stream("Contents")?;
    if u16_at(&contents, 0) != Some(0xace8) || u16_at(&contents, 2) != Some(0x2c) {
        return Err(
            "This file was saved by Publisher 2000 or older, in a format Pubcraft cannot read. Open it in a newer Publisher, save it again, and open that."
                .to_owned(),
        );
    }
    let quill = stream("Quill/QuillSub/CONTENTS")?;
    let shapes = stream("Escher/EscherStm").unwrap_or_default();
    let pictures = stream("Escher/EscherDelayStm").unwrap_or_default();
    build::publication(&Contents::read(&contents).ok_or_else(damaged)?, &quill, &shapes, &pictures).ok_or_else(damaged)
}
