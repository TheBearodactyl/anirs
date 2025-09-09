use crate::model::{ALLANIME_REFR, VideoLink};
use anyhow::Result;
use regex::Regex;
use reqwest::Client;

pub fn parse_wixmp_links(text: &str, links: &mut Vec<VideoLink>) -> Result<()> {
    let re = Regex::new(r#"link":"([^"]*)".*"resolutionStr":"([^"]*)"#)?;

    for captures in re.captures_iter(text) {
        let link = captures.get(1).unwrap().as_str();
        let resolution = captures.get(2).unwrap().as_str();

        links.push(VideoLink {
            quality: resolution.to_string(),
            url: link.to_string(),
            referer: None,
            subtitle: None,
        });
    }

    Ok(())
}

pub async fn parse_m3u8_links(
    client: &Client,
    text: &str,
    links: &mut Vec<VideoLink>,
) -> Result<()> {
    let re = Regex::new(r#"hls","url":"([^"]*)".*"hardsub_lang":"en-US""#)?;

    if let Some(captures) = re.captures(text) {
        let m3u8_url = captures.get(1).unwrap().as_str();

        let referer_re = Regex::new(r#"Referer":"([^"]*)""#)?;
        let referer = referer_re
            .captures(text)
            .map(|c| c.get(1).unwrap().as_str().to_string());

        let m3u8_response = client
            .get(m3u8_url)
            .header("Referer", referer.as_deref().unwrap_or(ALLANIME_REFR))
            .send()
            .await?;

        let m3u8_content = m3u8_response.text().await?;

        if m3u8_content.contains("EXTM3U") {
            parse_m3u8_streams(&m3u8_content, m3u8_url, links)?;
        }

        let sub_re = Regex::new(
            r#""subtitles":\[\{"lang":"en","label":"English","default":"default","src":"([^"]*)""#,
        )?;
        let subtitle = sub_re
            .captures(text)
            .map(|c| c.get(1).unwrap().as_str().to_string());

        for link in links.iter_mut() {
            link.subtitle = subtitle.clone();
            link.referer = referer.clone();
        }
    }

    Ok(())
}

pub fn parse_m3u8_streams(content: &str, base_url: &str, links: &mut Vec<VideoLink>) -> Result<()> {
    let base_path = base_url.rsplit_once('/').map(|x| x.0).unwrap_or("");
    let lines: Vec<&str> = content.lines().collect();

    let mut i = 0;
    while i < lines.len() {
        if lines[i].contains("EXT-X-STREAM") {
            if let Some(resolution) = extract_resolution(lines[i])
                && i + 1 < lines.len()
                && !lines[i + 1].starts_with('#')
            {
                let stream_url = if lines[i + 1].starts_with("http") {
                    lines[i + 1].to_string()
                } else {
                    format!("{}/{}", base_path, lines[i + 1])
                };

                links.push(VideoLink {
                    quality: format!("{}p", resolution),
                    url: stream_url,
                    referer: None,
                    subtitle: None,
                });
            }
            i += 2;
        } else {
            i += 1;
        }
    }

    Ok(())
}

fn extract_resolution(line: &str) -> Option<String> {
    let re = Regex::new(r"x(\d+)").ok()?;
    re.captures(line)?.get(1).map(|m| m.as_str().to_string())
}
