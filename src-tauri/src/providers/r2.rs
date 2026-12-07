use std::{collections::HashSet, time::SystemTime};

use aws_credential_types::Credentials;
use aws_sigv4::{
    http_request::{
        PayloadChecksumKind, PercentEncodingMode, SignableBody, SignableRequest, SigningSettings,
        UriPathNormalizationMode, sign,
    },
    sign::v4,
};
use futures_util::{StreamExt, stream};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::{
    Client, Method, Response, Url,
    header::{HeaderMap, HeaderName, HeaderValue},
};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

use crate::core::{
    error::{AppError, Result},
    profile::{Credential, Profile, Provider},
    transport,
};

const URI_ESCAPE: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');
const MAX_OBJECT_KEY: usize = 1024;
pub const BLOCK_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;
const MAX_PARTS: usize = 10_000;
const UPLOAD_MARKER: &str = "x-amz-meta-cfdeck-upload";

fn signing_error() -> AppError {
    AppError::new(
        "signing",
        "CFDeck could not sign the R2 request. Check the credentials and the system clock.",
    )
}

struct SignatureInput<'a> {
    method: &'a Method,
    url: &'a Url,
    headers: &'a HeaderMap,
    body: &'a [u8],
    time: SystemTime,
}

fn signed_headers(
    credential: Credentials,
    region: &str,
    input: SignatureInput<'_>,
) -> Result<HeaderMap> {
    let mut settings = SigningSettings::default();
    // S3 每段只编码一次，且不能折叠对象键中的重复斜杠。
    settings.percent_encoding_mode = PercentEncodingMode::Single;
    settings.uri_path_normalization_mode = UriPathNormalizationMode::Disabled;
    settings.payload_checksum_kind = PayloadChecksumKind::XAmzSha256;
    let identity = credential.into();
    let signing = v4::SigningParams::builder()
        .identity(&identity)
        .region(region)
        .name("s3")
        .time(input.time)
        .settings(settings)
        .build()
        .map_err(|_| signing_error())?
        .into();
    let mut header_pairs = Vec::with_capacity(input.headers.len());
    for (key, value) in input.headers {
        header_pairs.push((key.as_str(), value.to_str().map_err(|_| signing_error())?));
    }
    let request = SignableRequest::new(
        input.method.as_str(),
        input.url.as_str(),
        header_pairs.into_iter(),
        SignableBody::Bytes(input.body),
    )
    .map_err(|_| signing_error())?;
    let (instructions, _) = sign(request, &signing)
        .map_err(|_| signing_error())?
        .into_parts();
    let mut headers = input.headers.clone();
    for (name, value) in instructions.headers() {
        let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| signing_error())?;
        let mut value = HeaderValue::from_str(value).map_err(|_| signing_error())?;
        if name == reqwest::header::AUTHORIZATION || name == "x-amz-security-token" {
            value.set_sensitive(true);
        }
        headers.insert(name, value);
    }
    Ok(headers)
}

pub(super) fn validate_bucket(bucket: &str) -> Result<()> {
    let has_bad_bucket = bucket.len() < 3
        || bucket.len() > 63
        || !bucket
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        || !bucket
            .as_bytes()
            .last()
            .is_some_and(u8::is_ascii_alphanumeric)
        || bucket
            .bytes()
            .any(|b| !(b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'));
    if has_bad_bucket {
        return Err(AppError::new("validation", "Enter a valid R2 bucket name."));
    }
    Ok(())
}

fn r2_url(origin: &Url, bucket: &str, key: Option<&str>, query: &[(&str, &str)]) -> Result<Url> {
    validate_bucket(bucket)?;
    let mut target = format!("{}{bucket}", origin.as_str());
    if let Some(key) = key {
        if key.is_empty()
            || key.len() > MAX_OBJECT_KEY
            || key.chars().any(char::is_control)
            || key.split('/').any(|segment| matches!(segment, "." | ".."))
        {
            return Err(AppError::new(
                "validation",
                "This object key cannot be sent safely.",
            ));
        }
        target.push('/');
        target.push_str(
            &key.split('/')
                .map(|part| utf8_percent_encode(part, URI_ESCAPE).to_string())
                .collect::<Vec<_>>()
                .join("/"),
        );
    }
    if !query.is_empty() {
        target.push('?');
        target.push_str(
            &query
                .iter()
                .map(|(key, value)| {
                    format!(
                        "{}={}",
                        utf8_percent_encode(key, URI_ESCAPE),
                        utf8_percent_encode(value, URI_ESCAPE)
                    )
                })
                .collect::<Vec<_>>()
                .join("&"),
        );
    }
    Url::parse(&target).map_err(|_| AppError::internal())
}

pub struct R2<'a> {
    client: Client,
    origin: Url,
    credential: &'a Credential,
}

impl<'a> R2<'a> {
    pub fn from_profile(profile: &'a Profile) -> Result<Self> {
        let credential = profile.credentials.get(&Provider::R2).ok_or_else(|| {
            AppError::new("not_configured", "Connect an R2 S3 credential in settings.")
        })?;
        credential.validate(Provider::R2)?;
        Ok(Self {
            client: transport::client(&profile.proxy)?,
            origin: transport::https_origin(&format!(
                "https://{}.r2.cloudflarestorage.com",
                credential.resource
            ))?,
            credential,
        })
    }

    async fn request(
        &self,
        method: Method,
        url: Url,
        headers: HeaderMap,
        body: Vec<u8>,
    ) -> Result<Response> {
        let key_id = self.credential.key_id.as_ref().ok_or_else(signing_error)?;
        let key = Credentials::new(key_id, &self.credential.secret, None, None, "CFDeck R2");
        let headers = signed_headers(
            key,
            "auto",
            SignatureInput {
                method: &method,
                url: &url,
                headers: &headers,
                body: &body,
                time: SystemTime::now(),
            },
        )?;
        let download = method == Method::GET && headers.contains_key(reqwest::header::IF_MATCH);
        let mut request = self.client.request(method, url).headers(headers).body(body);
        if download {
            request = request.timeout(std::time::Duration::from_secs(180));
        }
        transport::checked(request.send().await)
    }

    fn require_write(&self) -> Result<()> {
        if self.credential.allow_writes {
            Ok(())
        } else {
            Err(AppError::new(
                "permission",
                "Enable confirmed writes for this credential in settings.",
            ))
        }
    }

    pub async fn put(
        &self,
        bucket: &str,
        key: &str,
        media_type: &str,
        body: Vec<u8>,
    ) -> Result<()> {
        self.require_write()?;
        if body.len() > BLOCK_BYTES {
            return Err(AppError::new(
                "validation",
                "Use multipart upload for files over 8 MiB.",
            ));
        }
        let url = r2_url(&self.origin, bucket, Some(key), &[])?;
        let mut headers = HeaderMap::new();
        headers.insert(reqwest::header::CONTENT_TYPE, media_header(media_type));
        // 不覆盖已有对象；预检 HEAD 无法避免两个客户端同时上传。
        headers.insert(
            reqwest::header::IF_NONE_MATCH,
            HeaderValue::from_static("*"),
        );
        let _ = self.request(Method::PUT, url, headers, body).await?;
        Ok(())
    }

    pub async fn remove_selected(
        &self,
        bucket: &str,
        targets: Vec<ObjectVersion>,
    ) -> Result<Vec<Removal>> {
        self.require_write()?;
        let mut keys = HashSet::new();
        if targets.is_empty()
            || targets.len() > 25
            || !targets.iter().all(|row| {
                keys.insert(row.key.as_str())
                    && valid_etag(&row.etag)
                    && r2_url(&self.origin, bucket, Some(&row.key), &[]).is_ok()
            })
        {
            return Err(AppError::new(
                "validation",
                "Choose 1 to 25 distinct R2 objects with a known ETag.",
            ));
        }
        Ok(stream::iter(targets.into_iter().map(|row| async move {
            let outcome = self.remove_snapshot(bucket, &row).await;
            Removal {
                key: row.key,
                outcome,
            }
        }))
        .buffered(4)
        .collect()
        .await)
    }

    async fn remove_snapshot(&self, bucket: &str, row: &ObjectVersion) -> RemovalState {
        let Ok(url) = r2_url(&self.origin, bucket, Some(&row.key), &[]) else {
            return RemovalState::Unverified;
        };
        match self.object_info(bucket, &row.key).await {
            Err(e) if e.status == Some(404) => return RemovalState::Absent,
            Err(_) => return RemovalState::Unverified,
            Ok(current)
                if !current.etag.as_deref().is_some_and(|tag| {
                    valid_etag(tag) && tag.trim_matches('"') == row.etag.trim_matches('"')
                }) =>
            {
                return RemovalState::Changed;
            }
            Ok(_) => {}
        }
        // R2 的公开兼容表未确认 DELETE 的 If-Match。紧邻 DELETE 前后回读版本，
        // 但无法阻止其他客户端在两次操作之间重写对象。
        let attempt = self
            .request(Method::DELETE, url, HeaderMap::new(), Vec::new())
            .await;
        if attempt.as_ref().is_err_and(|e| {
            e.status
                .is_some_and(|v| (400..500).contains(&v) && v != 404)
        }) {
            return RemovalState::Rejected;
        }
        match self.object_info(bucket, &row.key).await {
            Err(e) if e.status == Some(404) => RemovalState::Removed,
            _ => RemovalState::Unverified,
        }
    }

    pub async fn object_info(&self, bucket: &str, key: &str) -> Result<ObjectInfo> {
        let url = r2_url(&self.origin, bucket, Some(key), &[])?;
        let response = self
            .request(Method::HEAD, url, HeaderMap::new(), Vec::new())
            .await?;
        let header = |name: HeaderName| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
        };
        Ok(ObjectInfo {
            size: header(reqwest::header::CONTENT_LENGTH).and_then(|value| value.parse().ok()),
            etag: header(reqwest::header::ETAG),
            last_modified: header(reqwest::header::LAST_MODIFIED),
            content_type: header(reqwest::header::CONTENT_TYPE),
        })
    }

    pub async fn download(
        &self,
        bucket: &str,
        key: &str,
        etag: &str,
        mut output: tokio::fs::File,
    ) -> Result<()> {
        let url = r2_url(&self.origin, bucket, Some(key), &[])?;
        let mut headers = HeaderMap::new();
        // 用强 ETag 绑定用户刚查看的对象，拒绝通配符和多值 If-Match。
        if !etag
            .strip_prefix('"')
            .and_then(|tag| tag.strip_suffix('"'))
            .is_some_and(|tag| {
                !tag.is_empty()
                    && tag.len() <= 128
                    && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return Err(AppError::new(
                "validation",
                "Refresh object details before downloading.",
            ));
        }
        headers.insert(
            reqwest::header::IF_MATCH,
            HeaderValue::from_str(etag).map_err(|_| {
                AppError::new("validation", "Refresh object details before downloading.")
            })?,
        );
        let mut response = self.request(Method::GET, url, headers, Vec::new()).await?;
        if response.status() != reqwest::StatusCode::OK {
            return Err(AppError::new(
                "response",
                "R2 did not return the complete object.",
            ));
        }
        let expected = response.content_length();
        if expected.is_some_and(|size| size > MAX_DOWNLOAD_BYTES) {
            return Err(download_limit());
        }
        let mut bytes = 0u64;
        while let Some(chunk) = response.chunk().await.map_err(transport::network_error)? {
            bytes += chunk.len() as u64;
            if bytes > MAX_DOWNLOAD_BYTES {
                return Err(download_limit());
            }
            output.write_all(&chunk).await.map_err(|_| download_io())?;
        }
        if expected.is_some_and(|size| size != bytes) {
            return Err(AppError::new(
                "response",
                "R2 did not return the complete object.",
            ));
        }
        output.flush().await.map_err(|_| download_io())
    }

    pub async fn copy_object(
        &self,
        bucket: &str,
        source: ObjectVersion,
        destination: &str,
    ) -> Result<()> {
        self.require_write()?;
        let to = r2_url(&self.origin, bucket, Some(destination), &[])?;
        if source.key == destination || !valid_etag(&source.etag) {
            return Err(AppError::new(
                "validation",
                "Choose a different destination key and refresh the source object.",
            ));
        }
        let input = self.object_info(bucket, &source.key).await?;
        if !input.etag.as_deref().is_some_and(|tag| {
            valid_etag(tag) && tag.trim_matches('"') == source.etag.trim_matches('"')
        }) {
            return Err(AppError::new(
                "conflict",
                "The source object changed. Refresh before copying.",
            ));
        }
        let size = input.size.ok_or_else(xml_error)?;
        if size > MAX_DOWNLOAD_BYTES {
            return Err(AppError::new(
                "validation",
                "CFDeck copies support objects up to 256 MiB.",
            ));
        }
        match self.object_info(bucket, destination).await {
            Err(e) if e.status == Some(404) => (),
            Err(e) => return Err(e),
            _ => {
                return Err(AppError::new(
                    "conflict",
                    "The destination object already exists. Choose another key.",
                ));
            }
        }
        // 从同一个已校验的源版本流式下载到私有临时文件，避免 Android 为大对象分配同等大小的内存。
        let staged = tokio::task::spawn_blocking(tempfile::tempfile)
            .await
            .map_err(|_| download_io())?
            .map_err(|_| download_io())?;
        let mut staged = tokio::fs::File::from_std(staged);
        let tag = format!("\"{}\"", source.etag.trim_matches('"'));
        self.download(
            bucket,
            &source.key,
            &tag,
            staged.try_clone().await.map_err(|_| download_io())?,
        )
        .await?;
        if staged.metadata().await.map_err(|_| download_io())?.len() != size {
            return Err(xml_error());
        }
        staged
            .seek(std::io::SeekFrom::Start(0))
            .await
            .map_err(|_| download_io())?;
        let media = input
            .content_type
            .as_deref()
            .unwrap_or("application/octet-stream");
        if size <= BLOCK_BYTES as u64 {
            let mut bytes = vec![0; size as usize];
            staged
                .read_exact(&mut bytes)
                .await
                .map_err(|_| download_io())?;
            let marker = uuid::Uuid::new_v4().to_string();
            let mut headers = HeaderMap::new();
            headers.insert(reqwest::header::CONTENT_TYPE, media_header(media));
            headers.insert(
                reqwest::header::IF_NONE_MATCH,
                HeaderValue::from_static("*"),
            );
            headers.insert(
                UPLOAD_MARKER,
                marker.parse().map_err(|_| AppError::internal())?,
            );
            match self.request(Method::PUT, to, headers, bytes).await {
                Ok(_) => Ok(()),
                Err(e) if e.status.is_some_and(|v| (400..500).contains(&v)) => Err(e),
                Err(_) => {
                    if self
                        .verify(bucket, destination, &marker)
                        .await
                        .unwrap_or(false)
                    {
                        Ok(())
                    } else {
                        Err(unknown_copy())
                    }
                }
            }
        } else {
            let ticket = self.begin(bucket, destination, media).await?;
            let parts = async {
                let mut remaining = size;
                let mut numbers = Vec::new();
                while remaining > 0 {
                    let size = remaining.min(BLOCK_BYTES as u64);
                    let mut data = vec![0; size as usize];
                    staged
                        .read_exact(&mut data)
                        .await
                        .map_err(|_| download_io())?;
                    let part_number = numbers.len() as u32 + 1;
                    let etag = self
                        .part(bucket, destination, &ticket.upload_id, part_number, data)
                        .await?;
                    numbers.push(Part { part_number, etag });
                    remaining -= size;
                }
                Ok::<_, AppError>(numbers)
            }
            .await;
            match parts {
                Ok(parts) => {
                    let saved = ticket.upload_id.clone();
                    let result = self.complete(bucket, destination, ticket, parts).await;
                    if result.as_ref().is_err_and(|e| e.kind != "unknown_outcome") {
                        let _ = self.abort(bucket, destination, &saved).await;
                    }
                    result.map_err(|e| {
                        if e.kind == "unknown_outcome" {
                            unknown_copy()
                        } else {
                            e
                        }
                    })
                }
                Err(e) => {
                    let _ = self.abort(bucket, destination, &ticket.upload_id).await;
                    Err(e)
                }
            }
        }
    }

    pub async fn begin(&self, bucket: &str, key: &str, media_type: &str) -> Result<UploadTicket> {
        self.require_write()?;
        let url = r2_url(&self.origin, bucket, Some(key), &[("uploads", "")])?;
        let marker = uuid::Uuid::new_v4().to_string();
        let mut headers = HeaderMap::new();
        headers.insert(reqwest::header::CONTENT_TYPE, media_header(media_type));
        headers.insert(
            UPLOAD_MARKER,
            marker.parse().map_err(|_| AppError::internal())?,
        );
        let response = self.request(Method::POST, url, headers, Vec::new()).await?;
        let bytes = transport::response_bytes(response).await?;
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Initiated {
            upload_id: String,
        }
        let status: Initiated = decode_xml(&bytes, "InitiateMultipartUploadResult")?;
        validate_upload_id(&status.upload_id)?;
        Ok(UploadTicket {
            upload_id: status.upload_id,
            marker,
        })
    }

    pub async fn part(
        &self,
        bucket: &str,
        key: &str,
        upload_id: &str,
        number: u32,
        body: Vec<u8>,
    ) -> Result<String> {
        self.require_write()?;
        validate_upload_id(upload_id)?;
        if !(1..=MAX_PARTS as u32).contains(&number) || body.is_empty() || body.len() > BLOCK_BYTES
        {
            return Err(invalid_parts());
        }
        let number = number.to_string();
        let url = r2_url(
            &self.origin,
            bucket,
            Some(key),
            &[("partNumber", &number), ("uploadId", upload_id)],
        )?;
        let response = self
            .request(Method::PUT, url, HeaderMap::new(), body)
            .await?;
        let tag = response
            .headers()
            .get(reqwest::header::ETAG)
            .and_then(|value| value.to_str().ok())
            .filter(|value| valid_etag(value))
            .ok_or_else(xml_error)?;
        Ok(tag.to_owned())
    }

    pub async fn complete(
        &self,
        bucket: &str,
        key: &str,
        ticket: UploadTicket,
        parts: Vec<Part>,
    ) -> Result<()> {
        self.require_write()?;
        validate_upload_id(&ticket.upload_id)?;
        uuid::Uuid::parse_str(&ticket.marker).map_err(|_| invalid_parts())?;
        let body = multipart_body(parts)?;
        let url = r2_url(
            &self.origin,
            bucket,
            Some(key),
            &[("uploadId", &ticket.upload_id)],
        )?;
        let mut headers = HeaderMap::new();
        headers.insert(
            reqwest::header::CONTENT_TYPE,
            HeaderValue::from_static("application/xml"),
        );
        headers.insert(
            reqwest::header::IF_NONE_MATCH,
            HeaderValue::from_static("*"),
        );
        let finalized = async {
            let response = self.request(Method::POST, url, headers, body).await?;
            let bytes = transport::response_bytes(response).await?;
            #[derive(Deserialize)]
            struct Finished {
                #[serde(rename = "ETag")]
                etag: String,
            }
            let item: Finished = decode_xml(&bytes, "CompleteMultipartUploadResult")?;
            if !valid_etag(&item.etag) {
                return Err(xml_error());
            }
            Ok(())
        }
        .await;
        match finalized {
            Ok(()) => Ok(()),
            Err(error)
                if matches!(
                    error.kind,
                    "timeout" | "network" | "upstream" | "response" | "response_size"
                ) =>
            {
                if self
                    .verify(bucket, key, &ticket.marker)
                    .await
                    .unwrap_or(false)
                {
                    Ok(())
                } else {
                    Err(AppError::new(
                        "unknown_outcome",
                        "R2 did not confirm completion. Check the upload result before starting again.",
                    ))
                }
            }
            Err(error) => Err(error),
        }
    }

    pub async fn verify(&self, bucket: &str, key: &str, marker: &str) -> Result<bool> {
        uuid::Uuid::parse_str(marker).map_err(|_| invalid_parts())?;
        let url = r2_url(&self.origin, bucket, Some(key), &[])?;
        match self
            .request(Method::HEAD, url, HeaderMap::new(), Vec::new())
            .await
        {
            Ok(response) => Ok(response
                .headers()
                .get(UPLOAD_MARKER)
                .and_then(|value| value.to_str().ok())
                == Some(marker)),
            Err(error) if error.kind == "not_found" => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub async fn abort(&self, bucket: &str, key: &str, upload_id: &str) -> Result<()> {
        self.require_write()?;
        validate_upload_id(upload_id)?;
        let url = r2_url(&self.origin, bucket, Some(key), &[("uploadId", upload_id)])?;
        self.request(Method::DELETE, url, HeaderMap::new(), Vec::new())
            .await?;
        Ok(())
    }

    pub async fn check(&self, bucket: &str) -> Result<()> {
        let url = r2_url(
            &self.origin,
            bucket,
            None,
            &[("list-type", "2"), ("max-keys", "1")],
        )?;
        let response = self
            .request(Method::GET, url, HeaderMap::new(), Vec::new())
            .await?;
        let bytes = transport::response_bytes(response).await?;
        let _: S3List = decode_xml(&bytes, "ListBucketResult")?;
        Ok(())
    }

    pub async fn list(
        &self,
        bucket: &str,
        prefix: &str,
        cursor: Option<&str>,
    ) -> Result<ObjectPage> {
        if prefix.len() > MAX_OBJECT_KEY || prefix.chars().any(char::is_control) {
            return Err(AppError::new(
                "validation",
                "This object key cannot be sent safely.",
            ));
        }
        let mut query = vec![
            ("list-type", "2"),
            ("delimiter", "/"),
            ("max-keys", "100"),
            ("prefix", prefix),
        ];
        if let Some(cursor) = cursor {
            if cursor.len() > 16384 || cursor.chars().any(char::is_control) {
                return Err(AppError::new(
                    "validation",
                    "The pagination cursor is invalid.",
                ));
            }
            query.push(("continuation-token", cursor));
        }
        let url = r2_url(&self.origin, bucket, None, &query)?;
        let response = self
            .request(Method::GET, url, HeaderMap::new(), Vec::new())
            .await?;
        let bytes = transport::response_bytes(response).await?;
        let page: S3List = decode_xml(&bytes, "ListBucketResult")?;
        Ok(ObjectPage {
            objects: page.objects,
            prefixes: page.prefixes.into_iter().map(|item| item.prefix).collect(),
            cursor: if page.is_truncated {
                Some(page.next_continuation_token.ok_or_else(xml_error)?)
            } else {
                None
            },
        })
    }
}

#[derive(Deserialize)]
pub struct ObjectVersion {
    key: String,
    etag: String,
}

#[derive(Serialize)]
pub struct Removal {
    key: String,
    outcome: RemovalState,
}

#[derive(Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
enum RemovalState {
    Removed,
    Absent,
    Changed,
    Rejected,
    Unverified,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectInfo {
    size: Option<u64>,
    etag: Option<String>,
    last_modified: Option<String>,
    content_type: Option<String>,
}

fn download_limit() -> AppError {
    AppError::new(
        "validation",
        "CFDeck downloads support objects up to 256 MiB.",
    )
}

fn unknown_copy() -> AppError {
    AppError::new(
        "unknown_outcome",
        "R2 did not confirm the copy. Refresh the destination before trying again.",
    )
}

pub fn download_io() -> AppError {
    AppError::new("file", "CFDeck could not write the downloaded file.")
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadTicket {
    upload_id: String,
    marker: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(deserialize = "camelCase", serialize = "PascalCase"))]
pub struct Part {
    part_number: u32,
    #[serde(rename(serialize = "ETag"))]
    etag: String,
}

fn invalid_parts() -> AppError {
    AppError::new("validation", "The multipart upload data is invalid.")
}

fn validate_upload_id(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > 8192 || id.chars().any(char::is_control) {
        return Err(invalid_parts());
    }
    Ok(())
}

fn valid_etag(tag: &str) -> bool {
    let tag = tag
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(tag);
    !tag.is_empty()
        && tag.len() <= 128
        && tag
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn multipart_body(parts: Vec<Part>) -> Result<Vec<u8>> {
    if parts.is_empty()
        || parts.len() > MAX_PARTS
        || parts
            .iter()
            .enumerate()
            .any(|(i, part)| part.part_number != i as u32 + 1 || !valid_etag(&part.etag))
    {
        return Err(invalid_parts());
    }
    #[derive(Serialize)]
    #[serde(rename = "CompleteMultipartUpload")]
    struct Complete {
        #[serde(rename = "Part")]
        parts: Vec<Part>,
    }
    quick_xml::se::to_string(&Complete { parts })
        .map(String::into_bytes)
        .map_err(|_| xml_error())
}

fn media_header(media_type: &str) -> HeaderValue {
    let safe = match media_type {
        "image/png" => "image/png",
        "image/jpeg" => "image/jpeg",
        "image/gif" => "image/gif",
        "image/webp" => "image/webp",
        "image/avif" => "image/avif",
        _ => "application/octet-stream",
    };
    HeaderValue::from_static(safe)
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct S3List {
    is_truncated: bool,
    next_continuation_token: Option<String>,
    #[serde(rename = "Contents", default)]
    objects: Vec<Object>,
    #[serde(rename = "CommonPrefixes", default)]
    prefixes: Vec<Prefix>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Prefix {
    prefix: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all(deserialize = "PascalCase", serialize = "camelCase"))]
pub struct Object {
    key: String,
    size: u64,
    last_modified: Option<String>,
    #[serde(rename(deserialize = "ETag"))]
    etag: Option<String>,
}

#[derive(Serialize)]
pub struct ObjectPage {
    objects: Vec<Object>,
    prefixes: Vec<String>,
    cursor: Option<String>,
}

fn xml_error() -> AppError {
    AppError::new("response", "R2 returned an unexpected result.")
}

fn decode_xml<T: serde::de::DeserializeOwned>(bytes: &[u8], name: &str) -> Result<T> {
    use quick_xml::{Reader, events::Event};
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().trim_text(true);
    loop {
        match reader.read_event().map_err(|_| xml_error())? {
            Event::Start(element) | Event::Empty(element) => {
                // 包含 <Error> 的 HTTP 200 也须显式失败，且不向界面回传响应正文。
                if element.local_name().as_ref() != name {
                    return Err(xml_error());
                }
                break;
            }
            Event::Decl(_) | Event::Comment(_) => {}
            Event::Text(text) if text.is_empty() => {}
            _ => return Err(xml_error()),
        }
    }
    quick_xml::de::from_reader(bytes).map_err(|_| xml_error())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_copy_requires_the_selected_source_and_never_overwrites_destination() {
        use tokio::{
            io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
            net::TcpListener,
        };

        tauri::async_runtime::block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin = format!("http://{}/", listener.local_addr().unwrap())
                .parse()
                .unwrap();
            let server = async {
                for (method, path, status, body) in [
                    ("HEAD", "before", 200, ""),
                    ("HEAD", "after", 404, ""),
                    ("GET", "before", 200, "text"),
                    ("PUT", "after", 200, ""),
                ] {
                    let (socket, _) = listener.accept().await.unwrap();
                    let mut stream = BufReader::new(socket);
                    let mut line = String::new();
                    stream.read_line(&mut line).await.unwrap();
                    assert_eq!(line.trim_end(), format!("{method} /images/{path} HTTP/1.1"));
                    let mut headers = String::new();
                    loop {
                        line.clear();
                        if stream.read_line(&mut line).await.unwrap() == 0 || line == "\r\n" {
                            break;
                        }
                        headers.push_str(&line.to_ascii_lowercase());
                    }
                    if method == "GET" {
                        assert!(headers.contains("if-match: \"source-tag\"\r\n"));
                    }
                    if method == "PUT" {
                        assert!(headers.contains("if-none-match: *\r\n"));
                        assert!(headers.contains("content-type: image/png\r\n"));
                        assert!(headers.contains(UPLOAD_MARKER));
                        let mut bytes = [0; 4];
                        stream.read_exact(&mut bytes).await.unwrap();
                        assert_eq!(&bytes, b"text");
                    }
                    let size = if path == "before" { 4 } else { 0 };
                    stream.get_mut().write_all(format!(
                        "HTTP/1.1 {status} fixture\r\nContent-Type: image/png\r\nContent-Length: {size}\r\nETag: \"source-tag\"\r\nConnection: close\r\n\r\n{body}"
                    ).as_bytes()).await.unwrap();
                }
            };
            let check = async {
                let credential = Credential {
                    secret: "fixture".into(),
                    resource: "fixture".into(),
                    origin: None,
                    key_id: Some("fixture".into()),
                    bucket: None,
                    allow_writes: true,
                };
                let client = R2 {
                    client: Client::builder().no_proxy().build().unwrap(),
                    origin,
                    credential: &credential,
                };
                client
                    .copy_object(
                        "images",
                        ObjectVersion {
                            key: "before".into(),
                            etag: "\"source-tag\"".into(),
                        },
                        "after",
                    )
                    .await
                    .unwrap();
            };
            tokio::time::timeout(
                std::time::Duration::from_secs(8),
                futures_util::future::join(server, check),
            )
            .await
            .unwrap();
        });
    }

    #[test]
    fn object_deletion_never_writes_on_a_stale_tag_or_retries_after_an_uncertain_response() {
        use tokio::{
            io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
            net::TcpListener,
        };

        tauri::async_runtime::block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin = format!("http://{}/", listener.local_addr().unwrap())
                .parse()
                .unwrap();
            let server = async {
                for (method, path, status, tag) in [
                    ("HEAD", "changed", 200, "new"),
                    ("HEAD", "deleting", 200, "old"),
                    ("DELETE", "deleting", 503, "old"),
                    ("HEAD", "deleting", 404, "old"),
                ] {
                    let (stream, _) = listener.accept().await.unwrap();
                    let mut reader = BufReader::new(stream);
                    let mut line = String::new();
                    reader.read_line(&mut line).await.unwrap();
                    assert_eq!(line.trim_end(), format!("{method} /images/{path} HTTP/1.1"));
                    loop {
                        line.clear();
                        if reader.read_line(&mut line).await.unwrap() == 0 || line == "\r\n" {
                            break;
                        }
                    }
                    reader.get_mut().write_all(format!("HTTP/1.1 {status} fixture\r\nETag: \"{tag}\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
                }
            };
            let check = async {
                let credential = Credential {
                    secret: "fixture".into(),
                    resource: "fixture".into(),
                    origin: None,
                    key_id: Some("fixture".into()),
                    bucket: None,
                    allow_writes: true,
                };
                let client = R2 {
                    client: Client::builder().no_proxy().build().unwrap(),
                    origin,
                    credential: &credential,
                };
                for (key, outcome) in [
                    ("changed", RemovalState::Changed),
                    ("deleting", RemovalState::Removed),
                ] {
                    let result = client
                        .remove_selected(
                            "images",
                            vec![ObjectVersion {
                                key: key.into(),
                                etag: "\"old\"".into(),
                            }],
                        )
                        .await
                        .unwrap();
                    assert_eq!(result[0].outcome, outcome);
                }
            };
            tokio::time::timeout(
                std::time::Duration::from_secs(8),
                futures_util::future::join(server, check),
            )
            .await
            .unwrap();
        });
    }
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn s3_signing_matches_published_aws_vector() {
        // AWS 官方 S3 GET test.txt 示例，以下是公开测试凭证。
        let url = Url::parse("https://examplebucket.s3.amazonaws.com/test.txt").unwrap();
        let mut input = HeaderMap::new();
        input.insert(
            reqwest::header::RANGE,
            HeaderValue::from_static("bytes=0-9"),
        );
        let credential = Credentials::new(
            "AKIAIOSFODNN7EXAMPLE",
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            None,
            None,
            "AWS example",
        );
        let signed = signed_headers(
            credential,
            "us-east-1",
            SignatureInput {
                method: &Method::GET,
                url: &url,
                headers: &input,
                body: &[],
                time: UNIX_EPOCH + Duration::from_secs(1_369_353_600),
            },
        )
        .unwrap();
        let auth = &signed[reqwest::header::AUTHORIZATION];
        assert!(auth.is_sensitive());
        assert!(
            auth.to_str()
                .unwrap()
                .ends_with("f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41")
        );
    }

    #[test]
    fn multipart_uses_the_exact_part_order_and_xml_contract() {
        let parts = vec![
            Part {
                part_number: 1,
                etag: "\"f123\"".into(),
            },
            Part {
                part_number: 2,
                etag: "abc9".into(),
            },
        ];
        let document = String::from_utf8(multipart_body(parts).unwrap()).unwrap();
        assert!(
            document.starts_with("<CompleteMultipartUpload><Part><PartNumber>1</PartNumber><ETag>")
        );
        assert!(document.contains("<PartNumber>2</PartNumber><ETag>abc9</ETag>"));
        assert!(
            multipart_body(vec![Part {
                part_number: 2,
                etag: "abc9".into()
            }])
            .is_err()
        );
        assert!(
            multipart_body(vec![Part {
                part_number: 1,
                etag: "<bad>".into()
            }])
            .is_err()
        );
    }

    #[test]
    fn preserves_object_slashes_and_escapes_unicode_once() {
        let origin = Url::parse("https://account.r2.cloudflarestorage.com/").unwrap();
        let resolved = r2_url(
            &origin,
            "test-bucket",
            Some("图//a b.'%"),
            &[("continuation-token", "a+=/")],
        )
        .unwrap();
        assert_eq!(resolved.path(), "/test-bucket/%E5%9B%BE//a%20b.%27%25");
        assert_eq!(resolved.query(), Some("continuation-token=a%2B%3D%2F"));
        assert!(r2_url(&origin, "test-bucket", Some("images/../asset"), &[]).is_err());
    }

    #[test]
    fn parses_prefixes_objects_and_escaped_content_and_rejects_error_xml() {
        let payload = br#"<ListBucketResult><IsTruncated>true</IsTruncated><NextContinuationToken>a&amp;b</NextContinuationToken><Contents><Key>a.png</Key><Size>42</Size></Contents><CommonPrefixes><Prefix>images/</Prefix></CommonPrefixes></ListBucketResult>"#;
        let page: S3List = decode_xml(payload, "ListBucketResult").unwrap();
        assert_eq!(page.prefixes[0].prefix, "images/");
        assert_eq!(page.objects[0].size, 42);
        assert_eq!(page.next_continuation_token.as_deref(), Some("a&b"));
        assert!(decode_xml::<S3List>(b"<Error/>", "ListBucketResult").is_err());
    }
}
