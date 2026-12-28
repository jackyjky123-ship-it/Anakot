//! Gemini 3.8 TTS request, response, quota, and API-key status contracts.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TtsModelId {
    #[default]
    #[serde(rename = "gemini-3.8-flash-lite-tts")]
    Gemini38FlashLiteTts,
    #[serde(rename = "gemini-3.8-flash-tts")]
    Gemini38FlashTts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TtsVoiceName {
    #[default]
    Kore,
    Puck,
    Charon,
    Fenrir,
    Aoede,
    Leda,
    Orus,
    Zephyr,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsSynthesizeRequest {
    pub project_root: String,
    pub text: String,
    #[serde(default)]
    pub model: TtsModelId,
    #[serde(default)]
    pub voice: TtsVoiceName,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_prompt: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsSynthesizeResponse {
    pub audio_path: String,
    pub relative_path: String,
    pub duration_sec: f64,
    pub waveform_peaks: Vec<f32>,
    pub cached: bool,
    pub chunks_count: usize,
    pub model: TtsModelId,
    pub voice: TtsVoiceName,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsQuotaStatus {
    pub date: String,
    pub requests_today: u32,
    pub cache_hits_today: u32,
    pub estimated_limit: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_limit_retry_after_sec: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TtsKeySource {
    None,
    Env,
    SecretsFile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsApiKeyStatus {
    pub configured: bool,
    pub source: TtsKeySource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masked_key: Option<String>,
}
