//! The design checker: what would print badly or looks like a mistake.

use crate::model::*;
use crate::render::object_bounds;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum IssueSeverity {
    Warning,
    Info,
}

/// What can be done about an issue at a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    /// Let text shrink until it fits.
    ShrinkText,
    Delete,
    MoveOntoPage,
    ResetProportions,
}

impl Fix {
    pub fn label(self) -> &'static str {
        match self {
            Self::ShrinkText => "Shrink text to fit",
            Self::Delete => "Delete it",
            Self::MoveOntoPage => "Move onto the page",
            Self::ResetProportions => "Reset proportions",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DesignIssue {
    pub page_index: usize,
    pub object_id: Option<u64>,
    pub severity: IssueSeverity,
    pub title: String,
    pub detail: String,
    pub fix: Option<Fix>,
}

/// Pictures below this print visibly coarse.
pub const LOW_DPI: f32 = 150.0;

pub fn run_design_checker(doc: &Publication) -> Vec<DesignIssue> {
    use IssueSeverity::{Info, Warning};
    let mut out = Vec::new();
    let [pw, ph] = doc.page_dims_pt();
    let overflowing = doc.overflowing();
    for (page_index, page) in doc.pages.iter().enumerate() {
        let mut add = |o: Option<&PubObject>, severity, title: String, detail: &str, fix| {
            out.push(DesignIssue { page_index, object_id: o.map(|o| o.id), severity, title, detail: detail.to_owned(), fix });
        };
        if page.objects.is_empty() && doc.pages.len() > 1 {
            add(None, Info, format!("Page {} is empty", page_index + 1), "Empty pages are printed too.", None);
        }
        for o in page.objects.iter().filter(|o| o.visible) {
            let name = &o.name;
            let [x, y, w, h] = object_bounds(o);
            if x + w <= 0.0 || y + h <= 0.0 || x >= pw || y >= ph {
                add(Some(o), Info, format!("{name} is in the scratch area"), "Objects beside the page are not printed.", Some(Fix::MoveOntoPage));
                continue;
            }
            // A bleed is meant to run over the edge; a few points are not.
            let over = [-x, -y, x + w - pw, y + h - ph].into_iter().fold(0.0f32, f32::max);
            if over > 0.5 && !(8.0..=40.0).contains(&over) {
                let detail = "The part beyond the edge is cut off. Run objects at least 9 pt over the edge for a bleed.";
                add(Some(o), Warning, format!("{name} runs off the page"), detail, Some(Fix::MoveOntoPage));
            }
            if o.opacity <= 0.0 {
                add(Some(o), Info, format!("{name} is fully transparent"), "It will not show when printed.", Some(Fix::Delete));
            }
            match &o.kind {
                PubObjectKind::TextBox(t) => {
                    if let Some((_, left)) = overflowing.iter().find(|f| f.0 == o.id) {
                        let detail = format!("{left} characters do not fit. Enlarge the box, link it to another, or shrink the text.");
                        add(Some(o), Warning, format!("{name} has text in overflow"), &detail, Some(Fix::ShrinkText));
                    } else if t.text.trim().is_empty() && t.linked_prev.is_none() && t.fill[3] == 0 && t.stroke_width <= 0.0 {
                        add(Some(o), Info, format!("{name} is empty"), "Type in it or remove it.", Some(Fix::Delete));
                    }
                }
                PubObjectKind::Picture(p) => match &p.image_png {
                    None => add(Some(o), Info, format!("{name} has no picture"), "Choose a picture for the frame or remove it.", None),
                    Some(bytes) => {
                        let Some(pic) = crate::picture::load(bytes, &PictureEdit::default()) else {
                            add(Some(o), Warning, format!("{name} cannot be read"), "Insert the picture again.", None);
                            continue;
                        };
                        let c = crate::picture::clean_crop(p.edit.crop);
                        let (iw, ih) = pic.pixels.dimensions();
                        let (sw, sh) = (iw as f32 * (1.0 - c[0] - c[2]), ih as f32 * (1.0 - c[1] - c[3]));
                        let [_, _, w, h] = o.rect_pt;
                        let dpi = (sw / w.max(1.0)).min(sh / h.max(1.0)) * 72.0;
                        if dpi < LOW_DPI && !crate::drawing::is_drawing(bytes) {
                            let detail = format!("It prints at {dpi:.0} dots per inch; {LOW_DPI:.0} or more look sharp.");
                            add(Some(o), Warning, format!("{name} is low resolution"), &detail, None);
                        }
                        let stretch = (w / h.max(0.1)) / (sw / sh.max(0.1));
                        if !(0.95..=1.05).contains(&stretch) {
                            add(Some(o), Info, format!("{name} is not in proportion"), "The picture is stretched.", Some(Fix::ResetProportions));
                        }
                        if o.props.alt_text.trim().is_empty() {
                            add(Some(o), Info, format!("{name} has no alternative text"), "Describe it for people who cannot see it.", None);
                        }
                    }
                },
                _ => {}
            }
        }
    }
    // Two or more spaces and other colours than ink are the printer's concern.
    out.sort_by_key(|i| (i.severity, i.page_index));
    out
}

impl Publication {
    pub fn apply_fix(&mut self, issue: &DesignIssue) {
        let (Some(id), Some(fix)) = (issue.object_id, issue.fix) else { return };
        let [pw, ph] = self.page_dims_pt();
        match fix {
            Fix::Delete => {
                let was = std::mem::replace(&mut self.active_page, issue.page_index);
                let master = std::mem::take(&mut self.editing_master);
                self.delete_objects(&[id]);
                (self.active_page, self.editing_master) = (was, master);
            }
            Fix::ShrinkText => {
                let head = self.story_head(id);
                if let Some(PubObjectKind::TextBox(t)) = self.find_object_mut(head).map(|o| &mut o.kind) {
                    t.rich.fit = TextFit::ShrinkOnOverflow;
                }
            }
            Fix::MoveOntoPage => {
                if let Some(o) = self.find_object_mut(id) {
                    let [x, y, w, h] = object_bounds(o);
                    o.rect_pt[0] += x.min(pw - w).max(0.0) - x;
                    o.rect_pt[1] += y.min(ph - h).max(0.0) - y;
                }
            }
            Fix::ResetProportions => {
                if let Some(o) = self.find_object_mut(id)
                    && let PubObjectKind::Picture(p) = &o.kind
                    && let Some(pic) = p.image_png.as_ref().and_then(|b| crate::picture::load(b, &PictureEdit::default()))
                {
                    let c = crate::picture::clean_crop(p.edit.crop);
                    let (iw, ih) = pic.pixels.dimensions();
                    let ratio = (iw as f32 * (1.0 - c[0] - c[2])) / (ih as f32 * (1.0 - c[1] - c[3])).max(0.1);
                    let [x, y, w, h] = o.rect_pt;
                    let (nw, nh) = if w / h > ratio { (h * ratio, h) } else { (w, w / ratio) };
                    o.rect_pt = [x + (w - nw) / 2.0, y + (h - nh) / 2.0, nw, nh];
                }
            }
        }
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks;

    fn doc(o: PubObject) -> Publication {
        let mut d = Publication::from_template(TemplateKind::BlankLetter);
        d.insert(o);
        d
    }
    fn titles(d: &Publication) -> Vec<String> {
        run_design_checker(d).into_iter().map(|i| i.title).collect()
    }

    #[test]
    fn templates_are_clean() {
        for k in TemplateKind::ALL {
            let bad: Vec<_> =
                run_design_checker(&Publication::from_template(k)).into_iter().filter(|i| i.severity == IssueSeverity::Warning).collect();
            assert!(bad.is_empty(), "{k:?}: {bad:?}");
        }
    }

    #[test]
    fn overflow_is_found_and_fixed() {
        let mut d = doc(blocks::label([72.0, 72.0, 100.0, 30.0], &"words ".repeat(30), 12.0, [0, 0, 0, 255], TextAlign::Left, VAlign::Top));
        let issues = run_design_checker(&d);
        assert_eq!((issues.len(), issues[0].fix), (1, Some(Fix::ShrinkText)), "{issues:?}");
        d.apply_fix(&issues[0]);
        assert!(run_design_checker(&d).is_empty());
    }

    #[test]
    fn objects_off_the_page_come_back() {
        for x in [-300.0, 700.0, -3.0] {
            let mut d = doc(blocks::rectangle([x, 50.0, 60.0, 60.0], [0, 0, 0, 255], [0; 4], 0.0));
            let issues = run_design_checker(&d);
            assert_eq!(issues.len(), 1, "{x}");
            d.apply_fix(&issues[0]);
            assert!(run_design_checker(&d).is_empty());
        }
        let bleed = doc(blocks::rectangle([-9.0, -9.0, 630.0, 100.0], [0, 0, 0, 255], [0; 4], 0.0));
        assert!(titles(&bleed).is_empty(), "a bleed is no mistake");
    }

    #[test]
    fn coarse_and_stretched_pictures_are_reported() {
        let mut png = Vec::new();
        image::RgbaImage::new(100, 100).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let mut o = blocks::rectangle([72.0, 72.0, 300.0, 150.0], [0; 4], [0; 4], 0.0);
        o.name = "Photo".into();
        o.kind = PubObjectKind::Picture(PictureData { image_png: Some(ImageBytes::new(png)), ..PictureData::empty() });
        let mut d = doc(o);
        assert_eq!(titles(&d), ["Photo is low resolution", "Photo is not in proportion", "Photo has no alternative text"]);
        let i = run_design_checker(&d).into_iter().find(|i| i.fix == Some(Fix::ResetProportions)).unwrap();
        d.apply_fix(&i);
        assert_eq!(d.objects()[0].rect_pt, [147.0, 72.0, 150.0, 150.0]);
    }
}
