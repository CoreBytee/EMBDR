use reqwest::Client;
use url::Url;

use dumpert_client::{DumpertClient, DumpertItem};

use crate::sources::{ExtractError, MediaAuthor, MediaData, MediaItem, MediaProperty, Source};

pub struct DumpertSource {
    dumpert_client: DumpertClient,
}

impl DumpertSource {
    pub fn new() -> Self {
        let dumpert_client = match std::env::var("PROXY_URL") {
            Ok(proxy_url) if !proxy_url.is_empty() => {
                let proxy = reqwest::Proxy::all(&proxy_url).expect("Failed to parse PROXY_URL");
                let http_client = Client::builder()
                    .cookie_store(true)
                    .proxy(proxy)
                    .build()
                    .expect("Failed to build HTTP client with proxy");
                DumpertClient::new_with_http_client(http_client)
            }
            _ => DumpertClient::new().expect("Failed to create dumpert client"),
        };
        Self { dumpert_client }
    }
}

/// Removes HTML tags from a Dumpert description and decodes the most common
/// HTML entities, so it can be displayed in a Discord embed.
pub fn clean_description(description: &str) -> String {
    let mut text = String::with_capacity(description.len());
    let mut inside_tag = false;

    for character in description.chars() {
        match character {
            '<' => inside_tag = true,
            '>' => inside_tag = false,
            _ if !inside_tag => text.push(character),
            _ => {}
        }
    }

    text.replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .trim()
        .to_string()
}

fn media_items(item: &DumpertItem) -> Vec<MediaItem> {
    if let Some(video_url) = item.video_url() {
        return vec![MediaItem {
            url: video_url.to_string(),
        }];
    }

    item.still_url()
        .map(|still_url| {
            vec![MediaItem {
                url: still_url.to_string(),
            }]
        })
        .unwrap_or_default()
}

#[async_trait::async_trait]
impl Source for DumpertSource {
    fn name(&self) -> String {
        "Dumpert".to_string()
    }

    fn id(&self) -> String {
        "dumpert".to_string()
    }

    fn short_id(&self) -> String {
        "dp".to_string()
    }

    fn color(&self) -> u32 {
        0xF5A623
    }

    fn predicate(&self, url: &Url) -> bool {
        let Some(hostname) = url.host_str() else {
            return false;
        };

        let hostname_matches =
            hostname == "www.dumpert.nl" || hostname == "dumpert.nl" || hostname == "m.dumpert.nl";

        let path = url.path();
        let is_dumpert_path = path.contains("/item/") || path.contains("/mediabase/");

        return hostname_matches && is_dumpert_path;
    }

    async fn extract_media(&self, url: &Url) -> Result<MediaData, ExtractError> {
        let dumpert_item = self
            .dumpert_client
            .fetch_from_url(url.as_str())
            .await
            .map_err(ExtractError::other)?;

        let description = clean_description(&dumpert_item.description);

        let mut properties = Vec::new();
        if dumpert_item.stats.kudos_total > 0 {
            properties.push(MediaProperty::Score(dumpert_item.stats.kudos_total));
        }
        if dumpert_item.stats.views_total > 0 {
            properties.push(MediaProperty::Views(dumpert_item.stats.views_total));
        }

        Ok(MediaData {
            id: dumpert_item.id.clone(),
            url: url.to_string(),
            title: Some(dumpert_item.title.clone()).filter(|title| !title.is_empty()),
            author: MediaAuthor {
                name: "Dumpert".to_string(),
                url: url.to_string(),
            },
            community: None,
            description: Some(description).filter(|description| !description.is_empty()),
            items: media_items(&dumpert_item),
            properties,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_description_strips_tags_and_entities() {
        assert_eq!(clean_description("<p>FUCK DE EU!!!</p>"), "FUCK DE EU!!!");
        assert_eq!(
            clean_description("Het is &#x27;gezellig&#x27; &amp; druk"),
            "Het is 'gezellig' & druk"
        );
        assert_eq!(clean_description("  <b>vet</b>  "), "vet");
    }

    #[test]
    fn predicate_matches_dumpert_item_and_mediabase_urls() {
        let source = DumpertSource::new();

        assert!(
            source
                .predicate(&Url::parse("https://www.dumpert.nl/item/100011687_d47ffbc1").unwrap())
        );
        assert!(
            source.predicate(&Url::parse("https://dumpert.nl/item/100011687_d47ffbc1").unwrap())
        );
        assert!(source.predicate(
            &Url::parse("https://www.dumpert.nl/mediabase/7095997/1f72985c/mevrouw.html").unwrap()
        ));
        assert!(!source.predicate(&Url::parse("https://www.dumpert.nl/").unwrap()));
        assert!(
            !source
                .predicate(&Url::parse("https://www.example.com/item/100011687_d47ffbc1").unwrap())
        );
    }
}
