//! Structured import diagnostics for `.pub` (and future) importers.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Category of skipped or approximated content encountered during import.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum ImportCategory {
    /// Interactive web forms, form controls, or HTML code fragments.
    WebForm,
    /// Catalog merge or mail merge regions and data bindings.
    CatalogMerge,
    /// Embedded OLE objects (kept only as preview pictures, or skipped without a preview).
    EmbeddedOle,
    /// VBA macros or scripts.
    Macro,
    /// Shapes whose geometry kind is not supported and fell back to a simpler shape.
    UnsupportedShape,
    /// Fills (such as unsupported gradient or texture variants) that were approximated or dropped.
    UnsupportedFill,
    /// Visual effects (such as unsupported bevels or 3-D effects) that were skipped or approximated.
    UnsupportedEffect,
    /// Pictures or media that could not be decoded or were missing from the container.
    MissingPicture,
    /// Other page or document objects that could not be imported.
    UnsupportedObject,
    /// Content truncated or simplified due to importer limits or structural differences.
    Approximation,
}

impl ImportCategory {
    /// Plural display label for grouped summaries and UI banners.
    pub const fn label(self) -> &'static str {
        match self {
            Self::WebForm => "Web forms",
            Self::CatalogMerge => "Catalog merge regions",
            Self::EmbeddedOle => "Embedded OLE objects",
            Self::Macro => "Macros",
            Self::UnsupportedShape => "Unsupported shapes",
            Self::UnsupportedFill => "Unsupported fills",
            Self::UnsupportedEffect => "Unsupported effects",
            Self::MissingPicture => "Missing pictures",
            Self::UnsupportedObject => "Unsupported objects",
            Self::Approximation => "Approximated items",
        }
    }

    /// Singular display label for single-item counts.
    pub const fn singular_label(self) -> &'static str {
        match self {
            Self::WebForm => "Web form",
            Self::CatalogMerge => "Catalog merge region",
            Self::EmbeddedOle => "Embedded OLE object",
            Self::Macro => "Macro",
            Self::UnsupportedShape => "Unsupported shape",
            Self::UnsupportedFill => "Unsupported fill",
            Self::UnsupportedEffect => "Unsupported effect",
            Self::MissingPicture => "Missing picture",
            Self::UnsupportedObject => "Unsupported object",
            Self::Approximation => "Approximated item",
        }
    }
}

/// A single notice recorded while importing a publication.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportNotice {
    pub category: ImportCategory,
    /// 1-based page number where this item appeared, if known (`None` for document-wide or master items).
    pub page: Option<usize>,
    /// Optional detail about the skipped or approximated item.
    pub detail: Option<String>,
}

/// Notices of a single category aggregated across the imported publication.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupedNotice {
    pub category: ImportCategory,
    pub count: usize,
    /// Sorted, deduplicated 1-based page numbers where this category occurred.
    pub pages: Vec<usize>,
    /// Whether any occurrence had no specific 1-based page number (e.g. document-wide or master page).
    pub has_unpaged: bool,
    /// Distinct detail strings collected for this category (capped to keep summaries concise).
    pub details: Vec<String>,
}

impl GroupedNotice {
    /// Format the page reference portion (e.g. `"page 2"`, `"pages 1, 3"`), or empty if unpaged only.
    pub fn page_summary(&self) -> String {
        if self.pages.is_empty() {
            return String::new();
        }
        let joined: Vec<String> = self.pages.iter().map(usize::to_string).collect();
        if self.pages.len() == 1 && !self.has_unpaged {
            format!("page {}", joined[0])
        } else if !self.has_unpaged {
            format!("pages {}", joined.join(", "))
        } else {
            format!("pages {}, document", joined.join(", "))
        }
    }
}

/// Summary of skipped or approximated content from importing a publication.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    notices: Vec<ImportNotice>,
}

impl ImportReport {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a notice. `page` is 1-based when known.
    pub fn push(&mut self, category: ImportCategory, page: Option<usize>, detail: impl Into<Option<String>>) {
        self.notices.push(ImportNotice { category, page: page.filter(|&p| p > 0), detail: detail.into() });
    }

    /// Record a notice without extra detail.
    pub fn add(&mut self, category: ImportCategory, page: Option<usize>) {
        self.push(category, page, None);
    }

    /// Merge all notices from `other` into `self`.
    pub fn extend(&mut self, other: ImportReport) {
        self.notices.extend(other.notices);
    }

    /// True when nothing was skipped or approximated.
    pub fn is_clean(&self) -> bool {
        self.notices.is_empty()
    }

    /// True when at least one notice was recorded.
    pub fn has_notices(&self) -> bool {
        !self.notices.is_empty()
    }

    /// Total number of recorded notices before grouping.
    pub fn len(&self) -> usize {
        self.notices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.notices.is_empty()
    }

    pub fn notices(&self) -> &[ImportNotice] {
        &self.notices
    }

    /// Notices grouped by category, with total counts and sorted 1-based page references.
    pub fn grouped(&self) -> Vec<GroupedNotice> {
        const MAX_DETAILS: usize = 6;
        struct Acc {
            count: usize,
            pages: BTreeSet<usize>,
            has_unpaged: bool,
            details: Vec<String>,
        }
        let mut by_cat: BTreeMap<ImportCategory, Acc> = BTreeMap::new();
        for n in &self.notices {
            let entry = by_cat.entry(n.category).or_insert_with(|| Acc { count: 0, pages: BTreeSet::new(), has_unpaged: false, details: Vec::new() });
            entry.count += 1;
            match n.page {
                Some(p) => {
                    entry.pages.insert(p);
                }
                None => entry.has_unpaged = true,
            }
            if let Some(d) = n.detail.as_deref().map(str::trim).filter(|d| !d.is_empty())
                && entry.details.len() < MAX_DETAILS
                && !entry.details.iter().any(|existing| existing == d)
            {
                entry.details.push(d.to_owned());
            }
        }
        by_cat
            .into_iter()
            .map(|(category, acc)| GroupedNotice {
                category,
                count: acc.count,
                pages: acc.pages.into_iter().collect(),
                has_unpaged: acc.has_unpaged,
                details: acc.details,
            })
            .collect()
    }

    /// Concise human-readable summary grouped by type with page references, or empty when clean.
    pub fn summary(&self) -> String {
        if self.is_clean() {
            return String::new();
        }
        self.grouped()
            .into_iter()
            .map(|g| {
                let name = if g.count == 1 { g.category.singular_label() } else { g.category.label() };
                let pages = g.page_summary();
                if pages.is_empty() { format!("{name} ({})", g.count) } else { format!("{name} ({}, {pages})", g.count) }
            })
            .collect::<Vec<_>>()
            .join("; ")
    }
}

impl fmt::Display for ImportReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.summary())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_report_is_empty() {
        let report = ImportReport::new();
        assert!(report.is_clean());
        assert!(!report.has_notices());
        assert_eq!(report.summary(), "");
        assert!(report.grouped().is_empty());
    }

    #[test]
    fn grouped_notices_aggregate_counts_and_sort_pages() {
        let mut report = ImportReport::new();
        report.add(ImportCategory::WebForm, Some(3));
        report.add(ImportCategory::WebForm, Some(1));
        report.add(ImportCategory::WebForm, Some(3));
        report.push(ImportCategory::EmbeddedOle, Some(2), Some("Equation".to_owned()));
        report.add(ImportCategory::CatalogMerge, None);

        assert!(!report.is_clean());
        assert!(report.has_notices());
        assert_eq!(report.len(), 5);

        let grouped = report.grouped();
        assert_eq!(grouped.len(), 3);
        assert_eq!(grouped[0].category, ImportCategory::WebForm);
        assert_eq!(grouped[0].count, 3);
        assert_eq!(grouped[0].pages, vec![1, 3]);
        assert_eq!(grouped[1].category, ImportCategory::CatalogMerge);
        assert_eq!(grouped[1].count, 1);
        assert!(grouped[1].has_unpaged);
        assert_eq!(grouped[2].category, ImportCategory::EmbeddedOle);
        assert_eq!(grouped[2].pages, vec![2]);

        assert_eq!(report.summary(), "Web forms (3, pages 1, 3); Catalog merge region (1); Embedded OLE object (1, page 2)");
    }
}
