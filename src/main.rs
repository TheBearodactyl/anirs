#![allow(unused, clippy::unnecessary_filter_map)]

use anyhow::{Context, Result};
use clap::Parser;
use console::style;

mod anime_client;
mod cli;
mod episode_parser;
mod history;
mod model;
mod url_decoder;
mod video_player;

use anime_client::AniCli;
use cli::Cli;

#[tokio::main]
async fn main() -> Result<()> {
    let args = Cli::parse();
    let ani_cli = AniCli::new(&args).context("Failed to initialize ani-cli")?;

    clearscreen::clear().expect("Failed to clear screen");

    println!(
        "{}Checking dependencies...{}",
        style("[").cyan(),
        style("]").cyan()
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
