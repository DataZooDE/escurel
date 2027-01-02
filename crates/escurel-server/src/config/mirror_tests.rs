//! Unit tests for remote store mirror (`ESCUREL_MIRROR_*`) configuration and builders.

#[cfg(test)]
mod mirror_config_tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use super::super::build_mirror;
    use crate::config::*;

    fn cfg_from(pairs: &[(&str, &str)]) -> Result<EscurelConfig, ConfigError> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        EscurelConfig::from_source(&move |k: &str| map.get(k).cloned())
    }

    const FAKE: [(&str, &str); 4] = [
        ("ESCUREL_MIRROR_REMOTE", "fake"),
        ("ESCUREL_MIRROR_KINDS", "customer, meeting"),
        ("ESCUREL_MIRROR_FAKE_DIR", "/srv/fake-remote"),
        ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
    ];

    fn with(extra: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
        FAKE.iter().chain(extra.iter()).copied().collect()
    }

    #[test]
    fn no_mirror_settings_mirror_nothing() {
        assert!(cfg_from(&[]).unwrap().mirror.is_none());
        assert!(
            cfg_from(&[("ESCUREL_MIRROR_REMOTE", "none")])
                .unwrap()
                .mirror
                .is_none()
        );
    }

    #[test]
    fn the_fake_remote_reads_its_kinds_directory_and_hold() {
        let cfg = cfg_from(&with(&[("ESCUREL_MIRROR_FAKE_HOLD", "after-reserve")])).unwrap();
        let m = cfg.mirror.expect("mirror configured");
        assert_eq!(m.kinds, ["customer", "meeting"]);
        match m.remote {
            MirrorRemote::Fake { dir, hold } => {
                assert_eq!(dir, PathBuf::from("/srv/fake-remote"));
                assert_eq!(hold.as_deref(), Some("after-reserve"));
            }
            other => panic!("expected the fake, got {other:?}"),
        }
    }

    const DRIVE: [(&str, &str); 6] = [
        ("ESCUREL_MIRROR_REMOTE", "drive"),
        ("ESCUREL_MIRROR_KINDS", "agent"),
        ("ESCUREL_MIRROR_DRIVE_ID", "drive-1"),
        ("ESCUREL_MIRROR_DRIVE_KEY_FILE", "/run/secrets/drive.json"),
        ("ESCUREL_MIRROR_IDENTITY_NAMESPACE", "drive"),
        ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
    ];

    #[test]
    fn the_drive_remote_reads_its_target_and_key_file() {
        let m = cfg_from(&DRIVE).unwrap().mirror.expect("mirror configured");
        match m.remote {
            MirrorRemote::Drive {
                drive_id,
                folder_id,
                key_file,
                api_base,
            } => {
                assert_eq!(drive_id, "drive-1");
                assert_eq!(folder_id, "drive-1", "the drive's root by default");
                assert_eq!(key_file, PathBuf::from("/run/secrets/drive.json"));
                assert_eq!(api_base, None);
            }
            other => panic!("expected the drive, got {other:?}"),
        }
        let with_folder: Vec<(&str, &str)> = DRIVE
            .iter()
            .copied()
            .chain([("ESCUREL_MIRROR_DRIVE_FOLDER_ID", "folder-9")])
            .collect();
        let m = cfg_from(&with_folder).unwrap().mirror.unwrap();
        assert!(
            matches!(m.remote, MirrorRemote::Drive { folder_id, .. } if folder_id == "folder-9")
        );
    }

    /// A service account key file with a fresh RSA key.
    #[cfg(feature = "drive-store")]
    fn key_file(dir: &std::path::Path) -> PathBuf {
        use rsa::pkcs8::EncodePrivateKey;
        let key = rsa::RsaPrivateKey::new(&mut rand::thread_rng(), 2048).unwrap();
        let pem = key.to_pkcs8_pem(rsa::pkcs8::LineEnding::LF).unwrap();
        let path = dir.join("key.json");
        let json = serde_json::json!({
            "client_email": "Mirror@Service.Example",
            "private_key": pem.as_str(),
        });
        std::fs::write(&path, json.to_string()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        path
    }

    #[cfg(feature = "drive-store")]
    #[test]
    fn the_drive_mirror_opens_with_the_service_account_as_service_editor() {
        let dir = tempfile::tempdir().unwrap();
        let key = key_file(dir.path());
        let mut m = cfg_from(&DRIVE).unwrap().mirror.unwrap();
        m.remote = MirrorRemote::Drive {
            drive_id: "drive-1".to_owned(),
            folder_id: "drive-1".to_owned(),
            key_file: key,
            api_base: None,
        };
        let mirror = build_mirror(&m, &dir.path().join("t"), "t").unwrap();
        assert_eq!(mirror.remote().backend(), "drive");
        m.service_editor = Some("drive:someone@else.example".to_owned());
        let refused = build_mirror(&m, &dir.path().join("t2"), "t2");
        assert!(
            matches!(
                refused,
                Err(ConfigError::InvalidValue {
                    var: "ESCUREL_MIRROR_REMOTE",
                    ..
                })
            ),
            "{:?}",
            refused.as_ref().err()
        );
        m.service_editor = Some("DRIVE:mirror@service.example".to_owned());
        build_mirror(&m, &dir.path().join("t3"), "t3").unwrap();
    }

    #[cfg(not(feature = "drive-store"))]
    #[test]
    fn without_the_drive_feature_the_drive_mirror_is_refused_at_start() {
        let dir = tempfile::tempdir().unwrap();
        let m = cfg_from(&DRIVE).unwrap().mirror.unwrap();
        let refused = build_mirror(&m, dir.path(), "t");
        assert!(
            matches!(
                refused,
                Err(ConfigError::InvalidValue {
                    var: "ESCUREL_MIRROR_REMOTE",
                    ..
                })
            ),
            "{:?}",
            refused.as_ref().err()
        );
    }

    #[test]
    fn the_drive_remote_needs_its_drive_key_file_and_namespace() {
        for (var, missing) in [
            ("ESCUREL_MIRROR_DRIVE_ID", "ESCUREL_MIRROR_DRIVE_ID"),
            (
                "ESCUREL_MIRROR_DRIVE_KEY_FILE",
                "ESCUREL_MIRROR_DRIVE_KEY_FILE",
            ),
            (
                "ESCUREL_MIRROR_IDENTITY_NAMESPACE",
                "ESCUREL_MIRROR_IDENTITY_NAMESPACE",
            ),
        ] {
            let pairs: Vec<(&str, &str)> =
                DRIVE.iter().copied().filter(|(k, _)| *k != var).collect();
            assert_eq!(refused_var(&pairs), missing);
        }
    }

    const GRAPH: [(&str, &str); 10] = [
        ("ESCUREL_MIRROR_REMOTE", "graph"),
        ("ESCUREL_MIRROR_KINDS", "customer"),
        ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
        ("ESCUREL_MIRROR_IDENTITY_NAMESPACE", "store"),
        (
            "ESCUREL_MIRROR_GRAPH_TENANT_ID",
            "0a1b2c3d-0000-4000-8000-00000000000a",
        ),
        ("ESCUREL_MIRROR_GRAPH_CLIENT_ID", "client"),
        ("ESCUREL_MIRROR_GRAPH_DRIVE_ID", "b!drive"),
        ("ESCUREL_MIRROR_GRAPH_FOLDER", "/escurel/{tenant}/"),
        ("ESCUREL_MIRROR_GRAPH_CERT_FILE", "/run/secrets/graph.pem"),
        ("ESCUREL_MIRROR_GRAPH_KEY_FILE", "/run/secrets/graph.pem"),
    ];

    fn graph_with(extra: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
        let mut out: Vec<_> = GRAPH
            .iter()
            .filter(|(k, _)| !extra.iter().any(|(e, _)| e == k))
            .copied()
            .collect();
        out.extend(extra.iter().filter(|(_, v)| !v.is_empty()).copied());
        out
    }

    #[cfg(feature = "graph-store")]
    #[test]
    fn the_graph_remote_reads_its_settings() {
        let m = cfg_from(&graph_with(&[(
            "ESCUREL_MIRROR_GRAPH_URL",
            "http://127.0.0.1:9/v1.0/",
        )]))
        .unwrap()
        .mirror
        .expect("mirror configured");
        match m.remote {
            MirrorRemote::Graph(g) => {
                assert_eq!(g.tenant_id, "0a1b2c3d-0000-4000-8000-00000000000a");
                assert_eq!(g.folder, "escurel/{tenant}");
                assert_eq!(g.private_key_file, PathBuf::from("/run/secrets/graph.pem"));
                assert_eq!(g.graph_url.as_deref(), Some("http://127.0.0.1:9/v1.0"));
                assert_eq!(g.login_url, None);
            }
            other => panic!("expected graph, got {other:?}"),
        }
    }

    /// The configured client reaches the drive, folder and sign-in it was
    /// given: a page written through the mirror lands in the tenant's folder.
    #[cfg(feature = "graph-store")]
    #[tokio::test]
    async fn the_graph_mirror_writes_into_the_configured_folder() {
        use escurel_storage::remote::graph::mock::{self, MockGraph};
        let graph = MockGraph::start().await;
        let dir = tempfile::tempdir().unwrap();
        let client = graph.config(dir.path());
        let cfg = MirrorConfig {
            mode: MirrorMode::FourEyes,
            remote: MirrorRemote::Graph(GraphRemote {
                tenant_id: mock::TENANT_ID.to_owned(),
                client_id: mock::CLIENT_ID.to_owned(),
                drive_id: mock::DRIVE_ID.to_owned(),
                folder: "escurel/{tenant}".to_owned(),
                certificate_file: client.credentials.certificate_file.clone(),
                private_key_file: client.credentials.private_key_file.clone(),
                client_secret_file: None,
                graph_url: Some(client.graph_url.clone()),
                login_url: Some(client.login_url.clone()),
            }),
            kinds: vec!["customer".to_owned()],
            original_kinds: Vec::new(),
            max_file_bytes: escurel_mirror::DEFAULT_MAX_REMOTE_BYTES,
            service_editor: None,
            identity_namespace: Some(mock::NAMESPACE.to_owned()),
            identity_case_sensitive: Vec::new(),
            instance_file: None,
            sync_every: None,
            settle: std::time::Duration::ZERO,
            directory: None,
        };
        let mirror = build_mirror(&cfg, &dir.path().join("tenant"), "acme").unwrap();
        assert_eq!(mirror.remote().backend(), "graph");
        let key = escurel_storage::Key::new("acme", "customer/acme.md").unwrap();
        let meta = mirror
            .remote()
            .create(&key, bytes::Bytes::from_static(b"# Acme\n"))
            .await
            .unwrap();
        assert_eq!(meta.editor, None);
        assert_eq!(graph.paths(), ["escurel/acme/customer/acme.md"]);
    }

    #[cfg(feature = "graph-store")]
    #[test]
    fn the_graph_remote_signs_in_with_a_certificate_or_a_client_secret_never_both() {
        let secret_only = graph_with(&[
            ("ESCUREL_MIRROR_GRAPH_CERT_FILE", ""),
            ("ESCUREL_MIRROR_GRAPH_KEY_FILE", ""),
            (
                "ESCUREL_MIRROR_GRAPH_CLIENT_SECRET_FILE",
                "/run/secrets/graph-secret",
            ),
        ]);
        match cfg_from(&secret_only).unwrap().mirror.unwrap().remote {
            MirrorRemote::Graph(g) => {
                assert_eq!(
                    g.client_secret_file,
                    Some(PathBuf::from("/run/secrets/graph-secret"))
                );
                assert!(g.certificate_file.as_os_str().is_empty());
            }
            other => panic!("expected graph, got {other:?}"),
        }
        let both = graph_with(&[(
            "ESCUREL_MIRROR_GRAPH_CLIENT_SECRET_FILE",
            "/run/secrets/graph-secret",
        )]);
        assert_eq!(refused_var(&both), "ESCUREL_MIRROR_GRAPH_CERT_FILE");
    }

    #[cfg(not(feature = "graph-store"))]
    #[test]
    fn the_graph_remote_is_refused_by_a_build_without_it() {
        assert_eq!(refused_var(&graph_with(&[])), "ESCUREL_MIRROR_REMOTE");
    }

    #[test]
    fn the_graph_remote_refuses_missing_or_malformed_settings() {
        for var in [
            "ESCUREL_MIRROR_GRAPH_TENANT_ID",
            "ESCUREL_MIRROR_GRAPH_CLIENT_ID",
            "ESCUREL_MIRROR_GRAPH_DRIVE_ID",
            "ESCUREL_MIRROR_GRAPH_FOLDER",
            "ESCUREL_MIRROR_GRAPH_CERT_FILE",
            "ESCUREL_MIRROR_GRAPH_KEY_FILE",
        ] {
            assert_eq!(refused_var(&graph_with(&[(var, "")])), var);
        }
        assert_eq!(
            refused_var(&graph_with(&[(
                "ESCUREL_MIRROR_GRAPH_TENANT_ID",
                "contoso.example"
            )])),
            "ESCUREL_MIRROR_GRAPH_TENANT_ID"
        );
        assert_eq!(
            refused_var(&graph_with(&[("ESCUREL_MIRROR_GRAPH_FOLDER", "a/../b")])),
            "ESCUREL_MIRROR_GRAPH_FOLDER"
        );
        assert_eq!(
            refused_var(&graph_with(&[("ESCUREL_MIRROR_GRAPH_FOLDER", "/")])),
            "ESCUREL_MIRROR_GRAPH_FOLDER"
        );
    }

    #[cfg(feature = "graph-store")]
    #[test]
    fn the_graph_remote_needs_an_identity_namespace() {
        assert_eq!(
            refused_var(&graph_with(&[("ESCUREL_MIRROR_IDENTITY_NAMESPACE", "")])),
            "ESCUREL_MIRROR_IDENTITY_NAMESPACE"
        );
    }

    #[test]
    fn the_mirror_reads_its_identity_settings() {
        let cfg = cfg_from(&with(&[
            ("ESCUREL_MIRROR_IDENTITY_NAMESPACE", " Store "),
            ("ESCUREL_MIRROR_IDENTITY_CASE_SENSITIVE", "Perm, other"),
            ("ESCUREL_MIRROR_SERVICE_EDITOR", "store:gateway"),
            ("ESCUREL_MIRROR_FAKE_HOLD", "after-decide"),
        ]))
        .unwrap();
        let m = cfg.mirror.expect("mirror configured");
        assert_eq!(m.identity_namespace.as_deref(), Some("store"));
        assert_eq!(m.identity_case_sensitive, ["perm", "other"]);
        assert_eq!(m.service_editor.as_deref(), Some("store:gateway"));
        assert_eq!(
            refused_var(&with(&[("ESCUREL_MIRROR_IDENTITY_NAMESPACE", "st ore")])),
            "ESCUREL_MIRROR_IDENTITY_NAMESPACE"
        );
    }

    #[test]
    fn the_identity_directory_needs_both_settings_and_a_near_or_https_url() {
        let m = cfg_from(&FAKE).unwrap().mirror.unwrap();
        assert!(m.directory.is_none());
        let m = cfg_from(&with(&[
            (
                "ESCUREL_MIRROR_DIRECTORY_URL",
                "https://members.example/ask",
            ),
            (
                "ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE",
                "/run/secrets/directory",
            ),
        ]))
        .unwrap()
        .mirror
        .unwrap();
        let d = m.directory.expect("a directory");
        assert_eq!(d.url, "https://members.example/ask");
        assert_eq!(d.token_file, PathBuf::from("/run/secrets/directory"));
        assert!(
            cfg_from(&with(&[
                ("ESCUREL_MIRROR_DIRECTORY_URL", "http://10.0.0.7:8080/ask"),
                ("ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE", "/t"),
            ]))
            .is_ok()
        );
        assert_eq!(
            refused_var(&with(&[
                ("ESCUREL_MIRROR_DIRECTORY_URL", "http://members.example/ask"),
                ("ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE", "/t"),
            ])),
            "ESCUREL_MIRROR_DIRECTORY_URL"
        );
        assert_eq!(
            refused_var(&with(&[(
                "ESCUREL_MIRROR_DIRECTORY_URL",
                "https://members.example/ask"
            )])),
            "ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE"
        );
        assert_eq!(
            refused_var(&with(&[("ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE", "/t")])),
            "ESCUREL_MIRROR_DIRECTORY_URL"
        );
    }

    fn refused_var(pairs: &[(&str, &str)]) -> &'static str {
        match cfg_from(pairs) {
            Err(ConfigError::InvalidValue { var, .. }) => var,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn combinations_the_mirror_cannot_work_with_are_refused_at_start() {
        assert_eq!(
            refused_var(&with(&[
                ("ESCUREL_STORAGE_BACKEND", "s3"),
                ("ESCUREL_STORAGE_S3_BUCKET", "b"),
                ("ESCUREL_STORAGE_S3_ENDPOINT", "http://127.0.0.1:9000"),
                ("ESCUREL_STORAGE_S3_ACCESS_KEY_ID", "k"),
                ("ESCUREL_STORAGE_S3_SECRET_ACCESS_KEY", "s"),
            ])),
            "ESCUREL_MIRROR_REMOTE"
        );
        assert_eq!(
            refused_var(&with(&[("ESCUREL_REBUILD_INDEX_ON_BOOT", "always")])),
            "ESCUREL_MIRROR_REMOTE"
        );
        assert_eq!(
            refused_var(&[
                ("ESCUREL_MIRROR_REMOTE", "fake"),
                ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
            ]),
            "ESCUREL_MIRROR_KINDS"
        );
        assert_eq!(
            refused_var(&[
                ("ESCUREL_MIRROR_REMOTE", "fake"),
                ("ESCUREL_MIRROR_KINDS", "customer"),
                ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
            ]),
            "ESCUREL_MIRROR_FAKE_DIR"
        );
        assert_eq!(
            refused_var(&with(&[("ESCUREL_MIRROR_FAKE_HOLD", "somewhere")])),
            "ESCUREL_MIRROR_FAKE_HOLD"
        );
        assert_eq!(
            refused_var(&[
                ("ESCUREL_MIRROR_REMOTE", "elsewhere"),
                ("ESCUREL_MIRROR_KINDS", "customer"),
                ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
            ]),
            "ESCUREL_MIRROR_REMOTE"
        );
    }

    /// The reason a configuration is refused for, when it is.
    fn refusal(pairs: &[(&str, &str)]) -> String {
        match cfg_from(pairs) {
            Err(ConfigError::InvalidValue { var, reason, .. }) => format!("{var}: {reason}"),
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn original_kinds_are_empty_by_default_and_read_like_the_kinds() {
        let m = cfg_from(&FAKE).unwrap().mirror.unwrap();
        assert!(m.original_kinds.is_empty());
        let m = cfg_from(&with(&[(
            "ESCUREL_MIRROR_ORIGINAL_KINDS",
            " contract, ,offer ",
        )]))
        .unwrap()
        .mirror
        .unwrap();
        assert_eq!(m.original_kinds, ["contract", "offer"]);
        for bad in ["a/b", "x@y", "two words", "contract,customer"] {
            assert_eq!(
                refused_var(&with(&[("ESCUREL_MIRROR_ORIGINAL_KINDS", bad)])),
                "ESCUREL_MIRROR_ORIGINAL_KINDS",
                "{bad}"
            );
        }
        let m = cfg_from(&with(&[("ESCUREL_MIRROR_FAKE_HOLD", "original-recorded")]))
            .unwrap()
            .mirror
            .unwrap();
        assert!(
            matches!(m.remote, MirrorRemote::Fake { hold: Some(ref h), .. } if h == "original-recorded")
        );
    }

    #[test]
    fn the_size_limit_of_remote_files_defaults_and_is_read() {
        let m = cfg_from(&FAKE).unwrap().mirror.unwrap();
        assert_eq!(m.max_file_bytes, escurel_mirror::DEFAULT_MAX_REMOTE_BYTES);
        let m = cfg_from(&with(&[("ESCUREL_MIRROR_MAX_FILE_BYTES", "1048576")]))
            .unwrap()
            .mirror
            .unwrap();
        assert_eq!(m.max_file_bytes, 1_048_576);
        for bad in ["0", "big", "-1"] {
            assert_eq!(
                refused_var(&with(&[("ESCUREL_MIRROR_MAX_FILE_BYTES", bad)])),
                "ESCUREL_MIRROR_MAX_FILE_BYTES"
            );
        }
    }

    #[test]
    fn a_mirror_without_a_token_verifier_is_refused_at_start() {
        let pairs: Vec<_> = FAKE
            .iter()
            .filter(|(k, _)| *k != "ESCUREL_AUTH_OIDC_ISSUER")
            .copied()
            .collect();
        let why = refusal(&pairs);
        assert!(
            why.starts_with("ESCUREL_MIRROR_REMOTE") && why.contains("token verifier"),
            "{why}"
        );
        // An empty issuer is no issuer.
        let why = refusal(
            &pairs
                .iter()
                .copied()
                .chain([("ESCUREL_AUTH_OIDC_ISSUER", "")])
                .collect::<Vec<_>>(),
        );
        assert!(why.contains("token verifier"), "{why}");
    }

    #[test]
    fn a_mirror_without_an_enforced_write_acl_is_refused_at_start() {
        for mode in ["off", "log"] {
            let why = refusal(&with(&[("ESCUREL_WRITE_ACL", mode)]));
            assert!(
                why.starts_with("ESCUREL_MIRROR_REMOTE") && why.contains("ESCUREL_WRITE_ACL"),
                "{mode}: {why}"
            );
        }
        // Unset or `enforce` (or a typo, which enforces) is accepted.
        assert!(cfg_from(&FAKE).unwrap().mirror.is_some());
        assert!(
            cfg_from(&with(&[("ESCUREL_WRITE_ACL", "enforce")]))
                .unwrap()
                .mirror
                .is_some()
        );
    }
}
