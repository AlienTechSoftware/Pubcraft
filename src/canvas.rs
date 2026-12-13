use std::collections::HashMap;

use chrono::{Datelike, NaiveDate};
use egui::{
    Align2, Color32, ColorImage, CornerRadius, CursorIcon, FontId, Frame, Id, Key, Painter, Pos2,
    Rect, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2,
};

use crate::model::{
    BuildingBlockKind, GuideAxis, Margins, MeasureUnit, PT_PER_CM, PT_PER_INCH, PageBackground,
    PlaceholderArt, PubObject, PubObjectKind, Publication, ShapeKind, TextAlign,
};
use crate::text_layout::layout_text_box;
use crate::theme::ThemeTokens;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ActiveTool {
    #[default]
    Select,
    DrawTextBox,
    DrawShape(ShapeKind),
    LinkTextBox(u64),
    FormatPainter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeHandle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
    Rotate,
}

#[derive(Clone, Debug)]
pub enum DragState {
    Pan {
        start_pointer: Pos2,
        start_pan: Vec2,
    },
    MoveSelection {
        start_pt: Pos2,
        originals: Vec<(u64, [f32; 4])>,
    },
    Resize {
        object_id: u64,
        handle: ResizeHandle,
        start_pt: Pos2,
        orig_rect: [f32; 4],
        orig_rot: f32,
    },
    Marquee {
        start_pt: Pos2,
        current_pt: Pos2,
    },
    DrawNew {
        tool: ActiveTool,
        start_pt: Pos2,
        current_pt: Pos2,
    },
}

pub struct CanvasState {
    pub zoom: f32,
    pub pan_pt: Vec2,
    pub selected_ids: Vec<u64>,
    pub inline_edit_id: Option<u64>,
    pub inline_table_cell: Option<(u64, usize, usize)>,
    pub active_tool: ActiveTool,
    pub drag: Option<DragState>,
    pub cursor_page_pt: Option<Pos2>,
    pub snap_lines_x: Vec<f32>,
    pub snap_lines_y: Vec<f32>,
    pub request_fit_page: bool,
    pub textures: HashMap<u64, TextureHandle>,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            zoom: 0.71,
            pan_pt: Vec2::ZERO,
            selected_ids: Vec::new(),
            inline_edit_id: None,
            inline_table_cell: None,
            active_tool: ActiveTool::Select,
            drag: None,
            cursor_page_pt: None,
            snap_lines_x: Vec::new(),
            snap_lines_y: Vec::new(),
            request_fit_page: true,
            textures: HashMap::new(),
        }
    }
}

pub fn rgba(c: [u8; 4], opacity: f32) -> Color32 {
    let a = ((c[3] as f32) * opacity.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], a)
}

#[derive(Default)]
pub struct CanvasOutput {
    pub changed_snapshot: bool,
    pub context_menu_pos: Option<Pos2>,
    pub apply_format_painter_to: Option<u64>,
    pub linked_pair: Option<(u64, u64)>,
}

fn ensure_picture_texture<'a>(
    ctx: &egui::Context,
    textures: &'a mut HashMap<u64, TextureHandle>,
    obj_id: u64,
    bytes: &[u8],
) -> Option<&'a TextureHandle> {
    if let std::collections::hash_map::Entry::Vacant(entry) = textures.entry(obj_id) {
        let dyn_img = image::load_from_memory(bytes).ok()?;
        let rgba_img = dyn_img.to_rgba8();
        let size = [rgba_img.width() as usize, rgba_img.height() as usize];
        let color_img = ColorImage::from_rgba_unmultiplied(size, rgba_img.as_raw());
        let handle = ctx.load_texture(
            format!("pub_pic_{obj_id}"),
            color_img,
            TextureOptions::LINEAR,
        );
        entry.insert(handle);
    }
    textures.get(&obj_id)
}

/// Compute effective display text for every TextBox on a page, applying Mail Merge preview
/// substitution and flowing overflow text across linked TextBox chains.
fn compute_page_text_flow(
    ui: &Ui,
    pub_doc: &Publication,
    page: &crate::model::PubPage,
) -> HashMap<u64, String> {
    let mut resolved: HashMap<u64, String> = HashMap::new();
    for obj in &page.objects {
        if let PubObjectKind::TextBox(tb) = &obj.kind {
            resolved.insert(obj.id, pub_doc.resolve_merge_text(&tb.text));
        }
    }
    // Walk chains starting from head frames (no linked_prev)
    let heads: Vec<u64> = page
        .objects
        .iter()
        .filter_map(|o| match &o.kind {
            PubObjectKind::TextBox(tb) if tb.linked_prev.is_none() && tb.linked_next.is_some() => {
                Some(o.id)
            }
            _ => None,
        })
        .collect();

    for head_id in heads {
        let mut cur_id = head_id;
        let mut carried_overflow = String::new();
        let mut visited = Vec::new();
        while !visited.contains(&cur_id) {
            visited.push(cur_id);
            let Some(obj) = page.objects.iter().find(|o| o.id == cur_id) else {
                break;
            };
            let PubObjectKind::TextBox(tb) = &obj.kind else {
                break;
            };
            let effective = if carried_overflow.is_empty() {
                resolved.get(&cur_id).cloned().unwrap_or_default()
            } else {
                let own = resolved.get(&cur_id).cloned().unwrap_or_default();
                if own.trim().is_empty() || cur_id != head_id {
                    carried_overflow.clone()
                } else {
                    format!("{carried_overflow}\n{own}")
                }
            };
            resolved.insert(cur_id, effective.clone());
            let inner_w = (obj.rect_pt[2] - tb.margin_pt * 2.0).max(16.0);
            let inner_h = (obj.rect_pt[3] - tb.margin_pt * 2.0).max(10.0);
            let lay = layout_text_box(
                ui,
                &effective,
                tb.font_size,
                tb.line_spacing,
                tb.bulleted,
                tb.hyphenate,
                inner_w,
                inner_h,
            );
            carried_overflow = lay.overflow_text;
            let Some(next) = tb.linked_next else { break };
            cur_id = next;
        }
    }
    resolved
}

pub fn show_canvas(
    ui: &mut Ui,
    pub_doc: &mut Publication,
    canvas: &mut CanvasState,
    unit: MeasureUnit,
    show_rulers: bool,
    theme: &ThemeTokens,
) -> CanvasOutput {
    let mut output = CanvasOutput::default();
    let full_rect = ui.available_rect_before_wrap();
    if full_rect.width() < 40.0 || full_rect.height() < 40.0 {
        return output;
    }

    let ruler_thick = if show_rulers { 22.0 } else { 0.0 };
    let viewport_rect = Rect::from_min_max(
        pos2(
            full_rect.left() + ruler_thick,
            full_rect.top() + ruler_thick,
        ),
        full_rect.max,
    );

    let [pw, ph] = pub_doc.page_dims_pt();
    let spread_gap = 28.0;
    let total_spread_w = if pub_doc.two_page_spread && pub_doc.pages.len() > 1 {
        pw * 2.0 + spread_gap
    } else {
        pw
    };

    if canvas.request_fit_page {
        let avail_w = (viewport_rect.width() - 64.0).max(120.0);
        let avail_h = (viewport_rect.height() - 48.0).max(120.0);
        let fit_zoom = (avail_w / total_spread_w)
            .min(avail_h / ph)
            .clamp(0.25, 2.5);
        canvas.zoom = fit_zoom;
        canvas.pan_pt = Vec2::ZERO;
        canvas.request_fit_page = false;
    }

    let z = canvas.zoom.clamp(0.2, 4.0);
    let page_origin_screen = pos2(
        viewport_rect.center().x - (total_spread_w * z) * 0.5 + canvas.pan_pt.x,
        viewport_rect.top() + 24.0 + canvas.pan_pt.y,
    );

    let pt_to_screen = |pt: Pos2| -> Pos2 {
        pos2(
            page_origin_screen.x + pt.x * z,
            page_origin_screen.y + pt.y * z,
        )
    };
    let screen_to_pt = |scr: Pos2| -> Pos2 {
        pos2(
            (scr.x - page_origin_screen.x) / z,
            (scr.y - page_origin_screen.y) / z,
        )
    };
    let rect_pt_to_screen = |r: [f32; 4]| -> Rect {
        Rect::from_min_size(
            pos2(
                page_origin_screen.x + r[0] * z,
                page_origin_screen.y + r[1] * z,
            ),
            vec2(r[2] * z, r[3] * z),
        )
    };

    // Background scratch area
    ui.painter()
        .rect_filled(viewport_rect, 0.0, theme.workspace_bg);

    let canvas_resp = ui.interact(
        viewport_rect,
        Id::unique("mspub_canvas_interact"),
        Sense::click_and_drag(),
    );

    // Zoom with Ctrl+Scroll, Pan with Scroll
    if viewport_rect.contains(ui.input(|i| i.pointer.hover_pos()).unwrap_or(Pos2::ZERO)) {
        let (scroll, ctrl) = ui.input(|i| {
            (
                i.smooth_scroll_delta,
                i.modifiers.ctrl || i.modifiers.command,
            )
        });
        if ctrl && scroll.y.abs() > 0.1 {
            let factor = (1.0 + scroll.y * 0.002).clamp(0.85, 1.15);
            canvas.zoom = (canvas.zoom * factor).clamp(0.2, 4.0);
        } else if scroll != Vec2::ZERO {
            canvas.pan_pt += scroll;
        }
    }

    if let Some(hover) = ui.input(|i| i.pointer.hover_pos()) {
        if viewport_rect.contains(hover) {
            canvas.cursor_page_pt = Some(screen_to_pt(hover));
        } else {
            canvas.cursor_page_pt = None;
        }
    }

    // Determine visible pages (single page or spread)
    let page_indices: Vec<usize> = if pub_doc.two_page_spread && pub_doc.pages.len() > 1 {
        if pub_doc.active_page + 1 < pub_doc.pages.len() {
            vec![pub_doc.active_page, pub_doc.active_page + 1]
        } else {
            vec![pub_doc.active_page.saturating_sub(1), pub_doc.active_page]
        }
    } else {
        vec![pub_doc.active_page]
    };

    let painter = ui.painter_at(viewport_rect);

    // Draw scratch area subtle border
    let _ = (total_spread_w, ph);

    // Render pages
    for (slot, &p_idx) in page_indices.iter().enumerate() {
        let x_off = slot as f32 * (pw + spread_gap);
        let page_screen = Rect::from_min_size(pt_to_screen(pos2(x_off, 0.0)), vec2(pw * z, ph * z));

        let Some(page) = pub_doc.pages.get(p_idx) else {
            continue;
        };
        paint_page_background(&painter, page_screen, page.background);

        // Master page header/footer/objects
        if let Some(mid) = page.master_id
            && let Some(master) = pub_doc.masters.iter().find(|m| m.id == mid)
        {
            let m_alpha = if pub_doc.editing_master { 1.0 } else { 0.72 };
            for mobj in &master.objects {
                paint_object(
                    ui,
                    &painter,
                    mobj,
                    rect_pt_to_screen([
                        mobj.rect_pt[0] + x_off,
                        mobj.rect_pt[1],
                        mobj.rect_pt[2],
                        mobj.rect_pt[3],
                    ]),
                    z,
                    pub_doc.guides.show_boundaries,
                    m_alpha,
                    None,
                    Some(&mut canvas.textures),
                );
            }
            if !master.header_text.is_empty() {
                painter.text(
                    pos2(
                        page_screen.right() - pub_doc.margins.right * z,
                        page_screen.top() + 14.0 * z,
                    ),
                    Align2::RIGHT_TOP,
                    &master.header_text,
                    FontId::proportional((8.5 * z).max(6.0)),
                    Color32::from_rgba_unmultiplied(110, 118, 122, (220.0 * m_alpha) as u8),
                );
            }
            if !master.footer_text.is_empty() || master.show_page_number {
                let txt = if master.show_page_number {
                    if master.footer_text.is_empty() {
                        format!("Page {}", p_idx + 1)
                    } else {
                        format!("{}   •   Page {}", master.footer_text, p_idx + 1)
                    }
                } else {
                    master.footer_text.clone()
                };
                painter.text(
                    pos2(page_screen.center().x, page_screen.bottom() - 12.0 * z),
                    Align2::CENTER_BOTTOM,
                    txt,
                    FontId::proportional((8.5 * z).max(6.0)),
                    Color32::from_rgba_unmultiplied(110, 118, 122, (220.0 * m_alpha) as u8),
                );
            }
        }

        // Page outline (crisp light gray border matching MS Publisher)
        let border_col = Color32::from_rgb(198, 198, 198);
        painter.rect_stroke(
            page_screen,
            0.0,
            Stroke::new(1.0, border_col),
            StrokeKind::Outside,
        );

        // Objects on this page
        if !pub_doc.editing_master {
            let text_flow = compute_page_text_flow(ui, pub_doc, page);
            for obj in &page.objects {
                let obj_rect = rect_pt_to_screen([
                    obj.rect_pt[0] + x_off,
                    obj.rect_pt[1],
                    obj.rect_pt[2],
                    obj.rect_pt[3],
                ]);
                let is_inline =
                    canvas.inline_edit_id == Some(obj.id) && p_idx == pub_doc.active_page;
                let override_text = text_flow.get(&obj.id).map(String::as_str);
                paint_object(
                    ui,
                    &painter,
                    obj,
                    obj_rect,
                    z,
                    pub_doc.guides.show_boundaries && !is_inline,
                    if is_inline { 0.15 } else { 1.0 },
                    override_text,
                    Some(&mut canvas.textures),
                );
            }
        }

        // Guides overlay (margins, grid columns/rows, custom ruler guides)
        if pub_doc.guides.show_guides {
            paint_guides(
                &painter,
                page_screen,
                [pw, ph],
                &pub_doc.margins,
                &pub_doc.guides,
                z,
            );
        }
    }

    // Linked text box connector badges on active page
    if !pub_doc.editing_master
        && let Some(page) = pub_doc.pages.get(pub_doc.active_page)
    {
        for obj in &page.objects {
            if let PubObjectKind::TextBox(tb) = &obj.kind
                && let Some(next_id) = tb.linked_next
                && let Some(next_obj) = page.objects.iter().find(|o| o.id == next_id)
            {
                let a = rect_pt_to_screen(obj.rect_pt);
                let b = rect_pt_to_screen(next_obj.rect_pt);
                let start = pos2(a.right() - 6.0, a.bottom() - 6.0);
                let end = pos2(b.left() + 6.0, b.top() + 6.0);
                painter.line_segment(
                    [start, end],
                    Stroke::new(1.2, Color32::from_rgba_unmultiplied(7, 117, 104, 150)),
                );
                painter.circle_filled(start, 4.0, theme.accent);
                painter.circle_filled(end, 4.0, theme.accent);
            }
        }
    }

    // Dynamic smart snap lines while dragging
    for &sx in &canvas.snap_lines_x {
        let x_scr = pt_to_screen(pos2(sx, 0.0)).x;
        painter.line_segment(
            [
                pos2(x_scr, viewport_rect.top()),
                pos2(x_scr, viewport_rect.bottom()),
            ],
            Stroke::new(1.0, Color32::from_rgb(218, 56, 152)),
        );
    }
    for &sy in &canvas.snap_lines_y {
        let y_scr = pt_to_screen(pos2(0.0, sy)).y;
        painter.line_segment(
            [
                pos2(viewport_rect.left(), y_scr),
                pos2(viewport_rect.right(), y_scr),
            ],
            Stroke::new(1.0, Color32::from_rgb(218, 56, 152)),
        );
    }

    // Inline text box editor overlay
    if let Some(edit_id) = canvas.inline_edit_id {
        let mut close_inline = false;
        if let Some(page) = pub_doc.pages.get_mut(pub_doc.active_page)
            && let Some(obj) = page.objects.iter_mut().find(|o| o.id == edit_id)
        {
            let obj_rect = rect_pt_to_screen(obj.rect_pt);
            if let PubObjectKind::TextBox(tb) = &mut obj.kind {
                let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(obj_rect));
                let edit = egui::TextEdit::multiline(&mut tb.text)
                    .font(FontId::proportional((tb.font_size * z).max(9.0)))
                    .desired_width(obj_rect.width())
                    .frame(
                        Frame::new()
                            .fill(Color32::WHITE)
                            .stroke(Stroke::new(1.5, theme.accent))
                            .inner_margin(4.0),
                    );
                let resp = child_ui.add_sized(obj_rect.size(), edit);
                if resp.changed() {
                    pub_doc.dirty = true;
                }
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    close_inline = true;
                }
            }
        } else {
            close_inline = true;
        }
        if close_inline {
            canvas.inline_edit_id = None;
        }
    }

    // Inline table cell quick editor
    if let Some((tid, row, col)) = canvas.inline_table_cell {
        let mut close_cell = false;
        if let Some(page) = pub_doc.pages.get_mut(pub_doc.active_page)
            && let Some(obj) = page.objects.iter_mut().find(|o| o.id == tid)
            && let PubObjectKind::Table(tbl) = &mut obj.kind
        {
            let obj_rect = rect_pt_to_screen(obj.rect_pt);
            let cw = obj_rect.width() / tbl.cols.max(1) as f32;
            let rh = obj_rect.height() / tbl.rows.max(1) as f32;
            let cell_rect = Rect::from_min_size(
                pos2(
                    obj_rect.left() + col as f32 * cw,
                    obj_rect.top() + row as f32 * rh,
                ),
                vec2(cw, rh),
            );
            if let Some(cell) = tbl.cells.get_mut(row).and_then(|r| r.get_mut(col)) {
                let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(cell_rect));
                let resp = child_ui.add_sized(
                    cell_rect.size(),
                    egui::TextEdit::singleline(cell)
                        .font(FontId::proportional((tbl.font_size * z).max(9.0))),
                );
                if resp.changed() {
                    pub_doc.dirty = true;
                }
                if resp.lost_focus()
                    || ui.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter))
                {
                    close_cell = true;
                }
            } else {
                close_cell = true;
            }
        } else {
            close_cell = true;
        }
        if close_cell {
            canvas.inline_table_cell = None;
        }
    }

    // Selection handles & bounding boxes on active page
    if !pub_doc.editing_master
        && let Some(page) = pub_doc.pages.get(pub_doc.active_page)
    {
        for obj in &page.objects {
            if canvas.selected_ids.contains(&obj.id) {
                let r = rect_pt_to_screen(obj.rect_pt);
                paint_selection_chrome(&painter, r, obj.locked, theme.accent);
            }
        }
    }

    // Pointer interactions (Select / Move / Resize / Draw / Pan / Marquee)
    handle_canvas_input(
        ui,
        &canvas_resp,
        viewport_rect,
        pub_doc,
        canvas,
        &screen_to_pt,
        &rect_pt_to_screen,
        &mut output,
    );

    // Marquee or draw-new preview
    if let Some(drag) = &canvas.drag {
        match drag {
            DragState::Marquee {
                start_pt,
                current_pt,
            } => {
                let r = Rect::from_two_pos(pt_to_screen(*start_pt), pt_to_screen(*current_pt));
                painter.rect(
                    r,
                    0.0,
                    Color32::from_rgba_unmultiplied(7, 117, 104, 28),
                    Stroke::new(1.0, theme.accent),
                    StrokeKind::Inside,
                );
            }
            DragState::DrawNew {
                start_pt,
                current_pt,
                ..
            } => {
                let r = Rect::from_two_pos(pt_to_screen(*start_pt), pt_to_screen(*current_pt));
                painter.rect(
                    r,
                    2.0,
                    Color32::from_rgba_unmultiplied(7, 117, 104, 34),
                    Stroke::new(1.5, theme.accent),
                    StrokeKind::Inside,
                );
            }
            _ => {}
        }
    }

    // Draw Rulers last so they sit cleanly above scrolled canvas
    if show_rulers {
        paint_rulers(
            ui.painter(),
            full_rect,
            ruler_thick,
            page_origin_screen,
            [pw, ph],
            z,
            unit,
            canvas.cursor_page_pt,
            theme,
        );
    }

    output
}

#[allow(clippy::too_many_arguments)]
fn handle_canvas_input(
    ui: &mut Ui,
    canvas_resp: &egui::Response,
    viewport_rect: Rect,
    pub_doc: &mut Publication,
    canvas: &mut CanvasState,
    screen_to_pt: &impl Fn(Pos2) -> Pos2,
    rect_pt_to_screen: &impl Fn([f32; 4]) -> Rect,
    output: &mut CanvasOutput,
) {
    let pointer_pos = ui.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
    let middle_down = ui.input(|i| i.pointer.middle_down());
    let space_down = ui.input(|i| i.key_down(Key::Space));
    let shift = ui.input(|i| i.modifiers.shift);

    // Double click to edit TextBox or Table cell
    if canvas_resp.double_clicked()
        && let Some(pos) = pointer_pos
    {
        let pt = screen_to_pt(pos);
        if let Some(page) = pub_doc.pages.get(pub_doc.active_page)
            && let Some(obj) = hit_test_object(&page.objects, pt)
        {
            canvas.selected_ids = vec![obj.id];
            match &obj.kind {
                PubObjectKind::TextBox(_) => {
                    canvas.inline_edit_id = Some(obj.id);
                    canvas.inline_table_cell = None;
                }
                PubObjectKind::Table(tbl) => {
                    let [ox, oy, ow, oh] = obj.rect_pt;
                    let col = (((pt.x - ox) / ow.max(1.0)) * tbl.cols.max(1) as f32)
                        .floor()
                        .clamp(0.0, tbl.cols.saturating_sub(1) as f32)
                        as usize;
                    let row = (((pt.y - oy) / oh.max(1.0)) * tbl.rows.max(1) as f32)
                        .floor()
                        .clamp(0.0, tbl.rows.saturating_sub(1) as f32)
                        as usize;
                    canvas.inline_table_cell = Some((obj.id, row, col));
                    canvas.inline_edit_id = None;
                }
                _ => {}
            }
        }
    }

    if canvas_resp.secondary_clicked()
        && let Some(pos) = pointer_pos
    {
        let pt = screen_to_pt(pos);
        if let Some(page) = pub_doc.pages.get(pub_doc.active_page)
            && let Some(obj) = hit_test_object(&page.objects, pt)
        {
            if !canvas.selected_ids.contains(&obj.id) {
                canvas.selected_ids = vec![obj.id];
            }
            output.context_menu_pos = Some(pos);
        }
    }

    // Hover cursor feedback on resize handles
    if canvas.drag.is_none()
        && let Some(pos) = pointer_pos
        && viewport_rect.contains(pos)
        && canvas.selected_ids.len() == 1
        && let Some(page) = pub_doc.pages.get(pub_doc.active_page)
        && let Some(obj) = page.objects.iter().find(|o| o.id == canvas.selected_ids[0])
        && let Some(handle) = hit_test_handle(rect_pt_to_screen(obj.rect_pt), pos)
    {
        let cursor = match handle {
            ResizeHandle::TopLeft | ResizeHandle::BottomRight => CursorIcon::ResizeNwSe,
            ResizeHandle::TopRight | ResizeHandle::BottomLeft => CursorIcon::ResizeNeSw,
            ResizeHandle::Top | ResizeHandle::Bottom => CursorIcon::ResizeVertical,
            ResizeHandle::Left | ResizeHandle::Right => CursorIcon::ResizeHorizontal,
            ResizeHandle::Rotate => CursorIcon::Grab,
        };
        ui.ctx().set_cursor_icon(cursor);
    }

    if canvas_resp.drag_started()
        && let Some(pos) = pointer_pos
    {
        let pt = screen_to_pt(pos);
        if middle_down || space_down {
            canvas.drag = Some(DragState::Pan {
                start_pointer: pos,
                start_pan: canvas.pan_pt,
            });
        } else if matches!(
            canvas.active_tool,
            ActiveTool::DrawTextBox | ActiveTool::DrawShape(_)
        ) {
            canvas.inline_edit_id = None;
            canvas.inline_table_cell = None;
            canvas.drag = Some(DragState::DrawNew {
                tool: canvas.active_tool,
                start_pt: pt,
                current_pt: pt,
            });
        } else {
            // Check resize handle on single selected object first
            let mut hit_handle_obj = None;
            if canvas.selected_ids.len() == 1
                && let Some(page) = pub_doc.pages.get(pub_doc.active_page)
                && let Some(obj) = page.objects.iter().find(|o| o.id == canvas.selected_ids[0])
                && !obj.locked
                && let Some(handle) = hit_test_handle(rect_pt_to_screen(obj.rect_pt), pos)
            {
                hit_handle_obj = Some((obj.id, handle, obj.rect_pt, obj.rotation_deg));
            }

            if let Some((oid, handle, orig_rect, orig_rot)) = hit_handle_obj {
                canvas.inline_edit_id = None;
                canvas.inline_table_cell = None;
                canvas.drag = Some(DragState::Resize {
                    object_id: oid,
                    handle,
                    start_pt: pt,
                    orig_rect,
                    orig_rot,
                });
            } else if let Some(page) = pub_doc.pages.get(pub_doc.active_page)
                && let Some(obj) = hit_test_object(&page.objects, pt)
            {
                if !canvas.selected_ids.contains(&obj.id) {
                    if shift {
                        canvas.selected_ids.push(obj.id);
                    } else {
                        canvas.selected_ids = vec![obj.id];
                    }
                }
                if canvas.inline_edit_id != Some(obj.id) {
                    canvas.inline_edit_id = None;
                    canvas.inline_table_cell = None;
                }
                let originals = page
                    .objects
                    .iter()
                    .filter(|o| canvas.selected_ids.contains(&o.id) && !o.locked)
                    .map(|o| (o.id, o.rect_pt))
                    .collect();
                canvas.drag = Some(DragState::MoveSelection {
                    start_pt: pt,
                    originals,
                });
            } else {
                canvas.inline_edit_id = None;
                canvas.inline_table_cell = None;
                if !shift {
                    canvas.selected_ids.clear();
                }
                canvas.drag = Some(DragState::Marquee {
                    start_pt: pt,
                    current_pt: pt,
                });
            }
        }
    } else if canvas_resp.clicked()
        && let Some(pos) = pointer_pos
    {
        let pt = screen_to_pt(pos);
        match canvas.active_tool {
            ActiveTool::LinkTextBox(source_id) => {
                if let Some(page) = pub_doc.pages.get(pub_doc.active_page)
                    && let Some(obj) = hit_test_object(&page.objects, pt)
                    && obj.id != source_id
                    && matches!(obj.kind, PubObjectKind::TextBox(_))
                {
                    output.linked_pair = Some((source_id, obj.id));
                }
                canvas.active_tool = ActiveTool::Select;
            }
            ActiveTool::FormatPainter => {
                if let Some(page) = pub_doc.pages.get(pub_doc.active_page)
                    && let Some(obj) = hit_test_object(&page.objects, pt)
                {
                    output.apply_format_painter_to = Some(obj.id);
                    canvas.selected_ids = vec![obj.id];
                }
                canvas.active_tool = ActiveTool::Select;
            }
            ActiveTool::DrawTextBox | ActiveTool::DrawShape(_) => {
                let new_obj = create_object_from_tool(
                    pub_doc,
                    canvas.active_tool,
                    [pt.x.max(20.0), pt.y.max(20.0), 210.0, 110.0],
                );
                let nid = new_obj.id;
                if let Some(page) = pub_doc.current_page_mut() {
                    page.objects.push(new_obj);
                }
                canvas.selected_ids = vec![nid];
                canvas.active_tool = ActiveTool::Select;
                pub_doc.dirty = true;
                output.changed_snapshot = true;
            }
            ActiveTool::Select => {
                if let Some(page) = pub_doc.pages.get(pub_doc.active_page) {
                    if let Some(obj) = hit_test_object(&page.objects, pt) {
                        if shift {
                            if let Some(pos_idx) =
                                canvas.selected_ids.iter().position(|&id| id == obj.id)
                            {
                                canvas.selected_ids.remove(pos_idx);
                            } else {
                                canvas.selected_ids.push(obj.id);
                            }
                        } else {
                            canvas.selected_ids = vec![obj.id];
                        }
                        if canvas.inline_edit_id != Some(obj.id) {
                            canvas.inline_edit_id = None;
                        }
                        canvas.inline_table_cell = None;
                    } else {
                        canvas.selected_ids.clear();
                        canvas.inline_edit_id = None;
                        canvas.inline_table_cell = None;
                    }
                }
            }
        }
    }

    if canvas_resp.dragged()
        && let Some(pos) = pointer_pos
    {
        let pt = screen_to_pt(pos);
        canvas.snap_lines_x.clear();
        canvas.snap_lines_y.clear();
        match &mut canvas.drag {
            Some(DragState::Pan {
                start_pointer,
                start_pan,
            }) => {
                canvas.pan_pt = *start_pan + (pos - *start_pointer);
            }
            Some(DragState::MoveSelection {
                start_pt,
                originals,
            }) => {
                let mut dx = pt.x - start_pt.x;
                let mut dy = pt.y - start_pt.y;
                if let Some((first_id, first_orig)) = originals.first().copied() {
                    let cand_x = first_orig[0] + dx;
                    let cand_y = first_orig[1] + dy;
                    let (sx, snap_x) = snap_coordinate_x(pub_doc, first_id, cand_x, first_orig[2]);
                    let (sy, snap_y) = snap_coordinate_y(pub_doc, first_id, cand_y, first_orig[3]);
                    dx = sx - first_orig[0];
                    dy = sy - first_orig[1];
                    if let Some(lx) = snap_x {
                        canvas.snap_lines_x.push(lx);
                    }
                    if let Some(ly) = snap_y {
                        canvas.snap_lines_y.push(ly);
                    }
                }
                if let Some(page) = pub_doc.pages.get_mut(pub_doc.active_page) {
                    for (oid, orig) in originals.iter() {
                        if let Some(obj) = page.objects.iter_mut().find(|o| o.id == *oid) {
                            obj.rect_pt[0] = orig[0] + dx;
                            obj.rect_pt[1] = orig[1] + dy;
                        }
                    }
                }
                pub_doc.dirty = true;
            }
            Some(DragState::Resize {
                object_id,
                handle,
                start_pt,
                orig_rect,
                orig_rot,
            }) => {
                if *handle == ResizeHandle::Rotate {
                    let cx = orig_rect[0] + orig_rect[2] * 0.5;
                    let cy = orig_rect[1] + orig_rect[3] * 0.5;
                    let a0 = (start_pt.y - cy).atan2(start_pt.x - cx);
                    let a1 = (pt.y - cy).atan2(pt.x - cx);
                    let mut deg = *orig_rot + (a1 - a0).to_degrees();
                    if shift {
                        deg = (deg / 15.0).round() * 15.0;
                    }
                    if let Some(page) = pub_doc.pages.get_mut(pub_doc.active_page)
                        && let Some(obj) = page.objects.iter_mut().find(|o| o.id == *object_id)
                    {
                        obj.rotation_deg = deg;
                    }
                } else {
                    let dx = pt.x - start_pt.x;
                    let dy = pt.y - start_pt.y;
                    let mut r = *orig_rect;
                    match handle {
                        ResizeHandle::TopLeft => {
                            r[0] += dx;
                            r[1] += dy;
                            r[2] -= dx;
                            r[3] -= dy;
                        }
                        ResizeHandle::Top => {
                            r[1] += dy;
                            r[3] -= dy;
                        }
                        ResizeHandle::TopRight => {
                            r[1] += dy;
                            r[2] += dx;
                            r[3] -= dy;
                        }
                        ResizeHandle::Right => r[2] += dx,
                        ResizeHandle::BottomRight => {
                            r[2] += dx;
                            r[3] += dy;
                        }
                        ResizeHandle::Bottom => r[3] += dy,
                        ResizeHandle::BottomLeft => {
                            r[0] += dx;
                            r[2] -= dx;
                            r[3] += dy;
                        }
                        ResizeHandle::Left => {
                            r[0] += dx;
                            r[2] -= dx;
                        }
                        ResizeHandle::Rotate => {}
                    }
                    r[2] = r[2].max(14.0);
                    r[3] = r[3].max(8.0);
                    if let Some(page) = pub_doc.pages.get_mut(pub_doc.active_page)
                        && let Some(obj) = page.objects.iter_mut().find(|o| o.id == *object_id)
                    {
                        obj.rect_pt = r;
                    }
                }
                pub_doc.dirty = true;
            }
            Some(DragState::Marquee { current_pt, .. }) => {
                *current_pt = pt;
            }
            Some(DragState::DrawNew { current_pt, .. }) => {
                *current_pt = pt;
            }
            None => {}
        }
    }

    if canvas_resp.drag_stopped() {
        canvas.snap_lines_x.clear();
        canvas.snap_lines_y.clear();
        if let Some(drag) = canvas.drag.take() {
            match drag {
                DragState::MoveSelection { .. } | DragState::Resize { .. } => {
                    output.changed_snapshot = true;
                }
                DragState::Marquee {
                    start_pt,
                    current_pt,
                } => {
                    let sel = Rect::from_two_pos(start_pt, current_pt);
                    if let Some(page) = pub_doc.pages.get(pub_doc.active_page) {
                        for obj in &page.objects {
                            let r = Rect::from_min_size(
                                pos2(obj.rect_pt[0], obj.rect_pt[1]),
                                vec2(obj.rect_pt[2], obj.rect_pt[3]),
                            );
                            if sel.intersects(r) && !canvas.selected_ids.contains(&obj.id) {
                                canvas.selected_ids.push(obj.id);
                            }
                        }
                    }
                }
                DragState::DrawNew {
                    tool,
                    start_pt,
                    current_pt,
                } => {
                    let r = Rect::from_two_pos(start_pt, current_pt);
                    let w = if r.width() < 12.0 { 180.0 } else { r.width() };
                    let h = if r.height() < 12.0 { 90.0 } else { r.height() };
                    let new_obj = create_object_from_tool(pub_doc, tool, [r.min.x, r.min.y, w, h]);
                    let nid = new_obj.id;
                    if let Some(page) = pub_doc.current_page_mut() {
                        page.objects.push(new_obj);
                    }
                    canvas.selected_ids = vec![nid];
                    canvas.active_tool = ActiveTool::Select;
                    pub_doc.dirty = true;
                    output.changed_snapshot = true;
                }
                DragState::Pan { .. } => {}
            }
        }
    }
}

fn create_object_from_tool(
    pub_doc: &mut Publication,
    tool: ActiveTool,
    rect_pt: [f32; 4],
) -> PubObject {
    let id = pub_doc.alloc_id();
    let pal = pub_doc.color_scheme.palette();
    match tool {
        ActiveTool::DrawShape(shape_kind) => PubObject {
            id,
            name: shape_kind.label().to_owned(),
            rect_pt,
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            kind: PubObjectKind::Shape(crate::model::ShapeData {
                shape_kind,
                fill: if shape_kind == ShapeKind::Line {
                    [0, 0, 0, 0]
                } else {
                    pal.accent2
                },
                fill_end: None,
                stroke: pal.primary,
                stroke_width: 1.5,
                dashed: false,
                corner_radius: if shape_kind == ShapeKind::RoundedRect {
                    10.0
                } else {
                    0.0
                },
            }),
        },
        _ => PubObject {
            id,
            name: format!("Text Box {id}"),
            rect_pt,
            rotation_deg: 0.0,
            opacity: 1.0,
            shadow: false,
            locked: false,
            visible: true,
            group_id: None,
            kind: PubObjectKind::TextBox(crate::model::TextBoxData {
                color: pal.text_dark,
                stroke: pal.primary,
                stroke_width: 0.5,
                ..Default::default()
            }),
        },
    }
}

fn snap_coordinate_x(pub_doc: &Publication, self_id: u64, x: f32, w: f32) -> (f32, Option<f32>) {
    if !pub_doc.guides.snap_to_guides && !pub_doc.guides.snap_to_objects {
        return (x, None);
    }
    let [pw, _] = pub_doc.page_dims_pt();
    let thresh = 5.5;
    let mut targets = Vec::new();
    if pub_doc.guides.snap_to_guides {
        targets.push(0.0);
        targets.push(pub_doc.margins.left);
        targets.push(pw * 0.5);
        targets.push(pw - pub_doc.margins.right);
        targets.push(pw);
        for g in &pub_doc.guides.custom_guides {
            if g.axis == GuideAxis::Vertical {
                targets.push(g.pos_pt);
            }
        }
    }
    if pub_doc.guides.snap_to_objects
        && let Some(page) = pub_doc.current_page()
    {
        for obj in &page.objects {
            if obj.id != self_id {
                targets.push(obj.rect_pt[0]);
                targets.push(obj.rect_pt[0] + obj.rect_pt[2]);
            }
        }
    }
    for t in targets {
        if (x - t).abs() <= thresh {
            return (t, Some(t));
        }
        if ((x + w) - t).abs() <= thresh {
            return (t - w, Some(t));
        }
        if ((x + w * 0.5) - t).abs() <= thresh {
            return (t - w * 0.5, Some(t));
        }
    }
    (x, None)
}

fn snap_coordinate_y(pub_doc: &Publication, self_id: u64, y: f32, h: f32) -> (f32, Option<f32>) {
    if !pub_doc.guides.snap_to_guides && !pub_doc.guides.snap_to_objects {
        return (y, None);
    }
    let [_, ph] = pub_doc.page_dims_pt();
    let thresh = 5.5;
    let mut targets = Vec::new();
    if pub_doc.guides.snap_to_guides {
        targets.push(0.0);
        targets.push(pub_doc.margins.top);
        targets.push(ph * 0.5);
        targets.push(ph - pub_doc.margins.bottom);
        targets.push(ph);
        for g in &pub_doc.guides.custom_guides {
            if g.axis == GuideAxis::Horizontal {
                targets.push(g.pos_pt);
            }
        }
    }
    if pub_doc.guides.snap_to_objects
        && let Some(page) = pub_doc.current_page()
    {
        for obj in &page.objects {
            if obj.id != self_id {
                targets.push(obj.rect_pt[1]);
                targets.push(obj.rect_pt[1] + obj.rect_pt[3]);
            }
        }
    }
    for t in targets {
        if (y - t).abs() <= thresh {
            return (t, Some(t));
        }
        if ((y + h) - t).abs() <= thresh {
            return (t - h, Some(t));
        }
        if ((y + h * 0.5) - t).abs() <= thresh {
            return (t - h * 0.5, Some(t));
        }
    }
    (y, None)
}

fn hit_test_object(objects: &[PubObject], pt: Pos2) -> Option<&PubObject> {
    objects.iter().rev().find(|obj| {
        obj.visible
            && pt.x >= obj.rect_pt[0] - 4.0
            && pt.x <= obj.rect_pt[0] + obj.rect_pt[2] + 4.0
            && pt.y >= obj.rect_pt[1] - 4.0
            && pt.y <= obj.rect_pt[1] + obj.rect_pt[3] + 4.0
    })
}

fn handle_positions(r: Rect) -> [(ResizeHandle, Pos2); 9] {
    [
        (ResizeHandle::TopLeft, r.left_top()),
        (ResizeHandle::Top, pos2(r.center().x, r.top())),
        (ResizeHandle::TopRight, r.right_top()),
        (ResizeHandle::Right, pos2(r.right(), r.center().y)),
        (ResizeHandle::BottomRight, r.right_bottom()),
        (ResizeHandle::Bottom, pos2(r.center().x, r.bottom())),
        (ResizeHandle::BottomLeft, r.left_bottom()),
        (ResizeHandle::Left, pos2(r.left(), r.center().y)),
        (ResizeHandle::Rotate, pos2(r.center().x, r.top() - 18.0)),
    ]
}

fn hit_test_handle(r: Rect, pointer: Pos2) -> Option<ResizeHandle> {
    for (handle, center) in handle_positions(r) {
        if pointer.distance(center) <= 7.0 {
            return Some(handle);
        }
    }
    None
}

fn paint_selection_chrome(painter: &Painter, r: Rect, locked: bool, accent: Color32) {
    let color = if locked {
        Color32::from_rgb(160, 160, 160)
    } else {
        accent
    };
    painter.rect_stroke(r, 0.0, Stroke::new(1.5, color), StrokeKind::Outside);
    if locked {
        return;
    }
    let top_mid = pos2(r.center().x, r.top());
    let rot_pos = pos2(r.center().x, r.top() - 18.0);
    painter.line_segment([top_mid, rot_pos], Stroke::new(1.2, color));

    for (handle, center) in handle_positions(r) {
        if handle == ResizeHandle::Rotate {
            painter.circle_filled(center, 5.0, Color32::WHITE);
            painter.circle_stroke(
                center,
                5.0,
                Stroke::new(1.5, Color32::from_rgb(38, 138, 86)),
            );
        } else {
            let hr = Rect::from_center_size(center, vec2(7.0, 7.0));
            painter.rect_filled(hr, 1.0, Color32::WHITE);
            painter.rect_stroke(hr, 1.0, Stroke::new(1.25, color), StrokeKind::Outside);
        }
    }
}

fn paint_page_background(painter: &Painter, rect: Rect, bg: PageBackground) {
    match bg {
        PageBackground::Solid(c) => {
            painter.rect_filled(rect, 0.0, rgba(c, 1.0));
        }
        PageBackground::TopGradient(top, bottom) => {
            painter.rect_filled(rect, 0.0, rgba(bottom, 1.0));
            let bands = 16;
            let band_h = rect.height() / bands as f32;
            for i in 0..bands {
                let t = i as f32 / (bands - 1) as f32;
                let mix = [
                    (top[0] as f32 * (1.0 - t) + bottom[0] as f32 * t) as u8,
                    (top[1] as f32 * (1.0 - t) + bottom[1] as f32 * t) as u8,
                    (top[2] as f32 * (1.0 - t) + bottom[2] as f32 * t) as u8,
                    255,
                ];
                let band_rect = Rect::from_min_size(
                    pos2(rect.left(), rect.top() + i as f32 * band_h),
                    vec2(rect.width(), band_h + 0.5),
                );
                painter.rect_filled(band_rect, 0.0, rgba(mix, 1.0));
            }
        }
    }
}

fn paint_guides(
    painter: &Painter,
    page: Rect,
    dims_pt: [f32; 2],
    margins: &Margins,
    guides: &crate::model::GridGuides,
    zoom: f32,
) {
    let margin_color = Color32::from_rgb(122, 178, 232);
    let grid_color = Color32::from_rgba_unmultiplied(190, 96, 180, 140);

    let m_rect = Rect::from_min_max(
        pos2(
            page.left() + margins.left * zoom,
            page.top() + margins.top * zoom,
        ),
        pos2(
            page.right() - margins.right * zoom,
            page.bottom() - margins.bottom * zoom,
        ),
    );
    draw_dotted_rect(painter, m_rect, margin_color);

    let cols = guides.columns.max(1);
    if cols > 1 {
        let total_gut = (cols - 1) as f32 * guides.col_gutter * zoom;
        let col_w = ((m_rect.width() - total_gut) / cols as f32).max(4.0);
        for c in 0..cols - 1 {
            let x1 = m_rect.left() + (c + 1) as f32 * col_w + c as f32 * guides.col_gutter * zoom;
            let x2 = x1 + guides.col_gutter * zoom;
            draw_dashed_line(
                painter,
                pos2(x1, m_rect.top()),
                pos2(x1, m_rect.bottom()),
                grid_color,
            );
            draw_dashed_line(
                painter,
                pos2(x2, m_rect.top()),
                pos2(x2, m_rect.bottom()),
                grid_color,
            );
        }
    }

    let rows = guides.rows.max(1);
    if rows > 1 {
        let total_gut = (rows - 1) as f32 * guides.row_gutter * zoom;
        let row_h = ((m_rect.height() - total_gut) / rows as f32).max(4.0);
        for r in 0..rows - 1 {
            let y1 = m_rect.top() + (r + 1) as f32 * row_h + r as f32 * guides.row_gutter * zoom;
            let y2 = y1 + guides.row_gutter * zoom;
            draw_dashed_line(
                painter,
                pos2(m_rect.left(), y1),
                pos2(m_rect.right(), y1),
                grid_color,
            );
            draw_dashed_line(
                painter,
                pos2(m_rect.left(), y2),
                pos2(m_rect.right(), y2),
                grid_color,
            );
        }
    }

    for g in &guides.custom_guides {
        match g.axis {
            GuideAxis::Vertical => {
                let x = page.left() + g.pos_pt * zoom;
                if g.pos_pt >= 0.0 && g.pos_pt <= dims_pt[0] {
                    draw_dashed_line(
                        painter,
                        pos2(x, page.top()),
                        pos2(x, page.bottom()),
                        Color32::from_rgb(0, 168, 128),
                    );
                }
            }
            GuideAxis::Horizontal => {
                let y = page.top() + g.pos_pt * zoom;
                if g.pos_pt >= 0.0 && g.pos_pt <= dims_pt[1] {
                    draw_dashed_line(
                        painter,
                        pos2(page.left(), y),
                        pos2(page.right(), y),
                        Color32::from_rgb(0, 168, 128),
                    );
                }
            }
        }
    }
}

fn draw_dotted_rect(painter: &Painter, r: Rect, color: Color32) {
    draw_dotted_line(painter, r.left_top(), r.right_top(), color);
    draw_dotted_line(painter, r.right_top(), r.right_bottom(), color);
    draw_dotted_line(painter, r.right_bottom(), r.left_bottom(), color);
    draw_dotted_line(painter, r.left_bottom(), r.left_top(), color);
}

fn draw_dotted_line(painter: &Painter, a: Pos2, b: Pos2, color: Color32) {
    let delta = b - a;
    let len = delta.length();
    if len < 2.0 {
        return;
    }
    let dir = delta / len;
    let dash = 1.5;
    let gap = 2.0;
    let mut t = 0.0;
    while t < len {
        let t_end = (t + dash).min(len);
        painter.line_segment([a + dir * t, a + dir * t_end], Stroke::new(1.0, color));
        t += dash + gap;
    }
}

fn draw_dashed_rect(painter: &Painter, r: Rect, color: Color32) {
    draw_dashed_line(painter, r.left_top(), r.right_top(), color);
    draw_dashed_line(painter, r.right_top(), r.right_bottom(), color);
    draw_dashed_line(painter, r.right_bottom(), r.left_bottom(), color);
    draw_dashed_line(painter, r.left_bottom(), r.left_top(), color);
}

fn draw_dashed_line(painter: &Painter, a: Pos2, b: Pos2, color: Color32) {
    let delta = b - a;
    let len = delta.length();
    if len < 2.0 {
        return;
    }
    let dir = delta / len;
    let dash = 4.0;
    let gap = 4.0;
    let mut t = 0.0;
    while t < len {
        let t_end = (t + dash).min(len);
        painter.line_segment([a + dir * t, a + dir * t_end], Stroke::new(1.0, color));
        t += dash + gap;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_object(
    ui: &Ui,
    painter: &Painter,
    obj: &PubObject,
    rect: Rect,
    zoom: f32,
    show_boundaries: bool,
    extra_alpha: f32,
    override_text: Option<&str>,
    textures: Option<&mut HashMap<u64, TextureHandle>>,
) {
    if !obj.visible || rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
    let alpha = (obj.opacity * extra_alpha).clamp(0.0, 1.0);
    if obj.shadow {
        painter.rect_filled(
            rect.translate(vec2(3.0 * zoom.min(1.5), 3.0 * zoom.min(1.5))),
            CornerRadius::same(2),
            Color32::from_black_alpha((36.0 * alpha) as u8),
        );
    }

    match &obj.kind {
        PubObjectKind::TextBox(tb) => {
            if tb.fill[3] > 0 {
                painter.rect_filled(rect, 0.0, rgba(tb.fill, alpha));
            }
            if tb.stroke_width > 0.0 && tb.stroke[3] > 0 {
                painter.rect_stroke(
                    rect,
                    0.0,
                    Stroke::new((tb.stroke_width * zoom).max(0.5), rgba(tb.stroke, alpha)),
                    StrokeKind::Inside,
                );
            } else if show_boundaries {
                draw_dashed_rect(
                    painter,
                    rect,
                    Color32::from_rgba_unmultiplied(186, 194, 200, 160),
                );
            }

            let pad_pt = tb.margin_pt;
            let inner_w_pt = (obj.rect_pt[2] - pad_pt * 2.0).max(16.0);
            let inner_h_pt = (obj.rect_pt[3] - pad_pt * 2.0).max(10.0);
            let display_text = override_text.unwrap_or(&tb.text);
            let layout = layout_text_box(
                ui,
                display_text,
                tb.font_size,
                tb.line_spacing,
                tb.bulleted,
                tb.hyphenate,
                inner_w_pt,
                inner_h_pt,
            );
            let font_px = (tb.font_size * zoom).max(4.0);
            let lh_px = (tb.font_size * tb.line_spacing * zoom).max(font_px + 1.0);
            let pad_px = pad_pt * zoom;
            let text_col = rgba(tb.color, alpha);
            let clipped = painter.with_clip_rect(rect);
            for (idx, line) in layout.lines.iter().enumerate() {
                if line.text.is_empty() {
                    continue;
                }
                let y = rect.top() + pad_px + idx as f32 * lh_px;
                let (pos, align) = match tb.align {
                    TextAlign::Left | TextAlign::Justify => {
                        (pos2(rect.left() + pad_px, y), Align2::LEFT_TOP)
                    }
                    TextAlign::Center => (pos2(rect.center().x, y), Align2::CENTER_TOP),
                    TextAlign::Right => (pos2(rect.right() - pad_px, y), Align2::RIGHT_TOP),
                };
                clipped.text(
                    pos,
                    align,
                    &line.text,
                    FontId::proportional(font_px),
                    text_col,
                );
                if tb.underline && font_px >= 6.0 {
                    let lw = line.width_pt * zoom;
                    let ux = match tb.align {
                        TextAlign::Left | TextAlign::Justify => rect.left() + pad_px,
                        TextAlign::Center => rect.center().x - lw * 0.5,
                        TextAlign::Right => rect.right() - pad_px - lw,
                    };
                    clipped.line_segment(
                        [
                            pos2(ux, y + font_px + 1.0),
                            pos2(ux + lw, y + font_px + 1.0),
                        ],
                        Stroke::new(1.0, text_col),
                    );
                }
            }

            // MS Publisher signature red "Text in Overflow" indicator
            if layout.overflowed && tb.linked_next.is_none() && rect.width() > 28.0 {
                let badge = Rect::from_min_size(
                    pos2(rect.right() - 16.0, rect.bottom() - 14.0),
                    vec2(14.0, 12.0),
                );
                painter.rect_filled(badge, 2.0, Color32::WHITE);
                painter.rect_stroke(
                    badge,
                    2.0,
                    Stroke::new(1.2, Color32::from_rgb(198, 40, 40)),
                    StrokeKind::Inside,
                );
                painter.text(
                    badge.center(),
                    Align2::CENTER_CENTER,
                    "...",
                    FontId::proportional(9.0),
                    Color32::from_rgb(198, 40, 40),
                );
            }
        }
        PubObjectKind::Shape(s) => {
            paint_shape(painter, rect, s, zoom, alpha);
        }
        PubObjectKind::Picture(pic) => {
            paint_picture(ui, painter, obj.id, rect, pic, zoom, alpha, textures);
        }
        PubObjectKind::Table(tbl) => {
            paint_table(painter, rect, tbl, zoom, alpha);
        }
        PubObjectKind::WordArt(wa) => {
            let font_px = (wa.font_size * zoom).max(6.0);
            if obj.shadow {
                painter.text(
                    rect.center() + vec2(2.0 * zoom, 2.0 * zoom),
                    Align2::CENTER_CENTER,
                    &wa.text,
                    FontId::proportional(font_px),
                    rgba(wa.shadow_color, alpha),
                );
            }
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                &wa.text,
                FontId::proportional(font_px),
                rgba(wa.fill, alpha),
            );
            painter.line_segment(
                [
                    pos2(rect.left() + 8.0 * zoom, rect.bottom() - 4.0 * zoom),
                    pos2(rect.right() - 8.0 * zoom, rect.bottom() - 4.0 * zoom),
                ],
                Stroke::new((2.0 * zoom).max(0.8), rgba(wa.outline, alpha)),
            );
        }
        PubObjectKind::BuildingBlock(bb) => {
            paint_building_block(painter, rect, bb, zoom, alpha);
        }
    }
}

fn paint_shape(painter: &Painter, rect: Rect, s: &crate::model::ShapeData, zoom: f32, alpha: f32) {
    let fill = rgba(s.fill, alpha);
    let stroke = Stroke::new((s.stroke_width * zoom).max(0.0), rgba(s.stroke, alpha));
    match s.shape_kind {
        ShapeKind::Rectangle | ShapeKind::RoundedRect => {
            let cr = if s.shape_kind == ShapeKind::RoundedRect {
                CornerRadius::same((s.corner_radius * zoom).clamp(0.0, 40.0) as u8)
            } else {
                CornerRadius::ZERO
            };
            painter.rect(rect, cr, fill, stroke, StrokeKind::Inside);
        }
        ShapeKind::Ellipse => {
            let c = rect.center();
            let rx = rect.width() * 0.5;
            let ry = rect.height() * 0.5;
            let pts: Vec<Pos2> = (0..36)
                .map(|i| {
                    let a = (i as f32 / 36.0) * std::f32::consts::TAU;
                    pos2(c.x + rx * a.cos(), c.y + ry * a.sin())
                })
                .collect();
            painter.add(Shape::convex_polygon(pts, fill, stroke));
        }
        ShapeKind::Triangle => {
            let pts = vec![
                pos2(rect.center().x, rect.top()),
                rect.right_bottom(),
                rect.left_bottom(),
            ];
            painter.add(Shape::convex_polygon(pts, fill, stroke));
        }
        ShapeKind::Diamond => {
            let c = rect.center();
            let pts = vec![
                pos2(c.x, rect.top()),
                pos2(rect.right(), c.y),
                pos2(c.x, rect.bottom()),
                pos2(rect.left(), c.y),
            ];
            painter.add(Shape::convex_polygon(pts, fill, stroke));
        }
        ShapeKind::Star5 => {
            let c = rect.center();
            let r_outer = rect.width().min(rect.height()) * 0.5;
            let r_inner = r_outer * 0.4;
            let mut pts = Vec::with_capacity(11);
            for i in 0..10 {
                let r = if i % 2 == 0 { r_outer } else { r_inner };
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                pts.push(pos2(c.x + r * a.cos(), c.y + r * a.sin()));
            }
            painter.add(Shape::closed_line(pts.clone(), stroke));
            // Fill inner star triangles around center
            for i in 0..10 {
                let p1 = pts[i];
                let p2 = pts[(i + 1) % 10];
                painter.add(Shape::convex_polygon(vec![c, p1, p2], fill, Stroke::NONE));
            }
            painter.add(Shape::closed_line(pts, stroke));
        }
        ShapeKind::ArrowRight => {
            let y1 = rect.top() + rect.height() * 0.28;
            let y2 = rect.bottom() - rect.height() * 0.28;
            let head_x = rect.right() - rect.width() * 0.34;
            let pts = vec![
                pos2(rect.left(), y1),
                pos2(head_x, y1),
                pos2(head_x, rect.top()),
                pos2(rect.right(), rect.center().y),
                pos2(head_x, rect.bottom()),
                pos2(head_x, y2),
                pos2(rect.left(), y2),
            ];
            painter.add(Shape::closed_line(pts.clone(), stroke));
            let shaft = Rect::from_min_max(pos2(rect.left(), y1), pos2(head_x, y2));
            painter.rect_filled(shaft, 0.0, fill);
            painter.add(Shape::convex_polygon(
                vec![
                    pos2(head_x, rect.top()),
                    pos2(rect.right(), rect.center().y),
                    pos2(head_x, rect.bottom()),
                ],
                fill,
                Stroke::NONE,
            ));
            painter.add(Shape::closed_line(pts, stroke));
        }
        ShapeKind::Callout => {
            let body = Rect::from_min_max(
                rect.min,
                pos2(rect.right(), rect.bottom() - rect.height() * 0.18),
            );
            painter.rect(
                body,
                CornerRadius::same(6),
                fill,
                stroke,
                StrokeKind::Inside,
            );
            let tail = vec![
                pos2(body.left() + body.width() * 0.22, body.bottom() - 1.0),
                pos2(body.left() + body.width() * 0.14, rect.bottom()),
                pos2(body.left() + body.width() * 0.36, body.bottom() - 1.0),
            ];
            painter.add(Shape::convex_polygon(tail, fill, stroke));
        }
        ShapeKind::Line => {
            painter.line_segment(
                [
                    pos2(rect.left(), rect.center().y),
                    pos2(rect.right(), rect.center().y),
                ],
                Stroke::new((s.stroke_width * zoom).max(1.0), rgba(s.stroke, alpha)),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_picture(
    ui: &Ui,
    painter: &Painter,
    obj_id: u64,
    rect: Rect,
    pic: &crate::model::PictureData,
    zoom: f32,
    alpha: f32,
    textures: Option<&mut HashMap<u64, TextureHandle>>,
) {
    painter.rect(
        rect,
        0.0,
        Color32::from_rgba_unmultiplied(245, 247, 248, (255.0 * alpha) as u8),
        Stroke::new(
            (pic.border_width * zoom).max(0.8),
            rgba(pic.border_color, alpha),
        ),
        StrokeKind::Inside,
    );
    let art_rect = rect.shrink((6.0 * zoom).min(rect.width() * 0.12));
    let art_rect = if pic.show_caption && rect.height() > 36.0 {
        Rect::from_min_max(
            art_rect.min,
            pos2(
                art_rect.right(),
                (rect.bottom() - 18.0 * zoom).max(art_rect.top() + 8.0),
            ),
        )
    } else {
        art_rect
    };

    if let (Some(bytes), Some(tex_cache)) = (&pic.image_png, textures)
        && let Some(tex) = ensure_picture_texture(ui.ctx(), tex_cache, obj_id, bytes)
    {
        painter.image(
            tex.id(),
            art_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8),
        );
        if pic.show_caption && rect.height() > 36.0 && zoom > 0.35 {
            painter.text(
                pos2(rect.center().x, rect.bottom() - 4.0 * zoom),
                Align2::CENTER_BOTTOM,
                &pic.caption,
                FontId::proportional((8.5 * zoom).max(6.0)),
                Color32::from_gray(72),
            );
        }
        return;
    }

    let tint = rgba(pic.tint, alpha);
    let soft = Color32::from_rgba_unmultiplied(
        pic.tint[0],
        pic.tint[1],
        pic.tint[2],
        (44.0 * alpha) as u8,
    );
    painter.rect_filled(art_rect, 2.0, soft);

    let clipped = painter.with_clip_rect(art_rect);
    match pic.art {
        PlaceholderArt::ScenicMountain => {
            clipped.circle_filled(
                pos2(
                    art_rect.left() + art_rect.width() * 0.72,
                    art_rect.top() + art_rect.height() * 0.28,
                ),
                art_rect.width().min(art_rect.height()) * 0.11,
                Color32::from_rgba_unmultiplied(236, 178, 72, (230.0 * alpha) as u8),
            );
            clipped.add(Shape::convex_polygon(
                vec![
                    art_rect.left_bottom(),
                    pos2(
                        art_rect.left() + art_rect.width() * 0.36,
                        art_rect.top() + art_rect.height() * 0.36,
                    ),
                    pos2(art_rect.left() + art_rect.width() * 0.72, art_rect.bottom()),
                ],
                tint,
                Stroke::NONE,
            ));
            clipped.add(Shape::convex_polygon(
                vec![
                    pos2(art_rect.left() + art_rect.width() * 0.38, art_rect.bottom()),
                    pos2(
                        art_rect.left() + art_rect.width() * 0.72,
                        art_rect.top() + art_rect.height() * 0.44,
                    ),
                    art_rect.right_bottom(),
                ],
                Color32::from_rgba_unmultiplied(
                    pic.tint[0] / 2,
                    pic.tint[1] / 2,
                    pic.tint[2] / 2,
                    (210.0 * alpha) as u8,
                ),
                Stroke::NONE,
            ));
        }
        PlaceholderArt::GeometricAbstract | PlaceholderArt::ProductCard => {
            clipped.circle_filled(
                pos2(
                    art_rect.left() + art_rect.width() * 0.35,
                    art_rect.center().y,
                ),
                art_rect.width().min(art_rect.height()) * 0.3,
                tint,
            );
            let sq = Rect::from_center_size(
                pos2(
                    art_rect.left() + art_rect.width() * 0.65,
                    art_rect.center().y,
                ),
                vec2(art_rect.width() * 0.34, art_rect.height() * 0.56),
            );
            clipped.rect_filled(
                sq,
                4.0,
                Color32::from_rgba_unmultiplied(36, 62, 68, (180.0 * alpha) as u8),
            );
        }
        PlaceholderArt::EditorialPortrait => {
            let c = art_rect.center();
            clipped.circle_filled(
                pos2(c.x, c.y - art_rect.height() * 0.14),
                art_rect.height() * 0.16,
                tint,
            );
            clipped.rect_filled(
                Rect::from_center_size(
                    pos2(c.x, c.y + art_rect.height() * 0.24),
                    vec2(art_rect.width() * 0.45, art_rect.height() * 0.36),
                ),
                10.0,
                tint,
            );
        }
    }

    if pic.show_caption && rect.height() > 36.0 && zoom > 0.35 {
        painter.text(
            pos2(rect.center().x, rect.bottom() - 4.0 * zoom),
            Align2::CENTER_BOTTOM,
            &pic.caption,
            FontId::proportional((8.5 * zoom).max(6.0)),
            Color32::from_gray(72),
        );
    }
}

fn paint_table(
    painter: &Painter,
    rect: Rect,
    tbl: &crate::model::TableData,
    zoom: f32,
    alpha: f32,
) {
    let rows = tbl.rows.max(1);
    let cols = tbl.cols.max(1);
    let rh = rect.height() / rows as f32;
    let cw = rect.width() / cols as f32;
    let border = Stroke::new(
        (tbl.border_width * zoom).max(0.5),
        rgba(tbl.border_color, alpha),
    );
    let font_px = (tbl.font_size * zoom).max(4.0);

    for r in 0..rows {
        for c in 0..cols {
            let cr = Rect::from_min_size(
                pos2(rect.left() + c as f32 * cw, rect.top() + r as f32 * rh),
                vec2(cw, rh),
            );
            let fill = if tbl.header_row && r == 0 {
                rgba(tbl.header_fill, alpha)
            } else if r % 2 == 1 {
                rgba(tbl.stripe_fill, alpha)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8)
            };
            painter.rect(cr, 0.0, fill, border, StrokeKind::Inside);

            if let Some(txt) = tbl.cells.get(r).and_then(|row| row.get(c))
                && !txt.is_empty()
                && font_px >= 5.0
            {
                let tc = if tbl.header_row && r == 0 {
                    Color32::WHITE
                } else {
                    Color32::from_gray(38)
                };
                let clip = painter.with_clip_rect(cr.shrink(2.0));
                clip.text(
                    pos2(cr.left() + 4.0 * zoom, cr.center().y),
                    Align2::LEFT_CENTER,
                    txt,
                    FontId::proportional(font_px),
                    tc,
                );
            }
        }
    }
}

fn paint_building_block(
    painter: &Painter,
    rect: Rect,
    bb: &crate::model::BuildingBlockData,
    zoom: f32,
    alpha: f32,
) {
    let accent = rgba(bb.accent, alpha);
    let bg = rgba(bb.background, alpha);
    let tc = rgba(bb.text_color, alpha);
    let clip = painter.with_clip_rect(rect);

    match bb.block_kind {
        BuildingBlockKind::HeaderBanner => {
            clip.rect_filled(rect, 0.0, bg);
            let top_band = Rect::from_min_size(rect.min, vec2(rect.width(), rect.height() * 0.66));
            clip.rect_filled(top_band, 0.0, accent);
            clip.text(
                pos2(rect.left() + 14.0 * zoom, top_band.center().y),
                Align2::LEFT_CENTER,
                &bb.title,
                FontId::proportional((20.0 * zoom).max(5.0)),
                tc,
            );
            clip.text(
                pos2(rect.left() + 14.0 * zoom, rect.top() + rect.height() * 0.83),
                Align2::LEFT_CENTER,
                &bb.body,
                FontId::proportional((9.5 * zoom).max(4.0)),
                tc,
            );
        }
        BuildingBlockKind::PullQuote => {
            clip.rect_filled(rect, 2.0, bg);
            clip.rect_filled(
                Rect::from_min_size(rect.min, vec2(5.0 * zoom.max(0.5), rect.height())),
                0.0,
                accent,
            );
            clip.text(
                pos2(rect.left() + 12.0 * zoom, rect.top() + 8.0 * zoom),
                Align2::LEFT_TOP,
                &bb.title,
                FontId::proportional((8.5 * zoom).max(4.0)),
                accent,
            );
            clip.text(
                pos2(rect.left() + 12.0 * zoom, rect.top() + 22.0 * zoom),
                Align2::LEFT_TOP,
                &bb.body,
                FontId::proportional((10.5 * zoom).max(4.0)),
                tc,
            );
        }
        BuildingBlockKind::Sidebar => {
            clip.rect(rect, 0.0, bg, Stroke::new(1.0, accent), StrokeKind::Inside);
            let hdr = Rect::from_min_size(
                rect.min,
                vec2(rect.width(), (24.0 * zoom).min(rect.height() * 0.3)),
            );
            clip.rect_filled(hdr, 0.0, accent);
            clip.text(
                pos2(hdr.left() + 8.0 * zoom, hdr.center().y),
                Align2::LEFT_CENTER,
                &bb.title,
                FontId::proportional((10.5 * zoom).max(4.0)),
                Color32::WHITE,
            );
            clip.text(
                pos2(rect.left() + 8.0 * zoom, hdr.bottom() + 8.0 * zoom),
                Align2::LEFT_TOP,
                &bb.body,
                FontId::proportional((9.8 * zoom).max(4.0)),
                tc,
            );
        }
        BuildingBlockKind::CouponBox => {
            clip.rect_filled(rect, 2.0, bg);
            draw_dashed_rect(&clip, rect.shrink(1.0), accent);
            clip.text(
                pos2(rect.center().x, rect.top() + 12.0 * zoom),
                Align2::CENTER_TOP,
                &bb.title,
                FontId::proportional((11.5 * zoom).max(4.0)),
                accent,
            );
            clip.text(
                pos2(rect.center().x, rect.top() + 30.0 * zoom),
                Align2::CENTER_TOP,
                &bb.body,
                FontId::proportional((8.8 * zoom).max(4.0)),
                tc,
            );
        }
        BuildingBlockKind::MonthlyCalendar { year, month } => {
            clip.rect(rect, 0.0, bg, Stroke::new(1.0, accent), StrokeKind::Inside);
            let hdr_h = (28.0 * zoom).min(rect.height() * 0.16);
            let hdr = Rect::from_min_size(rect.min, vec2(rect.width(), hdr_h));
            clip.rect_filled(hdr, 0.0, accent);
            clip.text(
                hdr.center(),
                Align2::CENTER_CENTER,
                &bb.title,
                FontId::proportional((12.0 * zoom).max(4.0)),
                Color32::WHITE,
            );
            let days = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
            let body_top = hdr.bottom();
            let day_hdr_h = (18.0 * zoom).min(rect.height() * 0.1);
            let cw = rect.width() / 7.0;
            for (i, d) in days.iter().enumerate() {
                let dr = Rect::from_min_size(
                    pos2(rect.left() + i as f32 * cw, body_top),
                    vec2(cw, day_hdr_h),
                );
                clip.rect(
                    dr,
                    0.0,
                    Color32::from_gray(242),
                    Stroke::new(0.5, Color32::from_gray(208)),
                    StrokeKind::Inside,
                );
                if zoom > 0.35 {
                    clip.text(
                        dr.center(),
                        Align2::CENTER_CENTER,
                        *d,
                        FontId::proportional((8.5 * zoom).max(4.0)),
                        tc,
                    );
                }
            }
            let grid_top = body_top + day_hdr_h;
            let rh = ((rect.bottom() - grid_top) / 6.0).max(4.0);
            let first = NaiveDate::from_ymd_opt(year, month.clamp(1, 12), 1)
                .unwrap_or_else(|| NaiveDate::from_ymd_opt(2026, 12, 1).unwrap_or_default());
            let start_wd = first.weekday().num_days_from_sunday() as usize;
            let days_in_month = match month {
                1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                4 | 6 | 9 | 11 => 30,
                2 => {
                    if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) {
                        29
                    } else {
                        28
                    }
                }
                _ => 30,
            };
            for r in 0..6 {
                for c in 0..7 {
                    let cell_idx = r * 7 + c;
                    let cr = Rect::from_min_size(
                        pos2(rect.left() + c as f32 * cw, grid_top + r as f32 * rh),
                        vec2(cw, rh),
                    );
                    clip.rect_stroke(
                        cr,
                        0.0,
                        Stroke::new(0.5, Color32::from_gray(216)),
                        StrokeKind::Inside,
                    );
                    if cell_idx >= start_wd && cell_idx < start_wd + days_in_month && zoom > 0.35 {
                        let day_num = cell_idx - start_wd + 1;
                        clip.text(
                            pos2(cr.left() + 4.0 * zoom, cr.top() + 3.0 * zoom),
                            Align2::LEFT_TOP,
                            day_num.to_string(),
                            FontId::proportional((8.5 * zoom).max(4.0)),
                            tc,
                        );
                    }
                }
            }
        }
        BuildingBlockKind::BadgeRibbon => {
            clip.rect(
                rect,
                4.0,
                accent,
                Stroke::new(1.0, Color32::WHITE),
                StrokeKind::Inside,
            );
            clip.text(
                rect.center(),
                Align2::CENTER_CENTER,
                &bb.title,
                FontId::proportional((11.0 * zoom).max(4.0)),
                Color32::WHITE,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_rulers(
    painter: &Painter,
    full_rect: Rect,
    thick: f32,
    page_origin: Pos2,
    page_dims_pt: [f32; 2],
    zoom: f32,
    unit: MeasureUnit,
    cursor_pt: Option<Pos2>,
    theme: &ThemeTokens,
) {
    let corner = Rect::from_min_size(full_rect.min, vec2(thick, thick));
    let h_ruler = Rect::from_min_max(
        pos2(full_rect.left() + thick, full_rect.top()),
        pos2(full_rect.right(), full_rect.top() + thick),
    );
    let v_ruler = Rect::from_min_max(
        pos2(full_rect.left(), full_rect.top() + thick),
        pos2(full_rect.left() + thick, full_rect.bottom()),
    );

    let outside_bg = if theme.dark {
        Color32::from_rgb(32, 34, 38)
    } else {
        Color32::from_rgb(238, 238, 238)
    };
    painter.rect_filled(corner, 0.0, outside_bg);
    painter.rect_filled(h_ruler, 0.0, outside_bg);
    painter.rect_filled(v_ruler, 0.0, outside_bg);

    // Highlight active page span in crisp white on both rulers (just like MS Publisher)
    let h_active = Rect::from_min_max(
        pos2(
            (page_origin.x).clamp(h_ruler.left(), h_ruler.right()),
            h_ruler.top() + 2.0,
        ),
        pos2(
            (page_origin.x + page_dims_pt[0] * zoom).clamp(h_ruler.left(), h_ruler.right()),
            h_ruler.bottom(),
        ),
    );
    let v_active = Rect::from_min_max(
        pos2(
            v_ruler.left() + 2.0,
            (page_origin.y).clamp(v_ruler.top(), v_ruler.bottom()),
        ),
        pos2(
            v_ruler.right(),
            (page_origin.y + page_dims_pt[1] * zoom).clamp(v_ruler.top(), v_ruler.bottom()),
        ),
    );
    painter.rect_filled(h_active, 0.0, theme.ruler_bg);
    painter.rect_filled(v_active, 0.0, theme.ruler_bg);

    painter.line_segment(
        [h_ruler.left_bottom(), h_ruler.right_bottom()],
        Stroke::new(1.0, theme.hairline),
    );
    painter.line_segment(
        [v_ruler.right_top(), v_ruler.right_bottom()],
        Stroke::new(1.0, theme.hairline),
    );
    painter.rect_stroke(
        corner,
        0.0,
        Stroke::new(1.0, theme.hairline),
        StrokeKind::Inside,
    );

    let step_pt = match unit {
        MeasureUnit::Inches => PT_PER_INCH,
        MeasureUnit::Centimeters => PT_PER_CM,
        MeasureUnit::Points => 72.0,
    };

    // Horizontal ticks (8 subdivisions per inch like MS Publisher)
    let h_clip = painter.with_clip_rect(h_ruler);
    let min_u = ((h_ruler.left() - page_origin.x) / (step_pt * zoom)).floor() as i32 - 1;
    let max_u = ((h_ruler.right() - page_origin.x) / (step_pt * zoom)).ceil() as i32 + 1;
    for u in min_u..=max_u {
        let x = page_origin.x + u as f32 * step_pt * zoom;
        h_clip.line_segment(
            [pos2(x, h_ruler.top() + 2.0), pos2(x, h_ruler.bottom())],
            Stroke::new(1.0, theme.ruler_tick),
        );
        let label = match unit {
            MeasureUnit::Points => format!("{}", u.abs() * 72),
            _ => format!("{}", u.abs()),
        };
        h_clip.text(
            pos2(x + 2.0, h_ruler.top() + 2.0),
            Align2::LEFT_TOP,
            label,
            FontId::proportional(9.0),
            theme.ruler_tick,
        );
        for sub in 1..8 {
            let sx = x + (sub as f32 * 0.125) * step_pt * zoom;
            let th = if sub == 4 {
                7.5
            } else if sub % 2 == 0 {
                5.0
            } else {
                3.0
            };
            h_clip.line_segment(
                [pos2(sx, h_ruler.bottom() - th), pos2(sx, h_ruler.bottom())],
                Stroke::new(0.8, theme.ruler_tick),
            );
        }
    }

    // Vertical ticks
    let v_clip = painter.with_clip_rect(v_ruler);
    let min_vy = ((v_ruler.top() - page_origin.y) / (step_pt * zoom)).floor() as i32 - 1;
    let max_vy = ((v_ruler.bottom() - page_origin.y) / (step_pt * zoom)).ceil() as i32 + 1;
    for u in min_vy..=max_vy {
        let y = page_origin.y + u as f32 * step_pt * zoom;
        v_clip.line_segment(
            [pos2(v_ruler.left() + 2.0, y), pos2(v_ruler.right(), y)],
            Stroke::new(1.0, theme.ruler_tick),
        );
        let label = match unit {
            MeasureUnit::Points => format!("{}", u.abs() * 72),
            _ => format!("{}", u.abs()),
        };
        v_clip.text(
            pos2(v_ruler.left() + 2.0, y + 2.0),
            Align2::LEFT_TOP,
            label,
            FontId::proportional(9.0),
            theme.ruler_tick,
        );
        for sub in 1..8 {
            let sy = y + (sub as f32 * 0.125) * step_pt * zoom;
            let tw = if sub == 4 {
                7.5
            } else if sub % 2 == 0 {
                5.0
            } else {
                3.0
            };
            v_clip.line_segment(
                [pos2(v_ruler.right() - tw, sy), pos2(v_ruler.right(), sy)],
                Stroke::new(0.8, theme.ruler_tick),
            );
        }
    }

    // Live cursor tracker lines on rulers
    if let Some(pt) = cursor_pt {
        let sx = page_origin.x + pt.x * zoom;
        let sy = page_origin.y + pt.y * zoom;
        h_clip.line_segment(
            [pos2(sx, h_ruler.top()), pos2(sx, h_ruler.bottom())],
            Stroke::new(1.2, theme.accent),
        );
        v_clip.line_segment(
            [pos2(v_ruler.left(), sy), pos2(v_ruler.right(), sy)],
            Stroke::new(1.2, theme.accent),
        );
    }
}

pub fn paint_page_thumbnail(
    ui: &Ui,
    painter: &Painter,
    thumb_rect: Rect,
    pub_doc: &Publication,
    page_idx: usize,
) {
    let [pw, ph] = pub_doc.page_dims_pt();
    let Some(page) = pub_doc.pages.get(page_idx) else {
        return;
    };
    let z = (thumb_rect.width() / pw).min(thumb_rect.height() / ph);
    let draw_w = pw * z;
    let draw_h = ph * z;
    let page_rect = Rect::from_center_size(thumb_rect.center(), vec2(draw_w, draw_h));
    painter.rect_filled(
        page_rect.translate(vec2(1.5, 2.0)),
        0.0,
        Color32::from_black_alpha(30),
    );
    paint_page_background(painter, page_rect, page.background);
    for obj in &page.objects {
        let [ox, oy, ow, oh] = obj.rect_pt;
        if ox + ow <= 0.0 || oy + oh <= 0.0 || ox >= pw || oy >= ph {
            continue;
        }
        let or = Rect::from_min_size(
            pos2(page_rect.left() + ox * z, page_rect.top() + oy * z),
            vec2(ow * z, oh * z),
        );
        paint_object(ui, painter, obj, or, z, false, 1.0, None, None);
    }
    painter.rect_stroke(
        page_rect,
        0.0,
        Stroke::new(1.0, Color32::from_gray(175)),
        StrokeKind::Outside,
    );
}
