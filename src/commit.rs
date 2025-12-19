use std::collections::HashMap;
use std::time::SystemTime;
use serde::{Serialize, Deserialize};
use crate::store::BlobId;
use crate::utils::NormalizedPath;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileBlob {
    pub hash: BlobId,
    pub size: u64,
    pub timestamp: SystemTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Commit {
    pub id: String,
    pub message: String,
    pub parent: Option<String>,
    pub merge_parent: Option<String>,
    pub files: HashMap<NormalizedPath, FileBlob>,
}

impl Commit {
    pub fn new(id: String, message: String, parent: Option<String>, merge_parent: Option<String>, files: HashMap<NormalizedPath, FileBlob>) -> Self {
        Self { id, message, parent, merge_parent, files }
    }

    pub fn clone_with(
        source: &Commit,
        id: String,
        message: String,
        parent: Option<String>,
        merge_parent: Option<String>,
    ) -> Self {
        Self {
            id,
            message,
            parent,
            merge_parent,
            files: source.files.clone(),
        }
    }
}