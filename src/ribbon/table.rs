//! The tabs for tables.

use egui::{Ui, vec2};
use pubcraft_core::model::*;
use pubcraft_core::ops::TableFormat;

use crate::app::App;
use crate::lang::tr;
use crate::widgets::{self as w, State};

impl App {
    fn table(&self) -> Option<(TableData, [usize; 4])> {
        let (id, range) = self.s.cell_range()?;
        match &self.s.doc.find_object(id)?.kind {
            PubObjectKind::Table(t) => Some((t.clone(), range)),
            _ => None,
        }
    }

    /// Change the table itself, whatever cells are selected.
    fn whole_table(&mut self, label: &str, f: impl FnOnce(&mut TableData)) {
        self.s.change_table(label, |t, _| f(t));
    }

    pub fn table_design_tab(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let Some((table, [r0, c0, _, _])) = self.table() else { return };
        let p = self.s.doc.palette();
        w::group(ui, &t, "Table Formats", None, |ui| {
            for (f, name) in TableFormat::ALL {
                let version = u64::from(u32::from_le_bytes(p.primary));
                let r = w::tile(ui, &t, vec2(52.0, 46.0), "", name, false, |ui, r| {
                    self.pics.objects(ui, r, &format!("table {name}"), version, || {
                        let d = Publication::from_template(TemplateKind::BlankLetter);
                        let mut o = d.new_table(4, 3, [0.0, 0.0, 90.0, 72.0]);
                        if let PubObjectKind::Table(t) = &mut o.kind {
                            f.apply(t, &p);
                            t.cells.iter_mut().flatten().for_each(|c| *c = "Text".into());
                        }
                        vec![o]
                    });
                });
                if r.clicked() {
                    self.whole_table("Table Format", |t| f.apply(t, &p));
                }
            }
            let mut header = table.header_row;
            let b = ui.checkbox(&mut header, tr("Header\nrow"));
            crate::keytips::offer(ui, &b, "Header row");
            if b.changed() {
                self.whole_table("Header Row", |t| t.header_row = header);
            }
        });
        let cell = table.cell_style(r0, c0);
        w::group(ui, &t, "Cells", None, |ui| {
            ui.vertical(|ui| {
                let b = w::small(ui, &t, "Fill", "fill", State::default(), true);
                w::menu(&b, true, |ui| {
                    if let Some(c) = w::colors(ui, &t, &p, cell.fill, Some("No Fill")) {
                        self.s.style_cells("Cell Fill", |s| s.fill = Some(c));
                    }
                });
                let b = w::small(ui, &t, "Line Colour", "outline", State::default(), true);
                w::menu(&b, true, |ui| {
                    if let Some(c) = w::colors(ui, &t, &p, Some(table.border_color), None) {
                        self.pen.0 = c;
                        self.whole_table("Line Colour", |t| t.border_color = c);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(tr("Line width")).size(11.0));
                    let mut v = table.border_width;
                    if w::number(ui, &mut v, 0.0..=24.0, 0.05, " pt", 2) {
                        self.pen.1 = v;
                        self.whole_table("Line Width", |t| t.border_width = v);
                    }
                });
            });
            let b = w::big(ui, &t, "Borders", "borders", State::default(), true);
            w::menu(&b, true, |ui| self.borders_menu(ui));
            let b = w::big(ui, &t, "Diagonals", "diagonal", State::on(cell.diagonals != [false; 2]), true);
            w::menu(&b, false, |ui| {
                for (name, d) in
                    [("No Division", [false, false]), ("Divide Down", [true, false]), ("Divide Up", [false, true]), ("Both", [true, true])]
                {
                    if w::check(ui, name, cell.diagonals == d) {
                        self.s.style_cells("Diagonals", |s| s.diagonals = d);
                    }
                }
            });
        });
        w::group(ui, &t, "Effects", None, |ui| {
            let b = w::big(ui, &t, "Effects", "effects", State::default(), true);
            w::menu(&b, true, |ui| self.effects_menu(ui));
        });
        self.arrange_group(ui);
        self.size_group(ui);
    }

    /// Lines around, between or on one side of the selected cells, with the pen.
    fn borders_menu(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let p = self.s.doc.palette();
        ui.horizontal(|ui| {
            ui.label(tr("Pen"));
            if let Some(c) = w::color_menu(ui, &t, &p, ("Line colour", "outline"), Some(self.pen.0), None) {
                self.pen.0 = c;
            }
            w::number(ui, &mut self.pen.1, 0.0..=24.0, 0.05, " pt", 2);
        });
        let line = Some((self.pen.0, self.pen.1));
        let none = Some(([0; 4], 0.0));
        for (name, sides, inner, what) in [
            ("No Borders", [true; 4], true, none),
            ("All Borders", [true; 4], true, line),
            ("Outside Borders", [true; 4], false, line),
            ("Left", [true, false, false, false], false, line),
            ("Top", [false, true, false, false], false, line),
            ("Right", [false, false, true, false], false, line),
            ("Bottom", [false, false, false, true], false, line),
        ] {
            if w::item(ui, name) {
                self.s.change_table("Borders", |t, [r0, c0, r1, c1]| {
                    for r in r0..=r1 {
                        for c in c0..=c1 {
                            let edge = [c == c0, r == r0, c == c1, r == r1];
                            t.style_cell(r, c, |s| {
                                let mut b = s.borders.unwrap_or_default();
                                for i in 0..4 {
                                    if sides[i] && (inner || edge[i]) {
                                        b[i] = what;
                                    }
                                }
                                s.borders = Some(b);
                            });
                        }
                    }
                });
                ui.close();
            }
        }
        if w::item(ui, "Same as the Table") {
            self.s.style_cells("Borders", |s| s.borders = None);
            ui.close();
        }
    }

    pub fn table_layout_tab(&mut self, ui: &mut Ui) {
        let t = self.theme;
        let Some((table, range)) = self.table() else { return };
        let [r0, c0, r1, c1] = range;
        w::group(ui, &t, "Table", None, |ui| {
            let b = w::big(ui, &t, "Select", "select", State::default(), true);
            w::menu(&b, false, |ui| {
                let (lr, lc) = (table.rows - 1, table.cols - 1);
                for (name, to) in [("Cell", [r0, c0, r0, c0]), ("Column", [0, c0, lr, c1]), ("Row", [r0, 0, r1, lc]), ("Table", [0, 0, lr, lc])] {
                    if w::item(ui, name) {
                        self.s.stop_editing();
                        self.s.cells = Some(to);
                    }
                }
            });
        });
        w::group(ui, &t, "Rows & Columns", None, |ui| {
            let b = w::big(ui, &t, "Delete", "delete", State::default(), true);
            w::menu(&b, false, |ui| {
                if ui.add_enabled(r1 - r0 + 1 < table.rows, egui::Button::new(tr("Delete Rows"))).clicked() {
                    self.s.change_table("Delete Rows", |t, _| (r0..=r1).for_each(|_| t.delete_row(r0)));
                }
                if ui.add_enabled(c1 - c0 + 1 < table.cols, egui::Button::new(tr("Delete Columns"))).clicked() {
                    self.s.change_table("Delete Columns", |t, _| (c0..=c1).for_each(|_| t.delete_col(c0)));
                }
                if w::item(ui, "Delete Table") {
                    self.s.stop_editing();
                    self.s.cells = None;
                    self.s.change("Delete Table", |m| {
                        let ids = m.selection.clone();
                        m.doc.delete_objects(&ids);
                    });
                }
            });
            ui.vertical(|ui| {
                if w::small(ui, &t, "Insert Above", "insert_row", State::default(), false).clicked() {
                    self.s.change_table("Insert Rows", |t, _| (r0..=r1).for_each(|_| t.insert_row(r0)));
                }
                if w::small(ui, &t, "Insert Below", "insert_row", State::default(), false).clicked() {
                    self.s.change_table("Insert Rows", |t, _| (r0..=r1).for_each(|_| t.insert_row(r1 + 1)));
                }
            });
            ui.vertical(|ui| {
                if w::small(ui, &t, "Insert Left", "insert_col", State::default(), false).clicked() {
                    self.s.change_table("Insert Columns", |t, _| (c0..=c1).for_each(|_| t.insert_col(c0)));
                }
                if w::small(ui, &t, "Insert Right", "insert_col", State::default(), false).clicked() {
                    self.s.change_table("Insert Columns", |t, _| (c0..=c1).for_each(|_| t.insert_col(c1 + 1)));
                }
            });
        });
        w::group(ui, &t, "Merge", None, |ui| {
            let many = r0 != r1 || c0 != c1;
            if w::big(ui, &t, "Merge\nCells", "merge", State::enabled(many), false).clicked() {
                self.s.change_table("Merge Cells", |t, _| {
                    t.merge_cells(r0, c0, r1, c1);
                });
            }
            let merged = table.layout.merges.iter().any(|m| m.contains(r0, c0));
            if w::big(ui, &t, "Split\nCells", "split", State::enabled(merged), false).clicked() {
                self.s.change_table("Split Cells", |t, _| {
                    t.split_cell(r0, c0);
                });
            }
        });
        w::group(ui, &t, "Cell Size", None, |ui| {
            if w::big(ui, &t, "Even\nRows", "insert_row", State::default(), false).on_hover_text(tr("Make all rows equally high")).clicked() {
                self.whole_table("Even Rows", |t| t.layout.row_heights.clear());
            }
            if w::big(ui, &t, "Even\nColumns", "insert_col", State::default(), false).on_hover_text(tr("Make all columns equally wide")).clicked() {
                self.whole_table("Even Columns", |t| t.layout.col_widths.clear());
            }
            let grow = table.layout.grow_to_fit;
            if w::big(ui, &t, "Grow to\nFit Text", "fit", State::on(grow), false).clicked() {
                self.whole_table("Grow to Fit Text", |t| t.layout.grow_to_fit = !grow);
            }
        });
        w::group(ui, &t, "Alignment", None, |ui| {
            let cell = table.cell_style(r0, c0);
            if let Some((a, v)) = self.nine(ui, cell.align, cell.valign) {
                self.s.style_cells("Align Cells", |s| (s.align, s.valign) = (Some(a), Some(v)));
            }
            let b = w::big(ui, &t, "Cell\nMargins", "margins", State::default(), true);
            w::menu(&b, true, |ui| {
                let now = table.layout.cell_margin.unwrap_or(4.0);
                for (name, v) in [("None", 0.0), ("Narrow", 2.0), ("Moderate", 4.0), ("Wide", 8.0)] {
                    if w::check(ui, name, (now - v).abs() < 0.01) {
                        self.whole_table("Cell Margins", |t| t.layout.cell_margin = Some(v));
                        ui.close();
                    }
                }
                let mut v = now;
                if self.length(ui, &mut v, 0.0..=72.0) {
                    self.whole_table("Cell Margins", |t| t.layout.cell_margin = Some(v));
                }
            });
        });
        self.arrange_group(ui);
        self.size_group(ui);
    }
}
