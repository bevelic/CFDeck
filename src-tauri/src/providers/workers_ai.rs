use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;
use zeroize::Zeroizing;

use crate::core::{
    error::{AppError, Result},
    transport::{self, Page},
};

use super::{cloudflare::Cloudflare, graphql::utc_window};

pub const AUDIO_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
pub struct CatalogModel {
    name: String,
    description: Option<String>,
}

// totalNeurons 是推理分析中的实际计量字段。不能用 Token 或请求次数替代。
const NEURONS_QUERY: &str = "query ($account: string!, $from: Time!, $to: Time!) { viewer { accounts(filter: { accountTag: $account }) { usage: aiInferenceAdaptiveGroups(limit: 1, filter: { datetime_geq: $from, datetime_leq: $to }) { sum { totalNeurons } } } } }";

#[derive(Deserialize)]
struct AnalyticsAccount {
    usage: Vec<InferenceGroup>,
}

#[derive(Deserialize)]
struct InferenceGroup {
    sum: Option<NeuronSum>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NeuronSum {
    total_neurons: Option<f64>,
}

#[derive(Serialize)]
pub struct DailyNeurons {
    day: String,
    count: Option<f64>,
}

fn parse_neurons(account: AnalyticsAccount) -> Result<Option<f64>> {
    match account.usage.as_slice() {
        [] => Ok(None),
        [group] => Ok(group
            .sum
            .as_ref()
            .and_then(|sum| sum.total_neurons)
            .filter(|n| n.is_finite() && *n >= 0.0)),
        _ => Err(AppError::new(
            "response",
            "The provider returned an unexpected response.",
        )),
    }
}

#[derive(Deserialize)]
struct Embedding {
    shape: Vec<usize>,
    data: Vec<Vec<f32>>,
}

#[derive(Serialize)]
pub struct EmbeddingResult {
    dimensions: usize,
    vector: Vec<f32>,
}

#[derive(Deserialize, Serialize)]
pub struct Transcript {
    text: String,
}

fn input_text(text: &str) -> Result<&str> {
    let text = text.trim();
    if text.is_empty() || text.len() > 8192 || text.contains('\0') {
        return Err(AppError::new(
            "validation",
            "Enter text between 1 and 8,192 UTF-8 bytes.",
        ));
    }
    Ok(text)
}

fn wav(data: &[u8]) -> Result<()> {
    if data.len() < 44
        || data.len() > AUDIO_LIMIT
        || data.get(..4) != Some(b"RIFF")
        || data.get(8..12) != Some(b"WAVE")
    {
        return Err(AppError::new(
            "validation",
            "Choose a WAV file up to 2 MiB.",
        ));
    }
    Ok(())
}

impl TryFrom<Embedding> for EmbeddingResult {
    type Error = AppError;

    fn try_from(mut response: Embedding) -> Result<Self> {
        if response.shape != [1, 768]
            || response.data.len() != 1
            || response.data[0].len() != 768
            || !response.data[0].iter().all(|value| value.is_finite())
        {
            return Err(AppError::new(
                "response",
                "The provider returned an unexpected response.",
            ));
        }
        Ok(Self {
            dimensions: 768,
            vector: response.data.remove(0),
        })
    }
}

impl Cloudflare<'_> {
    pub async fn model_catalog(&self, search: &str, page: u32) -> Result<Page<CatalogModel>> {
        let search = search.trim();
        if search.len() > 100
            || search.chars().any(char::is_control)
            || !(1..=50_000).contains(&page)
        {
            return Err(AppError::new(
                "validation",
                "Enter a model search of up to 100 UTF-8 bytes.",
            ));
        }
        transport::cloudflare_page(
            self.request(
                Method::GET,
                &["accounts", self.account_id(), "ai", "models", "search"],
            )?
            .query(&[("page", page), ("per_page", 15)])
            .query(&[("search", search)]),
        )
        .await
    }

    pub async fn neurons_today(&self) -> Result<DailyNeurons> {
        let (from, to) = utc_window()?;
        let count = parse_neurons(
            self.account_graph(
                NEURONS_QUERY,
                json!({ "account": self.account_id(), "from": from, "to": to }),
            )
            .await?,
        )?;
        Ok(DailyNeurons {
            day: from[..10].to_owned(),
            count,
        })
    }

    pub async fn embed_text(&self, text: &str) -> Result<EmbeddingResult> {
        self.require_write()?;
        let request = self
            .request(
                Method::POST,
                &[
                    "accounts",
                    self.account_id(),
                    "ai",
                    "run",
                    "@cf",
                    "baai",
                    "bge-base-en-v1.5",
                ],
            )?
            .json(&json!({ "text": [input_text(text)?] }));
        let response: Embedding = transport::cloudflare(request).await?;
        response.try_into()
    }

    pub async fn transcribe(&self, audio: &[u8]) -> Result<Transcript> {
        self.require_write()?;
        wav(audio)?;
        #[derive(Serialize)]
        struct WhisperInput<'a> {
            audio: &'a [u8],
        }
        // 官方模型 schema 接受 JSON 中的 8 位整数数组，不需要转为 base64。
        let request = self
            .request(
                Method::POST,
                &[
                    "accounts",
                    self.account_id(),
                    "ai",
                    "run",
                    "@cf",
                    "openai",
                    "whisper",
                ],
            )?
            .json(&WhisperInput { audio });
        transport::cloudflare(request).await
    }
}

pub fn private_audio(audio: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    wav(audio)?;
    Ok(Zeroizing::new(audio.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neuron_analytics_supports_fractional_usage_and_preserves_missing_data() {
        let read = |usage| {
            parse_neurons(serde_json::from_value(json!({ "usage": usage })).unwrap()).unwrap()
        };
        assert_eq!(read(json!([])), None);
        assert_eq!(read(json!([{"sum":{"totalNeurons":0}}])), Some(0.0));
        assert_eq!(read(json!([{"sum":{"totalNeurons":27.125}}])), Some(27.125));
        assert_eq!(read(json!([{"sum":{"totalNeurons":-1}}])), None);
        assert_eq!(read(json!([{"sum":null}])), None);
    }

    #[test]
    fn validates_embedding_shapes_and_utf8_bytes() {
        assert!(input_text("   ").is_err());
        assert!(input_text(&"字".repeat(3000)).is_err());
        assert_eq!(input_text(" cloud ").unwrap(), "cloud");
        let embedding = Embedding {
            shape: vec![1, 768],
            data: vec![vec![0.0; 768]],
        };
        assert_eq!(
            EmbeddingResult::try_from(embedding).unwrap().dimensions,
            768
        );
        let invalid = Embedding {
            shape: vec![1, 768],
            data: vec![vec![1.0]],
        };
        assert!(EmbeddingResult::try_from(invalid).is_err());
    }

    #[test]
    fn rejects_unknown_oversize_and_truncated_audio() {
        let mut data = [0; 44];
        data[..4].copy_from_slice(b"RIFF");
        data[8..12].copy_from_slice(b"WAVE");
        assert!(wav(&data).is_ok());
        assert!(wav(&data[..12]).is_err());
        assert!(wav(b"").is_err());
        assert!(wav(&vec![0; AUDIO_LIMIT + 1]).is_err());
        data[8..12].copy_from_slice(b"AVI ");
        assert!(wav(&data).is_err());
    }
}
