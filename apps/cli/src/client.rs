use super::*;
use reqwest::{Certificate, RequestBuilder};
pub struct Client {
    pub base: String,
    http: reqwest::Client,
    token: Option<String>,
}
impl Client {
    pub fn new(cli: &Cli, dir: &Path) -> Result<Self> {
        let base = cli.api_url.trim_end_matches('/').to_string();
        let url = reqwest::Url::parse(&base)?;
        if url.scheme() != "https"
            || url.query().is_some()
            || url.fragment().is_some()
            || url.path() != "/"
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("expected an HTTPS origin".into());
        }
        let cert = cli
            .ca_cert
            .clone()
            .unwrap_or_else(|| CertPaths::new(dir).ca_cert);
        let http = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .tls_built_in_root_certs(false)
            .add_root_certificate(Certificate::from_pem(&fs::read(cert)?)?)
            .build()?;
        let token = cli.token.clone();
        Ok(Self { base, http, token })
    }
    async fn send(&self, request: RequestBuilder) -> Result {
        let request = match &self.token {
            Some(token) => request.bearer_auth(token),
            None => request,
        };
        let reply = request.send().await?;
        let status = reply.status();
        if !status.is_success() {
            return Err(format!("{status} {}", reply.text().await?).into());
        }
        Ok(reply.json().await?)
    }
    pub async fn get(&self, path: &str) -> Result {
        self.send(self.http.get(format!("{}/api/v1/{path}", self.base)))
            .await
    }
    pub async fn post(&self, path: &str, data: Value) -> Result {
        self.send(
            self.http
                .post(format!("{}/api/v1/{path}", self.base))
                .json(&data),
        )
        .await
    }
    pub async fn patch(&self, path: &str, data: Value) -> Result {
        self.send(
            self.http
                .patch(format!("{}/api/v1/{path}", self.base))
                .json(&data),
        )
        .await
    }
    pub async fn put(&self, path: &str, data: Value) -> Result {
        self.send(
            self.http
                .put(format!("{}/api/v1/{path}", self.base))
                .json(&data),
        )
        .await
    }
    pub async fn delete(&self, path: &str) -> Result {
        self.send(self.http.delete(format!("{}/api/v1/{path}", self.base)))
            .await
    }
}
