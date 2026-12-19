//! Optional server-side persistence. No client links this crate.
use std::fmt;
use std::path::Path;

use island_core::{Game, SAVE_BYTES};
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Debug)]
pub enum StoreError {
    InvalidSlot,
    InvalidSnapshot,
    Database(rusqlite::Error),
}

impl fmt::Display for StoreError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSlot => {
                out.write_str("slot must be 1–48 ASCII letters, digits, underscores or hyphens")
            }
            Self::InvalidSnapshot => out.write_str("invalid island snapshot"),
            Self::Database(error) => write!(out, "SQLite save store: {error}"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Database(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

fn validate_slot(slot: &str) -> Result<(), StoreError> {
    if slot.is_empty()
        || slot.len() > 48
        || !slot
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err(StoreError::InvalidSlot);
    }
    Ok(())
}

fn validate_snapshot(bytes: &[u8]) -> Result<(), StoreError> {
    Game::load(bytes)
        .map(|_| ())
        .ok_or(StoreError::InvalidSnapshot)
}

/// One optional local database. Names are slot labels, not filesystem paths or identities.
pub struct SaveStore(Connection);

impl SaveStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let connection = Connection::open(path)?;
        connection.execute_batch(&format!(
            "CREATE TABLE IF NOT EXISTS island_saves (
                 slot TEXT PRIMARY KEY,
                 snapshot BLOB NOT NULL CHECK(length(snapshot) = {SAVE_BYTES})
             ) STRICT, WITHOUT ROWID;"
        ))?;
        Ok(Self(connection))
    }

    pub fn put(&mut self, slot: &str, snapshot: &[u8]) -> Result<(), StoreError> {
        validate_slot(slot)?;
        validate_snapshot(snapshot)?;
        self.0.execute(
            "INSERT INTO island_saves(slot, snapshot) VALUES (?1, ?2)
             ON CONFLICT(slot) DO UPDATE SET snapshot = excluded.snapshot",
            params![slot, snapshot],
        )?;
        Ok(())
    }

    pub fn get(&self, slot: &str) -> Result<Option<Vec<u8>>, StoreError> {
        validate_slot(slot)?;
        let snapshot: Option<Option<Vec<u8>>> = self.0.query_row(
            "SELECT CASE WHEN length(snapshot) = ?2 THEN snapshot END FROM island_saves WHERE slot = ?1",
            params![slot, SAVE_BYTES as i64],
            |row| row.get(0),
        ).optional()?;
        match snapshot {
            None => Ok(None),
            Some(None) => Err(StoreError::InvalidSnapshot),
            Some(Some(bytes)) => {
                validate_snapshot(&bytes)?;
                Ok(Some(bytes))
            }
        }
    }
}

pub mod rpc;
