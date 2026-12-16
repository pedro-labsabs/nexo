use nexo_domain::annotations::{UserAnnotations, merge_user_annotations};
use nexo_domain::indicators::compute_indicators;
use nexo_domain::relations::extract_explicit_relationships;
use nexo_domain::validation::validate_snapshot;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn get_repo_root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .expect("parent of crates")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

const ALL_SCENARIOS: &[&str] = &[
    "valid_complete_snapshot",
    "valid_with_defaults_and_optionals_missing",
    "empty_snapshot",
    "archived_repository",
    "disabled_repository",
    "uninspected_tree",
    "truncated_tree",
    "inspection_error",
    "different_affiliations",
    "large_ids_and_renamed_entities",
    "precomputed_indicators",
    "unknown_and_partial_indicators",
    "belongs_to_relations",
    "explicit_readme_references",
    "explicit_manifest_dependencies",
    "manual_and_automatic_relations",
    "fork_with_proven_origin",
    "fork_without_proven_origin",
    "annotations_and_tombstones",
    "unknown_version",
    "missing_mandatory_fields",
    "invalid_types_and_malformed_dates",
    "inconsistent_identities",
];

#[test]
fn test_all_23_scenarios_exist() {
    let root = get_repo_root();
    let fixtures_dir = root.join("fixtures").join("domain");
    let expected_dir = fixtures_dir.join("expected");

    for scenario in ALL_SCENARIOS {
        let fixture_path = fixtures_dir.join(format!("{scenario}.json"));
        let expected_path = expected_dir.join(format!("{scenario}.expected.json"));
        assert!(
            fixture_path.exists(),
            "Missing fixture file: {}",
            fixture_path.display()
        );
        assert!(
            expected_path.exists(),
            "Missing expected file: {}",
            expected_path.display()
        );
    }
}

/// Comparação integral TS/Rust: a saída Rust completa (indicadores incl.
/// inputs, relações incl. evidence/description/createdAt, anotações incl.
/// authenticatedUser e assessments completos, e erros de validação com
/// caminho e mensagem) deve ser idêntica ao golden gerado pelo TS.
#[test]
fn test_cross_language_domain_equivalence_matrix() {
    let root = get_repo_root();
    let fixtures_dir = root.join("fixtures").join("domain");
    let expected_dir = fixtures_dir.join("expected");

    for scenario in ALL_SCENARIOS {
        let fixture_path = fixtures_dir.join(format!("{scenario}.json"));
        let expected_path = expected_dir.join(format!("{scenario}.expected.json"));

        let fixture_val: Value =
            serde_json::from_str(&std::fs::read_to_string(&fixture_path).unwrap()).unwrap();
        let expected_val: Value =
            serde_json::from_str(&std::fs::read_to_string(&expected_path).unwrap()).unwrap();

        let actual = run_scenario_rust(scenario, &fixture_val);
        assert_eq!(
            actual, expected_val,
            "Divergência integral TS/Rust no cenário '{scenario}'"
        );
    }
}

/// Espelho Rust de `runScenario` em scripts/run-parity-check.ts.
fn run_scenario_rust(scenario: &str, fixture_val: &Value) -> Value {
    let snapshot = match validate_snapshot(fixture_val) {
        Ok(s) => s,
        Err(errors) => {
            return serde_json::json!({
                "scenario": scenario,
                "valid": false,
                "validationErrors": errors
                    .iter()
                    .map(|e| format!("{}: {}", e.path, e.message))
                    .collect::<Vec<_>>(),
                "indicators": [],
                "extractedRelationships": [],
                "mergedAnnotations": Value::Null,
            });
        }
    };

    let ref_date = snapshot.metadata.reference_date.clone();
    let indicators: Vec<Value> = snapshot
        .repositories
        .iter()
        .map(|repo| {
            let computed = compute_indicators(repo, &ref_date);
            serde_json::json!({
                "repositoryId": repo.id,
                "repositoryName": repo.name,
                "overallQualityScore": computed.overall_quality_score,
                "indicators": serde_json::to_value(&computed).unwrap(),
            })
        })
        .collect();

    let mut readme_map = HashMap::new();
    if let Some(readmes) = fixture_val
        .get("readmeContents")
        .and_then(|v| v.as_object())
    {
        for (k, v) in readmes {
            if let (Ok(id), Some(s)) = (k.parse::<u64>(), v.as_str()) {
                readme_map.insert(id, s.to_string());
            }
        }
    }
    let mut manifest_map = HashMap::new();
    if let Some(manifests) = fixture_val
        .get("manifestContents")
        .and_then(|v| v.as_object())
    {
        for (k, v) in manifests {
            if let (Ok(id), Some(s)) = (k.parse::<u64>(), v.as_str()) {
                manifest_map.insert(id, s.to_string());
            }
        }
    }
    let extracted = extract_explicit_relationships(
        &snapshot.repositories,
        &snapshot.organizations,
        &readme_map,
        &manifest_map,
    );

    let merged_annotations = if let Some(incoming_val) = fixture_val.get("incomingAnnotations") {
        let incoming: UserAnnotations = serde_json::from_value(incoming_val.clone())
            .expect("incomingAnnotations should deserialize");
        let default_local = UserAnnotations {
            schema_version: "1.0".to_string(),
            exported_at: ref_date.clone(),
            authenticated_user: Some(snapshot.metadata.authenticated_user.clone()),
            manual_relationships: vec![],
            deleted_relationships: vec![],
            potential_assessments: std::collections::BTreeMap::new(),
        };
        let local = snapshot.user_annotations.as_ref().unwrap_or(&default_local);
        serde_json::to_value(merge_user_annotations(local, &incoming, Some(&ref_date))).unwrap()
    } else if let Some(annotations) = &snapshot.user_annotations {
        serde_json::to_value(annotations).unwrap()
    } else {
        Value::Null
    };

    serde_json::json!({
        "scenario": scenario,
        "valid": true,
        "validationErrors": [],
        "indicators": indicators,
        "extractedRelationships": serde_json::to_value(&extracted).unwrap(),
        "mergedAnnotations": merged_annotations,
    })
}

#[test]
fn test_archived_and_disabled_indicators_invariants() {
    let root = get_repo_root();
    let fixtures_dir = root.join("fixtures").join("domain");

    // Archived repo
    let raw = std::fs::read_to_string(fixtures_dir.join("archived_repository.json")).unwrap();
    let val: Value = serde_json::from_str(&raw).unwrap();
    let snapshot = validate_snapshot(&val).expect("Valid archived snapshot");
    let ind = compute_indicators(&snapshot.repositories[0], &snapshot.metadata.reference_date);
    assert_eq!(
        ind.maintenance_signals.status,
        nexo_domain::indicators::IndicatorStatus::Failed
    );
    assert_eq!(ind.maintenance_signals.score, 10);
    assert_eq!(
        ind.maintenance_signals.summary,
        "Repositório arquivado (somente leitura)."
    );

    // Disabled repo
    let raw = std::fs::read_to_string(fixtures_dir.join("disabled_repository.json")).unwrap();
    let val: Value = serde_json::from_str(&raw).unwrap();
    let snapshot = validate_snapshot(&val).expect("Valid disabled snapshot");
    let ind = compute_indicators(&snapshot.repositories[0], &snapshot.metadata.reference_date);
    assert_eq!(
        ind.maintenance_signals.status,
        nexo_domain::indicators::IndicatorStatus::Partial
    );
    assert_eq!(ind.maintenance_signals.score, 10);
}

#[test]
fn test_uninspected_and_truncated_trees_unknown_signals() {
    let root = get_repo_root();
    let fixtures_dir = root.join("fixtures").join("domain");

    // Uninspected
    let raw = std::fs::read_to_string(fixtures_dir.join("uninspected_tree.json")).unwrap();
    let val: Value = serde_json::from_str(&raw).unwrap();
    let snapshot = validate_snapshot(&val).expect("Valid uninspected snapshot");
    let ind = compute_indicators(&snapshot.repositories[0], &snapshot.metadata.reference_date);
    assert_eq!(
        ind.test_infrastructure.status,
        nexo_domain::indicators::IndicatorStatus::Unknown
    );
    assert_eq!(
        ind.ci_configuration.status,
        nexo_domain::indicators::IndicatorStatus::Unknown
    );
    assert_eq!(
        ind.documentation.status,
        nexo_domain::indicators::IndicatorStatus::Unknown
    );

    // Truncated tree without tests/CI
    let raw = std::fs::read_to_string(fixtures_dir.join("truncated_tree.json")).unwrap();
    let val: Value = serde_json::from_str(&raw).unwrap();
    let snapshot = validate_snapshot(&val).expect("Valid truncated snapshot");
    let ind = compute_indicators(&snapshot.repositories[0], &snapshot.metadata.reference_date);
    assert_eq!(
        ind.test_infrastructure.status,
        nexo_domain::indicators::IndicatorStatus::Unknown
    );
    assert_eq!(
        ind.ci_configuration.status,
        nexo_domain::indicators::IndicatorStatus::Unknown
    );
    assert_eq!(
        ind.documentation.status,
        nexo_domain::indicators::IndicatorStatus::Unknown
    );
}

#[test]
fn test_fork_provenance_isolation_invariants() {
    let root = get_repo_root();
    let fixtures_dir = root.join("fixtures").join("domain");

    let raw =
        std::fs::read_to_string(fixtures_dir.join("fork_without_proven_origin.json")).unwrap();
    let val: Value = serde_json::from_str(&raw).unwrap();
    let snapshot = validate_snapshot(&val).expect("Valid fork without proven origin");

    let extracted = extract_explicit_relationships(
        &snapshot.repositories,
        &snapshot.organizations,
        &HashMap::new(),
        &HashMap::new(),
    );
    // Verified: No fork_of relations fabricated for fork without provenance
    assert!(
        !extracted
            .iter()
            .any(|r| r.type_ == nexo_domain::relations::RelationType::ForkOf),
        "Fork without proven origin must never generate fabricated fork_of relations"
    );
}

#[test]
fn test_negative_validation_error_paths() {
    let root = get_repo_root();
    let fixtures_dir = root.join("fixtures").join("domain");

    // unknown version
    let raw = std::fs::read_to_string(fixtures_dir.join("unknown_version.json")).unwrap();
    let val: Value = serde_json::from_str(&raw).unwrap();
    let errs = validate_snapshot(&val).unwrap_err();
    assert!(errs.iter().any(|e| e.path == "metadata.version"));

    // missing mandatory fields
    let raw = std::fs::read_to_string(fixtures_dir.join("missing_mandatory_fields.json")).unwrap();
    let val: Value = serde_json::from_str(&raw).unwrap();
    let errs = validate_snapshot(&val).unwrap_err();
    assert!(errs.iter().any(|e| e.path == "metadata.authenticatedUser"));
    assert!(errs.iter().any(|e| e.path == "repositories[0].name"));

    // invalid types and malformed dates
    let raw = std::fs::read_to_string(fixtures_dir.join("invalid_types_and_malformed_dates.json"))
        .unwrap();
    let val: Value = serde_json::from_str(&raw).unwrap();
    let errs = validate_snapshot(&val).unwrap_err();
    assert!(errs.iter().any(|e| e.path == "metadata.createdAt"));
    assert!(errs.iter().any(|e| e.path == "repositories[0].id"));

    // inconsistent identities
    let raw = std::fs::read_to_string(fixtures_dir.join("inconsistent_identities.json")).unwrap();
    let val: Value = serde_json::from_str(&raw).unwrap();
    let errs = validate_snapshot(&val).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.path == "repositories[1].id" && e.message.contains("duplicado"))
    );
    assert!(
        errs.iter()
            .any(|e| e.path == "metadata.totalRepositories" && e.message.contains("diverge"))
    );
}
