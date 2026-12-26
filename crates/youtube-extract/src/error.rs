use thiserror::Error;

#[derive(Debug, Error)]
pub enum ExtractError {
    #[error("invalid url: {0}")]
    InvalidUrl(String),
    #[error("video id not found in url")]
    NoVideoId,
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("api error: {0}")]
    Api(String),
    #[error("no playable formats returned")]
    NoFormats,
    #[error("cipher error: {0}")]
    Cipher(String),
    #[error("js error: {0}")]
    Js(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, ExtractError>;
