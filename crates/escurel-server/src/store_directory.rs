//! The remote store mirror's **identity directory**
//! (`ESCUREL_MIRROR_DIRECTORY_URL`, `ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE`).
//!
//! A remote store may be edited by people who are not members of the
//! deployment. When a directory is configured, accepting a store proposal
//! nobody filed (`filed_by` empty) asks it whether every editor of the edit is
//! a member: `POST <url>` with `{"identities": [<canonical ids>]}` and the
//! bearer token read from the token file (mode 600, read at each call, never
//! logged), answered `{"members": {"<id>": true | false}}`. An editor who is
//! not a member makes the acceptance refused (`store_editor_not_member`): a
//! member files the edit under their own name first, then another member
//! accepts it. A directory that cannot answer for every editor (unreachable,
//! not 2xx, a malformed answer, an editor missing from it, no answer within
//! [`TIMEOUT`]) refuses the acceptance as `store_directory_unavailable`
//! (retryable): fail closed. See `docs/spec/storage.md` §"Who may decide".

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;

/// How long one question to the directory may take.
pub const TIMEOUT: Duration = Duration::from_secs(5);

/// At most this many bytes of an answer are read.
const MAX_ANSWER_BYTES: usize = 256 * 1024;

/// Who is a member of the deployment, by canonical identity: asked before a
/// store proposal nobody filed is accepted. [`StoreDirectory`] asks one over
/// HTTP; tests may answer from a table.
#[async_trait::async_trait]
pub trait MembershipDirectory: Send + Sync + std::fmt::Debug {
    /// Whether each of `identities` is a member, by identity.
    ///
    /// # Errors
    ///
    /// The directory could not answer for every identity (why, for the log
    /// and the refusal; never a secret).
    async fn members(&self, identities: &[String]) -> Result<HashMap<String, bool>, String>;
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct StoreDirectory {
    url: reqwest::Url,
    token_file: PathBuf,
    client: reqwest::Client,
}

#[derive(Deserialize)]
struct Answer {
    members: HashMap<String, bool>,
}

/// Whether `url` may carry the directory's bearer token: `https`, or plain
/// `http` to a loopback host or a private address (`10/8`, `172.16/12`,
/// `192.168/16`, `fc00::/7`), given as an IP literal.
///
/// # Errors
///
/// Why it may not, naming at most the scheme and host.
pub fn directory_url(url: &str) -> Result<reqwest::Url, String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| "not a URL".to_owned())?;
    let host = parsed
        .host_str()
        .ok_or_else(|| "a URL without a host".to_owned())?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_owned();
    match parsed.scheme() {
        "https" => Ok(parsed),
        "http" => {
            let near = match host.parse::<std::net::IpAddr>() {
                Ok(std::net::IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private(),
                Ok(std::net::IpAddr::V6(ip)) => {
                    ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00
                }
                Err(_) => host.eq_ignore_ascii_case("localhost"),
            };
            if near {
                Ok(parsed)
            } else {
                Err(format!(
                    "plain http to {} is refused; use https (plain http only to a loopback or \
                     private IP address)",
                    parsed.host_str().unwrap_or("?")
                ))
            }
        }
        other => Err(format!("the scheme {other:?} is refused; use https")),
    }
}

impl StoreDirectory {
    /// A directory at `url` whose bearer token is in `token_file`.
    ///
    /// # Errors
    ///
    /// The URL is refused ([`directory_url`]), or the token file cannot be
    /// read, is empty, or can be read by other users. The message names the
    /// file, never its content.
    pub fn new(url: &str, token_file: impl Into<PathBuf>) -> Result<Self, String> {
        let url = directory_url(url)?;
        let token_file = token_file.into();
        read_token(&token_file)?;
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .connect_timeout(TIMEOUT)
            // The bearer goes to this URL only, never to where it redirects.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| format!("the directory client cannot be built: {e}"))?;
        Ok(Self {
            url,
            token_file,
            client,
        })
    }
}

#[async_trait::async_trait]
impl MembershipDirectory for StoreDirectory {
    async fn members(&self, identities: &[String]) -> Result<HashMap<String, bool>, String> {
        let token_file = self.token_file.clone();
        let token = tokio::task::spawn_blocking(move || read_token(&token_file))
            .await
            .map_err(|_| {
                format!(
                    "the identity directory's token file {} cannot be read",
                    self.token_file.display()
                )
            })??;
        let call = async {
            let mut resp = self
                .client
                .post(self.url.clone())
                .bearer_auth(token)
                .json(&serde_json::json!({ "identities": identities }))
                .send()
                .await
                .map_err(|e| {
                    if e.is_timeout() {
                        format!("the identity directory did not answer within {TIMEOUT:?}")
                    } else {
                        "the identity directory cannot be reached".to_owned()
                    }
                })?;
            if !resp.status().is_success() {
                return Err(format!(
                    "the identity directory answered HTTP {}",
                    resp.status().as_u16()
                ));
            }
            let mut body = Vec::new();
            while let Some(chunk) = resp
                .chunk()
                .await
                .map_err(|_| "the identity directory's answer broke off".to_owned())?
            {
                if body.len() + chunk.len() > MAX_ANSWER_BYTES {
                    return Err("the identity directory's answer is too large".to_owned());
                }
                body.extend_from_slice(&chunk);
            }
            Ok(body)
        };
        let body = tokio::time::timeout(TIMEOUT, call)
            .await
            .map_err(|_| format!("the identity directory did not answer within {TIMEOUT:?}"))??;
        let answer: Answer = serde_json::from_slice(&body)
            .map_err(|_| "the identity directory's answer is not `{members: {..}}`".to_owned())?;
        let mut out = HashMap::with_capacity(identities.len());
        for id in identities {
            let member = answer.members.get(id).copied().ok_or_else(|| {
                "the identity directory did not answer for every editor".to_owned()
            })?;
            out.insert(id.clone(), member);
        }
        Ok(out)
    }
}

/// The bearer token, read now: mode 600, not empty.
fn read_token(path: &std::path::Path) -> Result<String, String> {
    escurel_storage::remote::check_secret_mode(path).map_err(|e| e.to_string())?;
    let raw = std::fs::read_to_string(path).map_err(|_| {
        format!(
            "the identity directory's token file {} cannot be read",
            path.display()
        )
    })?;
    let token = raw.trim();
    if token.is_empty() {
        return Err(format!(
            "the identity directory's token file {} is empty",
            path.display()
        ));
    }
    Ok(token.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_url_is_https_or_plain_http_to_a_near_address() {
        for ok in [
            "https://directory.example/members",
            "http://127.0.0.1:9/m",
            "http://localhost:9/m",
            "http://[::1]:9/m",
            "http://10.1.2.3/m",
            "http://172.20.0.5:8080/m",
            "http://192.168.1.1/m",
            "http://[fd00::1]/m",
        ] {
            assert!(directory_url(ok).is_ok(), "{ok}");
        }
        for refused in [
            "http://directory.example/m",
            "http://8.8.8.8/m",
            "http://172.32.0.1/m",
            "ftp://10.0.0.1/m",
            "not a url",
        ] {
            assert!(directory_url(refused).is_err(), "{refused}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_token_file_others_can_read_is_refused_without_quoting_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("token");
        std::fs::write(&path, "s3cret-token\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let e = StoreDirectory::new("https://d.example/m", &path).unwrap_err();
        assert!(e.contains("mode 600") && !e.contains("s3cret"), "{e}");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(StoreDirectory::new("https://d.example/m", &path).is_ok());
        std::fs::write(&path, "  \n").unwrap();
        let e = StoreDirectory::new("https://d.example/m", &path).unwrap_err();
        assert!(e.contains("empty"), "{e}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn members_reads_token_off_async_worker_and_enforces_mode_and_auth() {
        use std::os::unix::fs::PermissionsExt;
        use wiremock::matchers::{header, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/members"))
            .and(header("authorization", "Bearer live-secret-token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "members": {
                    "alice@example.com": true,
                    "outsider@example.com": false
                }
            })))
            .mount(&server)
            .await;

        let dir = tempfile::tempdir().unwrap();
        let token_path = dir.path().join("token");
        std::fs::write(&token_path, "live-secret-token\n").unwrap();
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();

        let directory =
            StoreDirectory::new(&format!("{}/members", server.uri()), &token_path).unwrap();
        let res = directory
            .members(&[
                "alice@example.com".to_owned(),
                "outsider@example.com".to_owned(),
            ])
            .await
            .unwrap();
        assert_eq!(res.get("alice@example.com"), Some(&true));
        assert_eq!(res.get("outsider@example.com"), Some(&false));

        // Changing permissions after construction still fails closed on the next async call.
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let err = directory
            .members(&["alice@example.com".to_owned()])
            .await
            .unwrap_err();
        assert!(
            err.contains("mode 600") && !err.contains("live-secret"),
            "{err}"
        );

        // Removing the token file fails closed with a clear message.
        std::fs::remove_file(&token_path).unwrap();
        let err = directory
            .members(&["alice@example.com".to_owned()])
            .await
            .unwrap_err();
        assert!(!err.contains("live-secret"), "{err}");
    }
}
