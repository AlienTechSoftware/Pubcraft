use crate::model::{PubObjectKind, Publication};
use crate::text_layout::wrap_text_approx;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IssueSeverity {
    Warning,
    Info,
}

#[derive(Clone, Debug)]
pub struct DesignIssue {
    pub page_index: usize,
    pub object_id: Option<u64>,
    pub severity: IssueSeverity,
    pub title: String,
    pub detail: String,
}

pub fn run_design_checker(pub_doc: &Publication) -> Vec<DesignIssue> {
    let mut issues = Vec::new();
    let [pw, ph] = pub_doc.page_dims_pt();

    for (page_idx, page) in pub_doc.pages.iter().enumerate() {
        if page.objects.is_empty() {
            issues.push(DesignIssue {
                page_index: page_idx,
                object_id: None,
                severity: IssueSeverity::Info,
                title: format!("Page {} is empty", page_idx + 1),
                detail: "Add a text box, picture, or building block.".to_owned(),
            });
            continue;
        }

        for obj in &page.objects {
            let [x, y, w, h] = obj.rect_pt;
            let on_scratch = x + w <= 0.0 || y + h <= 0.0 || x >= pw || y >= ph;
            if on_scratch {
                issues.push(DesignIssue {
                    page_index: page_idx,
                    object_id: Some(obj.id),
                    severity: IssueSeverity::Info,
                    title: format!("'{}' is in the scratch area", obj.name),
                    detail: "Objects outside the page will not print or export to PDF.".to_owned(),
                });
                continue;
            }

            let partially_outside = x < -1.0 || y < -1.0 || x + w > pw + 1.0 || y + h > ph + 1.0;
            if partially_outside {
                issues.push(DesignIssue {
                    page_index: page_idx,
                    object_id: Some(obj.id),
                    severity: IssueSeverity::Warning,
                    title: format!("'{}' extends beyond page edge", obj.name),
                    detail: "Move or resize object inside trim bounds unless bleed is intended."
                        .to_owned(),
                });
            }

            if let PubObjectKind::TextBox(tb) = &obj.kind {
                if tb.text.trim().is_empty() {
                    issues.push(DesignIssue {
                        page_index: page_idx,
                        object_id: Some(obj.id),
                        severity: IssueSeverity::Warning,
                        title: format!("Empty text box '{}'", obj.name),
                        detail: "Add text or remove the empty frame.".to_owned(),
                    });
                } else {
                    let inner_w = (w - tb.margin_pt * 2.0).max(16.0);
                    let inner_h = (h - tb.margin_pt * 2.0).max(12.0);
                    let lh = (tb.font_size * tb.line_spacing).max(8.0);
                    let max_lines = ((inner_h + 2.0) / lh).floor().max(1.0) as usize;
                    let lines = wrap_text_approx(&tb.text, tb.font_size, inner_w);
                    if lines.len() > max_lines && tb.linked_next.is_none() {
                        issues.push(DesignIssue {
                            page_index: page_idx,
                            object_id: Some(obj.id),
                            severity: IssueSeverity::Warning,
                            title: format!("Text overflow in '{}'", obj.name),
                            detail: format!(
                                "{} lines exceed frame height ({max_lines} fit). Resize frame or link another box.",
                                lines.len()
                            ),
                        });
                    }
                }
            }
        }
    }
    issues
}
