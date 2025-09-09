use std::{fmt::Display, path::PathBuf};
use clap::{Parser, ValueEnum};
use console::Term;
use reqwest::Client;
use serde::{Deserialize, Serialize};

pub const VERSION: &str = "4.10.3";
pub const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:109.0) Gecko/20100101 Firefox/121.0";
pub const ALLANIME_REFR: &str = "https://allmanga.to";
pub const ALLANIME_BASE: &str = "allanime.day";

#[derive(Parser)]
#[command(name = "ani-cli", version = VERSION)]
#[command(about = "A CLI to browse and watch anime")]
pub struct Cli {
    /// Continue watching from history
    #[arg(short, long)]
    pub continue_watching: bool,

    /// Download the video instead of playing it
    #[arg(short, long)]
    pub download: bool,

    /// Delete history
    #[arg(short = 'D', long)]
    pub delete_history: bool,

    /// Show logs
    #[arg(short = 'l', long)]
    pub logview: bool,

    /// Use Syncplay to watch with friends
    #[arg(short = 's', long)]
    pub syncplay: bool,

    /// Select nth entry
    #[arg(short = 'S', long)]
    pub select_nth: Option<usize>,

    /// Specify the video quality
    #[arg(short, long, default_value = "best")]
    pub quality: String,

    /// Use VLC to play the video
    #[arg(short = 'v', long)]
    pub vlc: bool,

    /// Specify the number of episodes to watch
    #[arg(short, long)]
    pub episode: Option<String>,

    /// Play dubbed version
    #[arg(long)]
    pub dub: bool,

    /// Use rofi instead of fzf for the interactive menu
    #[arg(long)]
    pub rofi: bool,

    /// Use ani-skip to skip the intro of the episode (mpv only)
    #[arg(long)]
    pub skip: bool,

    /// Don't detach the player (useful for in-terminal playback, mpv only)
    #[arg(long)]
    pub no_detach: bool,

    /// Exit the player, and return the player exit code
    #[arg(long)]
    pub exit_after_play: bool,

    /// Use given title as ani-skip query
    #[arg(long)]
    pub skip_title: Option<String>,

    /// Display a countdown to the next episode
    #[arg(short = 'N', long)]
    pub nextep_countdown: bool,

    /// Search query
    pub query: Vec<String>,
}

#[derive(Debug, Clone, ValueEnum)]
pub enum PlayerFunction {
    Mpv,
    Vlc,
    Iina,
    AndroidMpv,
    AndroidVlc,
    Download,
    Debug,
    Syncplay,
}

#[derive(Debug, Clone)]
pub enum TranslationType {
    Sub,
    Dub,
}

impl Display for TranslationType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TranslationType::Sub => write!(f, "sub"),
            TranslationType::Dub => write!(f, "dub"),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AnimeSearchResult {
    pub _id: String,
    pub name: String,
    #[serde(rename = "availableEpisodes")]
    pub available_episodes: AvailableEpisodes,
    #[serde(rename = "__typename")]
    pub typename: String,
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct AvailableEpisodes {
    pub sub: Option<u32>,
    pub dub: Option<u32>,
    pub raw: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SearchResponse {
    pub data: SearchData,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SearchData {
    pub shows: ShowsData,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ShowsData {
    pub edges: Vec<AnimeSearchResult>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct EpisodeResponse {
    pub data: EpisodeData,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct EpisodeData {
    pub episode: EpisodeInfo,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct EpisodeInfo {
    #[serde(rename = "sourceUrls")]
    pub source_urls: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct VideoLink {
    pub quality: String,
    pub url: String,
    pub referer: Option<String>,
    pub subtitle: Option<String>,
}

#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub episode: String,
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone)]
pub struct AniCli {
    pub client: Client,
    pub config_dir: PathBuf,
    pub history_file: PathBuf,
    pub download_dir: PathBuf,
    pub player_function: PlayerFunction,
    pub translation_type: TranslationType,
    pub quality: String,
    pub skip_intro: bool,
    pub no_detach: bool,
    pub exit_after_play: bool,
    pub term: Term,
}
