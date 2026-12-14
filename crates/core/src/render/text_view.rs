//! Where the text being edited is: its layout and how that maps to the page.

use std::rc::Rc;

use kurbo::{Affine, Point, Rect};

use super::{Chain, Renderer, cell_text, frame_transform, object_transform, shape_geometry};
use crate::layout::Frame;
use crate::model::*;

/// Editable text as drawn in one object.
#[derive(Clone, Debug)]
pub struct TextView {
    pub chain: Rc<Chain>,
    /// This object's frame in the chain's layout.
    pub frame: usize,
    /// From the frame's own points to the page.
    pub to_page: Affine,
    /// The frame's size.
    pub size: [f32; 2],
}

impl TextView {
    /// The byte of the story nearest to a page point.
    pub fn hit(&self, p: [f32; 2]) -> usize {
        let q = self.to_page.inverse() * Point::new(f64::from(p[0]), f64::from(p[1]));
        self.chain.layout.hit(self.frame, q.x as f32, q.y as f32).unwrap_or(0)
    }

    /// A rectangle of the frame as four corners on the page.
    pub fn corners(&self, r: [f32; 4]) -> [[f32; 2]; 4] {
        let r = Rect::new(f64::from(r[0]), f64::from(r[1]), f64::from(r[0] + r[2]), f64::from(r[1] + r[3]));
        [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)].map(|p| {
            let q = self.to_page * Point::from(p);
            [q.x as f32, q.y as f32]
        })
    }

    /// The caret before byte `at` as a line on the page, when it is in this frame.
    pub fn caret(&self, at: usize) -> Option<[[f32; 2]; 2]> {
        let (i, x) = self.chain.layout.caret(at)?;
        let l = &self.chain.layout.lines[i];
        if l.frame != self.frame {
            return None;
        }
        let c = self.corners([x, l.top, 0.0, l.height]);
        Some([c[0], c[3]])
    }

    /// What `range` covers in this frame, as four-cornered patches on the page.
    pub fn patches(&self, range: std::ops::Range<usize>) -> Vec<[[f32; 2]; 4]> {
        self.bars(range).into_iter().map(|r| self.corners(r)).collect()
    }

    /// Lines under `range`, for marking a misspelled word.
    pub fn underlines(&self, range: std::ops::Range<usize>) -> Vec<[[f32; 2]; 2]> {
        self.bars(range)
            .into_iter()
            .map(|r| {
                let c = self.corners(r);
                [c[3], c[2]]
            })
            .collect()
    }

    fn bars(&self, range: std::ops::Range<usize>) -> Vec<[f32; 4]> {
        let mut out: Vec<[f32; 4]> = Vec::new();
        for l in self.chain.layout.frame_lines(self.frame) {
            if l.range.end <= range.start || l.range.start >= range.end {
                continue;
            }
            let mut run: Option<(f32, f32)> = None;
            let mut stops: Vec<_> = l.stops.iter().filter(|s| s.at < range.end && s.end > range.start).collect();
            stops.sort_by(|a, b| a.x.total_cmp(&b.x));
            for s in stops {
                match &mut run {
                    Some((_, hi)) if s.x <= *hi + 0.5 => *hi = hi.max(s.x + s.width),
                    _ => {
                        if let Some((a, b)) = run.replace((s.x, s.x + s.width)) {
                            out.push([a, l.top, b - a, l.height]);
                        }
                    }
                }
            }
            match run {
                Some((a, b)) => out.push([a, l.top, b - a, l.height]),
                // A selected empty line still shows.
                None => out.push([l.x, l.top, 4.0, l.height]),
            }
        }
        out
    }
}

impl Renderer<'_> {
    /// The text of `o`, or of one of its table cells, laid out as it is drawn.
    pub fn text_view(&self, o: &PubObject, page: usize, above: &[PubObject], cell: Option<(usize, usize)>) -> Option<TextView> {
        let [_, _, w, h] = o.rect_pt;
        let place = object_transform(o);
        let raw = self.opts.raw == Some(o.id);
        match &o.kind {
            PubObjectKind::TextBox(tb) => {
                let (chain, frame) = self.box_layout(o, page, above)?;
                let size = if tb.rich.direction == TextFlowDirection::Horizontal { [w, h] } else { [h, w] };
                Some(TextView { chain, frame, to_page: place * frame_transform(tb.rich.direction, w, h), size })
            }
            PubObjectKind::Shape(s) => {
                let tb = s.style.text.as_deref()?;
                let r = shape_geometry(s, w, h).text_rect;
                let (w, h) = (r.width() as f32, r.height() as f32);
                let chain = Rc::new(self.compose(tb, &[Frame::of_box(tb, w, h)], page, raw, vec![o.id]));
                let to_page = place * Affine::translate(r.origin().to_vec2()) * frame_transform(tb.rich.direction, w, h);
                Some(TextView { chain, frame: 0, to_page, size: [w, h] })
            }
            PubObjectKind::Table(t) => {
                let (r, c) = cell?;
                let [x, y, w, h] = crate::hit::cell_rect(t, [w, h], r, c)?;
                let tb = table_cell(t, r, c)?;
                let chain = Rc::new(self.compose(&tb, &[Frame::of_box(&tb, w, h)], page, raw, vec![o.id]));
                let to_page = place * Affine::translate((f64::from(x), f64::from(y))) * frame_transform(tb.rich.direction, w, h);
                Some(TextView { chain, frame: 0, to_page, size: [w, h] })
            }
            _ => None,
        }
    }
}

/// A table cell as the text box it is drawn as.
pub fn table_cell(t: &TableData, r: usize, c: usize) -> Option<TextBoxData> {
    let text = t.cells.get(r)?.get(c)?;
    let st = t.layout.cells.iter().find(|s| (s.0, s.1) == (r, c)).map(|s| &s.2);
    Some(cell_text(t, text, st, t.header_row && r == 0))
}
