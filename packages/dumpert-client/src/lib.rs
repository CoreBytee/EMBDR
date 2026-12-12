use serde::{Deserialize, Deserializer};
use thiserror::Error;
use url::Url;

const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
const API_BASE_URL: &str = "https://api.dumpert.nl/mobile_api/json";

#[derive(Debug, Error)]
pub enum DumpertError {
    #[error("HTTP request failed: {0}")]
    Reqwest(#[from] reqwest::Error),

    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Could not extract a Dumpert item ID from URL: {url}")]
    InvalidUrl { url: String },
}

pub type Result<T> = std::result::Result<T, DumpertError>;

#[derive(Debug, Clone, Deserialize)]
pub struct DumpertItem {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub nsfw: bool,
    #[serde(default)]
    pub media: Vec<DumpertMedia>,
    #[serde(default)]
    pub stats: DumpertStats,
    #[serde(default)]
    pub stills: DumpertStills,
}

impl DumpertItem {
    /// Returns the URL of the best available video variant for this item.
    ///
    /// Higher quality variants are preferred. Embedded variants (such as
    /// YouTube embeds) are returned as-is when no direct video is available.
    pub fn video_url(&self) -> Option<&str> {
        self.media
            .iter()
            .find(|media| media.is_video())
            .and_then(DumpertMedia::best_variant)
            .map(|variant| variant.uri.as_str())
    }

    /// Returns the URL of the largest still image for this item.
    pub fn still_url(&self) -> Option<&str> {
        self.stills
            .still_large
            .as_deref()
            .or(self.stills.still_medium.as_deref())
            .or(self.stills.still.as_deref())
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct DumpertMedia {
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub duration: Option<u64>,
    #[serde(default, rename = "mediatype")]
    pub media_type: String,
    #[serde(default)]
    pub variants: Vec<DumpertMediaVariant>,
}

impl DumpertMedia {
    pub fn is_video(&self) -> bool {
        self.media_type.eq_ignore_ascii_case("VIDEO")
    }

    /// Selects the highest quality variant that uses a direct media URL.
    ///
    /// Variants are ordered from highest to lowest quality: 720p, tablet,
    /// mobile and finally the embedded (e.g. YouTube) variant.
    fn best_variant(&self) -> Option<&DumpertMediaVariant> {
        const QUALITY_ORDER: [&str; 3] = ["720p", "tablet", "mobile"];

        for quality in QUALITY_ORDER {
            if let Some(variant) = self
                .variants
                .iter()
                .find(|variant| variant.version.eq_ignore_ascii_case(quality))
            {
                return Some(variant);
            }
        }

        self.variants
            .iter()
            .find(|variant| variant.version.eq_ignore_ascii_case("embed"))
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct DumpertMediaVariant {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub uri: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct DumpertStats {
    #[serde(default)]
    pub kudos_today: u64,
    #[serde(default)]
    pub kudos_total: u64,
    #[serde(default)]
    pub views_today: u64,
    #[serde(default)]
    pub views_total: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct DumpertStills {
    #[serde(default)]
    pub still: Option<String>,
    #[serde(default, rename = "still-large")]
    pub still_large: Option<String>,
    #[serde(default, rename = "still-medium")]
    pub still_medium: Option<String>,
    #[serde(default)]
    pub thumb: Option<String>,
    #[serde(default, rename = "thumb-medium")]
    pub thumb_medium: Option<String>,
}

/// The response returned by the Dumpert list endpoints (latest, top5, search).
#[derive(Debug, Clone, Deserialize)]
pub struct DumpertResponse {
    #[serde(default)]
    pub gentime: u64,
    #[serde(default)]
    pub success: bool,
    #[serde(default)]
    pub items: Vec<DumpertItem>,
}

/// The response returned by the info endpoint.
///
/// Depending on the endpoint version the item is wrapped either in an `items`
/// array or in a single `item` object, so both are accepted.
#[derive(Debug, Clone)]
pub struct DumpertInfoResponse {
    pub item: DumpertItem,
    pub success: bool,
}

impl<'de> Deserialize<'de> for DumpertInfoResponse {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Raw {
            #[serde(default)]
            success: bool,
            #[serde(default)]
            items: Vec<DumpertItem>,
            #[serde(default)]
            item: Option<DumpertItem>,
        }

        let raw = Raw::deserialize(deserializer)?;

        let item = raw
            .items
            .into_iter()
            .next()
            .or(raw.item)
            .ok_or_else(|| serde::de::Error::custom("response did not contain an item"))?;

        Ok(DumpertInfoResponse {
            item,
            success: raw.success,
        })
    }
}

pub struct DumpertClient {
    http_client: reqwest::Client,
}

impl DumpertClient {
    pub fn new() -> Result<Self> {
        let http_client = reqwest::Client::builder()
            .user_agent(DEFAULT_USER_AGENT)
            .cookie_store(true)
            .build()?;
        Ok(Self::new_with_http_client(http_client))
    }

    pub fn new_with_http_client(http_client: reqwest::Client) -> Self {
        Self { http_client }
    }

    /// Fetches the info for a single Dumpert item by its ID.
    ///
    /// The ID has the form `{numeric_id}_{hash}`, e.g. `6693587_7ea8097a`.
    pub async fn fetch_item(&self, id: &str) -> Result<DumpertItem> {
        let api_url = format!("{}/info/{}", API_BASE_URL, id);

        let response = self.http_client.get(&api_url).send().await?;
        let response: DumpertInfoResponse = response.json().await?;

        Ok(response.item)
    }

    /// Fetches the info for a Dumpert item referenced by a Dumpert URL.
    pub async fn fetch_from_url(&self, url: &str) -> Result<DumpertItem> {
        let id = extract_item_id(url).ok_or_else(|| DumpertError::InvalidUrl {
            url: url.to_string(),
        })?;

        self.fetch_item(&id).await
    }

    /// Fetches a page of the latest uploaded items.
    pub async fn fetch_latest(&self, page: u32) -> Result<DumpertResponse> {
        let api_url = format!("{}/latest/{}", API_BASE_URL, page);

        let response = self.http_client.get(&api_url).send().await?;
        Ok(response.json().await?)
    }
}

/// Extracts the Dumpert item ID from a Dumpert URL.
///
/// Supports both the current `/item/{id}_{hash}` URLs and the older
/// `/mediabase/{numeric_id}/{hash}/...` URLs. Returns `None` if the URL does
/// not point to a Dumpert item.
pub fn extract_item_id(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;

    let hostname = url.host_str()?;
    let hostname = hostname.trim_start_matches("www.");
    if hostname != "dumpert.nl" {
        return None;
    }

    let segments: Vec<&str> = url
        .path_segments()
        .map(|segments| segments.filter(|segment| !segment.is_empty()).collect())
        .unwrap_or_default();

    for (index, segment) in segments.iter().enumerate() {
        if *segment == "item" {
            return segments.get(index + 1).map(|id| (*id).to_string());
        }

        if *segment == "mediabase" {
            let numeric_id = segments.get(index + 1)?;
            let hash = segments.get(index + 2)?;
            return Some(format!("{}_{}", numeric_id, hash));
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_ITEM: &str = r#"{
        "date": "2019-09-18T10:28:07+02:00",
        "description": "FUCK DE EU!!!",
        "id": "7757567_fac144f2",
        "media": [{
            "description": "",
            "duration": 57,
            "mediatype": "VIDEO",
            "variants": [
                {"uri": "https://media.dumpert.nl/tablet/fac144f2_Fuck_Europa.mp4", "version": "tablet"},
                {"uri": "https://media.dumpert.nl/mobile/fac144f2_Fuck_Europa.mp4", "version": "mobile"},
                {"uri": "https://media.dumpert.nl/720p/fac144f2_Fuck_Europa.mp4", "version": "720p"}
            ]
        }],
        "nopreroll": false,
        "nsfw": false,
        "stats": {"kudos_today": 82, "kudos_total": 82, "views_today": 2202, "views_total": 2202},
        "still": "https://media.dumpert.nl/stills/7757567_fac144f2.jpg",
        "stills": {
            "still": "https://media.dumpert.nl/stills/7757567_fac144f2.jpg",
            "still-large": "https://media.dumpert.nl/stills/large/7757567_fac144f2.jpg",
            "still-medium": "https://media.dumpert.nl/stills/medium/7757567_fac144f2.jpg",
            "thumb": "https://media.dumpert.nl/sq_thumbs/7757567_fac144f2.jpg"
        },
        "tags": "videofuck fuck willem koning",
        "thumbnail": "https://media.dumpert.nl/sq_thumbs/7757567_fac144f2.jpg",
        "title": "Willem heeft er genoeg van!",
        "upload_id": ""
    }"#;

    #[test]
    fn extract_item_id_from_item_url() {
        assert_eq!(
            extract_item_id("https://www.dumpert.nl/item/100011687_d47ffbc1").unwrap(),
            "100011687_d47ffbc1"
        );
    }

    #[test]
    fn extract_item_id_from_item_url_with_trailing_slash() {
        assert_eq!(
            extract_item_id("https://www.dumpert.nl/item/100011687_d47ffbc1/").unwrap(),
            "100011687_d47ffbc1"
        );
    }

    #[test]
    fn extract_item_id_from_mediabase_url() {
        assert_eq!(
            extract_item_id(
                "https://www.dumpert.nl/mediabase/7095997/1f72985c/mevrouw_heeft_internetje_thuis.html"
            )
            .unwrap(),
            "7095997_1f72985c"
        );
    }

    #[test]
    fn extract_item_id_ignores_non_dumpert_hosts() {
        assert!(extract_item_id("https://www.example.com/item/100011687_d47ffbc1").is_none());
        assert!(extract_item_id("https://www.dumpert.nl/").is_none());
        assert!(extract_item_id("not a url").is_none());
    }

    #[test]
    fn deserialize_item() {
        let item: DumpertItem = serde_json::from_str(SAMPLE_ITEM).unwrap();
        assert_eq!(item.id, "7757567_fac144f2");
        assert_eq!(item.title, "Willem heeft er genoeg van!");
        assert_eq!(item.stats.kudos_total, 82);
        assert_eq!(item.stats.views_total, 2202);
        assert_eq!(
            item.video_url(),
            Some("https://media.dumpert.nl/720p/fac144f2_Fuck_Europa.mp4")
        );
        assert_eq!(
            item.still_url(),
            Some("https://media.dumpert.nl/stills/large/7757567_fac144f2.jpg")
        );
    }

    #[test]
    fn deserialize_info_response_with_items_array() {
        let json = format!(r#"{{"success": true, "items": [{}]}}"#, SAMPLE_ITEM);
        let response: DumpertInfoResponse = serde_json::from_str(&json).unwrap();
        assert_eq!(response.item.id, "7757567_fac144f2");
    }

    #[test]
    fn deserialize_info_response_with_single_item() {
        let json = format!(r#"{{"success": true, "item": {}}}"#, SAMPLE_ITEM);
        let response: DumpertInfoResponse = serde_json::from_str(&json).unwrap();
        assert_eq!(response.item.id, "7757567_fac144f2");
    }

    #[test]
    fn deserialize_info_response_without_item_fails() {
        let result: std::result::Result<DumpertInfoResponse, _> =
            serde_json::from_str(r#"{"success": false, "items": []}"#);
        assert!(result.is_err());
    }

    #[test]
    fn video_url_prefers_embed_when_no_direct_video() {
        let json = r#"{
            "id": "1_abc",
            "media": [{
                "mediatype": "VIDEO",
                "variants": [{"uri": "youtube:wOeZB7bnoxw", "version": "embed"}]
            }]
        }"#;
        let item: DumpertItem = serde_json::from_str(json).unwrap();
        assert_eq!(item.video_url(), Some("youtube:wOeZB7bnoxw"));
    }

    #[tokio::test]
    #[ignore = "requires network access to the Dumpert API"]
    async fn fetch_from_url() {
        let client = DumpertClient::new().unwrap();
        let item = client
            .fetch_from_url("https://www.dumpert.nl/item/100011687_d47ffbc1")
            .await
            .unwrap();
        assert_eq!(item.id, "100011687_d47ffbc1");
    }

    #[tokio::test]
    #[ignore = "requires network access to the Dumpert API"]
    async fn fetch_latest() {
        let client = DumpertClient::new().unwrap();
        let response = client.fetch_latest(0).await.unwrap();
        assert!(!response.items.is_empty());
    }
}
