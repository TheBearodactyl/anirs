use clap::{Parser, ValueEnum};

pub const VERSION: &str = "4.10.3";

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
