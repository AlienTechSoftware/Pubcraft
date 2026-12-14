//! Parameters as they arrive: `name=value` from a command line, or the members of a JSON object.

use std::collections::BTreeMap;

use pubcraft_core::model::{ColorPalette, Rgba};
use serde_json::Value;

/// What a parameter holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Number,
    Flag,
    /// A length in points, or with a unit: `1in`, `2.5cm`, `10mm`, `12pt`.
    Length,
    /// `#RRGGBB`, `#RRGGBBAA`, `none`, or a colour of the scheme such as `primary`.
    Color,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "number",
            Self::Flag => "true or false",
            Self::Length => "length",
            Self::Color => "colour",
        }
    }

    /// The type in a JSON schema.
    pub fn schema(self) -> &'static str {
        match self {
            Self::Text | Self::Length | Self::Color => "string",
            Self::Number => "number",
            Self::Flag => "boolean",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Param {
    pub name: &'static str,
    pub kind: Kind,
    pub required: bool,
    pub about: &'static str,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Args(BTreeMap<String, String>);

impl Args {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, name: &str, value: impl ToString) -> Self {
        self.0.insert(name.to_owned(), value.to_string());
        self
    }

    /// `name=value` words.
    pub fn from_words<'a>(words: impl IntoIterator<Item = &'a str>) -> Result<Self, String> {
        let mut out = Self::new();
        for w in words {
            let (n, v) = w.split_once('=').ok_or_else(|| format!("\u{201c}{w}\u{201d} is not name=value"))?;
            out = out.with(n.trim(), v);
        }
        Ok(out)
    }

    /// The members of a JSON object; `null` counts as left out.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let mut out = Self::new();
        match v {
            Value::Null => {}
            Value::Object(m) => {
                for (k, v) in m {
                    out = match v {
                        Value::Null => out,
                        Value::String(s) => out.with(k, s),
                        Value::Bool(_) | Value::Number(_) => out.with(k, v),
                        Value::Array(list) => {
                            let words: Vec<String> = list.iter().map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned)).collect();
                            out.with(k, words.join(","))
                        }
                        Value::Object(_) => return Err(format!("{k} must be text, a number, true or false, or a list")),
                    };
                }
            }
            _ => return Err("the parameters must be an object".to_owned()),
        }
        Ok(out)
    }

    pub fn to_json(&self) -> Value {
        self.0.iter().map(|(k, v)| (k.clone(), Value::from(v.as_str()))).collect::<serde_json::Map<_, _>>().into()
    }

    /// Every parameter is one of `known` and nothing needed is missing.
    pub fn check(&self, known: &[Param]) -> Result<(), String> {
        if let Some(k) = self.0.keys().find(|k| !known.iter().any(|p| p.name == k.as_str())) {
            let names: Vec<&str> = known.iter().map(|p| p.name).collect();
            let has = if names.is_empty() { "it takes none".to_owned() } else { format!("it takes {}", names.join(", ")) };
            return Err(format!("there is no parameter called {k}; {has}"));
        }
        match known.iter().find(|p| p.required && !self.0.contains_key(p.name)) {
            Some(p) => Err(format!("{} is missing: {}", p.name, p.about)),
            None => Ok(()),
        }
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    pub fn text(&self, name: &str) -> Result<&str, String> {
        self.get(name).ok_or_else(|| format!("{name} is missing"))
    }

    pub fn number(&self, name: &str) -> Result<Option<f32>, String> {
        self.get(name).map(|v| number(name, v)).transpose()
    }

    pub fn whole(&self, name: &str) -> Result<Option<usize>, String> {
        self.get(name).map(|v| v.trim().parse().map_err(|_| format!("{name} must be a whole number, not \u{201c}{v}\u{201d}"))).transpose()
    }

    pub fn flag(&self, name: &str) -> Result<Option<bool>, String> {
        let read = |v: &str| match v.trim().to_lowercase().as_str() {
            "true" | "yes" | "on" | "1" => Ok(true),
            "false" | "no" | "off" | "0" => Ok(false),
            _ => Err(format!("{name} must be true or false, not \u{201c}{v}\u{201d}")),
        };
        self.get(name).map(read).transpose()
    }

    /// One of some choices, by its word.
    pub fn one_of<T: Copy>(&self, name: &str, all: &[(String, T)]) -> Result<Option<T>, String> {
        let pick = |v: &str| {
            let found = all.iter().find(|c| c.0.eq_ignore_ascii_case(v.trim()));
            found.map(|c| c.1).ok_or_else(|| {
                let words: Vec<&str> = all.iter().map(|c| c.0.as_str()).collect();
                format!("{name} must be one of {}, not \u{201c}{v}\u{201d}", words.join(", "))
            })
        };
        self.get(name).map(pick).transpose()
    }

    pub fn length(&self, name: &str) -> Result<Option<f32>, String> {
        self.get(name).map(|v| length(name, v)).transpose()
    }

    pub fn color(&self, name: &str, palette: &ColorPalette) -> Result<Option<Rgba>, String> {
        self.get(name).map(|v| color(v, palette).ok_or_else(|| format!("{name}: \u{201c}{v}\u{201d} is not a colour"))).transpose()
    }
}

fn number(name: &str, v: &str) -> Result<f32, String> {
    match v.trim().parse::<f32>() {
        Ok(n) if n.is_finite() && n.abs() < 1e7 => Ok(n),
        _ => Err(format!("{name} must be a number, not \u{201c}{v}\u{201d}")),
    }
}

pub(crate) fn length(name: &str, v: &str) -> Result<f32, String> {
    let v = v.trim();
    let (digits, per) = [("in", 72.0), ("cm", 72.0 / 2.54), ("mm", 72.0 / 25.4), ("pt", 1.0), ("\"", 72.0)]
        .iter()
        .find_map(|(unit, per)| Some((v.strip_suffix(unit)?, *per)))
        .unwrap_or((v, 1.0));
    number(name, digits).map(|n| n * per).map_err(|_| format!("{name} must be a length such as 36, 0.5in or 12mm, not \u{201c}{v}\u{201d}"))
}

/// The names of the colours a scheme has.
pub const SCHEME_COLORS: [&str; 7] = ["primary", "secondary", "accent1", "accent2", "accent3", "text", "muted"];

fn color(v: &str, p: &ColorPalette) -> Option<Rgba> {
    let v = v.trim();
    let named = match v.to_lowercase().as_str() {
        "none" | "transparent" => Some([0; 4]),
        "black" => Some([0, 0, 0, 255]),
        "white" => Some([255; 4]),
        "primary" => Some(p.primary),
        "secondary" => Some(p.secondary),
        "accent1" => Some(p.accent1),
        "accent2" => Some(p.accent2),
        "accent3" => Some(p.accent3),
        "text" => Some(p.text_dark),
        "muted" => Some(p.muted),
        _ => None,
    };
    named.or_else(|| {
        let hex = v.strip_prefix('#')?;
        let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
        match hex.len() {
            6 => Some([byte(0)?, byte(2)?, byte(4)?, 255]),
            8 => Some([byte(0)?, byte(2)?, byte(4)?, byte(6)?]),
            _ => None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pubcraft_core::model::ColorSchemeId;

    #[test]
    fn lengths_take_units() {
        for (v, want) in [("36", 36.0), ("0.5in", 36.0), ("2.54 cm", 72.0), ("25.4mm", 72.0), ("12pt", 12.0), ("1\"", 72.0), ("-3", -3.0)] {
            assert!((length("x", v).unwrap() - want).abs() < 0.001, "{v}");
        }
        for v in ["", "wide", "1ft", "NaN", "inf", "1e30"] {
            assert!(length("x", v).is_err(), "{v}");
        }
    }

    #[test]
    fn colours_by_number_and_by_name() {
        let p = ColorSchemeId::Office.palette();
        assert_eq!(color("#10aBff", &p), Some([16, 171, 255, 255]));
        assert_eq!(color("#10abff80", &p), Some([16, 171, 255, 128]));
        assert_eq!(color("Primary", &p), Some(p.primary));
        assert_eq!(color("none", &p), Some([0; 4]));
        for v in ["red-ish", "#12", "#gggggg", "#\u{e9}\u{e9}\u{e9}", ""] {
            assert_eq!(color(v, &p), None, "{v}");
        }
        assert!(SCHEME_COLORS.iter().all(|c| color(c, &p).is_some()));
    }

    #[test]
    fn misspelt_and_missing_parameters_are_named() {
        let known = [Param { name: "text", kind: Kind::Text, required: true, about: "what to write" }];
        assert!(Args::new().with("text", "a").check(&known).is_ok());
        assert!(Args::new().with("txt", "a").check(&known).unwrap_err().contains("it takes text"));
        assert!(Args::new().check(&known).unwrap_err().contains("what to write"));
        assert!(Args::from_words(["text"]).is_err());
        assert_eq!(Args::from_words(["text=a=b"]).unwrap().get("text"), Some("a=b"));
        assert_eq!(Args::from_json(&serde_json::json!({"n": 2, "ids": [1, 2], "gone": null})).unwrap(), Args::new().with("n", 2).with("ids", "1,2"));
        assert!(Args::from_json(&serde_json::json!({"a": {}})).is_err());
    }
}
