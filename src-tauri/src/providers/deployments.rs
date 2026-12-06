use futures_util::future::join;
use reqwest::{Method, RequestBuilder};
use serde::{Deserialize, Serialize};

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
pub struct WorkerDomain {
    hostname: String,
    environment: Option<String>,
    enabled: Option<bool>,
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

#[derive(Serialize, Deserialize)]
pub struct PagesDomain {
    name: String,
    status: Option<String>,
}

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
