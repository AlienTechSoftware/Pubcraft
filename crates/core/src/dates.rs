//! The date formats used in publication fields and calendar building blocks.

use std::sync::LazyLock;

use chrono::{DateTime, Datelike, Local, Timelike};
use craft_dates::{CalendarDate, DateFormat};

pub use craft_dates::{DateLength, DateStyle, NameLength, Weekday};

/// The writing conventions for a date or calendar, independent of the document's spelling checker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Locale {
    #[default]
    English,
    German,
    Spanish,
    French,
    BrazilianPortuguese,
    SimplifiedChinese,
}

impl Locale {
    pub const ALL: [Self; 6] = [Self::English, Self::German, Self::Spanish, Self::French, Self::BrazilianPortuguese, Self::SimplifiedChinese];

    pub fn tag(self) -> &'static str {
        match self {
            Self::English => "en-US",
            Self::German => "de-DE",
            Self::Spanish => "es-ES",
            Self::French => "fr-FR",
            Self::BrazilianPortuguese => "pt-BR",
            Self::SimplifiedChinese => "zh-CN",
        }
    }

    /// Accept a locale tag or its short language code.
    pub fn from_language(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|locale| {
            let tag = locale.tag();
            let language = tag.split('-').next().unwrap_or(tag);
            code.eq_ignore_ascii_case(tag) || code.eq_ignore_ascii_case(language)
        })
    }

    /// Resolve an optional language tag, falling back to [`Locale::English`].
    pub fn resolve(code: Option<&str>) -> Self {
        code.and_then(Self::from_language).unwrap_or_default()
    }

    /// Language tag stored on document objects when it differs from the default English locale.
    pub fn stored_tag(self) -> Option<String> {
        (self != Self::English).then(|| self.tag().to_owned())
    }

    pub fn dates(self) -> &'static DateFormat {
        static FORMATS: LazyLock<[DateFormat; Locale::ALL.len()]> = LazyLock::new(|| Locale::ALL.map(|locale| DateFormat::from_tag(locale.tag())));
        &FORMATS[self as usize]
    }

    pub fn format(self, now: DateTime<Local>, style: DateStyle) -> String {
        let date = CalendarDate { year: now.year().into(), month: now.month() as u8, day: now.day() as u8 };
        let time = craft_dates::DateTime { date, hour: now.hour() as u8, minute: now.minute() as u8, second: now.second() as u8 };
        self.dates().format(time, style)
    }

    /// The fixed date and time formats available in the Insert dialog.
    pub fn examples(self, now: DateTime<Local>) -> Vec<String> {
        if self == Self::English {
            return [
                "%B %-d, %Y",
                "%-m/%-d/%Y",
                "%A, %B %-d, %Y",
                "%-d %B %Y",
                "%d.%m.%Y",
                "%Y-%m-%d",
                "%b %-d, %Y",
                "%-I:%M %p",
                "%H:%M",
                "%-m/%-d/%Y %-I:%M %p",
            ]
            .into_iter()
            .map(|pattern| now.format(pattern).to_string())
            .collect();
        }
        let formats = [DateLength::Long, DateLength::Short, DateLength::Full, DateLength::Medium];
        let mut examples: Vec<_> = formats.into_iter().map(|date| self.format(now, DateStyle { date: Some(date), time: None })).collect();
        examples.push(now.format("%Y-%m-%d").to_string());
        examples.extend([DateStyle::TIME, DateStyle::DATE_TIME].map(|style| self.format(now, style)));
        // Some locales use the same pattern for more than one length.
        let mut seen = std::collections::HashSet::new();
        examples.retain(|s| seen.insert(s.clone()));
        examples
    }
}
