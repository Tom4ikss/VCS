use std::path::{PathBuf};
use std::fs;
use serde::{Deserialize, Serialize};
use sha2::digest::Update;
use sha2::{Digest, Sha256};
use crate::errors::VcsResult;


pub type BlobId = String;

#[derive(Debug, Serialize, Deserialize)]
pub struct BlobStore {
    store_path: PathBuf,
}

impl BlobStore {
    pub fn new(root_path: impl Into<PathBuf>) -> VcsResult<Self> {

        let store_path = root_path.into().join(".objects");

        if !store_path.exists() {
            fs::create_dir(&store_path)?;
        }
        Ok(Self { store_path: store_path.into() })
    }

    fn calc_hash(&self, bytes: &[u8]) -> VcsResult<BlobId> {
        let mut hasher = Sha256::new();
        Update::update(&mut hasher, bytes);
        let result = hasher.finalize();
        Ok(hex::encode(result))
    }

    pub fn save_blob(&self, bytes: &[u8]) -> VcsResult<BlobId> {

        let hash = self.calc_hash(bytes)?;
        let blop_path = &self.store_path.join(&hash);

        if !blop_path.exists() {
            fs::write(&blop_path, bytes)?;
        }

        Ok(hash)
    }

    pub fn get_blob(&self, blob_id: &BlobId) -> VcsResult<Vec<u8>> {
        let blop_path = &self.store_path.join(&blob_id);

        Ok(fs::read(blop_path)?)
    }
}
