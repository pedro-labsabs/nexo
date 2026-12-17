//! Testes de regressão das correções da revisão da issue #12 (paridade TS/Rust).
use nexo_domain::annotations::{UserAnnotations, is_valid_date, merge_user_annotations};
use nexo_domain::indicators::{IndicatorStatus, compute_indicators};
use nexo_domain::model::{Repository, Snapshot};
use nexo_domain::relations::extract_explicit_relationships;
use nexo_domain::validation::{validate_annotations, validate_snapshot};
use serde_json::{Value, json};
use std::collections::HashMap;

fn fixture() -> Value {
    let raw = std::fs::read_to_string("../../fixtures/domain/valid_complete_snapshot.json")
        .expect("fixture");
    serde_json::from_str(&raw).unwrap()
}

fn repo() -> Repository {
    serde_json::from_value(fixture()["repositories"][0].clone()).unwrap()
}

#[test]
fn invalid_reference_date_recency_is_unknown_not_passed() {
    let ind = compute_indicators(&repo(), "data-invalida");
    assert_eq!(ind.activity_recency.status, IndicatorStatus::Unknown);
    assert_eq!(ind.activity_recency.score, 0);
}

#[test]
fn unicode_description_counts_utf16_units_like_typescript() {
    let mut r = fixture()["repositories"][0].clone();
    r["description"] = json!("áéí"); // 3 unidades UTF-16, 6 bytes UTF-8
    r["treeSignals"]["readmeFound"] = json!(false);
    r["treeSignals"]["hasDocumentation"] = json!(false);
    r["treeSignals"]["documentationEvidence"] = json!([]);
    r["treeSignals"]["contributingFound"] = json!(false);
    r["treeSignals"]["licenseFileFound"] = json!(false);
    let repo: Repository = serde_json::from_value(r).unwrap();
    let ind = compute_indicators(&repo, "2026-11-01T12:00:00.000Z");
    assert_eq!(ind.documentation.score, 0);
}

#[test]
fn empty_inspection_error_becomes_null_in_inputs() {
    let mut r = fixture()["repositories"][0].clone();
    r["treeSignals"]["treeInspected"] = json!(false);
    r["treeSignals"]["inspectionError"] = json!("");
    let repo: Repository = serde_json::from_value(r).unwrap();
    let ind = compute_indicators(&repo, "2026-11-01T12:00:00.000Z");
    assert_eq!(
        ind.test_infrastructure.inputs["inspectionError"],
        Value::Null
    );
}

#[test]
fn date_grammar_is_strict_rfc3339_or_date_only() {
    assert!(is_valid_date("2026-11-01T12:00:00.000Z"));
    assert!(is_valid_date("2026-11-01T12:00:00-04:00"));
    assert!(is_valid_date("2026-11-01")); // somente data, UTC
    assert!(!is_valid_date("2026-11-01T12:00:00")); // naive: rejeitado
    assert!(!is_valid_date("Nov 1 2026"));
    assert!(!is_valid_date("2026/11/01"));
    assert!(!is_valid_date("2026-13-01"));
    assert!(!is_valid_date("2026-11-01 12:00:00Z"));
    assert!(!is_valid_date("2026-11-01t12:00:00z"));
    assert!(!is_valid_date("2026-11-01T12:00:60Z"));
    assert!(is_valid_date("0099-01-01"));
    assert!(!is_valid_date(""));
}

#[test]
fn validation_rejects_null_where_contract_is_optional_or_required() {
    let base = fixture();
    for mutate in [
        |v: &mut Value| v["userAnnotations"] = Value::Null,
        |v: &mut Value| v["repositories"][0]["indicators"] = Value::Null,
        |v: &mut Value| v["repositories"][0]["treeSignals"]["readmePath"] = Value::Null,
        |v: &mut Value| v["organizations"][0]["name"] = Value::Null,
    ] {
        let mut v = base.clone();
        mutate(&mut v);
        assert!(validate_snapshot(&v).is_err(), "deveria rejeitar: {v}");
    }
    // Coleções de anotações null são rejeitadas (ausentes usam default).
    let ann = json!({
        "schemaVersion": "1.0",
        "exportedAt": "2026-11-01T12:00:00.000Z",
        "manualRelationships": null
    });
    assert!(validate_annotations(&ann).is_err());
}

#[test]
fn validation_requires_nullable_fields_present() {
    let base = fixture();
    for field in ["description", "primaryLanguage"] {
        let mut v = base.clone();
        v["repositories"][0].as_object_mut().unwrap().remove(field);
        assert!(validate_snapshot(&v).is_err(), "ausência de {field}");
    }
    let mut v = base;
    v["organizations"][0]
        .as_object_mut()
        .unwrap()
        .remove("description");
    assert!(validate_snapshot(&v).is_err());
}

#[test]
fn validation_strict_numbers_with_typed_paths() {
    let base = fixture();
    type Mutator = Box<dyn Fn(&mut Value)>;
    let cases: Vec<(Mutator, &str)> = vec![
        (
            Box::new(|v: &mut Value| v["repositories"][0]["sizeKb"] = json!(-1)),
            "repositories[0].sizeKb",
        ),
        (
            Box::new(|v: &mut Value| v["repositories"][0]["languages"] = json!({"Rust": 1.5})),
            "repositories[0].languages.Rust",
        ),
        (
            Box::new(|v: &mut Value| {
                v["repositories"][0]["indicators"] = json!({"overallQualityScore": 85.5})
            }),
            "repositories[0].indicators.overallQualityScore",
        ),
        (
            Box::new(|v: &mut Value| v["repositories"][0]["name"] = json!("   ")),
            "repositories[0].name",
        ),
        (
            Box::new(|v: &mut Value| v["metadata"]["authenticatedUser"] = json!("")),
            "metadata.authenticatedUser",
        ),
    ];
    for (mutate, path) in cases {
        let mut v = base.clone();
        mutate(&mut v);
        let errs = validate_snapshot(&v).unwrap_err();
        assert!(
            errs.iter().any(|e| e.path == path),
            "esperado erro em {path}, obtido {errs:?}"
        );
        assert!(
            errs.iter().all(|e| !e.path.is_empty()),
            "path genérico: {errs:?}"
        );
    }
    // IDs de organização duplicados
    let mut v = base;
    let org = v["organizations"][0].clone();
    v["organizations"].as_array_mut().unwrap().push(org);
    let errs = validate_snapshot(&v).unwrap_err();
    assert!(errs.iter().any(|e| e.path == "organizations[1].id"));
}

#[test]
fn round_trip_does_not_add_absent_optional_fields_and_is_idempotent() {
    let snap: Snapshot = validate_snapshot(&fixture()).unwrap();
    let once = serde_json::to_value(&snap).unwrap();
    let snap2: Snapshot = validate_snapshot(&once).unwrap();
    let twice = serde_json::to_value(&snap2).unwrap();
    assert_eq!(once, twice);
    // readmePath/inspectionError ausentes na fixture não podem surgir como null.
    let ts = &once["repositories"][0]["treeSignals"];
    assert!(ts.get("inspectionError").is_none(), "{ts}");
    // description presente (string ou null) permanece presente.
    assert!(once["repositories"][0].get("description").is_some());
}

#[test]
fn merge_output_order_is_deterministic() {
    let local: UserAnnotations = serde_json::from_value(json!({
        "schemaVersion": "1.0",
        "exportedAt": "2026-11-01T12:00:00.000Z",
        "authenticatedUser": "",
        "manualRelationships": [
            {"id":"r2","source":"2","target":"1","type":"custom","provenance":"manual","verified":false,"sourceType":"repository","targetType":"repository","createdAt":"2026-10-01T00:00:00.000Z"},
            {"id":"r1","source":"1","target":"2","type":"custom","provenance":"manual","verified":false,"sourceType":"repository","targetType":"repository","createdAt":"2026-10-01T00:00:00.000Z"}
        ],
        "deletedRelationships": [],
        "potentialAssessments": {
            "10": {"repositoryId":10,"strategicValue":"low","commercialPotential":"none","updatedAt":"2026-10-01T00:00:00.000Z"},
            "2": {"repositoryId":2,"strategicValue":"low","commercialPotential":"none","updatedAt":"2026-10-01T00:00:00.000Z"}
        }
    }))
    .unwrap();
    let incoming: UserAnnotations = serde_json::from_value(json!({
        "schemaVersion": "1.0",
        "exportedAt": "2026-11-01T12:00:00.000Z",
        "authenticatedUser": "synthetic-tester",
        "manualRelationships": [],
        "deletedRelationships": [],
        "potentialAssessments": {}
    }))
    .unwrap();
    let merged = merge_user_annotations(&local, &incoming, Some("2026-11-01T12:00:00.000Z"));
    let ids: Vec<&str> = merged
        .manual_relationships
        .iter()
        .map(|r| r.id.as_str())
        .collect();
    assert_eq!(ids, vec!["r1", "r2"]); // ordenado por chave lógica
    assert_eq!(
        merged.authenticated_user.as_deref(),
        Some("synthetic-tester")
    );
    let serialized = serde_json::to_string(&merged).unwrap();
    let pos2 = serialized.find("\"2\":").unwrap();
    let pos10 = serialized.find("\"10\":").unwrap();
    assert!(pos2 < pos10, "assessments em ordem numérica: {serialized}");
}

#[test]
fn relations_dedup_duplicate_full_name_and_deterministic_created_at() {
    let mut v = fixture();
    // Duplica o repo 1002 com mesmo fullName e id distinto; README de 1001 cita o fullName.
    let mut dup = v["repositories"][1].clone();
    let target_full = dup["fullName"].as_str().unwrap().to_string();
    dup["id"] = json!(9999);
    v["repositories"].as_array_mut().unwrap().push(dup);
    v["metadata"]["totalRepositories"] = json!(3);
    let snap: Snapshot = validate_snapshot(&v).unwrap();
    let mut readme = HashMap::new();
    readme.insert(
        snap.repositories[0].id,
        format!("veja https://github.com/{target_full} para detalhes"),
    );
    let extracted = extract_explicit_relationships(
        &snap.repositories,
        &snap.organizations,
        &readme,
        &HashMap::new(),
    );
    let refs: Vec<_> = extracted
        .iter()
        .filter(|r| r.type_.as_str() == "references")
        .collect();
    assert_eq!(refs.len(), 1, "sem arestas duplicadas: {extracted:?}");
}

#[test]
fn integral_floats_and_safe_integer_ceiling_match_typescript() {
    let mut v = fixture();
    v["repositories"][0]["sizeKb"] = json!(5.0);
    assert!(
        validate_snapshot(&v).is_ok(),
        "5.0 integral é aceito nos dois"
    );
    let mut v = fixture();
    v["repositories"][0]["id"] = json!(9007199254740992u64);
    assert!(
        validate_snapshot(&v).is_err(),
        "acima de 2^53-1 é rejeitado nos dois"
    );
    // Escore float integral (85.0) é inteiro no TS: aceito; 85.5 rejeitado.
    let raw = std::fs::read_to_string("../../fixtures/domain/precomputed_indicators.json")
        .expect("fixture");
    let mut v: Value = serde_json::from_str(&raw).unwrap();
    v["repositories"][0]["indicators"]["testInfrastructure"]["score"] = json!(85.0);
    v["repositories"][0]["indicators"]["overallQualityScore"] = json!(85.0);
    assert!(
        validate_snapshot(&v).is_ok(),
        "escore 85.0 integral é aceito nos dois"
    );
    v["repositories"][0]["indicators"]["testInfrastructure"]["score"] = json!(85.5);
    assert!(
        validate_snapshot(&v).is_err(),
        "escore 85.5 é rejeitado nos dois"
    );
    // hasCI + hasCi simultâneos: canônico vence, sem erro genérico.
    let mut v = fixture();
    v["repositories"][0]["treeSignals"]["hasCi"] = json!(false);
    let snap = validate_snapshot(&v).expect("hasCI+hasCi aceito");
    assert!(snap.repositories[0].tree_signals.has_ci);
}
