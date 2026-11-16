//! API compatibility when optional HuggingFace support is disabled.
use super::{Backend, Tokenizer};
#[derive(Debug, Clone)]
pub struct HfTokenizer {
    never: std::convert::Infallible,
}
#[derive(Debug, thiserror::Error)]
#[error("HuggingFace support requires the hf-tokenizer feature; load a verified local tokenizer or use from_pretrained_verified with a commit and SHA-256")]
pub struct HfTokenizerError;
impl HfTokenizer {
    pub fn from_bytes(_name: impl Into<String>, _bytes: &[u8]) -> Result<Self, HfTokenizerError> {
        Err(HfTokenizerError)
    }
    pub fn from_file(
        _name: impl Into<String>,
        _path: impl AsRef<std::path::Path>,
    ) -> Result<Self, HfTokenizerError> {
        Err(HfTokenizerError)
    }
    pub fn from_pretrained(_repo: &str) -> Result<Self, HfTokenizerError> {
        Err(HfTokenizerError)
    }
    pub fn from_pretrained_verified(
        _repo: &str,
        _revision: &str,
        _sha256: &str,
    ) -> Result<Self, HfTokenizerError> {
        Err(HfTokenizerError)
    }
    pub fn name(&self) -> &str {
        match self.never {}
    }
}
impl Tokenizer for HfTokenizer {
    fn count_text(&self, _text: &str) -> usize {
        match self.never {}
    }
    fn backend(&self) -> Backend {
        Backend::HuggingFace
    }
}
