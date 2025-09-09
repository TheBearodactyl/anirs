use anyhow::Result;
use std::fs;
use std::path::PathBuf;
use crate::model::HistoryEntry;

#[derive(Debug, Clone)]
pub struct HistoryManager {
    history_file: PathBuf,
}

impl HistoryManager {
    pub fn new(history_file: PathBuf) -> Self {
        Self { history_file }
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
}
