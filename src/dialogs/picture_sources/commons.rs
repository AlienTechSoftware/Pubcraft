//! Search Commons for raster pictures with reusable licenses and attributable sources.

use std::io::Cursor;
use std::time::Duration;

use image::{ImageFormat, ImageReader};
use pubcraft_core::model::{ImageBytes, PictureCredit};
use quick_xml::{Reader, events::Event};
use serde::Deserialize;
use url::Url;

const API: &str = "https://commons.wikimedia.org/w/api.php";
const MAX_ORIGINAL: u64 = 25 << 20;
const MAX_PIXELS: u64 = 32_000_000;

#[derive(Clone)]
pub struct ResultPicture {
    pub title: String,
    pub credit: PictureCredit,
    original: Url,
    thumbnail: Url,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Network,
    Unavailable,
}

#[derive(Deserialize)]
struct Search {
    query: Option<Query>,
    error: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct Query {
    #[serde(default)]
    pages: Vec<Page>,
}

#[derive(Deserialize)]
struct Page {
    title: String,
    index: Option<u32>,
    #[serde(default)]
    imageinfo: Vec<Info>,
}

#[derive(Deserialize)]
struct Info {
    url: Option<String>,
    thumburl: Option<String>,
    descriptionurl: Option<String>,
    mime: Option<String>,
    size: Option<u64>,
    width: Option<u64>,
    height: Option<u64>,
    extmetadata: Option<Metadata>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Metadata {
    artist: Option<Value>,
    attribution: Option<Value>,
    license_short_name: Option<Value>,
    license_url: Option<Value>,
    restrictions: Option<Value>,
}

#[derive(Deserialize)]
struct Value {
    value: String,
}

fn https(value: &str) -> Option<Url> {
    let url = Url::parse(value).ok()?;
    (url.scheme() == "https" && url.username().is_empty() && url.password().is_none() && url.port().is_none()).then_some(url)
}

pub fn source_link(value: &str) -> Option<Url> {
    let url = https(value)?;
    (url.host_str() == Some("commons.wikimedia.org") && url.path().starts_with("/wiki/File:")).then_some(url)
}

pub fn license_link(value: &str) -> Option<Url> {
    let url = https(value)?;
    (url.host_str() == Some("creativecommons.org") && (url.path().starts_with("/licenses/") || url.path().starts_with("/publicdomain/")))
        .then_some(url)
}

fn media_link(value: &str, thumbnail: bool) -> Option<Url> {
    let mut url = https(value)?;
    let host = url.host_str()?;
    if (host == "upload.wikimedia.org" || (thumbnail && host == "thumb.wikimedia.org")) && url.path().starts_with("/wikipedia/commons/") {
        url.set_query(None);
        url.set_fragment(None);
        Some(url)
    } else {
        None
    }
}

/// Commons supplies snippets such as linked author names. Keep their text as plain credit.
fn plain_credit(html: &str) -> Option<String> {
    let mut reader = Reader::from_str(html);
    reader.config_mut().check_end_names = false;
    let mut text = String::new();
    loop {
        match reader.read_event().ok()? {
            Event::Text(t) => text.push_str(&t.decode().ok()?),
            Event::GeneralRef(entity) => {
                if let Some(c) = entity.resolve_char_ref().ok()? {
                    text.push(c);
                } else {
                    let entity = entity.decode().ok()?;
                    text.push_str(match entity.as_ref() {
                        "amp" => "&",
                        "lt" => "<",
                        "gt" => ">",
                        "apos" => "'",
                        "quot" => "\"",
                        "nbsp" => " ",
                        _ => return None,
                    });
                }
            }
            Event::Start(t) | Event::Empty(t) if matches!(t.name().as_ref(), b"br" | b"p" | b"div") => text.push(' '),
            Event::Eof => break,
            _ => {}
        }
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty() && text.len() <= 1600).then_some(text)
}

fn picture(page: Page) -> Option<ResultPicture> {
    let info = page.imageinfo.into_iter().next()?;
    if !matches!(info.mime.as_deref(), Some("image/jpeg" | "image/png"))
        || info.size? > MAX_ORIGINAL
        || info.width?.saturating_mul(info.height?) > MAX_PIXELS
    {
        return None;
    }
    let title = page.title.strip_prefix("File:")?.to_owned();
    let meta = info.extmetadata?;
    if meta.restrictions.is_some_and(|r| !r.value.trim().is_empty()) {
        return None;
    }
    let license = meta.license_short_name?.value;
    let license_url = if license == "Public domain" {
        None
    } else {
        let path = if matches!(license.as_str(), "CC0" | "CC0 1.0") {
            "/publicdomain/zero/1.0".to_owned()
        } else {
            let (kind, version) = license.rsplit_once(' ')?;
            let kind = match kind {
                "CC BY" => "by",
                "CC BY-SA" => "by-sa",
                _ => return None,
            };
            if !matches!(version, "2.0" | "2.5" | "3.0" | "4.0") {
                return None;
            }
            format!("/licenses/{kind}/{version}")
        };
        let url = license_link(&meta.license_url?.value)?;
        if url.path().trim_end_matches('/') != path {
            return None;
        }
        Some(url.to_string())
    };
    let author = plain_credit(&meta.attribution.or(meta.artist)?.value)?;
    let source = source_link(&info.descriptionurl?)?.to_string();
    Some(ResultPicture {
        title: title.clone(),
        credit: PictureCredit { title, author, license, license_url, source },
        original: media_link(&info.url?, false)?,
        thumbnail: media_link(&info.thumburl?, true)?,
    })
}

fn parse(bytes: &[u8]) -> Result<Vec<ResultPicture>, Failure> {
    let response: Search = serde_json::from_slice(bytes).map_err(|_e| {
        #[cfg(test)]
        eprintln!("Commons JSON: {_e}");
        Failure::Network
    })?;
    if response.error.is_some() {
        #[cfg(test)]
        eprintln!("Commons API: {:?}", response.error);
        return Err(Failure::Network);
    }
    let mut pages = response.query.map_or_else(Vec::new, |q| q.pages);
    pages.sort_by_key(|p| p.index.unwrap_or(u32::MAX));
    Ok(pages.into_iter().filter_map(picture).collect())
}

fn get(url: &Url, limit: u64) -> Result<Vec<u8>, Failure> {
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .user_agent(concat!("Pubcraft/", env!("CARGO_PKG_VERSION"), " (https://github.com/AlienTechSoftware/Pubcraft)"))
            .timeout_global(Some(Duration::from_secs(20)))
            .max_redirects(0)
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .unversioned_rustls_crypto_provider(std::sync::Arc::new(rustls::crypto::ring::default_provider()))
                    .build(),
            )
            .build(),
    );
    let mut response = agent.get(url.as_str()).call().map_err(|error| match error {
        ureq::Error::StatusCode(403 | 404 | 410) => Failure::Unavailable,
        _ => {
            #[cfg(test)]
            eprintln!("Commons transport: {error:?}");
            Failure::Network
        }
    })?;
    if !response.status().is_success() {
        return Err(Failure::Unavailable);
    }
    response.body_mut().with_config().limit(limit).read_to_vec().map_err(|_| Failure::Unavailable)
}

pub fn search(words: &str) -> Result<Vec<ResultPicture>, Failure> {
    let mut url = Url::parse(API).expect("valid Commons URL");
    url.query_pairs_mut().extend_pairs([
        ("action", "query"),
        ("format", "json"),
        ("formatversion", "2"),
        ("generator", "search"),
        ("gsrnamespace", "6"),
        ("gsrlimit", "20"),
        ("gsrsearch", &format!("{words} filetype:bitmap")),
        ("prop", "imageinfo"),
        ("iiprop", "url|extmetadata|mime|size"),
        ("iiextmetadatafilter", "Artist|Attribution|LicenseShortName|LicenseUrl|Restrictions"),
        ("iiurlwidth", "240"),
    ]);
    parse(&get(&url, 1 << 20)?)
}

fn raster(bytes: &[u8], max_pixels: u64) -> Result<(), Failure> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| Failure::Unavailable)?;
    if !matches!(reader.format(), Some(ImageFormat::Jpeg | ImageFormat::Png)) {
        return Err(Failure::Unavailable);
    }
    let (w, h) = reader.into_dimensions().map_err(|_| Failure::Unavailable)?;
    if u64::from(w) * u64::from(h) > max_pixels || w > pubcraft_core::picture::MAX_SIDE || h > pubcraft_core::picture::MAX_SIDE {
        return Err(Failure::Unavailable);
    }
    Ok(())
}

impl ResultPicture {
    pub fn preview(&self) -> Result<egui::ColorImage, Failure> {
        let bytes = get(&self.thumbnail, 1 << 20)?;
        raster(&bytes, 1_000_000)?;
        let image = pubcraft_core::picture::decode(&bytes).map_err(|_| Failure::Unavailable)?;
        let size = [image.width() as usize, image.height() as usize];
        Ok(egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
    }

    pub fn download(&self) -> Result<ImageBytes, Failure> {
        let bytes = get(&self.original, MAX_ORIGINAL)?;
        raster(&bytes, MAX_PIXELS)?;
        Ok(ImageBytes::new(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_attributed_commons_files_and_rejects_unsafe_sources() {
        let item = serde_json::json!({
            "title": "File:Sample lake.jpg", "index": 1,
            "imageinfo": [{
                "url": "https://upload.wikimedia.org/wikipedia/commons/sample.jpg?utm_source=commons.wikimedia.org",
                "thumburl": "https://thumb.wikimedia.org/wikipedia/commons/thumb/sample.jpg",
                "descriptionurl": "https://commons.wikimedia.org/wiki/File:Sample_lake.jpg",
                "mime": "image/jpeg", "size": 80, "width": 50, "height": 40,
                "extmetadata": {
                    "Artist": {"value": "<a href=\"https://example.org\">A &amp; B</a>"},
                    "LicenseShortName": {"value": "CC BY 4.0"},
                    "LicenseUrl": {"value": "https://creativecommons.org/licenses/by/4.0"}
                }
            }]
        });
        let read = |item| parse(serde_json::json!({"query":{"pages":[item]}}).to_string().as_bytes()).unwrap();
        let found = read(item.clone());
        assert_eq!(found[0].credit.author, "A & B");
        assert_eq!(found[0].credit.license, "CC BY 4.0");
        assert!(found[0].original.query().is_none());
        let mut foreign = item.clone();
        foreign["imageinfo"][0]["url"] = "https://upload.wikimedia.org.example.org/wikipedia/commons/sample.jpg".into();
        assert!(read(foreign).is_empty());
        let mut restricted = item.clone();
        restricted["imageinfo"][0]["extmetadata"]["Restrictions"] = serde_json::json!({"value":"additional restrictions"});
        assert!(read(restricted).is_empty());
        let mut unknown = item;
        unknown["imageinfo"][0]["extmetadata"]["LicenseShortName"]["value"] = "Unknown".into();
        assert!(read(unknown).is_empty());
        assert_eq!(parse(br#"{"error":{"code":"ratelimited"}}"#).err(), Some(Failure::Network));
        assert_eq!(raster(b"<!doctype html>", MAX_PIXELS), Err(Failure::Unavailable));
    }

    #[test]
    #[ignore = "uses Wikimedia Commons"]
    fn commons_search_previews_and_downloads_a_sample() {
        let results = search("mountain landscape").unwrap();
        assert!(results.iter().any(|p| p.preview().is_ok()));
        assert!(results.iter().any(|p| p.download().is_ok()));
    }
}
