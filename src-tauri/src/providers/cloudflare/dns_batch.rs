use std::collections::HashSet;

use serde_json::{Value, json};

use super::*;

const MAX_BATCH: usize = 25;
pub(super) static BATCH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Deserialize)]
pub struct BatchTarget {
    id: String,
    revision: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BatchChange {
    Remove,
    EnableProxy,
    DisableProxy,
}

#[derive(Serialize)]
pub struct BatchItemResult {
    id: String,
    confirmed: bool,
}

impl Cloudflare<'_> {
    pub async fn export_zone(&self, zone: &str) -> Result<(String, Vec<u8>)> {
        let name = self.owned_zone(zone).await?.name;
        let request = self.request(Method::GET, &["zones", zone, "dns_records", "export"])?;
        let response = transport::checked(request.send().await)?;
        if response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .is_none_or(|value| !value.trim().eq_ignore_ascii_case("text/plain"))
        {
            return Err(AppError::new(
                "response",
                "Cloudflare returned an invalid DNS zone file.",
            ));
        }
        let data = transport::response_bytes(response).await?;
        if data.is_empty() || std::str::from_utf8(&data).is_err() {
            return Err(AppError::new(
                "response",
                "Cloudflare returned an invalid DNS zone file.",
            ));
        }
        Ok((name, data))
    }

    pub async fn batch_dns(
        &self,
        zone: &str,
        targets: Vec<BatchTarget>,
        change: BatchChange,
    ) -> Result<Vec<BatchItemResult>> {
        self.require_write()?;
        if !(1..=MAX_BATCH).contains(&targets.len())
            || targets
                .iter()
                .map(|row| &row.id)
                .collect::<HashSet<_>>()
                .len()
                != targets.len()
        {
            return Err(AppError::new(
                "validation",
                "Choose between 1 and 25 distinct DNS records.",
            ));
        }
        let _guard = BATCH.lock().await;
        self.owned_zone(zone).await?;
        // 先验证每条记录的修改时间和代理能力，再提交整批请求。
        let mut records = Vec::with_capacity(targets.len());
        for result in futures_util::future::join_all(
            targets
                .iter()
                .map(|row| self.current_record(zone, &row.id, &row.revision)),
        )
        .await
        {
            records.push(result?);
        }
        let enabled = match change {
            BatchChange::Remove => None,
            BatchChange::EnableProxy => Some(true),
            BatchChange::DisableProxy => Some(false),
        };
        let payload = if let Some(proxied) = enabled {
            if records.iter().any(|row| row.proxiable != Some(true)) {
                return Err(AppError::new(
                    "validation",
                    "One or more selected DNS records cannot be proxied.",
                ));
            }
            let changes: Vec<_> = records
                .iter()
                .map(|row| {
                    if proxied {
                        json!({"id":row.id,"proxied":true,"ttl":1})
                    } else {
                        json!({"id":row.id,"proxied":false})
                    }
                })
                .collect();
            json!({"patches":changes})
        } else {
            json!({"deletes":records.iter().map(|row|json!({"id":row.id})).collect::<Vec<_>>()})
        };
        let request = self
            .request(Method::POST, &["zones", zone, "dns_records", "batch"])?
            .json(&payload);
        let result = transport::cloudflare::<Value>(request).await;
        if let Err(error) = result
            && error
                .status
                .is_some_and(|code| (400..500).contains(&code) && code != 404)
        {
            return Err(error);
        }
        if self.owned_zone(zone).await.is_err() {
            return Ok(records
                .into_iter()
                .map(|row| BatchItemResult {
                    id: row.id,
                    confirmed: false,
                })
                .collect());
        }
        // 批量写入的 DNS 传播并非原子操作。不确定时逐项回读，不重新发送批量请求。
        let checked = futures_util::future::join_all(records.into_iter().map(|row| async move {
            let fetch = async {
                transport::cloudflare::<DnsRecord>(
                    self.request(Method::GET, &["zones", zone, "dns_records", &row.id])?,
                )
                .await
            }
            .await;
            let confirmed = if let Some(expected) = enabled {
                fetch.is_ok_and(|actual| actual.id == row.id && actual.proxied == Some(expected))
            } else {
                fetch.is_err_and(|error| error.status == Some(404))
            };
            BatchItemResult {
                id: row.id,
                confirmed,
            }
        }))
        .await;
        Ok(checked)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        thread,
        time::{Duration, Instant},
    };

    use super::*;

    #[test]
    fn uncertain_batch_is_checked_per_record_without_repeating_the_write() {
        const ZONE: &str = "11111111111111111111111111111111";
        const FIRST: &str = "22222222222222222222222222222222";
        const SECOND: &str = "33333333333333333333333333333333";
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let origin = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let server = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(8);
            let mut writes = 0;
            for _ in 0..7 {
                let socket = loop {
                    match listener.accept() {
                        Ok((socket, _)) => break socket,
                        Err(err)
                            if err.kind() == std::io::ErrorKind::WouldBlock
                                && Instant::now() < deadline =>
                        {
                            thread::sleep(Duration::from_millis(5))
                        }
                        Err(err) => panic!("DNS fixture accept: {err}"),
                    }
                };
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(4)))
                    .unwrap();
                let mut reader = BufReader::new(socket);
                let mut request = String::new();
                reader.read_line(&mut request).unwrap();
                let mut length = 0usize;
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).unwrap() == 0 || header == "\r\n" {
                        break;
                    }
                    if let Some((name, value)) = header.split_once(':')
                        && name.eq_ignore_ascii_case("content-length")
                    {
                        length = value.trim().parse().unwrap();
                    }
                }
                let (status, body) = if request
                    .starts_with(&format!("GET /client/v4/zones/{ZONE} "))
                {
                    (
                        200,
                        json!({"name":"example.test","account":{"id":"test-account"}}),
                    )
                } else if request
                    .starts_with(&format!("POST /client/v4/zones/{ZONE}/dns_records/batch "))
                {
                    writes += 1;
                    let mut body = vec![0u8; length];
                    reader.read_exact(&mut body).unwrap();
                    assert_eq!(
                        serde_json::from_slice::<Value>(&body).unwrap(),
                        json!({"deletes":[{"id":FIRST},{"id":SECOND}]})
                    );
                    (500, Value::Null)
                } else {
                    let id = if request.contains(FIRST) {
                        FIRST
                    } else if request.contains(SECOND) {
                        SECOND
                    } else {
                        panic!("unexpected DNS fixture path")
                    };
                    if id == FIRST && writes > 0 {
                        (404, Value::Null)
                    } else {
                        (
                            200,
                            json!({"id":id,"modified_on":"seen","name":"example.test","type":"A","ttl":1,"proxied":true,"proxiable":true}),
                        )
                    }
                };
                let body = json!({"success":status==200,"result":body}).to_string();
                write!(reader.get_mut(),"HTTP/1.1 {status} fixture\r\nConnection: close\r\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n{body}",body.len()).unwrap();
            }
            assert_eq!(writes, 1);
        });
        let credential = Credential {
            secret: "test-token".into(),
            resource: "test-account".into(),
            origin: None,
            key_id: None,
            bucket: None,
            allow_writes: true,
        };
        let result =
            tauri::async_runtime::block_on(Cloudflare::fixture(origin, &credential).batch_dns(
                ZONE,
                vec![
                    BatchTarget {
                        id: FIRST.into(),
                        revision: "seen".into(),
                    },
                    BatchTarget {
                        id: SECOND.into(),
                        revision: "seen".into(),
                    },
                ],
                BatchChange::Remove,
            ))
            .unwrap();
        server.join().unwrap();
        assert_eq!(
            result
                .iter()
                .map(|result| (result.id.as_str(), result.confirmed))
                .collect::<Vec<_>>(),
            vec![(FIRST, true), (SECOND, false)]
        );
    }
}
