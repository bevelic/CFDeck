use futures_util::future::join;
use reqwest::{Method, RequestBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cloudflare::Cloudflare;
use crate::core::{
    error::{AppError, Result},
    transport::{self, Page},
};

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Worker {
    id: String,
    modified_on: Option<String>,
    last_deployed_from: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct WorkerVersion {
    version_id: String,
    percentage: Option<f64>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct WorkerDeployment {
    id: String,
    created_on: Option<String>,
    source: Option<String>,
    #[serde(default)]
    versions: Vec<WorkerVersion>,
}

#[derive(Serialize, Deserialize)]
pub struct WorkerBinding {
    name: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct WorkerVersionDetail {
    id: uuid::Uuid,
    resources: WorkerVersionResources,
}

#[derive(Deserialize)]
struct WorkerVersionResources {
    #[serde(default)]
    bindings: Vec<WorkerBinding>,
}

#[derive(Serialize, Deserialize)]
pub struct WorkerDomain {
    hostname: String,
    environment: Option<String>,
    enabled: Option<bool>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct WorkerRelease {
    id: String,
    number: Option<u64>,
    metadata: Option<ReleaseMetadata>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct ReleaseMetadata {
    created_on: Option<String>,
    source: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct WorkerRoute {
    id: String,
    pattern: String,
    script: Option<String>,
}

#[derive(Serialize)]
pub struct WorkerDetail {
    deployments: Result<Vec<WorkerDeployment>>,
    domains: Result<Vec<WorkerDomain>>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct Project {
    name: String,
    subdomain: Option<String>,
    production_branch: Option<String>,
    latest_deployment: Option<PagesDeployment>,
    canonical_deployment: Option<PagesDeployment>,
}

#[derive(Serialize, Deserialize)]
pub struct Stage {
    name: String,
    status: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct PagesDeployment {
    id: String,
    environment: Option<String>,
    created_on: Option<String>,
    latest_stage: Option<Stage>,
    is_skipped: Option<bool>,
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
pub struct PagesDomain {
    name: String,
    status: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "camelCase")]
pub enum PagesDomainChange {
    Attach { name: String },
    RetryValidation { expected: PagesDomain },
    Detach { expected: PagesDomain },
}

#[derive(Deserialize)]
struct CanonicalPagesDeployment {
    name: String,
    canonical_deployment: Option<PagesDeployment>,
}
static PAGES_WRITE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static WORKER_WRITE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Serialize)]
pub struct PagesDetail {
    deployments: Result<Page<PagesDeployment>>,
    domains: Result<Page<PagesDomain>>,
}

fn validate_name(name: &str) -> Result<()> {
    if !(1..=128).contains(&name.len())
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    {
        return Err(AppError::new(
            "validation",
            "Invalid Worker or Pages project name.",
        ));
    }
    Ok(())
}

fn paginate(request: RequestBuilder, page: u32, per_page: u32) -> Result<RequestBuilder> {
    if !(1..=50_000).contains(&page) {
        return Err(AppError::new("validation", "Invalid page number."));
    }
    Ok(request.query(&[("page", page), ("per_page", per_page)]))
}

impl Cloudflare<'_> {
    async fn worker_version_detail(
        &self,
        script: &str,
        version: uuid::Uuid,
    ) -> Result<WorkerVersionDetail> {
        validate_name(script)?;
        let response: WorkerVersionDetail = transport::cloudflare(self.request(
            Method::GET,
            &[
                "accounts",
                self.account_id(),
                "workers",
                "scripts",
                script,
                "versions",
                &version.to_string(),
            ],
        )?)
        .await?;
        if response.id != version {
            return Err(AppError::new(
                "response",
                "Cloudflare returned a different Worker version.",
            ));
        }
        Ok(response)
    }

    pub async fn worker_bindings(
        &self,
        script: &str,
        version: uuid::Uuid,
    ) -> Result<Vec<WorkerBinding>> {
        Ok(self
            .worker_version_detail(script, version)
            .await?
            .resources
            .bindings)
    }

    pub async fn worker_rollback(
        &self,
        script: &str,
        version: uuid::Uuid,
        expected_current: uuid::Uuid,
    ) -> Result<WorkerDeployment> {
        self.require_write()?;
        validate_name(script)?;
        let _guard = WORKER_WRITE
            .try_lock()
            .map_err(|_| AppError::new("busy", "Another Worker rollback is in progress."))?;
        let version_id = version.to_string();
        let expected = expected_current.to_string();
        self.worker_version_detail(script, version).await?;
        let deployments = self.worker_deployments(script).await?;
        if !worker_rollback_allowed(&deployments, &expected, &version_id) {
            return Err(AppError::new(
                "conflict",
                "Worker traffic changed or the version is no longer in recent deployment history. Refresh before retrying.",
            ));
        }
        // 绝不绕过供应商的资源或 Durable Object 迁移校验；超时后只读取，不重发。
        let applied = transport::cloudflare::<WorkerDeployment>(
            self.request(
                Method::POST,
                &[
                    "accounts",
                    self.account_id(),
                    "workers",
                    "scripts",
                    script,
                    "deployments",
                ],
            )?
            .json(&json!({
                "strategy": "percentage",
                "versions": [{"version_id":version_id,"percentage":100}],
            })),
        )
        .await;
        let written_id = match applied {
            Err(error)
                if error
                    .status
                    .is_some_and(|status| (400..500).contains(&status) && status != 408) =>
            {
                return Err(error);
            }
            Ok(deployment) => Some(deployment.id),
            Err(_) => None,
        };
        let current = self
            .worker_deployments(script)
            .await
            .ok()
            .and_then(|items| items.into_iter().next());
        current.filter(|item| item.id != expected
            && written_id.as_ref().is_none_or(|id| item.id == *id)
            && worker_full_traffic(item, &version_id))
            .ok_or_else(|| AppError::new("unknown_outcome", "Cloudflare did not confirm the Worker rollback. Refresh traffic before trying again."))
    }

    pub async fn worker_versions(&self, script: &str, page: u32) -> Result<Vec<WorkerRelease>> {
        validate_name(script)?;
        #[derive(Deserialize)]
        struct Versions {
            items: Vec<WorkerRelease>,
        }
        let result: Versions = transport::cloudflare(paginate(
            self.request(
                Method::GET,
                &[
                    "accounts",
                    self.account_id(),
                    "workers",
                    "scripts",
                    script,
                    "versions",
                ],
            )?,
            page,
            15,
        )?)
        .await?;
        Ok(result.items)
    }

    pub async fn worker_zone_routes(&self, zone: &str, script: &str) -> Result<Vec<WorkerRoute>> {
        validate_name(script)?;
        self.owned_zone(zone).await?;
        let routes: Vec<WorkerRoute> = transport::cloudflare(
            self.request(Method::GET, &["zones", zone, "workers", "routes"])?,
        )
        .await?;
        Ok(routes
            .into_iter()
            .filter(|route| route.script.as_deref() == Some(script))
            .collect())
    }

    pub async fn workers(&self) -> Result<Vec<Worker>> {
        transport::cloudflare(self.request(
            Method::GET,
            &["accounts", self.account_id(), "workers", "scripts"],
        )?)
        .await
    }

    async fn worker_deployments(&self, script: &str) -> Result<Vec<WorkerDeployment>> {
        #[derive(Deserialize)]
        struct Deployments {
            deployments: Vec<WorkerDeployment>,
        }
        let response: Deployments = transport::cloudflare(
            self.request(
                Method::GET,
                &[
                    "accounts",
                    self.account_id(),
                    "workers",
                    "scripts",
                    script,
                    "deployments",
                ],
            )?
            .query(&[("page", 1), ("per_page", 10)]),
        )
        .await?;
        Ok(response.deployments)
    }

    pub async fn worker_detail(&self, script: &str) -> Result<WorkerDetail> {
        validate_name(script)?;
        let domains = self
            .request(
                Method::GET,
                &["accounts", self.account_id(), "workers", "domains"],
            )?
            .query(&[("service", script)]);
        let (deployments, domains) = join(
            self.worker_deployments(script),
            transport::cloudflare(domains),
        )
        .await;
        Ok(WorkerDetail {
            deployments,
            domains,
        })
    }

    pub async fn pages_projects(&self, page: u32) -> Result<Page<Project>> {
        let request = self.request(
            Method::GET,
            &["accounts", self.account_id(), "pages", "projects"],
        )?;
        transport::cloudflare_page(paginate(request, page, 10)?).await
    }

    pub async fn pages_detail(
        &self,
        project: &str,
        deployment_page: u32,
        domain_page: u32,
    ) -> Result<PagesDetail> {
        validate_name(project)?;
        let deployments = self.request(
            Method::GET,
            &[
                "accounts",
                self.account_id(),
                "pages",
                "projects",
                project,
                "deployments",
            ],
        )?;
        let domains = self.request(
            Method::GET,
            &[
                "accounts",
                self.account_id(),
                "pages",
                "projects",
                project,
                "domains",
            ],
        )?;
        let (deployments, domains) = join(
            transport::cloudflare_page(paginate(deployments, deployment_page, 10)?),
            transport::cloudflare_page(paginate(domains, domain_page, 25)?),
        )
        .await;
        Ok(PagesDetail {
            deployments,
            domains,
        })
    }

    pub async fn pages_domain_change(
        &self,
        project: &str,
        change: PagesDomainChange,
    ) -> Result<()> {
        self.require_write()?;
        validate_name(project)?;
        let _guard = PAGES_WRITE
            .try_lock()
            .map_err(|_| AppError::new("busy", "Another Pages change is in progress."))?;
        let base = [
            "accounts",
            self.account_id(),
            "pages",
            "projects",
            project,
            "domains",
        ];
        let unknown = || {
            AppError::new(
                "unknown_outcome",
                "Cloudflare did not confirm the Pages domain change. Refresh before trying again.",
            )
        };
        match change {
            PagesDomainChange::Attach { name } => {
                let name = name.trim().trim_end_matches('.').to_ascii_lowercase();
                if !super::resend::valid_domain(&name) || name.parse::<std::net::IpAddr>().is_ok() {
                    return Err(AppError::new(
                        "validation",
                        "Enter a valid hostname without a scheme, port or path.",
                    ));
                }
                let target = [&base[..], &[name.as_str()]].concat();
                match transport::cloudflare::<PagesDomain>(self.request(Method::GET, &target)?)
                    .await
                {
                    Err(error) if error.status == Some(404) => {}
                    Err(error) => return Err(error),
                    Ok(_) => return Err(AppError::http(409, None)),
                }
                let created: PagesDomain = transport::cloudflare(
                    self.request(Method::POST, &base)?
                        .json(&json!({"name": name})),
                )
                .await?;
                let observed: PagesDomain =
                    transport::cloudflare(self.request(Method::GET, &target)?)
                        .await
                        .map_err(|_| unknown())?;
                if created.name == name && observed.name == name {
                    Ok(())
                } else {
                    Err(unknown())
                }
            }
            change => {
                let (expected, detach) = match change {
                    PagesDomainChange::RetryValidation { expected } => (expected, false),
                    PagesDomainChange::Detach { expected } => (expected, true),
                    PagesDomainChange::Attach { .. } => unreachable!(),
                };
                if !super::resend::valid_domain(&expected.name)
                    || expected.name.parse::<std::net::IpAddr>().is_ok()
                {
                    return Err(AppError::new(
                        "validation",
                        "Enter a valid hostname without a scheme, port or path.",
                    ));
                }
                let target = [&base[..], &[expected.name.as_str()]].concat();
                let current: PagesDomain =
                    transport::cloudflare(self.request(Method::GET, &target)?).await?;
                if current != expected || (!detach && current.status.as_deref() == Some("active")) {
                    return Err(AppError::http(409, None));
                }
                let method = if detach {
                    Method::DELETE
                } else {
                    Method::PATCH
                };
                let _: Value = transport::cloudflare(self.request(method, &target)?).await?;
                let observed =
                    transport::cloudflare::<PagesDomain>(self.request(Method::GET, &target)?).await;
                if detach
                    && observed
                        .as_ref()
                        .is_err_and(|error| error.status == Some(404))
                    || !detach && observed.is_ok_and(|item| item.name == expected.name)
                {
                    Ok(())
                } else {
                    Err(unknown())
                }
            }
        }
    }

    pub async fn pages_rollback(
        &self,
        project: &str,
        deployment: &str,
        expected_current: &str,
    ) -> Result<PagesDeployment> {
        self.require_write()?;
        validate_name(project)?;
        for id in [deployment, expected_current] {
            uuid::Uuid::parse_str(id)
                .map_err(|_| AppError::new("validation", "Invalid Pages deployment identifier."))?;
        }
        let _guard = PAGES_WRITE
            .try_lock()
            .map_err(|_| AppError::new("busy", "Another Pages change is in progress."))?;
        let project_path = ["accounts", self.account_id(), "pages", "projects", project];
        let target_path = [&project_path[..], &["deployments", deployment]].concat();
        let (project_info, target) = join(
            transport::cloudflare::<CanonicalPagesDeployment>(
                self.request(Method::GET, &project_path)?,
            ),
            transport::cloudflare::<PagesDeployment>(self.request(Method::GET, &target_path)?),
        )
        .await;
        let project_info = project_info?;
        let target = target?;
        if !rollback_candidate(&target)
            || target.id != deployment
            || project_info.name != project
            || expected_current == deployment
            || project_info
                .canonical_deployment
                .as_ref()
                .map(|item| item.id.as_str())
                != Some(expected_current)
        {
            return Err(AppError::new(
                "conflict",
                "The current production version changed or the selected deployment cannot be rolled back to.",
            ));
        }
        let result = transport::cloudflare::<PagesDeployment>(
            self.request(Method::POST, &[&target_path[..], &["rollback"]].concat())?,
        )
        .await;
        if let Err(error) = result
            && error
                .status
                .is_some_and(|status| (400..500).contains(&status))
        {
            return Err(error);
        }
        let current = transport::cloudflare::<CanonicalPagesDeployment>(
            self.request(Method::GET, &project_path)?,
        )
        .await;
        if current.is_ok_and(|item| {
            item.name == project
                && item
                    .canonical_deployment
                    .is_some_and(|item| item.id == deployment)
        }) {
            Ok(target)
        } else {
            Err(AppError::new(
                "unknown_outcome",
                "Cloudflare did not confirm the rollback. Refresh the production deployment before trying again.",
            ))
        }
    }

    pub async fn pages_retry(&self, project: &str, deployment: &str) -> Result<PagesDeployment> {
        self.require_write()?;
        validate_name(project)?;
        uuid::Uuid::parse_str(deployment)
            .map_err(|_| AppError::new("validation", "Invalid Pages deployment identifier."))?;
        let base = [
            "accounts",
            self.account_id(),
            "pages",
            "projects",
            project,
            "deployments",
            deployment,
        ];
        let before: PagesDeployment =
            transport::cloudflare(self.request(Method::GET, &base)?).await?;
        if before.id != deployment || !retryable(&before) {
            return Err(AppError::new(
                "conflict",
                "Only a confirmed failed Pages deployment can be retried.",
            ));
        }
        // Pages 接受重试并返回部署对象；构建完成由后续读取确认。
        transport::cloudflare(self.request(Method::POST, &[&base[..], &["retry"]].concat())?).await
    }
}

fn worker_full_traffic(deployment: &WorkerDeployment, target: &str) -> bool {
    matches!(&deployment.versions[..], [version] if version.version_id == target && version.percentage == Some(100.0))
}

fn worker_rollback_allowed(deployments: &[WorkerDeployment], expected: &str, target: &str) -> bool {
    deployments.split_first().is_some_and(|(current, history)| {
        current.id == expected
            && !worker_full_traffic(current, target)
            && history.iter().any(|item| {
                item.versions.iter().any(|version| {
                    version.version_id == target
                        && version
                            .percentage
                            .is_some_and(|percentage| percentage > 0.0)
                })
            })
    })
}

fn rollback_candidate(deployment: &PagesDeployment) -> bool {
    deployment.is_skipped != Some(true)
        && deployment.environment.as_deref() == Some("production")
        && deployment
            .latest_stage
            .as_ref()
            .is_some_and(|stage| stage.name == "deploy" && stage.status == "success")
}

fn retryable(deployment: &PagesDeployment) -> bool {
    deployment.is_skipped != Some(true)
        && deployment
            .latest_stage
            .as_ref()
            .is_some_and(|stage| stage.status == "failure")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_rollback_leaves_changed_traffic_alone_and_checks_after_one_post() {
        use crate::core::profile::Credential;
        use std::time::Duration;
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
        use tokio::net::TcpListener;

        const VERSION: &str = "a0000000-0000-4000-8000-000000000001";
        const OTHER: &str = "a0000000-0000-4000-8000-000000000002";
        const CURRENT: &str = "b0000000-0000-4000-8000-000000000001";
        const HISTORY: &str = "b0000000-0000-4000-8000-000000000002";
        const AFTER: &str = "b0000000-0000-4000-8000-000000000003";
        const ROOT: &str = "/client/v4/accounts/fixture/workers/scripts/example";
        tauri::async_runtime::block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin = format!("http://{}/", listener.local_addr().unwrap())
                .parse()
                .unwrap();
            let credential = Credential {
                secret: "fixture-token".into(),
                resource: "fixture".into(),
                origin: None,
                key_id: None,
                bucket: None,
                allow_writes: true,
            };
            let client = Cloudflare::fixture(origin, &credential);
            let server = async {
                for step in 0..7 {
                    let (socket, _) = listener.accept().await.unwrap();
                    let mut reader = BufReader::new(socket);
                    let mut request = String::new();
                    reader.read_line(&mut request).await.unwrap();
                    let mut size = 0usize;
                    loop {
                        let mut header = String::new();
                        if reader.read_line(&mut header).await.unwrap() == 0 || header == "\r\n" {
                            break;
                        }
                        if let Some((name, value)) = header.split_once(':')
                            && name.eq_ignore_ascii_case("content-length")
                        {
                            size = value.trim().parse().unwrap();
                        }
                    }
                    let (status, result) = match step {
                        0 | 1 | 3 => {
                            assert!(
                                request.starts_with(&format!("GET {ROOT}/versions/{VERSION} "))
                            );
                            (
                                200,
                                json!({"id":VERSION,"resources":{"bindings":[
                                    {"name":"CONFIG","type":"plain_text","text":"discard-fixture-value"}
                                ]}}),
                            )
                        }
                        2 | 4 | 6 => {
                            assert!(request.starts_with(&format!("GET {ROOT}/deployments?")));
                            let active = if step == 6 {
                                json!({"id":AFTER,"versions":[{"version_id":VERSION,"percentage":100}]})
                            } else {
                                json!({"id":CURRENT,"versions":[{"version_id":OTHER,"percentage":100}]})
                            };
                            (
                                200,
                                json!({"deployments":[active,{"id":HISTORY,"versions":[{"version_id":VERSION,"percentage":100}]}]}),
                            )
                        }
                        _ => {
                            assert!(request.starts_with(&format!("POST {ROOT}/deployments ")));
                            let mut body = vec![0; size];
                            reader.read_exact(&mut body).await.unwrap();
                            assert_eq!(
                                serde_json::from_slice::<Value>(&body).unwrap(),
                                json!({
                                    "strategy":"percentage","versions":[{"version_id":VERSION,"percentage":100}]
                                })
                            );
                            (503, Value::Null)
                        }
                    };
                    let body = json!({"success":status==200,"result":result}).to_string();
                    reader.get_mut().write_all(format!("HTTP/1.1 {status} fixture\r\nConnection: close\r\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
                }
            };
            let run = async {
                let version = VERSION.parse().unwrap();
                let bindings = client.worker_bindings("example", version).await.unwrap();
                assert_eq!(
                    serde_json::to_value(bindings).unwrap(),
                    json!([{"name":"CONFIG","type":"plain_text"}])
                );
                let stale = client
                    .worker_rollback("example", version, HISTORY.parse().unwrap())
                    .await;
                assert_eq!(stale.err().unwrap().kind, "conflict");
                let confirmed = client
                    .worker_rollback("example", version, CURRENT.parse().unwrap())
                    .await
                    .unwrap();
                assert_eq!(confirmed.id, AFTER);
            };
            tokio::time::timeout(Duration::from_secs(10), join(server, run))
                .await
                .unwrap();
        });
    }

    #[test]
    fn pages_uses_the_latest_reported_stage_and_never_exports_build_secrets() {
        let input = serde_json::json!({"id":"old", "environment":"production",
            "latest_stage":{"name":"build","status":"failure"},"env_vars":{"TEST":{"type":"secret_text","value":"test-placeholder"}}});
        let mut deployment: PagesDeployment = serde_json::from_value(input).unwrap();
        assert!(retryable(&deployment));
        assert!(
            !serde_json::to_string(&deployment)
                .unwrap()
                .contains("test-placeholder")
        );
        deployment.is_skipped = Some(true);
        assert!(!retryable(&deployment));
        deployment.is_skipped = None;
        deployment.latest_stage = None;
        assert!(!retryable(&deployment));
    }
}
