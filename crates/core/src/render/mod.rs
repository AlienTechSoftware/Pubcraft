//! Turns a publication's pages into [`Scene`]s.

mod borders;
mod effects;
mod text_view;

pub use text_view::{TextView, table_cell};

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use chrono::{DateTime, Local};
use craft_drawingml::preset::{self, FillMode, Geometry};
use craft_drawingml::warp::{self, WarpLine};
use kurbo::{Affine, BezPath, ParamCurve as _, PathSeg, Point, Rect, Shape as _, Vec2};

use crate::fields::FieldContext;
use crate::layout::{self, CharStyle, Exclusion, Frame, GlyphRun, Layout, Line, Story};
use crate::model::*;
use crate::picture;
use crate::reading::{self, Headings, Meaning, Paragraph};
use crate::scene::{Group, Node, Paint, Scene, Stroke, rect_path, run_outline};
use crate::{blocks, drawing};

/// Longest chain of linked text boxes.
const MAX_CHAIN: usize = 1000;
/// How far a background reaches past the page.
const BLEED_ROOM: f32 = 72.0;

#[derive(Clone, Debug)]
pub struct RenderOptions {
    /// The merge record to fill in.
    pub record: Option<usize>,
    pub now: DateTime<Local>,
    /// Show the codes of this text box's story instead of their values, because it is being edited.
    pub raw: Option<u64>,
    /// Draw what only helps on screen: empty picture frames.
    pub on_screen: bool,
    /// How far a picture behind a page reaches over its edges, to be cut off.
    pub bleed: f32,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self { record: None, now: Local::now(), raw: None, on_screen: false, bleed: 0.0 }
    }
}

impl RenderOptions {
    pub fn print(record: Option<usize>) -> Self {
        Self { record, ..Self::default() }
    }
}

/// A story laid out through its linked boxes.
#[derive(Debug)]
pub struct Chain {
    pub boxes: Vec<u64>,
    /// The story as laid out, its field codes replaced.
    pub text: String,
    /// The parts of it in a language of their own.
    pub languages: Vec<(std::ops::Range<usize>, String)>,
    pub layout: Layout,
}

pub struct Renderer<'a> {
    doc: &'a Publication,
    opts: RenderOptions,
    chains: RefCell<HashMap<u64, Rc<Chain>>>,
    /// Each object's page, for links between pages.
    home: HashMap<u64, usize>,
    headings: std::cell::OnceCell<Headings>,
}

impl<'a> Renderer<'a> {
    pub fn new(doc: &'a Publication, opts: RenderOptions) -> Self {
        let home = doc.pages.iter().enumerate().flat_map(|(i, p)| p.objects.iter().map(move |o| (o.id, i))).collect();
        Self { doc, opts, chains: RefCell::default(), home, headings: std::cell::OnceCell::new() }
    }

    fn fields(&self, page: usize) -> FieldContext<'_> {
        FieldContext { publication: self.doc, page, record: self.opts.record, now: self.opts.now }
    }

    pub fn page(&self, index: usize) -> Scene {
        let size = self.doc.page_dims_pt();
        let mut nodes = Vec::new();
        if let Some(page) = self.doc.pages.get(index) {
            let master = page.master_id.filter(|_| !page.hide_master).and_then(|id| self.doc.masters.iter().find(|m| m.id == id));
            match master {
                // A page shows its master's where it has none.
                Some(m) if page.background.is_paper() && page.background_fill.is_none() => {
                    self.background(m.background, m.background_fill.as_ref(), size, &mut nodes);
                }
                _ => self.background(page.background, page.background_fill.as_ref(), size, &mut nodes),
            }
            if let Some(master) = master {
                self.master_nodes(master, index, size, &mut nodes);
            }
            for (i, o) in page.objects.iter().enumerate() {
                nodes.extend(self.object(o, index, &page.objects[i + 1..]));
            }
        }
        Scene { size, nodes }
    }

    /// A master page by itself, for editing it.
    pub fn master(&self, index: usize) -> Scene {
        let size = self.doc.page_dims_pt();
        let mut nodes = Vec::new();
        if let Some(m) = self.doc.masters.get(index) {
            self.background(m.background, m.background_fill.as_ref(), size, &mut nodes);
            self.master_nodes(m, self.doc.active_page, size, &mut nodes);
        }
        Scene { size, nodes }
    }

    fn background(&self, color: PageBackground, fill: Option<&FillStyle>, [w, h]: [f32; 2], out: &mut Vec<Node>) {
        // Past the edges too, for a page printed with a bleed.
        let m = if self.opts.on_screen { 0.0 } else { BLEED_ROOM };
        let path = rect_path(-m, -m, w + 2.0 * m, h + 2.0 * m);
        let plain = match color {
            c if c.is_paper() => None,
            PageBackground::Solid(c) => Some(Paint::Solid(c)),
            PageBackground::TopGradient(a, b) => Some(linear(90.0, &two(a, b), [0.0, 0.0, w, h])),
        };
        if plain.is_some() {
            out.push(Node::Path { path: path.clone(), fill: plain, even_odd: false, stroke: None });
        }
        if let Some(f) = fill {
            let b = match f {
                FillStyle::Picture { tile: false, .. } if self.opts.bleed.is_finite() => self.opts.bleed.clamp(0.0, BLEED_ROOM),
                _ => 0.0,
            };
            fill_nodes(f, &path, false, [-b, -b, w + 2.0 * b, h + 2.0 * b], out);
        }
    }

    fn master_nodes(&self, m: &MasterPage, page: usize, [w, h]: [f32; 2], out: &mut Vec<Node>) {
        // The same on every page, so not read out on each.
        let start = out.len();
        for (i, o) in m.objects.iter().enumerate() {
            out.extend(self.object(o, page, &m.objects[i + 1..]));
        }
        for n in &mut out[start..] {
            if let Node::Group(g) = n
                && g.meaning != Some(Meaning::Echo)
            {
                g.meaning = Some(Meaning::Decor);
            }
        }
        let grey = [110, 118, 122, 255];
        let mg = self.doc.margins;
        let wide = (w - mg.left - mg.right).max(10.0);
        let mut band = |y: f32, text: &str, align, valign| {
            let o = blocks::label([mg.left, y, wide, 14.0], text, 8.5, grey, align, valign);
            let mut nodes = self.object(&o, page, &[]);
            for n in &mut nodes {
                if let Node::Group(g) = n {
                    g.meaning = Some(Meaning::Decor);
                }
            }
            out.extend(nodes);
        };
        if !m.header_text.is_empty() {
            band(14.0, &m.header_text, TextAlign::Right, VAlign::Top);
        }
        let number = format!("Page <<{}>>", crate::fields::PAGE_NUMBER);
        let foot = match (m.footer_text.is_empty(), m.show_page_number) {
            (true, false) => return,
            (true, true) => number,
            (false, false) => m.footer_text.clone(),
            (false, true) => format!("{}   \u{2022}   {number}", m.footer_text),
        };
        band(h - 26.0, &foot, TextAlign::Center, VAlign::Bottom);
    }

    /// The nodes of one object. `above` are the objects in front of it, which its text may wrap
    /// around.
    pub fn object(&self, o: &PubObject, page: usize, above: &[PubObject]) -> Vec<Node> {
        let [x, y, w, h] = o.rect_pt;
        if !o.visible || ![x, y, w, h].iter().all(|v| v.is_finite() && v.abs() < 1.0e5) || w < 0.0 || h < 0.0 {
            return Vec::new();
        }
        let place = Affine::translate((f64::from(x), f64::from(y)));
        let mut art = Vec::new();
        let mut words = Vec::new();
        match &o.kind {
            PubObjectKind::TextBox(tb) => {
                self.text_box(o, tb, &mut art);
                words = self.box_text(o, tb, page, above);
            }
            PubObjectKind::Shape(s) => {
                let g = shape_geometry(s, w, h);
                shape_nodes(s, &g, o.props.line, [w, h], &mut art);
                if let Some(tb) = &s.style.text {
                    let r = g.text_rect;
                    let inner = self.loose_text(tb, r.width() as f32, r.height() as f32, page, Vec::new(), self.opts.raw == Some(o.id), o.id);
                    words.push(Node::Group(Group { transform: Affine::translate(r.origin().to_vec2()), ..Group::of(inner) }));
                }
            }
            PubObjectKind::Picture(p) => self.picture(o, p, page, &mut art, &mut words),
            PubObjectKind::Table(t) => self.table(t, [w, h], page, o.id, &mut art),
            PubObjectKind::WordArt(wa) => word_art(wa, w, h, &mut art),
            PubObjectKind::BuildingBlock(b) => {
                for part in blocks::parts(b, [0.0, 0.0, w, h]) {
                    art.extend(self.object(&part, page, &[]));
                }
            }
        }
        if let Some(b) = &o.props.border_art {
            match &b.pictures {
                Some(p) => {
                    if !art.is_empty() {
                        art = vec![effects::within(b.size, w, h, art)];
                    }
                    effects::border_pictures(b, p, w, h, &mut art);
                }
                None => border_art(b, w, h, &mut art),
            }
        }
        let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
        if (o.props.flip_h || o.props.flip_v) && !art.is_empty() {
            let flip = Affine::translate((cx, cy))
                * Affine::scale_non_uniform(if o.props.flip_h { -1.0 } else { 1.0 }, if o.props.flip_v { -1.0 } else { 1.0 })
                * Affine::translate((-cx, -cy));
            art = vec![Node::Group(Group { transform: flip, ..Group::of(art) })];
        }
        let props = &o.props;
        let inner = props.shadow.filter(|s| s.inner && s.color[3] > 0);
        if !art.is_empty() && (props.bevel.is_some() || props.solid.is_some() || inner.is_some()) {
            let shape = effects::silhouette(&art);
            // Its line lies over them.
            let at = art.iter().rposition(|n| !matches!(n, Node::Path { fill: None, .. })).map_or(0, |i| i + 1);
            let light = effects::lightness(&art);
            let over = props.bevel.as_ref().and_then(|b| effects::bevel(b, &shape, light)).into_iter();
            let over: Vec<Node> = over.chain(inner.map(|s| effects::inner_shadow(&s, &shape))).collect();
            art.splice(at..at, over);
            if let Some(s) = &props.solid {
                art = effects::solid(s, art, std::mem::take(&mut words), &shape, [w, h]);
            }
        }
        if props.soft_edge > 0.0 && !art.is_empty() {
            art = vec![Node::Group(Group { soft: props.soft_edge.min(200.0), ..Group::of(art) })];
        }
        art.extend(words);
        if art.is_empty() {
            return art;
        }
        if let Some(target) = o.props.link.as_ref().filter(|l| !l.trim().is_empty()) {
            art.push(Node::Link { rect: Rect::new(0.0, 0.0, f64::from(w), f64::from(h)), target: target.clone() });
        }
        let turn = if o.rotation_deg.is_finite() { f64::from(o.rotation_deg).to_radians() } else { 0.0 };
        let transform = place * Affine::rotate_about(turn, Point::new(cx, cy));

        let echo = |n: Node| match n {
            Node::Group(g) => Node::Group(Group { meaning: Some(Meaning::Echo), ..g }),
            n => n,
        };
        let mut out = Vec::new();
        let shadow = o.props.shadow.or_else(|| {
            o.shadow.then(|| match &o.kind {
                PubObjectKind::WordArt(wa) => Shadow::of(wa.shadow_color, 2.0, 2.0, 1.0),
                _ => Shadow::default(),
            })
        });
        let opacity = if o.opacity.is_finite() { o.opacity.clamp(0.0, 1.0) } else { 1.0 };
        if let Some(g) = o.props.glow.filter(|g| g.radius > 0.0) {
            out.push(echo(effects::glow(&g, 0.5, &art, transform, opacity)));
        }
        if let Some(s) = shadow.filter(|s| !s.inner) {
            out.extend(effects::shadow(&s, &art, [w, h], transform, opacity).into_iter().map(echo));
        }
        if let Some(r) = o.props.reflection_fade.filter(|_| o.props.reflection > 0.0) {
            // It stands on the outside of its line.
            let line = match &o.kind {
                PubObjectKind::TextBox(t) => t.stroke_width,
                PubObjectKind::Shape(s) => s.stroke_width,
                PubObjectKind::Picture(p) => p.border_width,
                _ => 0.0,
            };
            let floor = h + line.clamp(0.0, 200.0) / 2.0;
            out.push(echo(effects::reflection(&r, art.clone(), floor, h, transform, o.props.reflection.min(1.0) * opacity)));
        } else if o.props.reflection > 0.0 {
            let mirror = Affine::translate((0.0, 2.0 * f64::from(h) + 2.0)) * Affine::scale_non_uniform(1.0, -1.0);
            out.push(Node::Group(Group {
                transform: transform * mirror,
                opacity: o.props.reflection.min(1.0) * opacity,
                clip: Some(rect_path(-0.1 * w, h * 0.45, w * 1.2, h * 0.6)),
                meaning: Some(Meaning::Echo),
                ..Group::of(art.clone())
            }));
        }
        out.push(Node::Group(Group { transform, opacity, meaning: Some(reading::meaning(o)), ..Group::of(art) }));
        out
    }

    fn text_box(&self, o: &PubObject, tb: &TextBoxData, out: &mut Vec<Node>) {
        let [_, _, w, h] = o.rect_pt;
        let path = rect_path(0.0, 0.0, w, h);
        if tb.fill[3] > 0 && o.props.fill.is_none() {
            out.push(Node::fill_rect(0.0, 0.0, w, h, tb.fill));
        }
        if let Some(f) = &o.props.fill {
            fill_nodes(f, &path, false, [0.0, 0.0, w, h], out);
        }
        if tb.stroke_width > 0.0 && tb.stroke[3] > 0 {
            effects::stroke_nodes(path, dashed(tb.stroke, tb.stroke_width, o.props.dash), o.props.line, out);
        }
    }

    /// A text box's text, or its share of the story it is linked into.
    fn box_text(&self, o: &PubObject, tb: &TextBoxData, page: usize, above: &[PubObject]) -> Vec<Node> {
        let [_, _, w, h] = o.rect_pt;
        if let Some(c) = self.chain(o.id)
            && let Some(i) = c.boxes.iter().position(|b| *b == o.id)
            && (i == 0 || c.layout.frame_lines(i).next().is_some() || tb.text.trim().is_empty())
        {
            return turned(tb.rich.direction, w, h, self.line_nodes(c.layout.frame_lines(i), page, c.boxes[0]));
        }
        self.loose_text(tb, w, h, page, exclusions(o, above), self.opts.raw == Some(o.id), o.id)
    }

    /// The story a text box belongs to, when it is linked to another.
    pub fn chain(&self, id: u64) -> Option<Rc<Chain>> {
        let text = |id: u64| match self.doc.find_object(id).map(|o| (&o.kind, o)) {
            Some((PubObjectKind::TextBox(t), o)) => Some((t, o)),
            _ => None,
        };
        let (tb, _) = text(id)?;
        if tb.linked_next.is_none() && tb.linked_prev.is_none() {
            return None;
        }
        let mut head = id;
        for _ in 0..MAX_CHAIN {
            let Some(prev) = text(head)?.0.linked_prev else { break };
            // A link only counts when both ends agree on it.
            if prev == id || text(prev).is_none_or(|p| p.0.linked_next != Some(head)) {
                break;
            }
            head = prev;
        }
        if let Some(c) = self.chains.borrow().get(&head) {
            return Some(c.clone());
        }
        let mut boxes = vec![head];
        let mut frames = Vec::new();
        loop {
            let at = *boxes.last()?;
            let (t, o) = text(at)?;
            let mut f = Frame::of_object(self.doc, o, t);
            f.exclusions = self.above(o.id).map(|above| turned_exclusions(t, o, exclusions(o, above))).unwrap_or_default();
            frames.push(f);
            match t.linked_next {
                Some(n) if boxes.len() < MAX_CHAIN && !boxes.contains(&n) && text(n).is_some_and(|x| x.0.linked_prev == Some(at)) => boxes.push(n),
                _ => break,
            }
        }
        if boxes.len() < 2 {
            return None;
        }
        let (tb, _) = text(head)?;
        let page = self.home.get(&head).copied().unwrap_or(self.doc.active_page);
        let chain = Rc::new(self.compose(tb, &frames, page, self.opts.raw.is_some_and(|r| boxes.contains(&r)), boxes));
        self.chains.borrow_mut().insert(head, chain.clone());
        Some(chain)
    }

    fn above(&self, id: u64) -> Option<&[PubObject]> {
        let lists = self.doc.pages.iter().map(|p| &p.objects).chain(self.doc.masters.iter().map(|m| &m.objects));
        lists.into_iter().find_map(|l| l.iter().position(|o| o.id == id).map(|i| &l[i + 1..]))
    }

    fn compose(&self, tb: &TextBoxData, frames: &[Frame], page: usize, raw: bool, boxes: Vec<u64>) -> Chain {
        let resolved = if raw { None } else { self.fields(page).resolve(&tb.text, &tb.rich) };
        let mut story = Story::of_box(tb);
        if let Some((t, r)) = &resolved {
            story.text = t;
            story.rich = r;
        }
        if story.base.lang.is_empty() {
            story.base.lang.clone_from(&self.doc.settings.language);
        }
        let layout = layout::flow_fitted(&story, frames, tb.rich.drop_cap.as_ref(), tb.rich.fit);
        let languages = crate::ops::languages(story.text, story.rich);
        let text = resolved.map_or_else(|| tb.text.clone(), |r| r.0);
        Chain { boxes, text, languages, layout }
    }

    /// The layout of any text box by itself or in its chain, with its place in the chain.
    pub fn box_layout(&self, o: &PubObject, page: usize, above: &[PubObject]) -> Option<(Rc<Chain>, usize)> {
        let PubObjectKind::TextBox(tb) = &o.kind else { return None };
        if let Some(c) = self.chain(o.id)
            && let Some(i) = c.boxes.iter().position(|b| *b == o.id)
        {
            return Some((c, i));
        }
        let mut f = Frame::of_object(self.doc, o, tb);
        f.exclusions = turned_exclusions(tb, o, exclusions(o, above));
        Some((Rc::new(self.compose(tb, &[f], page, self.opts.raw == Some(o.id), vec![o.id])), 0))
    }

    #[allow(clippy::too_many_arguments)]
    fn loose_text(&self, tb: &TextBoxData, w: f32, h: f32, page: usize, ex: Vec<Exclusion>, raw: bool, story: u64) -> Vec<Node> {
        let mut f = Frame::of_box(tb, w, h);
        f.exclusions = turn_exclusions(tb.rich.direction, w, h, ex);
        let c = self.compose(tb, &[f], page, raw, Vec::new());
        turned(tb.rich.direction, w, h, self.line_nodes(c.layout.lines.iter(), page, story))
    }

    /// The lines of a text, and the objects that stand in it.
    fn line_nodes<'l>(&self, lines: impl Iterator<Item = &'l layout::Line>, page: usize, story: u64) -> Vec<Node> {
        let mut objects = Vec::new();
        let headings = self.headings.get_or_init(|| Headings::of(self.doc));
        let mut out = line_nodes(lines.inspect(|l| objects.extend(l.objects.iter().cloned())), story, headings);
        for ([x, y], o) in objects {
            let mut o = o.object.clone();
            (o.rect_pt[0], o.rect_pt[1]) = (x, y);
            out.extend(self.object(&o, page, &[]));
        }
        out
    }

    fn picture(&self, o: &PubObject, p: &PictureData, page: usize, art: &mut Vec<Node>, words: &mut Vec<Node>) {
        let [_, _, w, h] = o.rect_pt;
        let strip = if p.show_caption && h > 36.0 { 18.0 } else { 0.0 };
        let frame = [0.0, 0.0, w, h - strip];
        let full = rect_path(0.0, 0.0, w, h);
        let mut outline = full.clone();
        if let Some(name) = &p.field {
            // A recipient's picture, whole, in the middle of the frame.
            let found = self.opts.record.and_then(|r| self.doc.mail_merge.picture(r, name)).and_then(|b| picture::load(b, &PictureEdit::default()));
            if let Some(picture) = found {
                let (iw, ih) = picture.pixels.dimensions();
                let k = (w / iw.max(1) as f32).min((h - strip) / ih.max(1) as f32);
                let (iw, ih) = (iw as f32 * k, ih as f32 * k);
                let (x, y) = (f64::from((w - iw) / 2.0), f64::from((h - strip - ih) / 2.0));
                art.push(Node::Image { picture, rect: Rect::new(x, y, x + f64::from(iw), y + f64::from(ih)) });
            } else if self.opts.on_screen {
                empty_frame(w, h, art);
                let l = blocks::label(
                    [2.0, 2.0, (w - 4.0).max(1.0), 14.0],
                    &format!("[{name}]"),
                    9.0,
                    [90, 100, 106, 255],
                    TextAlign::Center,
                    VAlign::Middle,
                );
                words.extend(self.object(&l, page, &[]));
            }
            return;
        }
        let place = Rect::new(0.0, 0.0, f64::from(w), f64::from(h - strip));
        let only_cropped = !picture::is_adjusted(&PictureEdit { crop: [0.0; 4], ..p.edit.clone() });
        let drawing = p.image_png.as_ref().filter(|_| only_cropped).and_then(drawing::load).map(|d| d.place(place, p.edit.crop));
        let shown =
            drawing.or_else(|| p.image_png.as_ref().and_then(|b| picture::load(b, &p.edit)).map(|picture| Node::Image { picture, rect: place }));
        if strip > 0.0 {
            art.push(Node::fill_rect(0.0, 0.0, w, h, [245, 247, 248, 255]));
        }
        let broken = p.image_png.is_some() && shown.is_none();
        if let Some(img) = shown {
            match &p.edit.crop_shape {
                Some(name) => {
                    let g = preset::build(name, f64::from(w), f64::from(h - strip), &[]);
                    outline = g.map_or(full, |g| filled_outline(&g));
                    art.push(Node::Group(Group { clip: Some(outline.clone()), ..Group::of(vec![img]) }));
                }
                None => art.push(img),
            }
        } else if p.art == PlaceholderArt::Empty || broken {
            if !self.opts.on_screen {
                return;
            }
            empty_frame(w, h, art);
            return;
        } else {
            placeholder(p, frame, art);
        }
        if p.border_width > 0.0 && p.border_color[3] > 0 {
            effects::stroke_nodes(outline, dashed(p.border_color, p.border_width, o.props.dash), o.props.line, art);
        }
        if strip > 0.0 && !p.caption.is_empty() {
            let mut l =
                blocks::label([3.0, h - strip, (w - 6.0).max(1.0), strip], &p.caption, 8.5, [72, 72, 72, 255], TextAlign::Center, VAlign::Middle);
            if let PubObjectKind::TextBox(t) = &mut l.kind {
                t.rich.fit = TextFit::ShrinkOnOverflow;
            }
            words.extend(self.object(&l, page, &[]));
        }
    }

    fn table(&self, t: &TableData, [w, h]: [f32; 2], page: usize, id: u64, out: &mut Vec<Node>) {
        let raw = self.opts.raw == Some(id);
        let (xs, ys) = table_grid(t, w, h);
        let (rows, cols) = (ys.len() - 1, xs.len() - 1);
        let mut styles: HashMap<(usize, usize), &CellStyle> = HashMap::new();
        for (r, c, s) in &t.layout.cells {
            styles.insert((*r, *c), s);
        }
        let mut lines = Vec::new();
        let mut words = Vec::new();
        for r in 0..rows {
            for c in 0..cols {
                let Some((r1, c1)) = cell_extent(t, r, c, rows, cols) else { continue };
                let (x, y, cw, ch) = (xs[c], ys[r], xs[c1] - xs[c], ys[r1] - ys[r]);
                let st = styles.get(&(r, c)).copied();
                let header = t.header_row && r == 0;
                let fill = st.and_then(|s| s.fill).unwrap_or(if header {
                    t.header_fill
                } else if r % 2 == 1 {
                    t.stripe_fill
                } else {
                    [255; 4]
                });
                if fill[3] > 0 {
                    out.push(Node::fill_rect(x, y, cw, ch, fill));
                }
                let edges = [((x, y), (x, y + ch)), ((x, y), (x + cw, y)), ((x + cw, y), (x + cw, y + ch)), ((x, y + ch), (x + cw, y + ch))];
                let own = st.and_then(|s| s.borders);
                for (i, (a, b)) in edges.into_iter().enumerate() {
                    let line = match own {
                        Some(b) => b[i],
                        None => (t.border_width > 0.0).then_some((t.border_color, t.border_width)),
                    };
                    if let Some((color, width)) = line.filter(|l| l.0[3] > 0 && l.1 > 0.0) {
                        lines.push((own.is_some(), Node::line(a, b, color, width)));
                    }
                }
                let corner = st
                    .and_then(|s| s.diagonal)
                    .or_else(|| own.and_then(|b| b.iter().flatten().next().copied()))
                    .unwrap_or((t.border_color, t.border_width.max(0.5)));
                if let Some(s) = st {
                    if s.diagonals[0] {
                        lines.push((true, Node::line((x, y), (x + cw, y + ch), corner.0, corner.1)));
                    }
                    if s.diagonals[1] {
                        lines.push((true, Node::line((x, y + ch), (x + cw, y), corner.0, corner.1)));
                    }
                }
                let text = t.cells.get(r).and_then(|row| row.get(c)).map_or("", String::as_str);
                let cell = Meaning::Cell(reading::Cell { table: id, at: (r, c), span: (r1 - r, c1 - c), header });
                if text.is_empty() {
                    words.push(Node::Group(Group { meaning: Some(cell), ..Group::default() }));
                } else {
                    let tb = cell_text(t, text, st, header);
                    let inner = self.loose_text(&tb, cw, ch, page, Vec::new(), raw, id);
                    words.push(Node::Group(Group {
                        meaning: Some(cell),
                        transform: Affine::translate((f64::from(x), f64::from(y))),
                        clip: Some(rect_path(0.0, 0.0, cw, ch)),
                        ..Group::of(inner)
                    }));
                }
            }
        }
        // A cell's own borders lie over the table's.
        lines.sort_by_key(|l| l.0);
        out.extend(words);
        out.extend(lines.into_iter().map(|l| l.1));
    }
}

/// Column and row edges of a table `w` by `h`.
pub fn table_grid(t: &TableData, w: f32, h: f32) -> (Vec<f32>, Vec<f32>) {
    let edges = |n: usize, shares: &[f32], total: f32| {
        let n = n.clamp(1, 500);
        let share = |i: usize| shares.get(i).copied().filter(|v| v.is_finite() && *v > 0.0).unwrap_or(1.0).clamp(0.001, 1.0e6);
        let sum: f32 = (0..n).map(share).sum();
        let mut at = 0.0;
        let mut out = vec![0.0];
        for i in 0..n {
            at += share(i) / sum * total;
            out.push(at);
        }
        out
    };
    (edges(t.cols, &t.layout.col_widths, w), edges(t.rows, &t.layout.row_heights, h))
}

/// The row and column after the cell at (r, c), or `None` when a merged cell covers it.
pub fn cell_extent(t: &TableData, r: usize, c: usize, rows: usize, cols: usize) -> Option<(usize, usize)> {
    match t.layout.merges.iter().find(|m| m.contains(r, c)) {
        Some(m) if (m.row, m.col) == (r, c) => Some(((r + m.rows.max(1)).min(rows), (c + m.cols.max(1)).min(cols))),
        Some(_) => None,
        None => Some((r + 1, c + 1)),
    }
}

/// A table cell's text as a text box the size of the cell.
pub fn cell_text(t: &TableData, text: &str, st: Option<&CellStyle>, header: bool) -> TextBoxData {
    let m = t.layout.cell_margin.unwrap_or(4.0).clamp(0.0, 100.0);
    let color = if header { [255; 4] } else { t.layout.text_color.unwrap_or([38, 38, 38, 255]) };
    TextBoxData {
        text: text.to_owned(),
        font_family: t.layout.font.clone().unwrap_or_default(),
        font_size: t.font_size,
        bold: header,
        color,
        align: st.and_then(|s| s.align).unwrap_or_default(),
        line_spacing: 1.2,
        margin_pt: m,
        rich: RichText {
            base: st.map(|s| s.text.clone()).unwrap_or_default(),
            spans: st.map(|s| s.spans.clone()).unwrap_or_default(),
            paras: st.map(|s| s.paras.clone()).unwrap_or_default(),
            direction: st.and_then(|s| s.direction).unwrap_or_default(),
            base_para: st.map(|s| s.para.clone()).unwrap_or_default(),
            gap_above: t.layout.gap_above,
            hyphen_zone: if t.layout.gap_above { RichText::HYPHEN_ZONE } else { 0.0 },
            valign: st.and_then(|s| s.valign).unwrap_or(VAlign::Middle),
            insets: Some(st.and_then(|s| s.insets).unwrap_or([m, m * 0.5, m, m * 0.5])),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn two(a: Rgba, b: Rgba) -> Vec<GradientStop> {
    vec![GradientStop { at: 0.0, color: a }, GradientStop { at: 1.0, color: b }]
}

fn linear(angle: f32, stops: &[GradientStop], [x, y, w, h]: [f32; 4]) -> Paint {
    let a = if angle.is_finite() { angle.to_radians() } else { 0.0 };
    let (dx, dy) = (a.cos(), a.sin());
    let half = (w * dx.abs() + h * dy.abs()) / 2.0;
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    Paint::Linear { from: (cx - dx * half, cy - dy * half), to: (cx + dx * half, cy + dy * half), stops: clean_stops(stops) }
}

/// Stops in order, within 0..1, at least two.
fn clean_stops(stops: &[GradientStop]) -> Vec<GradientStop> {
    let mut s: Vec<GradientStop> = stops.iter().filter(|s| s.at.is_finite()).map(|s| GradientStop { at: s.at.clamp(0.0, 1.0), ..*s }).collect();
    s.sort_by(|a, b| a.at.total_cmp(&b.at));
    match (s.first().copied(), s.len()) {
        (None, _) => two([0; 4], [0; 4]),
        (Some(only), 1) => two(only.color, only.color),
        _ => s,
    }
}

/// Fill `path`, whose bounding box is `rect`, with `fill`.
fn fill_nodes(fill: &FillStyle, path: &BezPath, even_odd: bool, rect: [f32; 4], out: &mut Vec<Node>) {
    let [x, y, w, h] = rect;
    let paint = match fill {
        FillStyle::Linear { angle, stops } => linear(*angle, stops, rect),
        FillStyle::Radial { stops, from } => {
            let from = from.map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 });
            // The furthest corner takes the last colour.
            let far = from.map(|v| (v - 0.5).abs() + 0.5);
            Paint::Radial {
                center: (x + w * from[0], y + h * from[1]),
                radius: ((w * far[0] * 1.4144).max(0.1), (h * far[1] * 1.4144).max(0.1)),
                stops: clean_stops(stops),
            }
        }
        FillStyle::Rectangular { stops, from } => {
            out.push(effects::rectangular(&clean_stops(stops), *from, path, rect));
            return;
        }
        FillStyle::Pattern { kind, fore, back } => Paint::Pattern { kind: *kind, fore: *fore, back: *back },
        FillStyle::Picture { image, tile, cover, opacity } => {
            let Some(pic) = picture::load(image, &PictureEdit::default()) else { return };
            let mut imgs = Vec::new();
            let (iw, ih) = (pic.pixels.width() as f32 * 0.75, pic.pixels.height() as f32 * 0.75);
            if *tile && iw >= 4.0 && ih >= 4.0 && (w / iw) * (h / ih) < 10_000.0 {
                // All over the path, which can be larger than what the first one is in the corner of.
                let all = path.bounding_box();
                let back = |from: f64, to: f32, size: f32| ((from as f32 - to) / size).floor().min(0.0) * size;
                let (left, right, bottom) = (back(all.x0, x, iw), all.x1 as f32 - x, all.y1 as f32 - y);
                let mut ty = back(all.y0, y, ih);
                while ty < bottom {
                    let mut tx = left;
                    while tx < right {
                        let r = Rect::new(f64::from(x + tx), f64::from(y + ty), f64::from(x + tx + iw), f64::from(y + ty + ih));
                        imgs.push(Node::Image { picture: pic.clone(), rect: r });
                        tx += iw;
                    }
                    ty += ih;
                }
            } else {
                let k = (w / iw).max(h / ih);
                let (fw, fh) = if *cover && k.is_finite() { (iw * k, ih * k) } else { (w, h) };
                let (x, y) = (x + (w - fw) / 2.0, y + (h - fh) / 2.0);
                imgs.push(Node::Image { picture: pic, rect: Rect::new(f64::from(x), f64::from(y), f64::from(x + fw), f64::from(y + fh)) });
            }
            let opacity = if opacity.is_finite() { opacity.clamp(0.0, 1.0) } else { 1.0 };
            out.push(Node::Group(Group { clip: Some(path.clone()), opacity, ..Group::of(imgs) }));
            return;
        }
    };
    out.push(Node::Path { path: path.clone(), fill: Some(paint), even_odd, stroke: None });
}

/// The outline of a shape `w` by `h`.
pub fn shape_geometry(s: &ShapeData, w: f32, h: f32) -> Geometry {
    let (fw, fh) = (f64::from(w.max(0.0)), f64::from(h.max(0.0)));
    if let Some(p) = &s.style.path {
        let fill = if p.closed { FillMode::Norm } else { FillMode::None };
        let sites = p.nodes.iter().map(|n| Point::new(f64::from(n.at[0]) * fw, f64::from(n.at[1]) * fh)).collect();
        let sub = preset::SubPath { path: p.to_path(w, h), fill, stroke: true, even_odd: false };
        return Geometry { paths: vec![sub], text_rect: Rect::new(0.0, 0.0, fw, fh), handles: Vec::new(), sites };
    }
    if let Some(g) = s.style.preset.as_deref().and_then(|n| preset::build(n, fw, fh, &s.style.adjust)) {
        return g;
    }
    let round;
    let (name, adj): (&str, &[f64]) = match s.shape_kind {
        ShapeKind::Rectangle => ("rect", &[]),
        ShapeKind::RoundedRect => {
            let r = f64::from(s.corner_radius) / fw.min(fh).max(0.01) * 100_000.0;
            round = [r.clamp(0.0, 50_000.0)];
            ("roundRect", &round)
        }
        ShapeKind::Ellipse => ("ellipse", &[]),
        ShapeKind::Triangle => ("triangle", &[]),
        ShapeKind::Diamond => ("diamond", &[]),
        ShapeKind::Star5 => ("star5", &[]),
        ShapeKind::ArrowRight => ("rightArrow", &[]),
        ShapeKind::Callout => ("wedgeRoundRectCallout", &[]),
        ShapeKind::Line => {
            // Version 0.1 drew its line through the middle of the box.
            let mut p = BezPath::new();
            p.move_to((0.0, fh / 2.0));
            p.line_to((fw, fh / 2.0));
            let sub = preset::SubPath { path: p, fill: FillMode::None, stroke: true, even_odd: false };
            return Geometry { paths: vec![sub], text_rect: Rect::new(0.0, 0.0, fw, fh), handles: Vec::new(), sites: Vec::new() };
        }
    };
    preset::build(name, fw, fh, adj).unwrap_or_else(|| Geometry {
        paths: Vec::new(),
        text_rect: Rect::new(0.0, 0.0, fw, fh),
        handles: Vec::new(),
        sites: Vec::new(),
    })
}

fn filled_outline(g: &Geometry) -> BezPath {
    g.paths.iter().find(|p| p.fill != FillMode::None).map_or_else(|| g.outline(), |p| p.path.clone())
}

fn shade(c: Rgba, mode: FillMode) -> Rgba {
    let mix = |to: f32, k: f32| [c[0], c[1], c[2]].map(|v| (f32::from(v) + (to - f32::from(v)) * k).round() as u8);
    let [r, g, b] = match mode {
        FillMode::Norm | FillMode::None => return c,
        FillMode::Lighten => mix(255.0, 0.4),
        FillMode::LightenLess => mix(255.0, 0.2),
        FillMode::Darken => mix(0.0, 0.4),
        FillMode::DarkenLess => mix(0.0, 0.2),
    };
    [r, g, b, c[3]]
}

/// An outline with the gaps of `dash`.
fn dashed(color: Rgba, width: f32, dash: DashKind) -> Stroke {
    let cap = if dash == DashKind::RoundDot { LineCap::Round } else { LineCap::Flat };
    Stroke { dash: dash.lengths(width), cap, ..Stroke::of(color, width) }
}

fn shape_nodes(s: &ShapeData, g: &Geometry, line: LineLook, [w, h]: [f32; 2], out: &mut Vec<Node>) {
    let dash = if s.style.dash == DashKind::Solid && s.dashed { DashKind::Dash } else { s.style.dash };
    let stroke = (s.stroke_width > 0.0 && s.stroke[3] > 0).then(|| dashed(s.stroke, s.stroke_width, dash));
    let rect = [0.0, 0.0, w, h];
    let rich = s.style.fill.clone().or_else(|| s.fill_end.map(|e| FillStyle::two_color(90.0, s.fill, e)));
    for p in &g.paths {
        if p.fill != FillMode::None {
            match &rich {
                Some(f) => fill_nodes(f, &p.path, p.even_odd, rect, out),
                None if s.fill[3] > 0 => {
                    let paint = Paint::Solid(shade(s.fill, p.fill));
                    out.push(Node::Path { path: p.path.clone(), fill: Some(paint), even_odd: p.even_odd, stroke: None });
                }
                None => {}
            }
        }
        if p.stroke
            && let Some(st) = &stroke
        {
            let mut path = p.path.clone();
            if p.fill == FillMode::None && (s.style.arrow_start != ArrowHead::None || s.style.arrow_end != ArrowHead::None) {
                path = arrow_heads(&path, s, out);
            }
            effects::stroke_nodes(path, st.clone(), line, out);
        }
    }
}

/// Draw the heads of an open path and return it shortened, so the line does not show past them.
fn arrow_heads(path: &BezPath, s: &ShapeData, out: &mut Vec<Node>) -> BezPath {
    let segs: Vec<PathSeg> = path.segments().collect();
    let (Some(first), Some(last)) = (segs.first(), segs.last()) else { return path.clone() };
    let mut head = |tip: Point, from: Point, kind: ArrowHead, scale: HeadSize| -> f64 {
        let [size, wide] = [scale.length, scale.width].map(|e| f64::from((s.stroke_width * e.times()).max(e.times() * 2.0)));
        let d = tip - from;
        if kind == ArrowHead::None || d.hypot() < 1e-6 {
            return 0.0;
        }
        let d = d / d.hypot();
        let n = Vec2::new(-d.y, d.x);
        let mut p = BezPath::new();
        let back = tip - d * size;
        let half = n * (wide * 0.5);
        let mut open = false;
        let cut = match kind {
            ArrowHead::Triangle => {
                p.move_to(tip);
                p.line_to(back + half);
                p.line_to(back - half);
                p.close_path();
                size * 0.8
            }
            ArrowHead::Stealth => {
                p.move_to(tip);
                p.line_to(back + half);
                p.line_to(tip - d * (size * 0.65));
                p.line_to(back - half);
                p.close_path();
                size * 0.6
            }
            ArrowHead::Open => {
                p.move_to(back + half);
                p.line_to(tip);
                p.line_to(back - half);
                open = true;
                0.0
            }
            ArrowHead::Diamond => {
                p.move_to(tip + d * (size * 0.5));
                p.line_to(tip + n * (wide * 0.5));
                p.line_to(tip - d * (size * 0.5));
                p.line_to(tip - n * (wide * 0.5));
                p.close_path();
                0.0
            }
            ArrowHead::Oval | ArrowHead::None => {
                p.extend(kurbo::Ellipse::new(tip, (size * 0.5, wide * 0.5), d.atan2()).path_elements(0.05));
                0.0
            }
        };
        out.push(if open {
            Node::Path { path: p, fill: None, even_odd: false, stroke: Some(Stroke::round(s.stroke, s.stroke_width)) }
        } else {
            Node::Path { path: p, fill: Some(Paint::Solid(s.stroke)), even_odd: false, stroke: None }
        });
        cut
    };
    let cut0 = head(first.start(), first.eval(0.05), s.style.arrow_start, s.style.start_size);
    let cut1 = head(last.end(), last.eval(0.95), s.style.arrow_end, s.style.end_size);
    let trim = |seg: &PathSeg, a: f64, b: f64| {
        use kurbo::ParamCurveArclen as _;
        let len = seg.arclen(0.1);
        if len <= 0.0 {
            return *seg;
        }
        let (t0, t1) = ((a / len).min(0.9), 1.0 - (b / len).min(0.9));
        seg.subsegment(t0..t1.max(t0))
    };
    let n = segs.len();
    let mut p = BezPath::new();
    for (i, seg) in segs.iter().enumerate() {
        let seg = trim(seg, if i == 0 { cut0 } else { 0.0 }, if i + 1 == n { cut1 } else { 0.0 });
        if i == 0 {
            p.move_to(seg.start());
        }
        p.push(seg.as_path_el());
    }
    p
}

/// Repeat a small shape around the edge of a box, or draw a designed edge-and-corner border.
fn border_art(b: &BorderArt, w: f32, h: f32, out: &mut Vec<Node>) {
    if borders::draw(b, w, h, out) {
        return;
    }
    let size = if b.size.is_finite() { b.size.clamp(3.0, 144.0) } else { 12.0 };
    if w < size * 2.0 || h < size * 2.0 {
        return;
    }
    let Some(g) = preset::build(&b.shape, f64::from(size) * 0.9, f64::from(size) * 0.9, &[]) else { return };
    let path = filled_outline(&g);
    let mut spots: Vec<(f32, f32)> = Vec::new();
    let steps = |len: f32| (((len - size) / size).round() as usize).clamp(1, 2000);
    let (nx, ny) = (steps(w), steps(h));
    let (dx, dy) = ((w - size) / nx as f32, (h - size) / ny as f32);
    spots.extend((0..nx).map(|i| (i as f32 * dx, 0.0)));
    spots.extend((0..ny).map(|i| (w - size, i as f32 * dy)));
    spots.extend((0..nx).map(|i| (w - size - i as f32 * dx, h - size)));
    spots.extend((0..ny).map(|i| (0.0, h - size - i as f32 * dy)));
    for (i, (x, y)) in spots.into_iter().enumerate() {
        let color = if i % 2 == 1 { b.second.unwrap_or(b.color) } else { b.color };
        let off = f64::from(size) * 0.05;
        out.push(Node::Path {
            path: Affine::translate((f64::from(x) + off, f64::from(y) + off)) * path.clone(),
            fill: Some(Paint::Solid(color)),
            even_odd: false,
            stroke: None,
        });
    }
}

fn empty_frame(w: f32, h: f32, out: &mut Vec<Node>) {
    out.push(Node::fill_rect(0.0, 0.0, w, h, [243, 245, 246, 255]));
    let grey = [150, 160, 166, 255];
    let s = Stroke { dash: vec![3.0, 2.0], ..Stroke::of(grey, 0.75) };
    out.push(Node::Path { path: rect_path(0.0, 0.0, w, h), fill: None, even_odd: false, stroke: Some(s) });
    let k = (w.min(h) * 0.35).min(40.0);
    let (x, y) = ((w - k) / 2.0, (h - k * 0.75) / 2.0);
    let line = Stroke::round(grey, 1.2);
    out.push(Node::Path { path: rect_path(x, y, k, k * 0.75), fill: None, even_odd: false, stroke: Some(line) });
    let mut hill = BezPath::new();
    for (i, (u, v)) in [(0.08, 0.68), (0.38, 0.3), (0.58, 0.52), (0.72, 0.4), (0.92, 0.68)].into_iter().enumerate() {
        let p = Point::new(f64::from(x + k * u), f64::from(y + k * v));
        if i == 0 { hill.move_to(p) } else { hill.line_to(p) }
    }
    hill.close_path();
    out.push(Node::Path { path: hill, fill: Some(Paint::Solid(grey)), even_odd: false, stroke: None });
}

/// The drawings version 0.1 templates use where a picture goes.
fn placeholder(p: &PictureData, [x, y, w, h]: [f32; 4], out: &mut Vec<Node>) {
    let inset = 6.0_f32.min(w * 0.12);
    out.push(Node::fill_rect(x, y, w, h, [245, 247, 248, 255]));
    let (x, y, w, h) = (x + inset, y + inset, (w - inset * 2.0).max(1.0), (h - inset * 2.0).max(1.0));
    let t = p.tint;
    let mut art = vec![Node::fill_rect(x, y, w, h, [t[0], t[1], t[2], 44])];
    let at = |u: f32, v: f32| Point::new(f64::from(x + w * u), f64::from(y + h * v));
    let poly = |pts: &[(f32, f32)], color: Rgba| {
        let mut b = BezPath::new();
        for (i, (u, v)) in pts.iter().enumerate() {
            if i == 0 { b.move_to(at(*u, *v)) } else { b.line_to(at(*u, *v)) }
        }
        b.close_path();
        Node::Path { path: b, fill: Some(Paint::Solid(color)), even_odd: false, stroke: None }
    };
    let disc = |u: f32, v: f32, r: f32, color: Rgba| Node::Path {
        path: kurbo::Circle::new(at(u, v), f64::from(r)).to_path(0.05),
        fill: Some(Paint::Solid(color)),
        even_odd: false,
        stroke: None,
    };
    let small = w.min(h);
    match p.art {
        PlaceholderArt::ScenicMountain => {
            art.push(disc(0.72, 0.28, small * 0.11, [236, 178, 72, 230]));
            art.push(poly(&[(0.0, 1.0), (0.36, 0.36), (0.72, 1.0)], t));
            art.push(poly(&[(0.38, 1.0), (0.72, 0.44), (1.0, 1.0)], [t[0] / 2, t[1] / 2, t[2] / 2, 210]));
        }
        PlaceholderArt::GeometricAbstract | PlaceholderArt::ProductCard => {
            art.push(disc(0.35, 0.5, small * 0.3, t));
            art.push(poly(&[(0.48, 0.22), (0.82, 0.22), (0.82, 0.78), (0.48, 0.78)], [36, 62, 68, 180]));
        }
        PlaceholderArt::EditorialPortrait => {
            art.push(disc(0.5, 0.36, h * 0.16, t));
            art.push(poly(&[(0.275, 0.56), (0.725, 0.56), (0.725, 0.92), (0.275, 0.92)], t));
        }
        PlaceholderArt::Empty => {}
    }
    out.push(Node::Group(Group { clip: Some(rect_path(x, y, w, h)), ..Group::of(art) }));
}

// ---------------------------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------------------------

/// The matrix from a turned text box's frame to the box.
pub fn frame_transform(dir: TextFlowDirection, w: f32, h: f32) -> Affine {
    match dir {
        TextFlowDirection::Horizontal => Affine::IDENTITY,
        TextFlowDirection::Rotate90 => Affine::new([0.0, 1.0, -1.0, 0.0, f64::from(w), 0.0]),
        TextFlowDirection::Rotate270 => Affine::new([0.0, -1.0, 1.0, 0.0, 0.0, f64::from(h)]),
    }
}

fn turned(dir: TextFlowDirection, w: f32, h: f32, nodes: Vec<Node>) -> Vec<Node> {
    if dir == TextFlowDirection::Horizontal || nodes.is_empty() {
        return nodes;
    }
    vec![Node::Group(Group { transform: frame_transform(dir, w, h), ..Group::of(nodes) })]
}

fn line_nodes<'l>(lines: impl Iterator<Item = &'l Line>, story: u64, headings: &Headings) -> Vec<Node> {
    let (mut under, mut all) = (Vec::new(), Vec::<(Paragraph, Vec<Node>)>::new());
    for l in lines {
        if all.last().is_none_or(|p| p.0.index != l.para) {
            all.push((Paragraph { story, index: l.para, level: 0, item: None }, Vec::new()));
        }
        let Some((about, out)) = all.last_mut() else { continue };
        about.item = about.item.or(l.item);
        if l.first && about.item.is_none() {
            // A drop cap says nothing about the size of its paragraph.
            about.level = l.runs.last().map_or(0, |r| headings.level(r.size));
        } else if !l.first && about.level > 0 {
            about.level = l.runs.last().map_or(0, |r| headings.level(r.size)).min(about.level);
        }
        for b in &l.highlights {
            under.push(Node::fill_rect(b.rect[0], b.rect[1], b.rect[2], b.rect[3], b.color));
        }
        for r in &l.runs {
            run_nodes(r, out);
            if let Some(target) = &r.link {
                let (a, z) = r.glyphs.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, z), g| (a.min(g.x), z.max(g.x + g.advance)));
                if a < z {
                    let rect = Rect::new(f64::from(a), f64::from(l.top), f64::from(z), f64::from(l.top + l.height));
                    out.push(Node::Link { rect, target: target.clone() });
                }
            }
        }
        for b in &l.bars {
            underline(b, out);
        }
    }
    under.extend(
        all.into_iter().filter(|p| !p.1.is_empty()).map(|(p, nodes)| Node::Group(Group { meaning: Some(Meaning::Paragraph(p)), ..Group::of(nodes) })),
    );
    under
}

/// A line under (or through) text: a bar, two, a row of marks or a wave.
fn underline(b: &layout::Bar, out: &mut Vec<Node>) {
    let [x, y, w, t] = b.rect;
    let line = |y: f32, dash: Vec<f32>| {
        let mut p = BezPath::new();
        p.move_to((f64::from(x), f64::from(y)));
        p.line_to((f64::from(x + w), f64::from(y)));
        Node::Path { path: p, fill: None, even_odd: false, stroke: Some(Stroke { dash, ..Stroke::of(b.color, t) }) }
    };
    if b.style == UnderlineStyle::Double {
        out.push(Node::fill_rect(x, y, w, t, b.color));
        out.push(Node::fill_rect(x, y + t * 2.2, w, t, b.color));
    } else if b.style.is_wave() {
        let wave = |y: f32| {
            let (step, high) = (f64::from(t * 2.2 / b.style.weight().sqrt()).max(0.6), f64::from(t * 1.1 / b.style.weight().sqrt()).max(0.3));
            let (x, y, end) = (f64::from(x), f64::from(y), f64::from(x + w));
            let mut p = BezPath::new();
            p.move_to((x, y));
            // The waves of neighbouring pieces of a line meet, as each begins anew at the same height.
            let n = (((end - x) / step / 2.0).round() as usize).clamp(1, 20_000) * 2;
            let step = (end - x) / n as f64;
            for i in 0..n {
                let from = x + i as f64 * step;
                let to = if i % 2 == 0 { y - high * 2.0 } else { y + high * 2.0 };
                p.quad_to((from + step / 2.0, to), (from + step, y));
            }
            Node::Path { path: p, fill: None, even_odd: false, stroke: Some(Stroke::of(b.color, t * 0.8)) }
        };
        out.push(wave(y + t));
        if b.style == UnderlineStyle::WavyDouble {
            out.push(wave(y + t * 3.8));
        }
    } else if b.style.dashes().is_empty() {
        out.push(Node::fill_rect(x, y, w, t, b.color));
    } else {
        let unit = t / b.style.weight();
        out.push(line(y + t / 2.0, b.style.dashes().iter().map(|d| d * unit).collect()));
    }
}

fn run_nodes(r: &GlyphRun, out: &mut Vec<Node>) {
    let copy = |dx: f32, dy: f32, color: Rgba| {
        let mut c = r.clone();
        c.color = color;
        for g in &mut c.glyphs {
            g.x += dx;
            g.y += dy;
        }
        // Only one copy is real text.
        Node::Path { path: run_outline(&c), fill: Some(Paint::Solid(color)), even_odd: false, stroke: None }
    };
    if let Some(look) = &r.look {
        effects::letters(r, look, out);
        return;
    }
    let off = (r.size * 0.045).max(0.3);
    match r.effect {
        TextEffect::None => {}
        TextEffect::Shadow => out.push(copy(off, off, [120, 120, 120, 150])),
        TextEffect::Outline => {
            let s = Stroke::round(r.color, (r.size * 0.03).max(0.25));
            out.push(Node::Path { path: run_outline(r), fill: Some(Paint::Solid([255; 4])), even_odd: false, stroke: Some(s) });
            return;
        }
        TextEffect::Emboss | TextEffect::Engrave => {
            let (a, b) = ([255, 255, 255, 220], [70, 70, 70, 160]);
            let (light, dark) = if r.effect == TextEffect::Emboss { (a, b) } else { (b, a) };
            let o = off * 0.6;
            out.push(copy(-o, -o, light));
            out.push(copy(o, o, dark));
        }
    }
    out.push(Node::Glyphs(r.clone()));
}

/// The outlines of the objects in front of `o` that its text runs around, in its own unturned
/// coordinates.
fn exclusions(o: &PubObject, above: &[PubObject]) -> Vec<Exclusion> {
    let (cx, cy) = (f64::from(o.rect_pt[2]) / 2.0, f64::from(o.rect_pt[3]) / 2.0);
    let to_page = Affine::translate((f64::from(o.rect_pt[0]), f64::from(o.rect_pt[1])))
        * Affine::rotate_about(f64::from(o.rotation_deg).to_radians(), Point::new(cx, cy));
    let back = to_page.inverse();
    let mine = Rect::new(0.0, 0.0, f64::from(o.rect_pt[2]), f64::from(o.rect_pt[3]));
    above
        .iter()
        .filter(|a| a.visible && a.props.wrap != WrapMode::None && (a.group_id.is_none() || a.group_id != o.group_id))
        .filter_map(|a| {
            let close = matches!(a.props.wrap, WrapMode::Tight | WrapMode::Through);
            let outline: Vec<(f32, f32)> = object_outline(a, close).into_iter().map(|p| back * p).map(|p| (p.x as f32, p.y as f32)).collect();
            // Its outline is part of it. Text that follows its shape keeps off it at the sides only.
            let half = a.half_outline();
            let mut gaps = a.props.gaps().map(|g| g + half);
            if close {
                (gaps[1], gaps[3]) = (half, half);
            }
            let near = outline.iter().fold(None::<Rect>, |r, p| {
                let p = Point::new(f64::from(p.0), f64::from(p.1));
                Some(r.map_or_else(|| Rect::from_points(p, p), |r| r.union_pt(p)))
            })?;
            let g = gaps.map(f64::from);
            let near = Rect::new(near.x0 - g[0], near.y0 - g[1], near.x1 + g[2], near.y1 + g[3]);
            let touches = near.x1 > mine.x0 && near.x0 < mine.x1 && near.y1 > mine.y0 && near.y0 < mine.y1;
            touches.then_some(Exclusion {
                outline,
                gaps,
                full_width: a.props.wrap == WrapMode::TopAndBottom,
                through: a.props.wrap == WrapMode::Through,
                side: a.props.wrap_side,
            })
        })
        .collect()
}

fn turned_exclusions(tb: &TextBoxData, o: &PubObject, ex: Vec<Exclusion>) -> Vec<Exclusion> {
    turn_exclusions(tb.rich.direction, o.rect_pt[2], o.rect_pt[3], ex)
}

fn turn_exclusions(dir: TextFlowDirection, w: f32, h: f32, mut ex: Vec<Exclusion>) -> Vec<Exclusion> {
    if dir != TextFlowDirection::Horizontal {
        let m = frame_transform(dir, w, h).inverse();
        for e in &mut ex {
            for p in &mut e.outline {
                let q = m * Point::new(f64::from(p.0), f64::from(p.1));
                *p = (q.x as f32, q.y as f32);
            }
            let [l, t, r, b] = e.gaps;
            e.gaps = if dir == TextFlowDirection::Rotate90 { [t, r, b, l] } else { [b, l, t, r] };
        }
    }
    ex
}

/// Where an object's matrix puts its local coordinates on the page.
pub fn object_transform(o: &PubObject) -> Affine {
    let [x, y, w, h] = o.rect_pt.map(f64::from);
    let turn = if o.rotation_deg.is_finite() { f64::from(o.rotation_deg).to_radians() } else { 0.0 };
    Affine::translate((x, y)) * Affine::rotate_about(turn, Point::new(w / 2.0, h / 2.0))
}

/// An object's outline on the page: its turned rectangle, or with `tight` its drawn shape.
pub fn object_outline(o: &PubObject, tight: bool) -> Vec<Point> {
    let [_, _, w, h] = o.rect_pt;
    let m = object_transform(o);
    if tight {
        if let Some(points) = crate::outline::wrap_outline(o) {
            return points;
        }
        let path = match &o.kind {
            PubObjectKind::Shape(s) => Some(filled_outline(&shape_geometry(s, w, h))),
            PubObjectKind::Picture(p) => {
                p.edit.crop_shape.as_deref().and_then(|n| preset::build(n, f64::from(w), f64::from(h), &[])).map(|g| filled_outline(&g))
            }
            _ => None,
        };
        if let Some(path) = path {
            let mut pts = Vec::new();
            kurbo::flatten(&path, 1.0, |el| match el {
                kurbo::PathEl::MoveTo(p) | kurbo::PathEl::LineTo(p) => pts.push(p),
                _ => {}
            });
            if pts.len() >= 3 {
                let (fx, fy) = (o.props.flip_h, o.props.flip_v);
                return pts
                    .into_iter()
                    .map(|p| m * Point::new(if fx { f64::from(w) - p.x } else { p.x }, if fy { f64::from(h) - p.y } else { p.y }))
                    .collect();
            }
        }
    }
    let (w, h) = (f64::from(w), f64::from(h));
    [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].into_iter().map(|p| m * Point::from(p)).collect()
}

/// The upright rectangle around an object, turned as it is: x, y, width, height.
pub fn object_bounds(o: &PubObject) -> [f32; 4] {
    let pts = object_outline(o, false);
    let (mut a, mut b) = (Point::new(f64::INFINITY, f64::INFINITY), Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY));
    for p in pts {
        a = Point::new(a.x.min(p.x), a.y.min(p.y));
        b = Point::new(b.x.max(p.x), b.y.max(p.y));
    }
    [a.x as f32, a.y as f32, (b.x - a.x) as f32, (b.y - a.y) as f32]
}

// ---------------------------------------------------------------------------------------------
// WordArt
// ---------------------------------------------------------------------------------------------

fn word_art(wa: &WordArtData, w: f32, h: f32, out: &mut Vec<Node>) {
    let st = &wa.style;
    let chars = CharStyle {
        font: st.font.clone().unwrap_or_default(),
        size: if wa.font_size.is_finite() { wa.font_size.clamp(1.0, 1000.0) } else { 36.0 },
        bold: st.bold,
        italic: st.italic,
        tracking: if st.tracking.is_finite() { st.tracking } else { 0.0 },
        ..CharStyle::default()
    };
    let stacked: String;
    let text = if st.vertical {
        stacked = wa.text.chars().filter(|c| !c.is_whitespace()).map(String::from).collect::<Vec<_>>().join("\n");
        &stacked
    } else {
        &wa.text
    };
    let rich = RichText::default();
    let para = layout::ParaStyle { align: TextAlign::Center, line_spacing: if st.vertical { 0.95 } else { 1.1 }, ..Default::default() };
    let story = Story { text, rich: &rich, base: chars, para, hyphenate: false, zoom: 1.0 };
    // Lines break only where the text does.
    let wide = 1.0e5;
    let l = layout::flow(&story, &[Frame { width: wide, height: 1.0e6, columns: 1, ..Default::default() }], None);
    let db = pubcraft_fonts::FontDb::global();

    // Each line's glyphs, with the text centred on x = 0 and starting at y = 0.
    let mut lines: Vec<Vec<(BezPath, f64)>> = Vec::new();
    let mut info: Vec<WarpLine> = Vec::new();
    for line in l.lines.iter().take(200) {
        let mut glyphs = Vec::new();
        for r in &line.runs {
            let unit = f64::from(r.size) / r.face.upem;
            for g in &r.glyphs {
                let mut p = (*db.outline(&r.face, g.gid)).clone();
                if st.even_height
                    && let Some(b) = Some(p.bounding_box()).filter(|b| b.height() > 1.0)
                {
                    // Stretch to the height of the capitals, feet on the baseline.
                    let k = r.face.cap_height / b.height();
                    p = Affine::scale_non_uniform(1.0, k) * Affine::translate((0.0, -b.y1)) * p;
                }
                let x = f64::from(g.x - wide / 2.0);
                let p = Affine::translate((x, f64::from(g.y))) * Affine::scale(unit) * p;
                glyphs.push((p, x + f64::from(g.advance) / 2.0));
            }
        }
        let ink = glyphs.iter().filter(|g| !g.0.elements().is_empty()).map(|g| g.0.bounding_box()).reduce(|a, b| a.union(b));
        let left = f64::from(line.x - wide / 2.0);
        info.push(WarpLine { ink, extent: (left, left + f64::from(line.width)), ref_y: f64::from(line.baseline) });
        lines.push(glyphs);
    }
    let Some(ink) = info.iter().filter_map(|l| l.ink).reduce(|a, b| a.union(b)) else { return };
    let rect = Rect::new(0.0, 0.0, f64::from(w), f64::from(h));
    let name = if st.warp.is_empty() && wa.wave { "textWave1" } else { st.warp.as_str() };
    let mut path = BezPath::new();
    match (!name.is_empty() && !st.vertical).then(|| warp::warp(name, &st.adjust, rect)).flatten() {
        Some(warp) => {
            let follow = warp::is_follow(name);
            let mapper = warp.mapper(&info, rect);
            for (i, glyphs) in lines.iter().enumerate() {
                for (p, pivot) in glyphs {
                    if follow {
                        path.extend(map_path(p, |q| mapper.map_rigid(i, *pivot, q)).iter());
                    } else {
                        path.extend(map_path(p, |q| mapper.map(i, q)).iter());
                    }
                }
            }
        }
        None => {
            // Straight: its own size, made smaller when the box is.
            let k = (rect.width() / ink.width().max(1e-6)).min(rect.height() / ink.height().max(1e-6)).min(1.0);
            let m = Affine::translate(rect.center().to_vec2()) * Affine::scale(k) * Affine::translate(-ink.center().to_vec2());
            for (p, _) in lines.iter().flatten() {
                path.extend((m * p.clone()).iter());
            }
        }
    }
    if !path.is_finite() {
        return;
    }
    match &st.fill {
        Some(f) => {
            let b = path.bounding_box();
            fill_nodes(f, &path, false, [b.x0 as f32, b.y0 as f32, b.width() as f32, b.height() as f32], out);
        }
        None if wa.fill[3] > 0 => out.push(Node::Path { path: path.clone(), fill: Some(Paint::Solid(wa.fill)), even_odd: false, stroke: None }),
        None => {}
    }
    if st.outline_width > 0.0 && wa.outline[3] > 0 {
        let s = Stroke::round(wa.outline, st.outline_width.min(50.0));
        out.push(Node::Path { path, fill: None, even_odd: false, stroke: Some(s) });
    }
}

/// `p` with every point moved by `f`, its straight edges cut up so they bend.
fn map_path(p: &BezPath, f: impl Fn(Point) -> Point) -> BezPath {
    let mut out = BezPath::new();
    let mut at = Point::ZERO;
    let mut open = Point::ZERO;
    for el in p.elements() {
        let seg = match *el {
            kurbo::PathEl::MoveTo(q) => {
                out.move_to(f(q));
                (at, open) = (q, q);
                continue;
            }
            kurbo::PathEl::LineTo(q) => PathSeg::Line(kurbo::Line::new(at, q)),
            kurbo::PathEl::QuadTo(a, q) => PathSeg::Quad(kurbo::QuadBez::new(at, a, q)),
            kurbo::PathEl::CurveTo(a, b, q) => PathSeg::Cubic(kurbo::CubicBez::new(at, a, b, q)),
            kurbo::PathEl::ClosePath => {
                let seg = PathSeg::Line(kurbo::Line::new(at, open));
                for i in 1..8 {
                    out.line_to(f(seg.eval(f64::from(i) / 8.0)));
                }
                out.close_path();
                at = open;
                continue;
            }
        };
        for i in 1..=8 {
            out.line_to(f(seg.eval(f64::from(i) / 8.0)));
        }
        at = seg.end();
    }
    out
}

#[cfg(test)]
mod tests;
