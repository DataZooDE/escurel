use escurel_types::skill_improvement::{EvaluationConfiguration, EvaluationSuite};

#[test]
fn evaluation_configuration_binds_model_budget_and_fixed_isolation_policy() {
    let config = EvaluationConfiguration::bound("gemini", "gemini-test", 2);
    assert!(config.valid());
    let same: EvaluationConfiguration =
        serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
    assert_eq!(config.sha256(), same.sha256());
    let mut changed = config.clone();
    changed.model = "another-model".into();
    assert_ne!(config.sha256(), changed.sha256());
    changed.max_turns = 2;
    assert!(
        !changed.valid(),
        "mutable settings cannot weaken the single-turn gate"
    );
    assert!(!EvaluationConfiguration::bound("gemini", "", 2).valid());
    assert!(!EvaluationConfiguration::bound("gemini", "gemini-test", 4).valid());
}

#[test]
fn suite_requires_unique_cases_and_explicit_nonempty_assertions() {
    let valid = serde_json::json!({"cases":[{"id":"fix","input":"fixture","contains":["expected"]}],
        "acceptance":{"candidate_passes_all":true,"no_regressions":true}});
    let suite: EvaluationSuite = serde_json::from_value(valid.clone()).unwrap();
    assert!(suite.valid());
    let mut duplicate = valid.clone();
    duplicate["cases"]
        .as_array_mut()
        .unwrap()
        .push(valid["cases"][0].clone());
    assert!(
        !serde_json::from_value::<EvaluationSuite>(duplicate)
            .unwrap()
            .valid()
    );
    let mut no_assertions = valid;
    no_assertions["cases"][0]["contains"] = serde_json::json!([]);
    assert!(
        !serde_json::from_value::<EvaluationSuite>(no_assertions)
            .unwrap()
            .valid()
    );
}
