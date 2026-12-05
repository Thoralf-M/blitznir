//! The command log: one line per thing hands-free heard and did ("Spotify
//! → app: Spotify", "Heard \"Blitz.\": no command"), newest last, for the
//! history's Command log page. Kept to its last [`KEEP`] lines.

use super::Store;
use crate::{Result, now_stamp};
use std::io::ErrorKind;

const KEEP: usize = 300;

impl Store {
    pub fn add_command(&self, line: &str) -> Result<()> {
        let _g = self.guard();
        let path = self.paths.commands();
        let mut text = std::fs::read_to_string(&path).unwrap_or_default();
        let line = line.replace('\n', " ");
        text.push_str(&format!("{}  {line}\n", now_stamp().replace('T', " ")));
        let lines: Vec<&str> = text.lines().collect();
        let kept = lines[lines.len().saturating_sub(KEEP)..].join("\n");
        std::fs::write(&path, kept + "\n")?;
        Ok(())
    }

    pub fn command_log(&self) -> String {
        std::fs::read_to_string(self.paths.commands()).unwrap_or_default()
    }

    pub fn clear_command_log(&self) -> Result<()> {
        match std::fs::remove_file(self.paths.commands()) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::store::tests::tmp;

    #[test]
    fn the_log_keeps_its_last_lines_and_deletes() {
        let t = tmp(10);
        for i in 0..super::KEEP + 5 {
            t.0.add_command(&format!("line {i}")).expect("added");
        }
        let log = t.0.command_log();
        assert_eq!(log.lines().count(), super::KEEP);
        assert!(
            log.trim_end()
                .ends_with(&format!("line {}", super::KEEP + 4))
        );
        t.0.clear_command_log().expect("deleted");
        assert!(t.0.command_log().is_empty());
        t.0.clear_command_log().expect("none is fine");
    }
}
