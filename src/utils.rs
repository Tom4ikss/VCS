use std::fmt::Display;
use std::path::{Path, PathBuf, Component};
use std::ops::Deref;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Hash, PartialEq, Eq,  Serialize, Deserialize)]
pub struct NormalizedPath(PathBuf);

impl NormalizedPath {

    fn normalize_path<P: AsRef<Path>>(path: P) -> PathBuf {
        let mut result = PathBuf::new();

        for component in path.as_ref().components() {
            match component {
                Component::CurDir => {
                }
                Component::ParentDir => {
                    result.pop();
                }
                Component::Normal(part) => {
                    result.push(part);
                }
                Component::RootDir | Component::Prefix(_) => {
                }
            }
        }

        result
    }

    pub fn new(path: impl Into<PathBuf>) -> Self {
        let p = path.into();

        NormalizedPath(Self::normalize_path(p))
    }

    pub fn into_inner(self) -> PathBuf {
        self.0
    }
}
impl Deref for NormalizedPath {
    type Target = Path;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Display for NormalizedPath {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> Result<(), std::fmt::Error> {
        write!(f, "{}", self.0.display())
    }
}
