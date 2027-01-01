//! Receiving files needs the macOS folder adapter; elsewhere no folder opens, so
//! no inbox can start.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::inbox::FolderRefusal;

#[derive(Debug)]
pub enum InboxFolder {}

impl InboxFolder {
    pub fn open(_path: &Path, _home: &Path) -> Result<Self, FolderRefusal> {
        Err(FolderRefusal::Unreadable)
    }

    pub fn path(&self) -> io::Result<PathBuf> {
        match *self {}
    }

    pub fn free_bytes(&self) -> io::Result<u64> {
        match *self {}
    }

    pub fn create(self: &Arc<Self>) -> io::Result<IncomingFile> {
        match **self {}
    }
}

#[derive(Debug)]
pub enum IncomingFile {}

impl IncomingFile {
    pub fn write_at(&self, _bytes: &[u8], _offset: u64) -> io::Result<()> {
        match *self {}
    }

    pub fn place(self, _wanted: &str) -> io::Result<String> {
        match self {}
    }
}
