use serde::{Serialize, Deserialize};




#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Branch {
    pub name: String,
    pub head: Option<String>,
}

impl Branch {
    pub fn new(name: &str) -> Self {
        Self { name: name.to_string(), head: None }
    }
}
