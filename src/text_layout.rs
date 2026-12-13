use craft_text::bidi::{Direction, Paragraph};
use craft_text::hyphen::{Limits, hyphen_points};
use craft_text::segment::{Options as SegmentOptions, emergency_breaks, line_breaks};
use egui::{FontId, Ui};

#[derive(Clone, Debug)]
pub struct LaidOutLine {
    pub text: String,
    pub width_pt: f32,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct TextBoxLayoutResult {
    pub lines: Vec<LaidOutLine>,
    pub overflowed: bool,
    pub overflow_text: String,
    pub word_count: usize,
}

fn measure_str(ui: &Ui, text: &str, font_id: &FontId) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    ui.fonts_mut(|fonts| {
        let galley = fonts.layout_no_wrap(text.to_owned(), font_id.clone(), egui::Color32::BLACK);
        galley.size().x
    })
}

/// Lay out `text` inside a frame of `inner_width_pt` × `inner_height_pt` using `craft_text`
/// (UAX #14 segmentation, optional English hyphenation, and UAX #9 bidi embedding).
#[allow(clippy::too_many_arguments)]
pub fn layout_text_box(
    ui: &Ui,
    text: &str,
    font_size_pt: f32,
    line_spacing: f32,
    bulleted: bool,
    hyphenate: bool,
    inner_width_pt: f32,
    inner_height_pt: f32,
) -> TextBoxLayoutResult {
    let font_id = FontId::proportional(font_size_pt.max(6.0));
    let line_height_pt = (font_size_pt.max(6.0) * line_spacing.max(0.9)).max(8.0);
    let max_width = inner_width_pt.max(16.0);
    let max_lines = ((inner_height_pt.max(0.0) + 2.0) / line_height_pt)
        .floor()
        .max(1.0) as usize;

    let mut all_lines = Vec::new();
    let mut word_count = 0usize;
    let seg_opts = SegmentOptions::default();

    for raw_para in text.split('\n') {
        let trimmed_para = raw_para.trim_end_matches('\r');
        word_count += trimmed_para.split_whitespace().count();
        let para_text = if bulleted && !trimmed_para.trim().is_empty() {
            format!("• {trimmed_para}")
        } else {
            trimmed_para.to_owned()
        };

        if para_text.is_empty() {
            all_lines.push(LaidOutLine {
                text: String::new(),
                width_pt: 0.0,
            });
            continue;
        }

        // Resolve UAX #9 paragraph embedding so RTL runs can be inspected cleanly.
        let _bidi = Paragraph::new(&para_text, Direction::Auto);
        let breaks = line_breaks(&para_text, &seg_opts);

        let mut line_start = 0usize;
        let mut last_good_end = 0usize;

        for brk in &breaks {
            let candidate_end = brk.offset;
            if candidate_end <= line_start {
                continue;
            }
            let slice = para_text[line_start..candidate_end].trim_end_matches([' ', '\t']);
            let w = measure_str(ui, slice, &font_id);

            if w <= max_width {
                last_good_end = candidate_end;
                if brk.mandatory {
                    let s = para_text[line_start..candidate_end].trim_end_matches([' ', '\t']);
                    all_lines.push(LaidOutLine {
                        text: s.to_owned(),
                        width_pt: measure_str(ui, s, &font_id),
                    });
                    line_start = candidate_end;
                    last_good_end = candidate_end;
                }
            } else if last_good_end > line_start {
                let s = para_text[line_start..last_good_end].trim_end_matches([' ', '\t']);
                all_lines.push(LaidOutLine {
                    text: s.to_owned(),
                    width_pt: measure_str(ui, s, &font_id),
                });
                line_start = last_good_end;
                while line_start < para_text.len() && para_text[line_start..].starts_with(' ') {
                    line_start += 1;
                }
                last_good_end = line_start;
                // Re-check current segment after advancing line_start.
                if candidate_end > line_start {
                    let next_slice =
                        para_text[line_start..candidate_end].trim_end_matches([' ', '\t']);
                    if measure_str(ui, next_slice, &font_id) <= max_width {
                        last_good_end = candidate_end;
                    }
                    if brk.mandatory && last_good_end == candidate_end {
                        all_lines.push(LaidOutLine {
                            text: next_slice.to_owned(),
                            width_pt: measure_str(ui, next_slice, &font_id),
                        });
                        line_start = candidate_end;
                    }
                }
            } else {
                // Single long word exceeds max_width: try hyphenation first, then emergency breaks.
                let word_slice = &para_text[line_start..candidate_end];
                let mut split_at = None;
                if hyphenate {
                    for hp in hyphen_points(word_slice, &Limits::default())
                        .into_iter()
                        .rev()
                    {
                        let part = format!("{}-", &word_slice[..hp]);
                        if measure_str(ui, &part, &font_id) <= max_width {
                            split_at = Some((line_start + hp, true));
                            break;
                        }
                    }
                }
                if split_at.is_none() {
                    for eb in emergency_breaks(&para_text, line_start..candidate_end)
                        .into_iter()
                        .rev()
                    {
                        if measure_str(ui, &para_text[line_start..eb], &font_id) <= max_width {
                            split_at = Some((eb, false));
                            break;
                        }
                    }
                }
                if let Some((split_idx, add_hyphen)) = split_at {
                    let mut piece = para_text[line_start..split_idx].to_owned();
                    if add_hyphen {
                        piece.push('-');
                    }
                    let pw = measure_str(ui, &piece, &font_id);
                    all_lines.push(LaidOutLine {
                        text: piece,
                        width_pt: pw,
                    });
                    line_start = split_idx;
                    last_good_end = candidate_end;
                } else {
                    let s = word_slice.trim_end_matches([' ', '\t']);
                    all_lines.push(LaidOutLine {
                        text: s.to_owned(),
                        width_pt: measure_str(ui, s, &font_id),
                    });
                    line_start = candidate_end;
                    last_good_end = candidate_end;
                }
            }
        }

        if line_start < para_text.len() {
            let tail = para_text[line_start..].trim_end_matches([' ', '\t']);
            if !tail.is_empty() {
                all_lines.push(LaidOutLine {
                    text: tail.to_owned(),
                    width_pt: measure_str(ui, tail, &font_id),
                });
            }
        }
    }

    let overflowed = all_lines.len() > max_lines;
    let overflow_text = if overflowed {
        all_lines[max_lines..]
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        String::new()
    };
    let lines = all_lines.into_iter().take(max_lines).collect();
    TextBoxLayoutResult {
        lines,
        overflowed,
        overflow_text,
        word_count,
    }
}

/// Simple deterministic word-wrapper used for PDF export & preflight checks when no egui `Ui` is needed.
pub fn wrap_text_approx(text: &str, font_size_pt: f32, inner_width_pt: f32) -> Vec<String> {
    let approx_char_w = (font_size_pt * 0.52).max(3.5);
    let max_chars = ((inner_width_pt.max(20.0)) / approx_char_w)
        .floor()
        .max(4.0) as usize;
    let seg_opts = SegmentOptions::default();
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let p = para.trim_end_matches('\r');
        if p.is_empty() {
            lines.push(String::new());
            continue;
        }
        let breaks = line_breaks(p, &seg_opts);
        let mut start = 0usize;
        let mut last = 0usize;
        for brk in breaks {
            let end = brk.offset;
            if end <= start {
                continue;
            }
            let count = p[start..end].trim_end().chars().count();
            if count <= max_chars {
                last = end;
                if brk.mandatory {
                    lines.push(p[start..end].trim_end().to_owned());
                    start = end;
                    last = end;
                }
            } else if last > start {
                lines.push(p[start..last].trim_end().to_owned());
                start = last;
                while start < p.len() && p[start..].starts_with(' ') {
                    start += 1;
                }
                last = end;
                if brk.mandatory {
                    lines.push(p[start..end].trim_end().to_owned());
                    start = end;
                }
            } else {
                lines.push(p[start..end].trim_end().to_owned());
                start = end;
                last = end;
            }
        }
        if start < p.len() {
            lines.push(p[start..].trim_end().to_owned());
        }
    }
    lines
}
