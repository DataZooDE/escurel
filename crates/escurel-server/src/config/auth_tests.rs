//! Unit tests for auth, bridge trust, verified identities, and local signing-key config.

#[cfg(test)]
mod role_and_signing_tests {
    use super::super::*;
    use crate::config::{ConfigError, EscurelConfig};
    use std::collections::HashMap;

    fn cfg_from(vars: &[(&str, &str)]) -> EscurelConfig {
        let map: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        EscurelConfig::from_source(&|k: &str| map.get(k).cloned()).unwrap()
    }

    #[test]
    fn required_run_roles_are_loaded_from_the_auth_config_source() {
        let cfg = cfg_from(&[
            ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
            ("ESCUREL_AUTH_ROLE_REQUIRES_RUN", " app:worker, app:batch "),
        ]);
        let roles = cfg.auth.unwrap().role_tools;
        assert!(roles.requires_run(&["app:worker".into()]));
        assert!(roles.requires_run(&["app:batch".into()]));
        assert!(!roles.requires_run(&["editors".into()]));
        assert!(roles.restriction(&["app:worker".into()]).is_none());
    }

    #[test]
    fn required_run_builtin_collision_names_the_correct_setting() {
        let vars = HashMap::from([
            ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
            ("ESCUREL_AUTH_ADMIN_ROLE_VALUE", "app:boss"),
            ("ESCUREL_AUTH_ROLE_REQUIRES_RUN", "app:boss"),
        ]);
        let result = EscurelConfig::from_source(&|k: &str| vars.get(k).map(|v| (*v).to_owned()));
        assert!(
            matches!(result, Err(ConfigError::RoleRequiresRun(_))),
            "{result:?}"
        );
    }

    // The write ACL is chosen through the config SOURCE, not the process environment, so an embedded

    #[cfg(unix)]
    #[test]
    fn local_signing_key_directory_is_closed_to_others() {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode();
        let set = |p: &std::path::Path, m| {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        };
        let dir = tempfile::TempDir::new().unwrap();
        set(dir.path(), 0o775);
        load_or_generate_local_signing_key(&dir.path().join("signing.key")).unwrap();
        assert_eq!(mode(dir.path()) & 0o777, 0o700);
        // Nothing but the key is left behind.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        // A shared directory like /tmp is refused, not changed.
        let shared = tempfile::TempDir::new().unwrap();
        set(shared.path(), 0o1777);
        assert!(load_or_generate_local_signing_key(&shared.path().join("signing.key")).is_err());
        assert_eq!(mode(shared.path()) & 0o7777, 0o1777);
    }

    #[test]
    fn local_signing_key_is_0600_persists_and_rejects_symlink() {
        let dir = tempfile::TempDir::new().unwrap();
        let key_path = dir.path().join("signing.key");
        let pem1 = load_or_generate_local_signing_key(&key_path).unwrap();
        assert!(pem1.contains("BEGIN RSA PRIVATE KEY"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&key_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "signing.key must be 0600, got {mode:04o}");
        }
        let pem2 = load_or_generate_local_signing_key(&key_path).unwrap();
        assert_eq!(pem1, pem2, "existing signing.key must be reused");

        #[cfg(unix)]
        {
            let link = dir.path().join("signing-link.key");
            std::os::unix::fs::symlink(&key_path, &link).unwrap();
            assert!(
                load_or_generate_local_signing_key(&link).is_err(),
                "symlink signing key must be rejected"
            );
        }
    }
}

#[cfg(test)]
mod bridge_config_tests {
    use crate::config::*;
    use std::collections::HashMap;

    const ISS: &str = "https://idp.example/realms/main";
    const BRIDGE: &str = "https://bridge.example";

    fn cfg_from(pairs: &[(&str, &str)]) -> Result<EscurelConfig, ConfigError> {
        let mut map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        map.insert("ESCUREL_AUTH_OIDC_ISSUER".into(), ISS.into());
        EscurelConfig::from_source(&move |k: &str| map.get(k).cloned())
    }

    fn refused(pairs: &[(&str, &str)]) -> String {
        match cfg_from(pairs) {
            Err(ConfigError::Bridge(why)) => why,
            other => panic!("expected a bridge refusal, got {other:?}"),
        }
    }

    /// The bridge restriction belongs to a trust entry (crew security F1), so
    /// a kid with no entry to pin, or an entry the gateway does not trust,
    /// is a configuration that cannot mean what it says: refuse to start.
    #[test]
    fn a_bridge_kid_needs_a_bridge_issuer_that_is_a_trusted_issuer() {
        let why = refused(&[("ESCUREL_AUTH_BRIDGE_KID", "bridge-key")]);
        assert!(why.contains("ESCUREL_AUTH_BRIDGE_ISSUER"), "{why}");

        let why = refused(&[
            ("ESCUREL_AUTH_BRIDGE_KID", "bridge-key"),
            ("ESCUREL_AUTH_BRIDGE_ISSUER", BRIDGE),
        ]);
        assert!(why.contains("not a trusted issuer"), "{why}");

        let why = refused(&[
            ("ESCUREL_AUTH_OIDC_ISSUER_2", BRIDGE),
            ("ESCUREL_AUTH_BRIDGE_ISSUER", BRIDGE),
        ]);
        assert!(why.contains("ESCUREL_AUTH_BRIDGE_KID"), "{why}");

        let bridge = [
            ("ESCUREL_TENANT", "acme"),
            ("ESCUREL_AUTH_OIDC_ISSUER_2", BRIDGE),
            (
                "ESCUREL_AUTH_JWKS_URI_2",
                "https://bridge.example/.well-known/jwks.json",
            ),
            ("ESCUREL_AUTH_BRIDGE_ISSUER", BRIDGE),
            ("ESCUREL_AUTH_BRIDGE_KID", "bridge-key"),
        ];
        // The bridge entry is pinned to the served tenant (crew security F2).
        let why = refused(&bridge);
        assert!(why.contains("ESCUREL_AUTH_BRIDGE_TENANT"), "{why}");
        let why = refused(&[&bridge[..], &[("ESCUREL_AUTH_BRIDGE_TENANT", "globex")]].concat());
        assert!(why.contains("not the served tenant"), "{why}");

        let ok = cfg_from(&[&bridge[..], &[("ESCUREL_AUTH_BRIDGE_TENANT", "acme")]].concat())
            .expect("a bridge entry with a kid starts");
        let v = ok.build_verifier().expect("a verifier");
        assert_eq!(v.config().bridge_issuer.as_deref(), Some(BRIDGE));
    }

    /// Crew U-F4: the env path an IT admin takes to `mint_user_token`, row by
    /// row: every boot refusal names the key to fix, and each provider's
    /// happy path maps to the config the gateway runs with.
    mod mint_from_env {
        use super::*;
        use crate::group_directory::{DirectoryConfig, google, okta};

        const GRAPH: &[(&str, &str)] = &[
            ("ESCUREL_AUTH_SIGNING_KEY", "pem-not-parsed-here"),
            (
                "ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE",
                "user:{aadObjectId}",
            ),
            ("ESCUREL_AUTH_GROUP_DIRECTORIES", "graph"),
            ("ESCUREL_AUTH_GRAPH_TENANT_ID", "tenant-guid"),
            ("ESCUREL_AUTH_GRAPH_CLIENT_ID", "app-id"),
            ("ESCUREL_AUTH_GRAPH_CLIENT_SECRET", "s3cret"),
            ("ESCUREL_AUTH_GRAPH_GROUP_PREFIX", "escurel-"),
        ];

        /// `(key, Some(v))` sets a key, `(key, None)` removes it.
        type Change<'a> = (&'a str, Option<&'a str>);

        /// `base` with `changes` applied.
        fn with(base: &[(&str, &str)], changes: &[Change]) -> Vec<(String, String)> {
            let mut out: Vec<(String, String)> = base
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
            for (k, v) in changes {
                out.retain(|(key, _)| key != k);
                if let Some(v) = v {
                    out.push(((*k).to_owned(), (*v).to_owned()));
                }
            }
            out
        }

        fn build(pairs: &[(String, String)]) -> Result<EscurelConfig, ConfigError> {
            let borrowed: Vec<(&str, &str)> = pairs
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            cfg_from(&borrowed)
        }

        fn sa_key(dir: &std::path::Path) -> String {
            use rsa::pkcs8::EncodePrivateKey;
            let pem = rsa::RsaPrivateKey::new(&mut rand::thread_rng(), 2048)
                .unwrap()
                .to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
                .unwrap()
                .to_string();
            let path = dir.join("sa.json");
            std::fs::write(
                &path,
                serde_json::json!({ "client_email": "sa@p.iam.gserviceaccount.com",
                                    "private_key": pem, "private_key_id": "k1" })
                .to_string(),
            )
            .unwrap();
            path.display().to_string()
        }

        /// An Okta service app's private key (PKCS#8 PEM), in a file.
        fn okta_app_key(dir: &std::path::Path) -> String {
            use rsa::pkcs8::EncodePrivateKey;
            let pem = rsa::RsaPrivateKey::new(&mut rand::thread_rng(), 2048)
                .unwrap()
                .to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
                .unwrap();
            let path = dir.join("okta-app.pem");
            std::fs::write(&path, pem.as_bytes()).unwrap();
            path.display().to_string()
        }

        /// #835: plain http to a loopback address is for stand-ins in tests and
        /// local development, so it needs the egress dev flag; to anything else
        /// it is refused even with the flag.
        #[test]
        fn plain_http_directory_urls_need_the_loopback_dev_flag() {
            let dir = tempfile::tempdir().unwrap();
            let sa = sa_key(dir.path());
            let google: Vec<Change> = vec![
                ("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("graph,google")),
                ("ESCUREL_AUTH_GOOGLE_SA_KEY_FILE", Some(sa.as_str())),
                ("ESCUREL_AUTH_GOOGLE_GROUP_PREFIX", Some("escurel-")),
            ];
            let okta: Vec<Change> = vec![
                ("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("graph,okta")),
                ("ESCUREL_AUTH_OKTA_BASE_URL", Some("https://o.okta.com")),
                ("ESCUREL_AUTH_OKTA_API_TOKEN", Some("t")),
                ("ESCUREL_AUTH_OKTA_GROUP_PREFIX", Some("escurel-")),
            ];
            let app_key = okta_app_key(dir.path());
            let okta_app: Vec<Change> = [
                &okta[..],
                &[
                    ("ESCUREL_AUTH_OKTA_API_TOKEN", None),
                    ("ESCUREL_AUTH_OKTA_AUTH", Some("oauth")),
                    ("ESCUREL_AUTH_OKTA_CLIENT_ID", Some("0oa-app")),
                    ("ESCUREL_AUTH_OKTA_PRIVATE_KEY_FILE", Some(app_key.as_str())),
                ],
            ]
            .concat();
            let teams: Vec<Change> = vec![
                ("ESCUREL_AUTH_TEAMS_APP_ID", Some("bot-app")),
                ("ESCUREL_AUTH_TEAMS_APP_SECRET", Some("s")),
            ];
            let cases: [(&str, &[Change]); 8] = [
                ("ESCUREL_AUTH_GRAPH_TOKEN_URL", &[]),
                ("ESCUREL_AUTH_GRAPH_BASE_URL", &[]),
                ("ESCUREL_AUTH_GOOGLE_TOKEN_URL", &google),
                ("ESCUREL_AUTH_GOOGLE_BASE_URL", &google),
                ("ESCUREL_AUTH_OKTA_BASE_URL", &okta),
                ("ESCUREL_AUTH_OKTA_TOKEN_URL", &okta_app),
                ("ESCUREL_AUTH_TEAMS_OPENID_METADATA", &teams),
                ("ESCUREL_AUTH_TEAMS_TOKEN_URL", &teams),
            ];
            for (key, provider) in cases {
                let at = |url: &'static str, flag: Option<&'static str>| {
                    let mut changes = provider.to_vec();
                    changes.push((key, Some(url)));
                    changes.push(("ESCUREL_EGRESS_ALLOW_LOOPBACK", flag));
                    build(&with(GRAPH, &changes))
                };
                let err = at("http://127.0.0.1:9/x", None)
                    .err()
                    .unwrap_or_else(|| panic!("{key}: loopback http started without the flag"));
                let why = err.to_string();
                assert!(
                    why.contains(key) && why.contains("ESCUREL_EGRESS_ALLOW_LOOPBACK"),
                    "{key}: {why}"
                );
                for (url, flag) in [
                    ("http://127.0.0.1:9/x", "true"),
                    ("http://[::1]:9/x", "1"),
                    ("http://localhost:9/x", "true"),
                ] {
                    if let Err(e) = at(url, Some(flag)) {
                        panic!("{key} {url} with the flag: {e}");
                    }
                }
                let err = at("http://dir.example/x", Some("true"))
                    .err()
                    .unwrap_or_else(|| panic!("{key}: non-loopback http started"));
                assert!(err.to_string().contains(key), "{key}: {err}");
            }
        }

        #[test]
        fn every_boot_refusal_names_what_to_fix() {
            let dir = tempfile::tempdir().unwrap();
            let file = |name: &str, body: &str| {
                let p = dir.path().join(name);
                std::fs::write(&p, body).unwrap();
                p.display().to_string()
            };
            let admin_map = file("admin.json", r#"{"oid-1": "admin"}"#);
            let bad_map = file("bad.json", "not json");
            let not_a_key = file("not-a-key.json", r#"{"client_email": "x"}"#);
            let secret = file("secret", "s3cret");
            let sa = sa_key(dir.path());
            let app_key = okta_app_key(dir.path());
            let okta: [Change; 4] = [
                ("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("graph,okta")),
                ("ESCUREL_AUTH_OKTA_BASE_URL", Some("https://o.okta.com")),
                ("ESCUREL_AUTH_OKTA_API_TOKEN", Some("t")),
                ("ESCUREL_AUTH_OKTA_GROUP_PREFIX", Some("escurel-")),
            ];
            let okta_app = [
                &okta[..],
                &[
                    ("ESCUREL_AUTH_OKTA_API_TOKEN", None),
                    ("ESCUREL_AUTH_OKTA_AUTH", Some("oauth")),
                    ("ESCUREL_AUTH_OKTA_CLIENT_ID", Some("0oa-app")),
                    ("ESCUREL_AUTH_OKTA_PRIVATE_KEY_FILE", Some(app_key.as_str())),
                ],
            ]
            .concat();
            let google = [
                ("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("google")),
                ("ESCUREL_AUTH_GRAPH_TENANT_ID", None),
                ("ESCUREL_AUTH_GRAPH_CLIENT_ID", None),
                ("ESCUREL_AUTH_GRAPH_CLIENT_SECRET", None),
                ("ESCUREL_AUTH_GRAPH_GROUP_PREFIX", None),
                ("ESCUREL_AUTH_GOOGLE_SA_KEY_FILE", Some(sa.as_str())),
                ("ESCUREL_AUTH_GOOGLE_GROUP_PREFIX", Some("escurel-")),
            ];
            let rows: Vec<(&str, Vec<Change>, &str)> = vec![
                (
                    "a directory without the template",
                    vec![("ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE", None)],
                    "ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE is not",
                ),
                (
                    "a Teams key without the template",
                    vec![
                        ("ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE", None),
                        ("ESCUREL_AUTH_GROUP_DIRECTORIES", None),
                        ("ESCUREL_AUTH_GRAPH_TENANT_ID", None),
                        ("ESCUREL_AUTH_GRAPH_CLIENT_ID", None),
                        ("ESCUREL_AUTH_GRAPH_CLIENT_SECRET", None),
                        ("ESCUREL_AUTH_GRAPH_GROUP_PREFIX", None),
                        ("ESCUREL_AUTH_TEAMS_APP_ID", Some("bot-app")),
                    ],
                    "ESCUREL_AUTH_TEAMS_APP_ID is set but ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE",
                ),
                (
                    "a mint cap without the template",
                    vec![
                        ("ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE", None),
                        ("ESCUREL_AUTH_GROUP_DIRECTORIES", None),
                        ("ESCUREL_AUTH_GRAPH_TENANT_ID", None),
                        ("ESCUREL_AUTH_GRAPH_CLIENT_ID", None),
                        ("ESCUREL_AUTH_GRAPH_CLIENT_SECRET", None),
                        ("ESCUREL_AUTH_GRAPH_GROUP_PREFIX", None),
                        ("ESCUREL_AUTH_BRIDGE_MINT_PER_MINUTE", Some("100")),
                    ],
                    "ESCUREL_AUTH_BRIDGE_MINT_PER_MINUTE is set but ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE",
                ),
                (
                    "a template that merges people",
                    vec![("ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE", Some("everyone"))],
                    "must name the person",
                ),
                (
                    "a reserved-prefix template",
                    vec![(
                        "ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE",
                        Some("svc:{userId}"),
                    )],
                    "not a person",
                ),
                (
                    "no signing key",
                    vec![("ESCUREL_AUTH_SIGNING_KEY", None)],
                    "ESCUREL_AUTH_SIGNING_KEY",
                ),
                (
                    "groups in another claim",
                    vec![("ESCUREL_AUTH_GROUPS_CLAIM", Some("groups"))],
                    "ESCUREL_AUTH_GROUPS_CLAIM",
                ),
                (
                    "an unknown provider",
                    vec![("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("graph,ldap"))],
                    "names `ldap`",
                ),
                (
                    "a provider twice",
                    vec![("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("graph, GRAPH"))],
                    "twice",
                ),
                (
                    "an unlisted provider's key",
                    vec![("ESCUREL_AUTH_OKTA_BASE_URL", Some("https://o.okta.com"))],
                    "ESCUREL_AUTH_OKTA_BASE_URL is set but `okta` is not",
                ),
                (
                    "a missing required key",
                    vec![("ESCUREL_AUTH_GRAPH_CLIENT_ID", None)],
                    "ESCUREL_AUTH_GRAPH_CLIENT_ID is required",
                ),
                (
                    "a secret twice",
                    vec![(
                        "ESCUREL_AUTH_GRAPH_CLIENT_SECRET_FILE",
                        Some(secret.as_str()),
                    )],
                    "ESCUREL_AUTH_GRAPH_CLIENT_SECRET or …_FILE, not both",
                ),
                (
                    "no secret",
                    vec![("ESCUREL_AUTH_GRAPH_CLIENT_SECRET", None)],
                    "ESCUREL_AUTH_GRAPH_CLIENT_SECRET (or …_FILE) is required",
                ),
                (
                    "no mapping rule",
                    vec![("ESCUREL_AUTH_GRAPH_GROUP_PREFIX", None)],
                    "without a mapping rule",
                ),
                (
                    "a map naming a reserved group",
                    vec![(
                        "ESCUREL_AUTH_GRAPH_GROUP_MAP_FILE",
                        Some(admin_map.as_str()),
                    )],
                    "cannot be a group",
                ),
                (
                    "a map that is not JSON",
                    vec![("ESCUREL_AUTH_GRAPH_GROUP_MAP_FILE", Some(bad_map.as_str()))],
                    "not a JSON object",
                ),
                (
                    "a plain-http directory",
                    vec![("ESCUREL_AUTH_GRAPH_BASE_URL", Some("http://graph.example"))],
                    "must be an https URL",
                ),
                (
                    "an opt-in that is not a boolean",
                    vec![("ESCUREL_AUTH_GRAPH_INCLUDE_M365_GROUPS", Some("yes"))],
                    "`true` or `false`",
                ),
                (
                    "a service-account file that is not a key",
                    [
                        &google[..],
                        &[("ESCUREL_AUTH_GOOGLE_SA_KEY_FILE", Some(not_a_key.as_str()))],
                    ]
                    .concat(),
                    "has no `client_email` / `private_key`",
                ),
                (
                    "an unknown Google naming",
                    [
                        &google[..],
                        &[("ESCUREL_AUTH_GOOGLE_GROUP_NAME", Some("display"))],
                    ]
                    .concat(),
                    "is `email` or `email_local`",
                ),
                (
                    "email_local without pinned domains",
                    [
                        &google[..],
                        &[("ESCUREL_AUTH_GOOGLE_GROUP_NAME", Some("email_local"))],
                    ]
                    .concat(),
                    "needs ESCUREL_AUTH_GOOGLE_GROUP_DOMAIN",
                ),
                (
                    "an unknown Okta user key",
                    vec![
                        ("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("graph,okta")),
                        ("ESCUREL_AUTH_OKTA_BASE_URL", Some("https://o.okta.com")),
                        ("ESCUREL_AUTH_OKTA_API_TOKEN", Some("t")),
                        ("ESCUREL_AUTH_OKTA_GROUP_PREFIX", Some("escurel-")),
                        ("ESCUREL_AUTH_OKTA_USER_KEY", Some("login")),
                    ],
                    "is `email` or `upn`",
                ),
                (
                    "okta with no way to authenticate",
                    [&okta[..], &[("ESCUREL_AUTH_OKTA_API_TOKEN", None)]].concat(),
                    "set ESCUREL_AUTH_OKTA_AUTH",
                ),
                (
                    "an unknown Okta auth",
                    [&okta[..], &[("ESCUREL_AUTH_OKTA_AUTH", Some("basic"))]].concat(),
                    "is `ssws` or `oauth`",
                ),
                (
                    "an Okta service app without a client id",
                    [&okta_app[..], &[("ESCUREL_AUTH_OKTA_CLIENT_ID", None)]].concat(),
                    "ESCUREL_AUTH_OKTA_CLIENT_ID is required",
                ),
                (
                    "an Okta service app without a key",
                    [
                        &okta_app[..],
                        &[("ESCUREL_AUTH_OKTA_PRIVATE_KEY_FILE", None)],
                    ]
                    .concat(),
                    "ESCUREL_AUTH_OKTA_PRIVATE_KEY (or …_FILE) is required",
                ),
                (
                    "an Okta service app key that is not a PEM key",
                    [
                        &okta_app[..],
                        &[("ESCUREL_AUTH_OKTA_PRIVATE_KEY_FILE", Some(secret.as_str()))],
                    ]
                    .concat(),
                    "ESCUREL_AUTH_OKTA_PRIVATE_KEY: ",
                ),
                (
                    "an Okta service app with an API token too",
                    [&okta_app[..], &[("ESCUREL_AUTH_OKTA_API_TOKEN", Some("t"))]].concat(),
                    "ESCUREL_AUTH_OKTA_API_TOKEN is set but ESCUREL_AUTH_OKTA_AUTH is `oauth`",
                ),
                (
                    "an API token with a service app's key",
                    [&okta[..], &[("ESCUREL_AUTH_OKTA_CLIENT_ID", Some("0oa"))]].concat(),
                    "ESCUREL_AUTH_OKTA_CLIENT_ID is set but ESCUREL_AUTH_OKTA_AUTH is `ssws`",
                ),
            ];
            for (what, changes, want) in rows {
                let err = build(&with(GRAPH, &changes))
                    .err()
                    .unwrap_or_else(|| panic!("{what}: started"));
                assert!(err.to_string().contains(want), "{what}: {err}");
            }
        }

        #[test]
        fn each_provider_maps_its_keys_to_the_config_it_runs_with() {
            let graph = build(&with(
                GRAPH,
                &[("ESCUREL_AUTH_GRAPH_INCLUDE_M365_GROUPS", Some("true"))],
            ))
            .unwrap();
            let mint = graph.bridge_mint.expect("minting configured");
            assert_eq!(mint.principal_template, "user:{aadObjectId}");
            let [DirectoryConfig::Graph(g)] = mint.directories.as_slice() else {
                panic!("{:?}", mint.directories);
            };
            assert_eq!(g.tenant_id, "tenant-guid");
            assert_eq!(
                g.token_url,
                "https://login.microsoftonline.com/tenant-guid/oauth2/v2.0/token"
            );
            assert_eq!(g.base_url, "https://graph.microsoft.com");
            assert_eq!(g.rule.prefix.as_deref(), Some("escurel-"));
            assert!(g.include_m365_groups);

            let dir = tempfile::tempdir().unwrap();
            let sa = sa_key(dir.path());
            let google = build(&with(
                GRAPH,
                &[
                    ("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("google,okta")),
                    ("ESCUREL_AUTH_GRAPH_TENANT_ID", None),
                    ("ESCUREL_AUTH_GRAPH_CLIENT_ID", None),
                    ("ESCUREL_AUTH_GRAPH_CLIENT_SECRET", None),
                    ("ESCUREL_AUTH_GRAPH_GROUP_PREFIX", None),
                    ("ESCUREL_AUTH_GOOGLE_SA_KEY_FILE", Some(sa.as_str())),
                    ("ESCUREL_AUTH_GOOGLE_SUBJECT", Some("admin@acme.example")),
                    ("ESCUREL_AUTH_GOOGLE_GROUP_PREFIX", Some("escurel-")),
                    ("ESCUREL_AUTH_GOOGLE_GROUP_NAME", Some("email_local")),
                    (
                        "ESCUREL_AUTH_GOOGLE_GROUP_DOMAIN",
                        Some("Acme.Example, acme.test"),
                    ),
                    ("ESCUREL_AUTH_OKTA_BASE_URL", Some("https://o.okta.com")),
                    ("ESCUREL_AUTH_OKTA_API_TOKEN", Some("ssws")),
                    ("ESCUREL_AUTH_OKTA_USER_KEY", Some("upn")),
                    ("ESCUREL_AUTH_OKTA_GROUP_PREFIX", Some("escurel-")),
                ],
            ))
            .unwrap()
            .bridge_mint
            .unwrap();
            let [DirectoryConfig::Google(g), DirectoryConfig::Okta(o)] =
                google.directories.as_slice()
            else {
                panic!("{:?}", google.directories);
            };
            assert_eq!(g.client_email, "sa@p.iam.gserviceaccount.com");
            assert_eq!(g.subject.as_deref(), Some("admin@acme.example"));
            assert_eq!(g.token_url, google::DEFAULT_TOKEN_URL);
            assert_eq!(g.group_name, google::GroupName::EmailLocal);
            assert_eq!(g.group_domains, ["acme.example", "acme.test"]);
            assert_eq!(o.base_url, "https://o.okta.com");
            assert!(matches!(&o.auth, okta::OktaAuth::ApiToken(t) if t == "ssws"));
            assert_eq!(o.user_key, okta::UserKey::Upn);
            assert!(!o.include_app_groups);

            let app_key = okta_app_key(dir.path());
            let app = build(&with(
                GRAPH,
                &[
                    ("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("graph,okta")),
                    ("ESCUREL_AUTH_OKTA_BASE_URL", Some("https://o.okta.com/")),
                    ("ESCUREL_AUTH_OKTA_AUTH", Some("oauth")),
                    ("ESCUREL_AUTH_OKTA_CLIENT_ID", Some("0oa-app")),
                    ("ESCUREL_AUTH_OKTA_PRIVATE_KEY_FILE", Some(app_key.as_str())),
                    ("ESCUREL_AUTH_OKTA_KEY_ID", Some("kid-1")),
                    ("ESCUREL_AUTH_OKTA_GROUP_PREFIX", Some("escurel-")),
                ],
            ))
            .unwrap()
            .bridge_mint
            .unwrap();
            let [_, DirectoryConfig::Okta(o)] = app.directories.as_slice() else {
                panic!("{:?}", app.directories);
            };
            let okta::OktaAuth::ServiceApp {
                client_id,
                key_id,
                token_url,
                ..
            } = &o.auth
            else {
                panic!("{o:?}");
            };
            assert_eq!(client_id, "0oa-app");
            assert_eq!(key_id.as_deref(), Some("kid-1"));
            assert_eq!(token_url, "https://o.okta.com/oauth2/v1/token");
            assert!(
                !format!("{o:?}").contains("PRIVATE KEY"),
                "the key never prints"
            );

            // No directory at all is a 1:1-only gateway (crew U-F7), not a refusal.
            let bare = build(&with(
                GRAPH,
                &[
                    ("ESCUREL_AUTH_GROUP_DIRECTORIES", None),
                    ("ESCUREL_AUTH_GRAPH_TENANT_ID", None),
                    ("ESCUREL_AUTH_GRAPH_CLIENT_ID", None),
                    ("ESCUREL_AUTH_GRAPH_CLIENT_SECRET", None),
                    ("ESCUREL_AUTH_GRAPH_GROUP_PREFIX", None),
                ],
            ))
            .unwrap();
            assert!(bare.bridge_mint.unwrap().directories.is_empty());
        }
    }
}

#[cfg(test)]
mod identities_config_tests {
    use crate::config::*;
    use std::collections::HashMap;

    const ISS: &str = "https://idp.example/realms/main";
    const OTHER: &str = "https://other.example";

    fn cfg_from(pairs: &[(&str, &str)]) -> Result<EscurelConfig, ConfigError> {
        let mut map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        map.insert("ESCUREL_AUTH_OIDC_ISSUER".into(), ISS.into());
        EscurelConfig::from_source(&move |k: &str| map.get(k).cloned())
    }

    #[test]
    fn the_identities_claim_may_not_name_a_claim_read_for_something_else() {
        for name in ["sub", "roles", "same_person", "tenant"] {
            match cfg_from(&[("ESCUREL_AUTH_IDENTITIES_CLAIM", name)]) {
                Err(ConfigError::Identities(why)) => assert!(why.contains(name), "{why}"),
                other => panic!("{name}: {other:?}"),
            }
        }
        assert!(cfg_from(&[("ESCUREL_AUTH_IDENTITIES_CLAIM", "store_ids")]).is_ok());
    }

    #[test]
    fn only_trusted_additional_issuers_may_be_listed_for_identities() {
        match cfg_from(&[("ESCUREL_AUTH_IDENTITIES_ISSUERS", OTHER)]) {
            Err(ConfigError::Identities(why)) => assert!(why.contains(OTHER), "{why}"),
            other => panic!("{other:?}"),
        }
        let cfg = cfg_from(&[
            ("ESCUREL_AUTH_OIDC_ISSUER_2", OTHER),
            ("ESCUREL_AUTH_IDENTITIES_ISSUERS", OTHER),
        ])
        .unwrap();
        assert_eq!(cfg.auth.unwrap().identities_issuers, [OTHER]);
    }
}
