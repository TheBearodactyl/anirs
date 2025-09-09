#![allow(unused, clippy::unnecessary_filter_map)]

use anyhow::{Context, Result, anyhow};
use clap::{Parser, ValueEnum};
use console::{Term, style};
use directories::ProjectDirs;
use inquire::{MultiSelect, Select, Text};
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Display;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use crate::model::*;

mod model;
mod url_decoder;
mod history;
mod episode_parser;
mod video_player;
mod cli;
mod anime_client;

impl AniCli {
    pub fn new(args: &Cli) -> Result<Self> {
        let proj_dirs = ProjectDirs::from("", "", "ani-cli")
            .ok_or_else(|| anyhow!("Could not determine project directories"))?;

        let config_dir = proj_dirs.config_dir().to_path_buf();
        fs::create_dir_all(&config_dir)?;

        let history_file = config_dir.join("ani-hsts");
        if !history_file.exists() {
            fs::write(&history_file, "")?;
        }

        let download_dir = std::env::var("ANI_CLI_DOWNLOAD_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

        let client = Client::builder()
            .user_agent(USER_AGENT)
            .build()
            .context("Failed to create HTTP client")?;

        let player_function = Self::determine_player(args)?;
        let translation_type = if args.dub {
            TranslationType::Dub
        } else {
            TranslationType::Sub
        };

        Ok(AniCli {
            client,
            config_dir,
            history_file,
            download_dir,
            player_function,
            translation_type,
            quality: args.quality.clone(),
            skip_intro: args.skip,
            no_detach: args.no_detach,
            exit_after_play: args.exit_after_play,
            term: Term::stdout(),
        })
    }

    pub fn determine_player(args: &Cli) -> Result<PlayerFunction> {
        if args.download {
            return Ok(PlayerFunction::Download);
        }
        if args.vlc {
            return Ok(PlayerFunction::Vlc);
        }
        if args.syncplay {
            return Ok(PlayerFunction::Syncplay);
        }

        #[cfg(target_os = "macos")]
        return Ok(PlayerFunction::Iina);

        #[cfg(target_os = "android")]
        return Ok(PlayerFunction::AndroidMpv);

        #[cfg(any(target_os = "windows", target_os = "linux"))]
        return Ok(PlayerFunction::Mpv);

        #[cfg(not(any(
            target_os = "macos",
            target_os = "android",
            target_os = "windows",
            target_os = "linux"
        )))]
        return Ok(PlayerFunction::Mpv);
    }

    pub async fn search_anime(&self, query: &str) -> Result<Vec<AnimeSearchResult>> {
        let search_gql = r#"
        query($search: SearchInput, $limit: Int, $page: Int, $translationType: VaildTranslationTypeEnumType, $countryOrigin: VaildCountryOriginEnumType) {
            shows(search: $search, limit: $limit, page: $page, translationType: $translationType, countryOrigin: $countryOrigin) {
                edges {
                    _id
                    name
                    availableEpisodes
                    __typename
                }
            }
        }"#;

        let variables = serde_json::json!({
            "search": {
                "allowAdult": false,
                "allowUnknown": false,
                "query": query
            },
            "limit": 40,
            "page": 1,
            "translationType": self.translation_type.to_string(),
            "countryOrigin": "ALL"
        });

        let response = self
            .client
            .get(format!("https://api.{}/api", ALLANIME_BASE))
            .header("Referer", ALLANIME_REFR)
            .query(&[
                ("variables", variables.to_string()),
                ("query", search_gql.to_string()),
            ])
            .send()
            .await
            .context("Failed to send search request")?;

        let search_response: SearchResponse = response
            .json()
            .await
            .context("Failed to get JSON from response")?;

        Ok(search_response.data.shows.edges)
    }

    pub async fn get_episodes_list(&self, show_id: &str) -> Result<Vec<String>> {
        let episodes_gql = r#"
        query ($showId: String!) {
            show(_id: $showId) {
                _id
                availableEpisodesDetail
            }
        }"#;

        let variables = serde_json::json!({
            "showId": show_id
        });

        let response = self
            .client
            .get(format!("https://api.{}/api", ALLANIME_BASE))
            .header("Referer", ALLANIME_REFR)
            .query(&[
                ("variables", variables.to_string()),
                ("query", episodes_gql.to_string()),
            ])
            .send()
            .await
            .context("Failed to get episodes list")?;

        let text = response.text().await?;

        let re = Regex::new(&format!(r#""{}":\[([0-9.\",]*)\]"#, self.translation_type))?;

        if let Some(captures) = re.captures(&text) {
            let episodes_str = captures.get(1).unwrap().as_str();
            let episodes: Vec<String> = episodes_str
                .split(',')
                .map(|s| s.trim_matches('"').to_string())
                .filter(|s| !s.is_empty())
                .collect();

            let mut sorted_episodes = episodes;
            sorted_episodes.sort_by(|a, b| {
                a.parse::<f32>()
                    .unwrap_or(0.0)
                    .partial_cmp(&b.parse::<f32>().unwrap_or(0.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });

            Ok(sorted_episodes)
        } else {
            Ok(vec![])
        }
    }

    pub async fn get_episode_urls(&self, show_id: &str, episode: &str) -> Result<Vec<VideoLink>> {
        let episode_gql = r#"
    query ($showId: String!, $translationType: VaildTranslationTypeEnumType!, $episodeString: String!) {
        episode(showId: $showId, translationType: $translationType, episodeString: $episodeString) {
            episodeString
            sourceUrls
        }
    }"#;

        let variables = serde_json::json!({
            "showId": show_id,
            "translationType": self.translation_type.to_string(),
            "episodeString": episode
        });

        let response = self
            .client
            .get(format!("https://api.{}/api", ALLANIME_BASE))
            .header("Referer", ALLANIME_REFR)
            .header("User-Agent", USER_AGENT)
            .query(&[
                ("variables", variables.to_string()),
                ("query", episode_gql.to_string()),
            ])
            .send()
            .await
            .context("Failed to get episode URLs")?;

        let text = response.text().await?;
        println!("Raw API response: {}", text);
        let text = text.replace("\\u002F", "/").replace("\\", "");
        println!("Processed text: {}", text);

        let re = Regex::new(r#""sourceUrl":"--([^"]*)".*?"sourceName":"([^"]*)"#)?;
        let mut tasks = Vec::new();

        for caps in re.captures_iter(&text) {
            let encoded_url = caps.get(1).unwrap().as_str().to_string(); // This is the encoded URL
            let provider = caps.get(2).unwrap().as_str().to_string(); // This is the provider name

            println!(
                "Found capture: provider={}, encoded_url={}",
                provider, encoded_url
            );

            let this = self.clone();
            tasks.push(tokio::spawn(async move {
                match this.decode_provider_url(&encoded_url) {
                    Ok(decoded_url) => {
                        println!("Decoded URL for {}: {}", provider, &decoded_url);
                        this.get_links(&decoded_url).await.unwrap_or_else(|e| {
                            println!("Failed to get links for {}: {}", provider, e);
                            Vec::new()
                        })
                    }
                    Err(e) => {
                        println!("Failed to decode URL for {}: {}", provider, e);
                        Vec::new()
                    }
                }
            }));
        }

        let mut all_links: Vec<VideoLink> = futures::future::join_all(tasks)
            .await
            .into_iter()
            .filter_map(|res| res.ok())
            .flatten()
            .collect();

        println!("Total links collected: {}", all_links.len());

        all_links.sort_by(|a, b| b.quality.cmp(&a.quality));

        if let Some(best) = all_links.iter().find(|v| v.quality == self.quality) {
            all_links = vec![best.clone()];
        }

        if all_links.is_empty() {
            anyhow::bail!("Episode is released, but no valid sources!");
        }

        Ok(all_links)
    }

    pub fn decode_provider_url(&self, encoded: &str) -> Result<String> {
        let encoded = if encoded.starts_with("--") {
            &encoded[2..]
        } else {
            encoded
        };

        let hex_chars: Vec<char> = encoded.chars().collect();
        let mut result = String::new();

        let mut i = 0;
        while i < hex_chars.len() {
            if i + 1 < hex_chars.len() {
                let hex_pair: String = hex_chars[i..i + 2].iter().collect();

                let decoded_char = match hex_pair.as_str() {
                    "79" => 'A',
                    "7a" => 'B',
                    "7b" => 'C',
                    "7c" => 'D',
                    "7d" => 'E',
                    "7e" => 'F',
                    "7f" => 'G',
                    "70" => 'H',
                    "71" => 'I',
                    "72" => 'J',
                    "73" => 'K',
                    "74" => 'L',
                    "75" => 'M',
                    "76" => 'N',
                    "77" => 'O',
                    "68" => 'P',
                    "69" => 'Q',
                    "6a" => 'R',
                    "6b" => 'S',
                    "6c" => 'T',
                    "6d" => 'U',
                    "6e" => 'V',
                    "6f" => 'W',
                    "60" => 'X',
                    "61" => 'Y',
                    "62" => 'Z',
                    "59" => 'a',
                    "5a" => 'b',
                    "5b" => 'c',
                    "5c" => 'd',
                    "5d" => 'e',
                    "5e" => 'f',
                    "5f" => 'g',
                    "50" => 'h',
                    "51" => 'i',
                    "52" => 'j',
                    "53" => 'k',
                    "54" => 'l',
                    "55" => 'm',
                    "56" => 'n',
                    "57" => 'o',
                    "48" => 'p',
                    "49" => 'q',
                    "4a" => 'r',
                    "4b" => 's',
                    "4c" => 't',
                    "4d" => 'u',
                    "4e" => 'v',
                    "4f" => 'w',
                    "40" => 'x',
                    "41" => 'y',
                    "42" => 'z',
                    "08" => '0',
                    "09" => '1',
                    "0a" => '2',
                    "0b" => '3',
                    "0c" => '4',
                    "0d" => '5',
                    "0e" => '6',
                    "0f" => '7',
                    "00" => '8',
                    "01" => '9',
                    "15" => '-',
                    "16" => '.',
                    "67" => '_',
                    "46" => '~',
                    "02" => ':',
                    "17" => '/',
                    "07" => '?',
                    "1b" => '#',
                    "63" => '[',
                    "65" => ']',
                    "78" => '@',
                    "19" => '!',
                    "1c" => '$',
                    "1e" => '&',
                    "10" => '(',
                    "11" => ')',
                    "12" => '*',
                    "13" => '+',
                    "14" => ',',
                    "03" => ';',
                    "05" => '=',
                    "1d" => '%',
                    _ => {
                        if let Ok(byte_val) = u8::from_str_radix(&hex_pair, 16) {
                            byte_val as char
                        } else {
                            result.push_str(&hex_pair);
                            i += 2;
                            continue;
                        }
                    }
                };
                result.push(decoded_char);
                i += 2;
            } else {
                i += 1;
            }
        }

        if result.ends_with("/clock") {
            result.push_str(".json");
        }

        println!("{result}");
        Ok(result)
    }

    pub async fn get_links(&self, url: &str) -> Result<Vec<VideoLink>> {
        println!("Getting links for URL: {}", url);

        let processed_url = if url.ends_with("/clock") && !url.ends_with("/clock.json") {
            format!("{}.json", url)
        } else {
            url.to_string()
        };

        let mut absolute_url = if processed_url.starts_with('/') {
            if processed_url.contains("/apivtwo/clock") {
                format!("https://blog.{}{}", ALLANIME_BASE, processed_url)
            } else {
                format!("https://api.{}{}", ALLANIME_BASE, processed_url)
            }
        } else if processed_url.contains("tools.fast4speed.rsvp") {
            processed_url.to_string()
        } else if !processed_url.starts_with("http") {
            format!("https://api.{}/{}", ALLANIME_BASE, processed_url)
        } else {
            processed_url.to_string()
        };

        absolute_url = absolute_url.replace("/apivtwo/clock", "/apivtwo/clock.json");

        if absolute_url.ends_with(".mp4")
            || absolute_url.ends_with(".m4v")
            || absolute_url.ends_with(".webm")
            || absolute_url.ends_with(".mkv")
            || absolute_url.contains("/sub/")
            || absolute_url.contains("/video/")
        {
            println!("Direct video file detected: {}", absolute_url);
            return Ok(vec![VideoLink {
                quality: "unknown".to_string(),
                url: absolute_url,
                referer: Some(ALLANIME_REFR.to_string()),
                subtitle: None,
            }]);
        }

        let response = self
            .client
            .get(&absolute_url)
            .header("Referer", ALLANIME_REFR)
            .header("User-Agent", USER_AGENT)
            .send()
            .await?;

        let text = response.text().await?;
        let mut links = Vec::new();

        if text.contains("repackager.wixmp.com") {
            println!("Processing wixmp links");
            self.parse_wixmp_links(&text, &mut links)?;
        } else if text.contains("master.m3u8") || text.contains(".m3u8") {
            println!("Processing m3u8 links");
            self.parse_m3u8_links(&text, &mut links).await?;
        } else if url.contains("tools.fast4speed.rsvp") {
            println!("Processing fast4speed link");
            if let Ok(json_value) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(links_array) = json_value.get("links").and_then(|v| v.as_array()) {
                    for link_obj in links_array {
                        if let (Some(link), Some(resolution)) = (
                            link_obj.get("link").and_then(|v| v.as_str()),
                            link_obj.get("resolutionStr").and_then(|v| v.as_str()),
                        ) {
                            links.push(VideoLink {
                                quality: resolution.to_string(),
                                url: link.to_string(),
                                referer: Some(ALLANIME_REFR.to_string()),
                                subtitle: None,
                            });
                        }
                    }
                }
            } else {
                links.push(VideoLink {
                    quality: "unknown".to_string(),
                    url: absolute_url.clone(),
                    referer: Some(ALLANIME_REFR.to_string()),
                    subtitle: None,
                });
            }
        } else {
            println!("No recognized pattern found in response for URL: {}", url);
            println!("Response preview: {}", &text[..text.len().min(500)]);
            links.push(VideoLink {
                quality: "unknown".to_string(),
                url: absolute_url,
                referer: Some(ALLANIME_REFR.to_string()),
                subtitle: None,
            });
        }

        println!("Found {} links for this provider", links.len());
        Ok(links)
    }

    pub fn parse_wixmp_links(&self, text: &str, links: &mut Vec<VideoLink>) -> Result<()> {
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

    pub async fn parse_m3u8_links(&self, text: &str, links: &mut Vec<VideoLink>) -> Result<()> {
        let re = Regex::new(r#"hls","url":"([^"]*)".*"hardsub_lang":"en-US""#)?;

        if let Some(captures) = re.captures(text) {
            let m3u8_url = captures.get(1).unwrap().as_str();

            let referer_re = Regex::new(r#"Referer":"([^"]*)""#)?;
            let referer = referer_re
                .captures(text)
                .map(|c| c.get(1).unwrap().as_str().to_string());

            let m3u8_response = self
                .client
                .get(m3u8_url)
                .header("Referer", referer.as_deref().unwrap_or(ALLANIME_REFR))
                .send()
                .await?;

            let m3u8_content = m3u8_response.text().await?;

            if m3u8_content.contains("EXTM3U") {
                self.parse_m3u8_streams(&m3u8_content, m3u8_url, links)?;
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

    pub fn parse_m3u8_streams(
        &self,
        content: &str,
        base_url: &str,
        links: &mut Vec<VideoLink>,
    ) -> Result<()> {
        let base_path = base_url.rsplit_once('/').map(|x| x.0).unwrap_or("");
        let lines: Vec<&str> = content.lines().collect();

        let mut i = 0;
        while i < lines.len() {
            if lines[i].contains("EXT-X-STREAM") {
                if let Some(resolution) = self.extract_resolution(lines[i])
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

    pub fn extract_resolution(&self, line: &str) -> Option<String> {
        let re = Regex::new(r"x(\d+)").ok()?;
        re.captures(line)?.get(1).map(|m| m.as_str().to_string())
    }

    pub fn select_quality(&self, links: &[VideoLink]) -> Option<VideoLink> {
        match self.quality.as_str() {
            "best" => links.first().cloned(),
            "worst" => links.last().cloned(),
            quality => links
                .iter()
                .find(|link| link.quality.contains(quality))
                .cloned()
                .or_else(|| links.first().cloned()),
        }
    }

    pub async fn play_episode(&self, link: &VideoLink, title: &str, episode: &str) -> Result<()> {
        let episode_title = format!("{} - Episode {}", title, episode);

        match &self.player_function {
            PlayerFunction::Debug => {
                println!("Selected link: {}", link.url);
                println!("Quality: {}", link.quality);
                if let Some(ref referer) = link.referer {
                    println!("Referer: {}", referer);
                }
                if let Some(ref subtitle) = link.subtitle {
                    println!("Subtitle: {}", subtitle);
                }
            }
            PlayerFunction::Download => {
                self.download_video(link, &episode_title).await?;
            }
            PlayerFunction::Mpv => {
                self.play_with_mpv(link, &episode_title).await?;
            }
            PlayerFunction::Vlc => {
                self.play_with_vlc(link, &episode_title).await?;
            }
            _ => {
                return Err(anyhow!("Player function not implemented yet"));
            }
        }

        Ok(())
    }

    pub async fn play_with_mpv(&self, link: &VideoLink, title: &str) -> Result<()> {
        let mut cmd = Command::new("mpv");
        cmd.arg(&link.url);
        cmd.arg("--force-media-title").arg(title);

        if let Some(ref referer) = link.referer {
            cmd.arg("--http-header-fields")
                .arg(format!("Referer: {}", referer));
        }

        if let Some(ref subtitle) = link.subtitle {
            cmd.arg("--sub-file").arg(subtitle);
        }

        if self.no_detach {
            cmd.status()?;
        } else {
            cmd.spawn()?;
        }

        Ok(())
    }

    pub async fn play_with_vlc(&self, link: &VideoLink, title: &str) -> Result<()> {
        let mut cmd = Command::new("vlc");
        cmd.arg(&link.url);
        cmd.arg("--play-and-exit");
        cmd.arg("--meta-title").arg(title);

        if let Some(ref referer) = link.referer {
            cmd.arg("--http-referrer").arg(referer);
        }

        cmd.spawn()?;

        Ok(())
    }

    pub async fn download_video(&self, link: &VideoLink, title: &str) -> Result<()> {
        let filename = format!(
            "{}.mp4",
            title.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
        );
        let filepath = self.download_dir.join(&filename);

        println!("Downloading: {}", title);

        if link.url.contains("m3u8") {
            let mut cmd = Command::new("yt-dlp");
            cmd.arg(&link.url);
            cmd.arg("-o").arg(&filepath);
            cmd.arg("--no-skip-unavailable-fragments");
            cmd.arg("--fragment-retries").arg("infinite");
            cmd.arg("-N").arg("16");

            if let Some(ref referer) = link.referer {
                cmd.arg("--referer").arg(referer);
            }

            cmd.status()?;
        } else {
            let mut cmd = Command::new("aria2c");
            cmd.arg(&link.url);
            cmd.arg("--dir").arg(&self.download_dir);
            cmd.arg("-o").arg(&filename);
            cmd.arg("--enable-rpc=false");
            cmd.arg("--check-certificate=false");
            cmd.arg("--continue");
            cmd.arg("--summary-interval=0");
            cmd.arg("-x").arg("16");
            cmd.arg("-s").arg("16");
            cmd.arg("--download-result=hide");

            if let Some(ref referer) = link.referer {
                cmd.arg("--referer").arg(referer);
            }

            cmd.status()?;
        }

        if let Some(ref subtitle_url) = link.subtitle {
            let sub_filename = format!(
                "{}.vtt",
                title.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
            );
            let sub_filepath = self.download_dir.join(&sub_filename);

            let response = self.client.get(subtitle_url).send().await?;
            let content = response.bytes().await?;
            tokio::fs::write(&sub_filepath, &content).await?;
        }

        Ok(())
    }

    pub fn load_history(&self) -> Result<Vec<HistoryEntry>> {
        let content = fs::read_to_string(&self.history_file)?;
        let mut entries = Vec::new();

        for line in content.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 3 {
                entries.push(HistoryEntry {
                    episode: parts[0].to_string(),
                    id: parts[1].to_string(),
                    title: parts[2].to_string(),
                });
            }
        }

        Ok(entries)
    }

    pub fn update_history(&self, episode: &str, id: &str, title: &str) -> Result<()> {
        let mut entries = self.load_history().unwrap_or_default();

        entries.retain(|entry| entry.id != id);
        entries.push(HistoryEntry {
            episode: episode.to_string(),
            id: id.to_string(),
            title: title.to_string(),
        });

        let content = entries
            .iter()
            .map(|entry| format!("{}\t{}\t{}", entry.episode, entry.id, entry.title))
            .collect::<Vec<_>>()
            .join("\n");

        fs::write(&self.history_file, content)?;

        Ok(())
    }

    pub fn clear_history(&self) -> Result<()> {
        fs::write(&self.history_file, "")?;
        Ok(())
    }

    pub async fn run(&self, args: &Cli) -> Result<()> {
        if args.delete_history {
            self.clear_history()?;
            println!("History cleared!");
            return Ok(());
        }

        if args.logview {
            self.show_logs()?;
            return Ok(());
        }

        if args.continue_watching {
            self.continue_from_history(args).await?;
        } else if args.nextep_countdown {
            self.show_next_episode_countdown(&args.query.join(" "))
                .await?;
        } else {
            self.interactive_search(args).await?;
        }

        Ok(())
    }

    pub async fn continue_from_history(&self, args: &Cli) -> Result<()> {
        let history = self.load_history()?;
        if history.is_empty() {
            return Err(anyhow!("No unwatched series in history!"));
        }

        let selection = if let Some(index) = args.select_nth {
            if index == 0 || index > history.len() {
                return Err(anyhow!("Invalid selection index"));
            }
            history.get(index - 1).unwrap().clone()
        } else {
            let options: Vec<String> = history
                .iter()
                .map(|entry| format!("{} - Episode {}", entry.title, entry.episode))
                .collect();

            let selected_index = Select::new("Select anime to continue:", options)
                .prompt()
                .context("No anime selected")?;

            history
                .into_iter()
                .nth(
                    selected_index
                        .parse::<usize>()
                        .expect("Failed to parse history idx"),
                )
                .ok_or_else(|| anyhow!("Invalid selection"))?
        };

        self.play_from_history(&selection).await
    }

    pub async fn play_from_history(&self, entry: &HistoryEntry) -> Result<()> {
        let episodes = self.get_episodes_list(&entry.id).await?;
        let current_ep_index = episodes
            .iter()
            .position(|ep| ep == &entry.episode)
            .ok_or_else(|| anyhow!("Episode not found in list"))?;

        let next_episode = episodes
            .get(current_ep_index + 1)
            .unwrap_or(&entry.episode)
            .clone();

        self.play_episode_interactive(&entry.id, &entry.title, &next_episode, &episodes)
            .await
    }

    pub async fn interactive_search(&self, args: &Cli) -> Result<()> {
        let query = if args.query.is_empty() {
            Text::new("Search anime:")
                .prompt()
                .context("No query entered")?
        } else {
            args.query.join(" ")
        };

        println!(
            "{}Searching for '{}'...{}",
            style("[").cyan(),
            style(&query).yellow().bold(),
            style("]").cyan()
        );

        let search_results = self.search_anime(&query).await?;

        if search_results.is_empty() {
            return Err(anyhow!("No results found!"));
        }

        let anime = if let Some(index) = args.select_nth {
            if index == 0 || index > search_results.len() {
                return Err(anyhow!("Invalid selection index"));
            }
            search_results.into_iter().nth(index - 1).unwrap()
        } else {
            let options: Vec<String> = search_results
                .iter()
                .map(|anime| {
                    let episode_count = match self.translation_type.to_string().as_str() {
                        "sub" => anime.available_episodes.sub.unwrap_or(0),
                        "dub" => anime.available_episodes.dub.unwrap_or(0),
                        "raw" => anime.available_episodes.raw.unwrap_or(0),
                        _ => 0,
                    };
                    format!("{} ({} episodes)", anime.name, episode_count)
                })
                .collect();

            let selected_index = Select::new("Select anime:", options)
                .prompt()
                .context("No anime selected")?;

            search_results
                .into_iter()
                .find(|res| selected_index.contains(&res.name.clone()))
                .unwrap()
        };

        let episodes = self.get_episodes_list(&anime._id).await?;

        if episodes.is_empty() {
            return Err(anyhow!("No episodes available for this anime"));
        }

        let selected_episodes = if let Some(ref ep_range) = args.episode {
            self.parse_episode_range(ep_range, &episodes)?
        } else {
            let episode_options: Vec<String> = episodes
                .iter()
                .map(|ep| format!("Episode {}", ep))
                .collect();

            if args.rofi || episode_options.len() == 1 {
                vec![episodes[0].clone()]
            } else if episode_options.len() > 20 {
                let selected = MultiSelect::new("Select episodes:", episode_options)
                    .prompt()
                    .context("No episodes selected")?;
                selected
                    .into_iter()
                    .filter_map(|idx| {
                        Some(
                            episodes
                                .get(
                                    idx.strip_prefix("Episode")?
                                        .trim()
                                        .parse::<usize>()
                                        .expect("Failed to parse ep num")
                                        - 1,
                                )
                                .unwrap()
                                .to_owned(),
                        )
                    })
                    .collect()
            } else {
                let selected_index = Select::new("Select episode:", episode_options)
                    .prompt()
                    .context("No episode selected")?;
                vec![
                    episodes[selected_index
                        .parse::<usize>()
                        .expect("Failed to parse ep num")]
                    .clone(),
                ]
            }
        };

        for episode in selected_episodes {
            self.play_episode_interactive(&anime._id, &anime.name, &episode, &episodes)
                .await?;
        }

        Ok(())
    }

    pub fn parse_episode_range(&self, range_str: &str, episodes: &[String]) -> Result<Vec<String>> {
        if range_str == "-1" {
            return Ok(vec![episodes.last().unwrap().clone()]);
        }

        if range_str.contains('-') {
            let parts: Vec<&str> = range_str.split('-').collect();
            if parts.len() != 2 {
                return Err(anyhow!("Invalid range format"));
            }

            let start = if parts[0].is_empty() {
                episodes.first().unwrap().clone()
            } else {
                parts[0].to_string()
            };

            let end = if parts[1].is_empty() || parts[1] == "-1" {
                episodes.last().unwrap().clone()
            } else {
                parts[1].to_string()
            };

            let start_idx = episodes
                .iter()
                .position(|ep| ep == &start)
                .ok_or_else(|| anyhow!("Start episode not found"))?;
            let end_idx = episodes
                .iter()
                .position(|ep| ep == &end)
                .ok_or_else(|| anyhow!("End episode not found"))?;

            if start_idx > end_idx {
                return Err(anyhow!("Invalid range: start is after end"));
            }

            Ok(episodes[start_idx..=end_idx].to_vec())
        } else if range_str.contains(' ') {
            let episode_list: Vec<String> = range_str
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();

            for ep in &episode_list {
                if !episodes.contains(ep) {
                    return Err(anyhow!("Episode {} not found", ep));
                }
            }

            Ok(episode_list)
        } else if episodes.contains(&range_str.to_string()) {
            Ok(vec![range_str.to_string()])
        } else {
            Err(anyhow!("Episode {} not found", range_str))
        }
    }

    pub async fn play_episode_interactive(
        &self,
        anime_id: &str,
        anime_title: &str,
        episode: &str,
        episodes: &[String],
    ) -> Result<()> {
        println!(
            "{}Playing episode {} of {}...{}",
            style("[").cyan(),
            style(episode).yellow().bold(),
            style(anime_title).green().bold(),
            style("]").cyan()
        );

        let links = self.get_episode_urls(anime_id, episode).await?;

        if links.is_empty() {
            return Err(anyhow!("No valid sources found for episode {}", episode));
        }

        let selected_link = self
            .select_quality(&links)
            .ok_or_else(|| anyhow!("No suitable quality found"))?;

        self.play_episode(&selected_link, anime_title, episode)
            .await?;

        self.update_history(episode, anime_id, anime_title)?;

        if !matches!(
            self.player_function,
            PlayerFunction::Download | PlayerFunction::Debug
        ) {
            return Ok(());
        }

        Ok(())
    }

    pub async fn post_playback_menu(
        &self,
        anime_id: &str,
        anime_title: &str,
        current_episode: &str,
        episodes: &[String],
    ) -> Result<()> {
        let current_index = episodes
            .iter()
            .position(|ep| ep == current_episode)
            .unwrap_or(0);

        let mut options = Vec::new();

        if current_index + 1 < episodes.len() {
            options.push("Next episode");
        }

        options.extend_from_slice(&[
            "Replay current episode",
            "Select different episode",
            "Change quality",
            "Quit",
        ]);

        if current_index > 0 {
            options.insert(options.len() - 1, "Previous episode");
        }

        loop {
            let action = Select::new(
                &format!(
                    "Episode {} of {} finished. What would you like to do?",
                    current_episode, anime_title
                ),
                options.clone(),
            )
            .prompt()?;

            match action {
                "Next episode" => {
                    if let Some(next_ep) = episodes.get(current_index + 1) {
                        return self
                            .play_episode_interactive(anime_id, anime_title, next_ep, episodes)
                            .await;
                    }
                }
                "Previous episode" => {
                    if let Some(prev_ep) = episodes.get(current_index.saturating_sub(1)) {
                        return self
                            .play_episode_interactive(anime_id, anime_title, prev_ep, episodes)
                            .await;
                    }
                }
                "Replay current episode" => {
                    return self
                        .play_episode_interactive(anime_id, anime_title, current_episode, episodes)
                        .await;
                }
                "Select different episode" => {
                    let episode_options: Vec<String> = episodes
                        .iter()
                        .map(|ep| format!("Episode {}", ep))
                        .collect();

                    let selected_index =
                        Select::new("Select episode:", episode_options).prompt()?;

                    let selected_ep = &episodes[selected_index.parse::<usize>()?];
                    return self
                        .play_episode_interactive(anime_id, anime_title, selected_ep, episodes)
                        .await;
                }
                "Change quality" => {
                    let links = self.get_episode_urls(anime_id, current_episode).await?;
                    let quality_options: Vec<String> =
                        links.iter().map(|link| link.quality.clone()).collect();

                    if !quality_options.is_empty() {
                        let selected_quality =
                            Select::new("Select quality:", quality_options).prompt()?;

                        if let Some(selected_link) =
                            links.iter().find(|link| link.quality == selected_quality)
                        {
                            self.play_episode(selected_link, anime_title, current_episode)
                                .await?;
                            continue;
                        }
                    }
                }
                "Quit" => break,
                _ => break,
            }
        }

        Ok(())
    }

    pub async fn show_next_episode_countdown(&self, query: &str) -> Result<()> {
        println!(
            "Next episode countdown for '{}' - Feature not implemented yet",
            query
        );
        println!("This would show upcoming episode release times from animeschedule.net");
        Ok(())
    }

    pub fn show_logs(&self) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            Command::new("log")
                .args(&["show", "--predicate", "process == \"logger\""])
                .status()?;
        }

        #[cfg(target_os = "linux")]
        {
            Command::new("journalctl")
                .args(&["-t", "ani-cli"])
                .status()?;
        }

        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            println!("Logger not implemented for your platform");
        }

        Ok(())
    }

    fn check_dependencies(&self) -> Result<()> {
        let required_commands = match &self.player_function {
            PlayerFunction::Download => vec!["aria2c", "yt-dlp"],
            PlayerFunction::Mpv => vec!["mpv"],
            PlayerFunction::Vlc => vec!["vlc"],
            PlayerFunction::Syncplay => vec!["syncplay"],
            _ => vec![],
        };

        for cmd in required_commands {
            if Command::new(cmd).arg("--version").output().is_err() {
                return Err(anyhow!(
                    "Required program '{}' not found. Please install it.",
                    cmd
                ));
            }
        }

        if self.skip_intro && Command::new("ani-skip").arg("--version").output().is_err() {
            return Err(anyhow!(
                "ani-skip not found. Please install it to use --skip option."
            ));
        }

        Ok(())
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Cli::parse();

    let ani_cli = AniCli::new(&args).context("Failed to initialize ani-cli")?;

    println!(
        "{} {} {}",
        style("===").cyan(),
        style("Checking Dependencies").bold().blue(),
        style("===").cyan()
    );

    if let Err(e) = ani_cli.check_dependencies() {
        eprintln!("{}{}{}", style("Error: ").red().bold(), e, style(""));
        std::process::exit(1);
    }

    if let Err(e) = ani_cli.run(&args).await {
        eprintln!("{}{}{}", style("Error: ").red().bold(), e, style(""));
        std::process::exit(1);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_decode_provider_url() {
        let ani_cli = AniCli::new(&Cli::parse_from(["ani-cli"])).unwrap();

        let encoded = "68796021";
        let result = ani_cli.decode_provider_url(encoded);
        assert!(result.is_ok());
    }

    #[test]
    fn test_parse_episode_range() {
        let ani_cli = AniCli::new(&Cli::parse_from(["ani-cli"])).unwrap();
        let episodes = vec![
            "1".to_string(),
            "2".to_string(),
            "3".to_string(),
            "4".to_string(),
            "5".to_string(),
        ];

        let result = ani_cli.parse_episode_range("3", &episodes).unwrap();
        assert_eq!(result, vec!["3"]);

        let result = ani_cli.parse_episode_range("2-4", &episodes).unwrap();
        assert_eq!(result, vec!["2", "3", "4"]);

        let result = ani_cli.parse_episode_range("-1", &episodes).unwrap();
        assert_eq!(result, vec!["5"]);
    }

    #[test]
    fn test_select_quality() {
        let ani_cli = AniCli::new(&Cli::parse_from(["ani-cli"])).unwrap();
        let links = vec![
            VideoLink {
                quality: "1080p".to_string(),
                url: "test1080".to_string(),
                referer: None,
                subtitle: None,
            },
            VideoLink {
                quality: "720p".to_string(),
                url: "test720".to_string(),
                referer: None,
                subtitle: None,
            },
        ];

        let result = ani_cli.select_quality(&links).unwrap();
        assert_eq!(result.quality, "1080p");
    }
}
