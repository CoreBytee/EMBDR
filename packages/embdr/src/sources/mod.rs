use url::Url;

use crate::sources::dumpert::DumpertSource;
use crate::sources::instagram::InstagramSource;
use crate::sources::reddit::RedditSource;
use crate::sources::tiktok::TiktokSource;

mod dumpert;
mod instagram;
mod reddit;
mod tiktok;

#[derive(Debug, thiserror::Error)]
pub enum ExtractError {
    #[error("The content of this link is age restricted")]
    AgeRestricted,

    #[error(transparent)]
    Other(#[from] Box<dyn std::error::Error + Send + Sync>),
}

impl ExtractError {
    pub fn other(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Other(Box::new(error))
    }
}

#[allow(dead_code)]
#[async_trait::async_trait]
pub trait Source {
    /// Returns the name of the source.
    fn name(&self) -> String;

    /// Returns the unique identifier of the source.
    fn id(&self) -> String;

    /// Returns the short identifier of the source.
    fn short_id(&self) -> String;

    /// Returns the color associated with the source.
    fn color(&self) -> u32;

    /// Returns true if the source can handle the given URL.
    fn predicate(&self, url: &Url) -> bool;

    /// Returns the media data for the given URL.
    async fn extract_media(&self, url: &Url) -> Result<MediaData, ExtractError>;
}

pub fn get_sources() -> Sources {
    vec![
        Box::new(DumpertSource::new()),
        Box::new(InstagramSource::new()),
        Box::new(RedditSource::new()),
        Box::new(TiktokSource::new()),
    ]
}

pub type Sources = Vec<Box<dyn Source + Send + Sync>>;

#[derive(Debug)]
pub struct MediaData {
    #[allow(dead_code)]
    pub id: String,
    pub url: String,
    pub title: Option<String>,
    pub author: MediaAuthor,
    pub community: Option<MediaCommunity>,
    pub description: Option<String>,
    pub items: Vec<MediaItem>,
    pub properties: Vec<MediaProperty>,
}

#[derive(Debug)]
pub struct MediaAuthor {
    pub name: String,
    pub url: String,
}

#[derive(Debug)]
pub struct MediaCommunity {
    pub name: String,
    pub url: String,
}

#[derive(Debug)]
pub struct MediaItem {
    pub url: String,
}

#[derive(Debug)]
pub enum MediaProperty {
    Score(u64),
    LikeCount(u64),
    CommentCount(u64),
    RepostCount(u64),
    Views(u64),
}

impl MediaProperty {
    pub fn emoji(&self) -> String {
        match self {
            MediaProperty::Score(_) => "↕️".to_string(),
            MediaProperty::LikeCount(_) => "❤️".to_string(),
            MediaProperty::CommentCount(_) => "💬".to_string(),
            MediaProperty::RepostCount(_) => "🔁".to_string(),
            MediaProperty::Views(_) => "👁️".to_string(),
        }
    }
}
