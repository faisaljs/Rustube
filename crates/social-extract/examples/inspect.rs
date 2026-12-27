//! Inspect public link support without saving media or printing temporary CDN links.
use reqwest::Url;
use social_extract::{platform, resolve};
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let client = youtube_extract::client::transfer_client()?;
    for link in std::env::args().skip(1) {
        let url = Url::parse(&link)?;
        println!(
            "{} {:?}",
            platform(&url),
            resolve(&client, &url).await.map(|p| p
                .assets
                .iter()
                .map(|a| a.kind)
                .collect::<Vec<_>>())
        );
    }
    Ok(())
}
