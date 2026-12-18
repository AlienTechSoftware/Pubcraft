//! Requests sent only when the user submits a selection in a language dialog.

use std::time::Duration;

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use pubcraft_core::dates::Locale;
use serde::Deserialize;

pub const TRANSLATION_LIMIT: usize = 500;
const DICTIONARY_API: &str = "https://api.dictionaryapi.dev/api/v2/entries/en";
const TRANSLATION_API: &str = "https://api.mymemory.translated.net/get";

#[derive(Clone, Copy)]
pub enum ServiceError {
    Unavailable,
    RateLimited,
    InvalidReply,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub word: String,
    pub phonetic: Option<String>,
    pub meanings: Vec<Meaning>,
    pub license: Option<License>,
    #[serde(default)]
    pub source_urls: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meaning {
    pub part_of_speech: String,
    pub definitions: Vec<Definition>,
}

#[derive(Deserialize)]
pub struct Definition {
    pub definition: String,
    pub example: Option<String>,
}

#[derive(Deserialize)]
pub struct License {
    pub name: String,
    pub url: String,
}

fn client() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .user_agent(concat!("Pubcraft/", env!("CARGO_PKG_VERSION")))
        .timeout_global(Some(Duration::from_secs(20)))
        // These are fixed endpoints. A redirect must never forward the selected text elsewhere.
        .max_redirects(0)
        .tls_config(crate::http::system_tls())
        .build();
    ureq::Agent::new_with_config(config)
}

fn fetch(url: &str, allow_missing: bool) -> Result<Option<String>, ServiceError> {
    match client().get(url).header("Accept", "application/json").call() {
        Ok(mut reply) if reply.status().is_success() => {
            reply.body_mut().with_config().limit(256 * 1024).read_to_string().map(Some).map_err(|_| ServiceError::InvalidReply)
        }
        Err(ureq::Error::StatusCode(404)) if allow_missing => Ok(None),
        Err(ureq::Error::StatusCode(429)) => Err(ServiceError::RateLimited),
        _ => Err(ServiceError::Unavailable),
    }
}

fn dictionary_url(word: &str) -> String {
    format!("{DICTIONARY_API}/{}", utf8_percent_encode(word, NON_ALPHANUMERIC))
}

fn dictionary_reply(body: &str) -> Result<Option<Vec<Entry>>, ServiceError> {
    let mut entries: Vec<Entry> = serde_json::from_str(body).map_err(|_| ServiceError::InvalidReply)?;
    entries.retain(|entry| entry.meanings.iter().any(|meaning| !meaning.definitions.is_empty()));
    Ok((!entries.is_empty()).then_some(entries))
}

pub fn lookup(word: &str) -> Result<Option<Vec<Entry>>, ServiceError> {
    match fetch(&dictionary_url(word), true)? {
        Some(body) => dictionary_reply(&body),
        None => Ok(None),
    }
}

fn translation_url(text: &str, from: Locale, to: Locale) -> String {
    let encoded = utf8_percent_encode(text, NON_ALPHANUMERIC);
    format!("{TRANSLATION_API}?q={encoded}&langpair={}%7C{}", from.tag(), to.tag())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TranslationReply {
    response_status: u16,
    response_data: Option<TranslationText>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TranslationText {
    translated_text: String,
}

fn translation_reply(body: &str) -> Result<Option<String>, ServiceError> {
    let reply: TranslationReply = serde_json::from_str(body).map_err(|_| ServiceError::InvalidReply)?;
    match reply.response_status {
        200 => {
            let text = reply.response_data.ok_or(ServiceError::InvalidReply)?.translated_text;
            let decoded = decode_entities(text.trim());
            Ok((!decoded.trim().is_empty()).then_some(decoded))
        }
        429 => Err(ServiceError::RateLimited),
        _ => Err(ServiceError::Unavailable),
    }
}

pub fn translate(text: &str, from: Locale, to: Locale) -> Result<Option<String>, ServiceError> {
    let body = fetch(&translation_url(text, from, to), false)?.ok_or(ServiceError::InvalidReply)?;
    translation_reply(&body)
}

/// MyMemory sometimes returns HTML entities for punctuation.
fn decode_entities(mut text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    while let Some((plain, after)) = text.split_once('&') {
        out.push_str(plain);
        let end = after.bytes().take(11).position(|c| c == b';');
        let entity = end.map(|at| (&after[..at], &after[at + 1..]));
        let decoded = entity.and_then(|(name, rest)| {
            let c = match name {
                "amp" => '&',
                "apos" => '\'',
                "quot" => '"',
                "lt" => '<',
                "gt" => '>',
                "nbsp" => '\u{a0}',
                _ if name.starts_with("#x") || name.starts_with("#X") => char::from_u32(u32::from_str_radix(&name[2..], 16).ok()?)?,
                _ => char::from_u32(name.strip_prefix('#')?.parse().ok()?)?,
            };
            (!c.is_control()).then_some((c, rest))
        });
        if let Some((c, rest)) = decoded {
            out.push(c);
            text = rest;
        } else {
            out.push('&');
            text = after;
        }
    }
    out.push_str(text);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "uses the public providers"]
    fn public_language_providers_answer_sample_requests() {
        assert!(matches!(lookup("typesetting"), Ok(Some(_))));
        assert!(matches!(lookup("pubcraftnonexistingword"), Ok(None)));
        assert!(matches!(translate("Good morning", Locale::English, Locale::French), Ok(Some(_))));
    }

    #[test]
    fn text_is_encoded_as_a_single_provider_parameter() {
        assert_eq!(dictionary_url("café"), format!("{DICTIONARY_API}/caf%C3%A9"));
        assert_eq!(
            translation_url("café & #?", Locale::French, Locale::German),
            format!("{TRANSLATION_API}?q=caf%C3%A9%20%26%20%23%3F&langpair=fr-FR%7Cde-DE")
        );
    }

    #[test]
    fn parses_dictionary_entries_and_empty_results() {
        let json =
            r#"[{"word":"type","phonetic":"/taɪp/","meanings":[{"partOfSpeech":"noun","definitions":[{"definition":"A kind or category."}]}]}]"#;
        let entries = dictionary_reply(json).ok().flatten().unwrap();
        assert_eq!(entries[0].meanings[0].definitions[0].definition, "A kind or category.");
        assert!(dictionary_reply("[]").ok().unwrap().is_none());
        assert!(matches!(dictionary_reply("{}"), Err(ServiceError::InvalidReply)));
    }

    #[test]
    fn parses_translation_text_and_rejects_provider_errors() {
        let json = r#"{"responseStatus":200,"responseData":{"translatedText":"C&#39;est du th&#xE9; &amp; du café."}}"#;
        assert_eq!(translation_reply(json).ok().flatten().as_deref(), Some("C'est du thé & du café."));
        assert!(matches!(
            translation_reply(r#"{"responseStatus":429,"responseData":{"translatedText":"Quota exceeded"}}"#),
            Err(ServiceError::RateLimited)
        ));
        assert!(matches!(translation_reply(r#"{"responseStatus":200}"#), Err(ServiceError::InvalidReply)));
    }
}
