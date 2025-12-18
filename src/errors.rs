use std::io;
use std::path::StripPrefixError;
//use std::fmt;

#[derive(Debug)]
#[allow(dead_code)]
pub enum VcsError {
    BranchNotFound(String),
    CommitNotFound(String),
    NoInitialCommit,
    IoError(io::Error),
    SerializeError(serde_json::Error),
    MergeError(String),
    Unknown(String),
}

//impl fmt::Display for VcsError {}

impl From<io::Error> for VcsError {
    fn from(err: io::Error) -> Self {
        VcsError::IoError(err)
    }
}

impl From<serde_json::Error> for VcsError {
    fn from(e: serde_json::Error) -> Self {
        VcsError::SerializeError(e)
    }
}

impl From<StripPrefixError> for VcsError {
    fn from(e: StripPrefixError) -> Self {
        VcsError::IoError(io::Error::new(io::ErrorKind::Other, e))
    }
}



pub type VcsResult<T> = Result<T, VcsError>;