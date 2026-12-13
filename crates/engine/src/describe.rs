//! A publication, and the commands themselves, put into words.

use pubcraft_core::gallery;
use pubcraft_core::model::*;
use pubcraft_core::ops::text_of;
use serde_json::{Value, json};

use crate::COMMANDS;

/// Longest piece of text an outline shows of one object.
const SNIPPET: usize = 200;

pub fn hex([r, g, b, a]: Rgba) -> String {
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

fn round(v: f32) -> f64 {
    (f64::from(v) * 100.0).round() / 100.0
}

/// The text of an object, cell by cell for a table.
pub fn text(o: &PubObject) -> String {
    match &o.kind {
        PubObjectKind::WordArt(w) => w.text.clone(),
        PubObjectKind::Table(t) => t.cells.iter().map(|r| r.join("\t")).collect::<Vec<_>>().join("\n"),
        PubObjectKind::BuildingBlock(b) => format!("{}\n{}", b.title, b.body).trim().to_owned(),
        PubObjectKind::Picture(p) if p.show_caption => p.caption.clone(),
        _ => text_of(o).map(|t| t.text.clone()).unwrap_or_default(),
    }
}

/// One object: what it is, where it is and what it says.
pub fn object_json(o: &PubObject, full: bool) -> Value {
    let [x, y, w, h] = o.rect_pt.map(round);
    let mut v = json!({ "id": o.id, "type": o.kind.type_name(), "name": o.name, "x": x, "y": y, "width": w, "height": h });
    let mut put = |k: &str, value: Value| {
        v[k] = value;
    };
    let words = text(o);
    if full || words.chars().count() <= SNIPPET {
        if !words.is_empty() {
            put("text", words.into());
        }
    } else {
        put("text", words.chars().take(SNIPPET).chain(['\u{2026}']).collect::<String>().into());
        put("characters", words.chars().count().into());
    }
    if o.rotation_deg != 0.0 {
        put("rotation", round(o.rotation_deg).into());
    }
    if o.opacity < 1.0 {
        put("opacity", round(o.opacity).into());
    }
    if !o.visible {
        put("visible", false.into());
    }
    if o.locked {
        put("locked", true.into());
    }
    if let Some(g) = o.group_id {
        put("group", g.into());
    }
    if !o.props.alt_text.is_empty() {
        put("alt_text", o.props.alt_text.clone().into());
    }
    if let Some(l) = &o.props.link {
        put("link", l.clone().into());
    }
    match &o.kind {
        PubObjectKind::Shape(s) => {
            if let Some(p) = s.style.preset.as_deref() {
                put("type", gallery::SHAPES.iter().find(|i| i.name == p).map_or(p, |i| i.label).into());
                put("shape", p.into());
            }
            put("fill", hex(s.fill).into());
            put("line", hex(s.stroke).into());
        }
        PubObjectKind::TextBox(t) => {
            put("font", t.font_family.clone().into());
            put("size", round(t.font_size).into());
            if let Some(n) = t.linked_next {
                put("continues_in", n.into());
            }
            if let Some(p) = t.linked_prev {
                put("continues_from", p.into());
            }
        }
        PubObjectKind::Picture(p) => put("has_picture", p.image_png.is_some().into()),
        PubObjectKind::Table(t) => {
            put("rows", t.rows.into());
            put("columns", t.cols.into());
        }
        _ => {}
    }
    v
}

/// The publication page by page, with the id of every object.
pub fn outline(doc: &Publication) -> Value {
    let [w, h] = doc.page_dims_pt().map(round);
    let overflow = doc.overflowing();
    let objects = |list: &[PubObject]| -> Vec<Value> {
        list.iter()
            .map(|o| {
                let mut v = object_json(o, false);
                if let Some((_, left)) = overflow.iter().find(|f| f.0 == o.id) {
                    v["does_not_fit"] = (*left).into();
                }
                v
            })
            .collect()
    };
    let pages: Vec<Value> = doc
        .pages
        .iter()
        .enumerate()
        .map(|(i, p)| json!({ "page": i + 1, "number": doc.page_label(i), "name": p.name, "objects": objects(&p.objects) }))
        .collect();
    let masters: Vec<Value> = doc.masters.iter().map(|m| json!({ "name": m.name, "objects": objects(&m.objects) })).collect();
    json!({
        "title": doc.title,
        "file": doc.file_path,
        "unsaved": doc.dirty,
        "width": w,
        "height": h,
        "unit": "points, from the top left corner of the page",
        "pages": pages,
        "masters": masters,
    })
}

/// Every command with its parameters, for programs.
pub fn commands_json() -> Value {
    let one = |c: &crate::Command| {
        let params: Vec<Value> =
            c.params.iter().map(|p| json!({ "name": p.name, "type": p.kind.label(), "required": p.required, "about": p.about })).collect();
        json!({ "id": c.id, "about": c.about, "effect": c.effect.label(), "params": params })
    };
    COMMANDS.iter().map(one).collect()
}

/// `docs/commands.md`.
pub fn markdown() -> String {
    let colors: Vec<String> = crate::args::SCHEME_COLORS.iter().map(|c| format!("`{c}`")).collect();
    let mut out = format!(
        "# Commands\n\n\
         Made from the list in `crates/engine`. Do not edit it by hand: \
         `UPDATE_DOCS=1 cargo test -p pubcraft-engine` writes it again.\n\n\
         The command line, the window's [control channel](control-protocol.md) and the [MCP server](mcp.md) \
         all take these. Pages count from 1. Lengths are in points unless they say otherwise (`0.5in`, `12mm`, `2cm`), \
         from the top left corner of the page. Colours are `#RRGGBB`, `#RRGGBBAA`, `none`, or one of the scheme's: \
         {}.\n",
        colors.join(", ")
    );
    let mut group = "";
    for c in COMMANDS {
        let g = c.id.split('.').next().unwrap_or_default();
        if g != group {
            group = g;
            let mut title = g.to_owned();
            title[..1].make_ascii_uppercase();
            out.push_str(&format!("\n## {title}\n"));
        }
        out.push_str(&format!("\n### `{}`\n\n{} ({})\n", c.id, c.about, c.effect.label()));
        if !c.params.is_empty() {
            out.push_str("\n| Parameter | Holds | Meaning |\n|---|---|---|\n");
            for p in c.params {
                let need = if p.required { ", required" } else { "" };
                out.push_str(&format!("| `{}` | {}{need} | {} |\n", p.name, p.kind.label(), p.about));
            }
        }
    }
    out
}
