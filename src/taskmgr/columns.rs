// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Which columns the list of processes has (kept in `data/columns.json`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::list::Column;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// By name. None: as usual.
    columns: Option<Vec<String>>,
}

fn file() -> PathBuf {
    crate::kept::data_dir().join("columns.json")
}

pub fn load() -> Vec<Column> {
    known(crate::kept::load::<Kept>(&file()).unwrap_or_default().columns)
}

/// In the order they stand in; names nobody knows are left out.
fn known(names: Option<Vec<String>>) -> Vec<Column> {
    names.map_or_else(|| Column::USUAL.to_vec(), |names| Column::ALL.iter().filter(|(_, n)| names.iter().any(|k| k == n)).map(|c| c.0).collect())
}

pub fn save(columns: &[Column]) -> std::io::Result<()> {
    let names = Column::ALL.iter().filter(|(c, _)| columns.contains(c)).map(|(_, n)| n.to_string()).collect();
    crate::kept::save(&file(), &Kept { columns: Some(names) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_are_kept_by_name() {
        assert_eq!(known(None), Column::USUAL);
        assert_eq!(known(Some(vec!["handles".into(), "cpu".into(), "from a later version".into()])), [Column::Cpu, Column::Handles]);
        assert!(known(Some(Vec::new())).is_empty(), "only the names are wanted");
    }
}
