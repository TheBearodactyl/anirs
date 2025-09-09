use crate::cli::PlayerFunction;
use crate::model::VideoLink;
use anyhow::{Result, anyhow};
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone)]
pub struct VideoPlayer {
    pub player_function: PlayerFunction,
    pub download_dir: PathBuf,
    pub no_detach: bool,
}

impl VideoPlayer {
    pub fn new(player_function: PlayerFunction, download_dir: PathBuf, no_detach: bool) -> Self {
        Self {
            player_function,
            download_dir,
            no_detach,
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

    async fn play_with_mpv(&self, link: &VideoLink, title: &str) -> Result<()> {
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

    async fn play_with_vlc(&self, link: &VideoLink, title: &str) -> Result<()> {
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

    async fn download_video(&self, link: &VideoLink, title: &str) -> Result<()> {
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

        Ok(())
    }
}
