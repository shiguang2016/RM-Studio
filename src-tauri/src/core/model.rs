use crate::error::AppError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GameEngine {
    Mv,
    Mz,
    Xp,
    Vx,
    Vxace,
    Unknown,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AssetType {
    Texture,
    Audio,
    Video,
    Data,
    Font,
    Archive,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AssetSource {
    Fs {
        abs_path: String,
    },
    Rgssad {
        archive_path: String,
        offset: u64,
        size: u64,
        data_key: u32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AssetEntry {
    pub id: String,
    pub name: String,
    pub container: String,
    pub asset_type: AssetType,
    pub ext: String,
    pub size: u64,
    pub encrypted: bool,
    pub source: AssetSource,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MvmzHeaderConfig {
    pub header_len: usize,
    pub signature: String,
    pub version: String,
    pub remain: String,
}

impl Default for MvmzHeaderConfig {
    fn default() -> Self {
        Self {
            header_len: 16,
            signature: "5250474d56000000".into(),
            version: "000301".into(),
            remain: "0000000000".into(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MvmzHeaderOverrides {
    pub header_len: Option<usize>,
    pub signature: Option<String>,
    pub version: Option<String>,
    pub remain: Option<String>,
}

impl MvmzHeaderOverrides {
    pub fn apply_to(&self, mut base: MvmzHeaderConfig) -> MvmzHeaderConfig {
        if let Some(value) = self.header_len {
            base.header_len = value;
        }
        if let Some(value) = &self.signature {
            base.signature = value.clone();
        }
        if let Some(value) = &self.version {
            base.version = value.clone();
        }
        if let Some(value) = &self.remain {
            base.remain = value.clone();
        }
        base
    }

    pub fn is_customized(&self) -> bool {
        self.header_len.is_some()
            || self.signature.is_some()
            || self.version.is_some()
            || self.remain.is_some()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Warning {
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<BTreeMap<String, String>>,
}

impl Warning {
    pub fn new(code: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            details: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IndexResult {
    pub engine: GameEngine,
    pub root: String,
    pub assets: Vec<AssetEntry>,
    pub encryption_key: Option<String>,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AssetDescriptor {
    pub mime: String,
    pub real_ext: String,
    pub meta: BTreeMap<String, Value>,
    pub original_size: u64,
    pub loaded_size: u64,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssetPayload {
    pub data: Vec<u8>,
    pub descriptor: AssetDescriptor,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KeyDetectResult {
    pub key: Option<String>,
    pub source: Option<String>,
    pub error: Option<AppError>,
}

pub fn encrypted_real_ext(ext: &str) -> Option<&'static str> {
    match ext {
        "rpgmvp" | "png_" => Some("png"),
        "rpgmvm" | "m4a_" => Some("m4a"),
        "rpgmvo" | "ogg_" => Some("ogg"),
        _ => None,
    }
}

pub fn asset_type_for_ext(ext: &str) -> AssetType {
    match ext {
        "png" | "rpgmvp" | "png_" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" => AssetType::Texture,
        "ogg" | "rpgmvo" | "ogg_" | "m4a" | "rpgmvm" | "m4a_" | "wav" | "mp3" | "mid" | "midi" => {
            AssetType::Audio
        }
        "webm" | "mp4" | "ogv" => AssetType::Video,
        "json" | "rxdata" | "rvdata" | "rvdata2" | "txt" | "ini" | "csv" | "rpgsave" => {
            AssetType::Data
        }
        "ttf" | "otf" | "woff" | "woff2" => AssetType::Font,
        "rgssad" | "rgss2a" | "rgss3a" => AssetType::Archive,
        _ => AssetType::Other,
    }
}
