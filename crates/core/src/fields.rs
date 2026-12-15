//! `<<Field>>` codes in text: page numbers, dates, business information and merge fields.

use chrono::{DateTime, Local};

use crate::dates::{DateLength, DateStyle, Locale};
use crate::model::{Publication, RichText};

pub const PAGE_NUMBER: &str = "Page Number";
pub const PAGE_COUNT: &str = "Page Count";
pub const DATE: &str = "Date";
pub const TIME: &str = "Time";

/// Codes that stand for the business information set.
pub const BUSINESS: [&str; 7] = ["My Organization", "My Name", "My Job Title", "My Tagline", "My Address", "My Phone", "My Email"];

/// An updating date or time. An explicit locale travels with the field in the publication.
#[derive(Clone, Copy)]
pub enum DateField {
    Date,
    Time,
}

impl DateField {
    pub const ALL: [Self; 2] = [Self::Date, Self::Time];

    pub fn code(self, locale: Locale) -> String {
        let name = match self {
            Self::Date => DATE,
            Self::Time => TIME,
        };
        if locale == Locale::English { name.to_owned() } else { format!("{name}:{}", locale.tag()) }
    }

    fn parse(code: &str) -> Option<(Self, Locale)> {
        let (name, tag) = code.split_once(':').unwrap_or((code, Locale::English.tag()));
        let field = match name {
            DATE => Self::Date,
            TIME => Self::Time,
            _ => return None,
        };
        let locale = Locale::ALL.into_iter().find(|locale| locale.tag() == tag)?;
        Some((field, locale))
    }

    pub fn format(self, locale: Locale, now: DateTime<Local>) -> String {
        if locale == Locale::English {
            // Keep the date and clock conventions of existing <<Date>> and <<Time>> fields.
            let pattern = match self {
                Self::Date => "%B %-d, %Y",
                Self::Time => "%-I:%M %p",
            };
            return now.format(pattern).to_string();
        }
        let style = match self {
            Self::Date => DateStyle { date: Some(DateLength::Long), time: None },
            Self::Time => DateStyle::TIME,
        };
        locale.format(now, style)
    }
}

/// Where a text is shown, which decides what its codes say.
#[derive(Clone, Copy, Debug)]
pub struct FieldContext<'a> {
    pub publication: &'a Publication,
    /// Zero-based page.
    pub page: usize,
    /// The merge record; `None` leaves merge codes as they are.
    pub record: Option<usize>,
    pub now: DateTime<Local>,
}

impl FieldContext<'_> {
    pub fn value(&self, name: &str) -> Option<String> {
        let b = &self.publication.business_info;
        let s = match name {
            PAGE_NUMBER => self.publication.page_label(self.page),
            PAGE_COUNT => self.publication.pages.len().to_string(),
            "My Organization" => b.organization.clone(),
            "My Name" => b.individual.clone(),
            "My Job Title" => b.job_title.clone(),
            "My Tagline" => b.tagline.clone(),
            "My Address" => b.address.clone(),
            "My Phone" => b.phone.clone(),
            "My Email" => b.email.clone(),
            _ => {
                if let Some((field, locale)) = DateField::parse(name) {
                    return Some(field.format(locale, self.now));
                }
                return self.record.and_then(|r| self.publication.mail_merge.value(r, name));
            }
        };
        Some(s)
    }

    /// `text` with its codes replaced, and the formatting moved along. `None` when it has none.
    pub fn resolve(&self, text: &str, rich: &RichText) -> Option<(String, RichText)> {
        if !text.contains("<<") {
            return None;
        }
        let (mut out, mut fmt) = (text.to_owned(), rich.clone());
        let mut at = 0;
        let mut changed = false;
        while let Some(open) = out[at..].find("<<").map(|i| at + i) {
            let Some(len) = out[open..].find(">>") else { break };
            let name = &out[open + 2..open + len];
            // `<<a <<Name>>`: the innermost opening counts.
            if let Some(inner) = name.rfind("<<") {
                at = open + 2 + inner;
                continue;
            }
            match self.value(name) {
                Some(v) => {
                    // The value takes the formatting of the code's first character.
                    let mut keep = fmt.patch_at(open);
                    if let Some((_, locale)) = DateField::parse(name).filter(|(_, locale)| *locale != Locale::English) {
                        keep.lang = Some(locale.tag().to_owned());
                    }
                    let len = len + 2;
                    fmt.splice(&out, open, len, &v);
                    fmt.clear_format(open..open + v.len());
                    fmt.format(open..open + v.len(), &keep);
                    out.replace_range(open..open + len, &v);
                    at = open + v.len();
                    changed = true;
                }
                None => at = open + len + 2,
            }
        }
        changed.then_some((out, fmt))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CharPatch, TemplateKind};
    use chrono::TimeZone;

    #[test]
    fn codes_resolve_and_keep_their_formatting() {
        let mut doc = Publication::from_template(TemplateKind::BlankLetter);
        doc.mail_merge = crate::merge::MailMergeState::default();
        doc.business_info.phone = "555".into();
        let now = Local.with_ymd_and_hms(2026, 3, 9, 14, 5, 0).unwrap();
        let cx = FieldContext { publication: &doc, page: 0, record: Some(0), now };
        let text = "Dear <<First Name>>, call <<My Phone>> on <<Date>> at <<Time>>; <<Unknown>>";
        let mut rich = RichText::default();
        let bold = CharPatch { bold: Some(true), ..Default::default() };
        rich.format(5..19, &bold);
        let (out, fmt) = cx.resolve(text, &rich).unwrap();
        assert_eq!(out, "Dear Jordan, call 555 on March 9, 2026 at 2:05 PM; <<Unknown>>");
        assert_eq!((fmt.spans.len(), fmt.spans[0].start, fmt.spans[0].end), (1, 5, 11));
        let cx = FieldContext { record: None, ..cx };
        assert!(cx.resolve("<<First Name>>", &rich).is_none(), "merge codes stay until a record is shown");
    }

    #[test]
    fn updating_dates_and_times_keep_their_inserted_locale() {
        let doc = Publication::from_template(TemplateKind::BlankLetter);
        let now = Local.with_ymd_and_hms(2026, 3, 9, 14, 5, 0).unwrap();
        let cx = FieldContext { publication: &doc, page: 0, record: None, now };
        let text = "<<Date>> / <<Date:de-DE>> / <<Date:es-ES>> / <<Date:fr-FR>> / <<Date:pt-BR>> / <<Date:zh-CN>> / <<Time:de-DE>>";
        let (resolved, rich) = cx.resolve(text, &RichText::default()).unwrap();
        assert_eq!(resolved, "March 9, 2026 / 9. März 2026 / 9 de marzo de 2026 / 9 mars 2026 / 9 de março de 2026 / 2026年3月9日 / 14:05");
        assert_eq!(rich.patch_at(resolved.find("mars").unwrap()).lang.as_deref(), Some("fr-FR"));
        let next_day = FieldContext { now: Local.with_ymd_and_hms(2026, 3, 10, 8, 0, 0).unwrap(), ..cx };
        assert_eq!(next_day.value("Date:fr-FR").as_deref(), Some("10 mars 2026"));
        assert_eq!(next_day.value("Time").as_deref(), Some("8:00 AM"));
        assert_eq!(next_day.value("Date:invalid"), None);
    }

    #[test]
    fn unclosed_and_nested_codes_are_left_alone() {
        let doc = Publication::from_template(TemplateKind::BlankLetter);
        let cx = FieldContext { publication: &doc, page: 0, record: None, now: Local::now() };
        let r = RichText::default();
        assert!(cx.resolve("a << b", &r).is_none());
        assert_eq!(cx.resolve("<<x <<Page Number>>", &r).unwrap().0, "<<x 1");
    }
}
