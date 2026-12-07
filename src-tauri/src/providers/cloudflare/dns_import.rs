use std::collections::{HashMap, HashSet};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use domain::{
    base::{
        Name,
        iana::{Class, Rtype},
        name::ToLabelIter,
    },
    zonefile::inplace::{Entry, Zonefile},
};
use futures_util::{StreamExt, TryStreamExt, stream};
use reqwest::multipart::{Form, Part};

use super::{dns_batch::BATCH, *};

const MAX_FILE: usize = 256 * 1024;
const MAX_RECORDS: usize = 100;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    zone: String,
    fingerprint: Option<String>,
    records: Vec<Proposed>,
}

#[derive(Serialize)]
struct Proposed {
    name: String,
    kind: String,
    ttl: u32,
    content: String,
    blocked: Option<&'static str>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct ImportResult {
    recs_added: u32,
    total_records_parsed: u32,
}

fn rejected() -> AppError {
    AppError::new(
        "validation",
        "Use a valid BIND file up to 256 KiB with 1 to 100 records. Include and Generate directives are not supported.",
    )
}

fn unknown() -> AppError {
    AppError::new(
        "unknown_outcome",
        "Cloudflare did not confirm the DNS import. Refresh DNS records before trying again.",
    )
}

fn records_only(text: &str) -> Result<String> {
    if text.is_empty() || text.len() > MAX_FILE || text.contains('\0') {
        return Err(rejected());
    }
    let text = text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .replace("\r\n", "\n");
    if text.contains('\r') {
        return Err(rejected());
    }
    // Cloudflare 的行注释能覆盖 API 的代理设定，只传记录。保留 TXT 等值里的分号。
    let mut out = String::with_capacity(text.len());
    let (mut quoted, mut escaped, mut comment) = (false, false, false);
    for ch in text.chars() {
        if comment && ch != '\n' {
            continue;
        }
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            quoted = !quoted;
        } else if ch == ';' && !quoted {
            comment = true;
            continue;
        }
        comment = false;
        out.push(ch);
    }
    Ok(out)
}

fn collect(text: &str, zone: &str) -> Result<Vec<Proposed>> {
    let clean = records_only(text)?;
    let mut file = Zonefile::from(clean.as_str());
    let origin = Name::from_chars(zone.chars()).map_err(|_| rejected())?;
    file.set_origin(origin.clone());
    file.set_default_class(Class::IN);
    let mut records = Vec::new();
    let mut duplicates = HashSet::new();
    while let Some(entry) = file.next_entry().map_err(|_| rejected())? {
        let Entry::Record(row) = entry else {
            return Err(rejected());
        };
        let name = row
            .owner()
            .to_string()
            .trim_end_matches('.')
            .to_ascii_lowercase();
        let kind = row.rtype().to_string();
        let content = row.data().to_string();
        let duplicate = !duplicates.insert((name.clone(), kind.clone(), content.clone()));
        let mut blocked = None;
        if records.len() >= MAX_RECORDS || content.len() > 4096 || name.len() > 253 {
            return Err(rejected());
        }
        if row.class() != Class::IN || !row.owner().ends_with(&origin) {
            blocked = Some("Record is outside this DNS zone or is not class IN.");
        }
        if row.rtype() == Rtype::SOA || (row.rtype() == Rtype::NS && name == zone) {
            blocked = Some("Remove the SOA and apex nameserver records before importing.");
        }
        if duplicate {
            blocked = Some("This DNS record is duplicated in the import file.");
        }
        records.push(Proposed {
            name,
            kind,
            ttl: row.ttl().as_secs(),
            content,
            blocked,
        });
    }
    if records.is_empty() {
        return Err(rejected());
    }
    let mut groups = HashMap::<String, (usize, usize, usize)>::new();
    for row in &records {
        let group = groups.entry(row.name.clone()).or_default();
        group.0 += 1;
        group.1 += usize::from(row.kind == "CNAME");
        group.2 += usize::from(row.kind == "NS");
    }
    for row in &mut records {
        let (count, cnames, nameservers) = groups[&row.name];
        if row.blocked.is_none()
            && ((cnames > 0 && count > 1) || (nameservers > 0 && nameservers < count))
        {
            row.blocked = Some("CNAME or NS records conflict with other records at this name.");
        }
    }
    Ok(records)
}

fn import_key(zone: &str, text: &str) -> String {
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    hash.update(zone.as_bytes());
    hash.update(b"\0");
    hash.update(text.as_bytes());
    URL_SAFE_NO_PAD.encode(hash.finish())
}

impl Cloudflare<'_> {
    pub async fn preview_zone_import(&self, zone: &str, text: &str) -> Result<ImportPreview> {
        self.require_write()?;
        let zone_info = self.owned_zone(zone).await?;
        let name = zone_info.name.trim_end_matches('.').to_ascii_lowercase();
        let mut records = collect(text, &name)?;
        let candidates = records
            .iter()
            .filter(|row| row.blocked.is_none())
            .map(|row| row.name.clone())
            .collect::<HashSet<_>>();
        let occupied: HashMap<String, bool> =
            stream::iter(candidates.into_iter().map(|name| async move {
                let request = self
                    .request(Method::GET, &["zones", zone, "dns_records"])?
                    .query(&[
                        ("name.exact", name.as_str()),
                        ("page", "1"),
                        ("per_page", "5"),
                    ]);
                let page: transport::Page<DnsRecord> = transport::cloudflare_page(request).await?;
                Ok::<_, AppError>((
                    name,
                    !page.items.is_empty() || page.total_pages.is_some_and(|pages| pages > 1),
                ))
            }))
            .buffer_unordered(8)
            .try_collect()
            .await?;
        for row in &mut records {
            if row.blocked.is_none() && occupied.get(&row.name) == Some(&true) {
                row.blocked =
                    Some("This DNS name already has records. Import does not replace them.");
            }
        }
        let fingerprint = records
            .iter()
            .all(|row| row.blocked.is_none())
            .then(|| import_key(zone, text));
        Ok(ImportPreview {
            zone: name,
            records,
            fingerprint,
        })
    }

    pub async fn apply_zone_import(
        &self,
        zone: &str,
        text: &str,
        expected: &str,
    ) -> Result<ImportResult> {
        self.require_write()?;
        let _guard = BATCH.lock().await;
        if text.len() > MAX_FILE || expected.len() != 43 || import_key(zone, text) != expected {
            return Err(rejected());
        }
        let plan = self.preview_zone_import(zone, text).await?;
        if plan.fingerprint.as_deref() != Some(expected) {
            return Err(AppError::new(
                "conflict",
                "DNS records changed since the preview. Check the import again.",
            ));
        }
        let file = Part::text(records_only(text)?).file_name("records.zone");
        let request = self
            .request(Method::POST, &["zones", zone, "dns_records", "import"])?
            .multipart(Form::new().part("file", file).text("proxied", "false"));
        let result: ImportResult = transport::cloudflare(request).await.map_err(|e| {
            if e.status.is_some_and(|status| (400..500).contains(&status)) {
                e
            } else {
                unknown()
            }
        })?;
        if result.recs_added > result.total_records_parsed {
            return Err(unknown());
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dns_only_upload_strips_provider_metadata_without_altering_record_data() {
        let input = "\u{feff}; backup\r\napp 300 IN TXT \"x;y\" ; cf_tags=cf-proxied:true\r\napp 300 IN TXT escaped\\;data ; comment\r\n";
        let clean = records_only(input).unwrap();
        assert_eq!(
            clean,
            "\napp 300 IN TXT \"x;y\" \napp 300 IN TXT escaped\\;data \n"
        );
        assert_eq!(collect(input, "example.test").unwrap().len(), 2);
    }

    #[test]
    fn zone_preview_resolves_relative_owners_and_blocks_unsafe_boundaries() {
        let rows=collect("$TTL 300\n@ IN NS ns.example.test.\napp A 192.0.2.20\n  AAAA 2001:db8::1\nout.other.test. IN A 192.0.2.70\napp A 192.0.2.20\n", "example.test").unwrap();
        assert!(rows[0].blocked.is_some());
        assert_eq!(rows[1].name, "app.example.test");
        assert_eq!(rows[2].name, "app.example.test");
        assert!(rows[2].blocked.is_none());
        assert!(rows[3].blocked.is_some());
        assert!(rows[4].blocked.is_some());
        assert!(collect("$INCLUDE /tmp/anything.zone\n", "example.test").is_err());
        assert!(collect("$GENERATE 1-1000000 host$ IN A 192.0.2.1\n", "example.test").is_err());
    }
}
