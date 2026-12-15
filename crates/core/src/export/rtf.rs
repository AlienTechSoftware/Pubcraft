//! Paragraph tabs that the shared RTF writer does not yet emit.

use std::fmt::Write as _;

use craft_wordmodel::props::{TabAlign, TabLeader, TabStop, VMerge};
use craft_wordmodel::{Block, Blocks, Document};

pub(super) fn write(doc: &Document) -> String {
    let rtf = craft_rtf::doc::export_with_generator(doc, "Pubcraft");
    let mut paragraphs = Vec::new();
    collect_tabs(&doc.body, &mut paragraphs);
    if paragraphs.iter().all(|tabs| tabs.is_empty()) {
        return rtf;
    }

    // The shared writer starts body and cell paragraphs on fresh lines. Inline groups,
    // including list labels with their own paragraph reset, do not start this way.
    const START: &str = r"\pard\plain";
    if rtf.lines().filter(|line| line.starts_with(START)).count() != paragraphs.len() {
        return rtf;
    }

    let mut out = String::with_capacity(rtf.len());
    let mut paragraphs = paragraphs.into_iter();
    for line in rtf.split_inclusive('\n') {
        if let Some(rest) = line.strip_prefix(START) {
            out.push_str(START);
            for tab in paragraphs.next().expect("one tab list per paragraph") {
                write_tab(&mut out, tab);
            }
            out.push_str(rest);
        } else {
            out.push_str(line);
        }
    }
    out
}

fn collect_tabs<'a>(blocks: &'a Blocks, paragraphs: &mut Vec<&'a [TabStop]>) {
    for block in blocks {
        match block.as_ref() {
            Block::Para(p) => paragraphs.push(p.props.tabs.as_deref().unwrap_or_default()),
            Block::Table(table) => {
                for cell in table.rows.iter().flat_map(|row| &row.cells) {
                    if cell.props.vmerge == VMerge::Continue || cell.blocks.is_empty() {
                        // The shared writer emits a placeholder paragraph for these cells.
                        paragraphs.push(&[]);
                    } else {
                        collect_tabs(&cell.blocks, paragraphs);
                    }
                }
            }
        }
    }
}

fn write_tab(out: &mut String, tab: &TabStop) {
    if !tab.pos.is_finite() || tab.pos < 0.0 || tab.align == TabAlign::Clear {
        return;
    }
    out.push_str(match tab.align {
        TabAlign::Center => r"\tqc",
        TabAlign::Right => r"\tqr",
        TabAlign::Decimal => r"\tqdec",
        _ => "",
    });
    out.push_str(match tab.leader {
        TabLeader::None => "",
        TabLeader::Dot => r"\tldot",
        TabLeader::Hyphen => r"\tlhyph",
        TabLeader::Underscore => r"\tlul",
        TabLeader::MiddleDot => r"\tlmdot",
    });
    let word = if tab.align == TabAlign::Bar { "tb" } else { "tx" };
    let _ = write!(out, "\\{word}{}", (f64::from(tab.pos) * 20.0).round() as i32);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn tabs_stay_with_their_cell_after_a_vertical_merge() {
        let mut table = craft_wordmodel::table::Table::new(2, 2, 300.0);
        table.rows[0].cells[0].props.vmerge = VMerge::Restart;
        table.rows[1].cells[0].props.vmerge = VMerge::Continue;
        let mut text = craft_wordmodel::Paragraph::with_text(r"\pard\plain", Default::default());
        text.props.tabs = Some(vec![TabStop { pos: 72.0, align: TabAlign::Right, leader: TabLeader::Dot }]);
        table.rows[1].cells[1].blocks = vec![Arc::new(Block::Para(text))];
        let mut doc = Document::default();
        doc.body = vec![Arc::new(Block::Table(table))];
        let out = write(&doc);
        let stops: Vec<_> = out.lines().filter(|line| line.contains(r"\tx1440")).collect();
        assert_eq!(stops.len(), 1);
        assert!(stops[0].contains(r"\tqr\tldot\tx1440") && stops[0].contains(r"\\pard\\plain") && stops[0].ends_with(r"\cell"));
    }
}
