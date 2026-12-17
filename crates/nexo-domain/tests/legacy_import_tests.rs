#![recursion_limit = "256"]

use nexo_domain::legacy_import::import_legacy_snapshot;
use nexo_domain::validation::validate_snapshot;
use serde_json::{Value, json};

// Testes da importação/migração de snapshots 1.0 históricos (Etapa 1).
// Espelho TS: src/test/legacy-import.test.ts — mesmos casos, mesmos
// caminhos e mesmas descrições de normalização.

fn canonical_snapshot() -> Value {
    json!({
        "metadata": {
            "version": "1.0",
            "createdAt": "2026-11-01T12:00:00.000Z",
            "referenceDate": "2026-11-01T12:00:00.000Z",
            "authenticatedUser": "synthetic-tester",
            "totalRepositories": 1,
            "incompleteSync": false,
            "syncWarnings": []
        },
        "organizations": [{
            "id": 902,
            "login": "minimal-org",
            "description": null,
            "repositoryCount": 1
        }],
        "repositories": [{
            "id": 1003,
            "nodeId": "R_synth_1003",
            "name": "minimal-repo",
            "fullName": "minimal-org/minimal-repo",
            "owner": { "login": "minimal-org", "id": 902, "type": "Organization" },
            "isPrivate": true,
            "htmlUrl": "https://github.com/minimal-org/minimal-repo",
            "description": null,
            "fork": false,
            "createdAt": "2025-06-01T00:00:00.000Z",
            "updatedAt": "2026-10-01T00:00:00.000Z",
            "pushedAt": "2026-10-01T00:00:00.000Z",
            "sizeKb": 100,
            "stargazersCount": 0,
            "watchersCount": 0,
            "openIssuesCount": 0,
            "forksCount": 0,
            "primaryLanguage": null,
            "languages": { "Rust": 42000 },
            "archived": false,
            "disabled": false,
            "defaultBranch": "main",
            "affiliation": "owner",
            "treeSignals": {
                "hasTests": false,
                "testEvidence": [],
                "hasCI": true,
                "ciEvidence": [],
                "hasDocumentation": false,
                "documentationEvidence": [],
                "readmeFound": false,
                "contributingFound": false,
                "licenseFileFound": false,
                "packageJsonFound": false,
                "isEmptyRepo": false,
                "treeTruncated": false,
                "treeInspected": true
            }
        }],
        "relationships": [{
            "id": "rel_belongs_1003_902",
            "source": "1003",
            "target": "902",
            "sourceType": "repository",
            "targetType": "organization",
            "type": "belongs_to",
            "provenance": "automatic",
            "verified": true,
            "createdAt": "2025-06-01T00:00:00.000Z"
        }],
        "userAnnotations": {
            "schemaVersion": "1.0",
            "exportedAt": "2026-11-01T12:00:00.000Z",
            "authenticatedUser": "synthetic-tester",
            "manualRelationships": [],
            "deletedRelationships": [],
            "potentialAssessments": {
                "1003": {
                    "repositoryId": 1003,
                    "strategicValue": "high",
                    "commercialPotential": "viable",
                    "tags": [],
                    "updatedAt": "2026-11-01T12:00:00.000Z"
                }
            }
        }
    })
}

/// Legado sintético como texto JSON (preserva a notação float integral).
fn legacy_snapshot_value() -> Value {
    let mut legacy = canonical_snapshot();
    // Datas ingênuas (sem fuso) em vários pontos do contrato.
    legacy["metadata"]["createdAt"] = json!("2026-11-01T12:00:00");
    legacy["metadata"]["referenceDate"] = json!("2026-11-01T12:00:00.000");
    legacy["repositories"][0]["createdAt"] = json!("2025-06-01T00:00:00");
    legacy["repositories"][0]["pushedAt"] = json!("2026-10-01T00:00:00.500");
    legacy["relationships"][0]["createdAt"] = json!("2025-06-01T00:00:00");
    legacy["userAnnotations"]["exportedAt"] = json!("2026-11-01T12:00:00");
    legacy["userAnnotations"]["potentialAssessments"]["1003"]["updatedAt"] =
        json!("2026-11-01T12:00:00");
    // Coleções opcionais (e defaults booleanos) ausentes.
    legacy["metadata"]
        .as_object_mut()
        .unwrap()
        .remove("incompleteSync");
    legacy["metadata"]
        .as_object_mut()
        .unwrap()
        .remove("syncWarnings");
    legacy["repositories"][0]
        .as_object_mut()
        .unwrap()
        .remove("languages");
    let tree = legacy["repositories"][0]["treeSignals"]
        .as_object_mut()
        .unwrap();
    tree.remove("testEvidence");
    tree.remove("ciEvidence");
    tree.remove("documentationEvidence");
    tree.remove("packageJsonFound");
    tree.remove("isEmptyRepo");
    // Alias legado hasCi no lugar de hasCI.
    tree.insert("hasCi".into(), json!(true));
    tree.remove("hasCI");
    legacy["userAnnotations"]
        .as_object_mut()
        .unwrap()
        .remove("deletedRelationships");
    legacy["userAnnotations"]["potentialAssessments"]["1003"]
        .as_object_mut()
        .unwrap()
        .remove("tags");
    // Campo desconhecido de versão antiga da CLI.
    legacy["legacyExtra"] = json!("remover-com-registro");

    let text = serde_json::to_string_pretty(&legacy)
        .unwrap()
        .replace("\"totalRepositories\": 1", "\"totalRepositories\": 1.0")
        .replace("\"sizeKb\": 100", "\"sizeKb\": 100.0")
        .replace("\"repositoryCount\": 1", "\"repositoryCount\": 1e0");
    serde_json::from_str(&text).unwrap()
}

#[test]
fn importa_legado_sintetico_sem_perda_silenciosa() {
    let legacy = legacy_snapshot_value();
    let before = legacy.clone();
    let imported = import_legacy_snapshot(&legacy).expect("legado sintético deve importar");
    assert_eq!(legacy, before, "entrada não pode ser mutada");

    let snapshot = &imported.snapshot;
    assert_eq!(snapshot.metadata.created_at, "2026-11-01T12:00:00Z");
    assert_eq!(snapshot.metadata.reference_date, "2026-11-01T12:00:00.000Z");
    assert_eq!(snapshot.repositories[0].created_at, "2025-06-01T00:00:00Z");
    assert_eq!(
        snapshot.repositories[0].pushed_at,
        "2026-10-01T00:00:00.500Z"
    );
    assert_eq!(snapshot.relationships[0].created_at, "2025-06-01T00:00:00Z");
    assert_eq!(
        snapshot.user_annotations.as_ref().unwrap().exported_at,
        "2026-11-01T12:00:00Z"
    );
    assert_eq!(snapshot.metadata.total_repositories, 1);
    assert_eq!(snapshot.repositories[0].size_kb, 100);
    assert!(snapshot.metadata.sync_warnings.is_empty());
    assert!(!snapshot.metadata.incomplete_sync);
    assert!(snapshot.repositories[0].languages.is_empty());
    assert!(
        snapshot.repositories[0]
            .tree_signals
            .test_evidence
            .is_empty()
    );
    assert!(snapshot.repositories[0].tree_signals.has_ci);
    assert!(
        snapshot
            .user_annotations
            .as_ref()
            .unwrap()
            .deleted_relationships
            .is_empty()
    );
    assert!(
        snapshot
            .user_annotations
            .as_ref()
            .unwrap()
            .potential_assessments["1003"]
            .tags
            .is_empty()
    );

    let paths: Vec<&str> = imported
        .normalizations
        .iter()
        .map(|n| n.path.as_str())
        .collect();
    assert!(!paths.is_empty());
    for expected in [
        "legacyExtra",
        "metadata.createdAt",
        "metadata.referenceDate",
        "metadata.totalRepositories",
        "metadata.incompleteSync",
        "metadata.syncWarnings",
        "repositories[0].createdAt",
        "repositories[0].pushedAt",
        "repositories[0].sizeKb",
        "repositories[0].languages",
        "repositories[0].treeSignals.testEvidence",
        "repositories[0].treeSignals.ciEvidence",
        "repositories[0].treeSignals.documentationEvidence",
        "repositories[0].treeSignals.hasCI",
        "repositories[0].treeSignals.packageJsonFound",
        "repositories[0].treeSignals.isEmptyRepo",
        "organizations[0].repositoryCount",
        "relationships[0].createdAt",
        "userAnnotations.exportedAt",
        "userAnnotations.deletedRelationships",
        "userAnnotations.potentialAssessments.1003.tags",
        "userAnnotations.potentialAssessments.1003.updatedAt",
    ] {
        assert!(
            paths.contains(&expected),
            "normalização ausente: {expected} em {paths:?}"
        );
    }
    let description = |path: &str| {
        imported
            .normalizations
            .iter()
            .find(|n| n.path == path)
            .map(|n| n.description.as_str())
            .unwrap_or("")
    };
    assert!(description("metadata.createdAt").contains("UTC"));
    assert!(description("metadata.totalRepositories").contains("float integral"));
    assert!(description("repositories[0].treeSignals.hasCI").contains("hasCi"));
    assert!(description("metadata.syncWarnings").contains("default"));

    // O resultado é um snapshot canônico: passa na validação estrita.
    let serialized = serde_json::to_value(snapshot).unwrap();
    assert!(validate_snapshot(&serialized).is_ok());
    assert!(serialized.get("legacyExtra").is_none());
}

#[test]
fn snapshot_canonico_importa_com_zero_normalizacoes() {
    let canonical = canonical_snapshot();
    let imported = import_legacy_snapshot(&canonical).expect("canônico deve importar");
    assert_eq!(imported.normalizations, Vec::new());
    assert_eq!(serde_json::to_value(&imported.snapshot).unwrap(), canonical);
}

#[test]
fn rejeita_legado_irrecuperavel_com_erro_tipado() {
    type Mutator = Box<dyn Fn(&mut Value)>;
    let cases: Vec<(&str, Mutator)> = vec![
        (
            "metadata.createdAt",
            Box::new(|v| v["metadata"]["createdAt"] = json!("01/11/2026")),
        ),
        (
            "metadata.createdAt",
            Box::new(|v| v["metadata"]["createdAt"] = json!("Nov 1 2026")),
        ),
        (
            "metadata.createdAt",
            Box::new(|v| v["metadata"]["createdAt"] = json!("2026-11-01 12:00:00")),
        ),
        (
            "metadata.createdAt",
            Box::new(|v| v["metadata"]["createdAt"] = json!("2026-11-01t12:00:00z")),
        ),
        (
            "repositories[0].sizeKb",
            Box::new(|v| v["repositories"][0]["sizeKb"] = json!(100.5)),
        ),
        (
            "repositories[0].id",
            Box::new(|v| v["repositories"][0]["id"] = json!(0)),
        ),
        (
            "repositories[0].id",
            Box::new(|v| {
                v["repositories"][0].as_object_mut().unwrap().remove("id");
            }),
        ),
        (
            "metadata.version",
            Box::new(|v| v["metadata"]["version"] = json!("2.0")),
        ),
        (
            "repositories[0].treeSignals.hasCI",
            Box::new(|v| v["repositories"][0]["treeSignals"]["hasCi"] = json!(false)),
        ),
    ];
    for (path, mutate) in cases {
        let mut v = canonical_snapshot();
        mutate(&mut v);
        let errors = import_legacy_snapshot(&v).expect_err("legado irrecuperável deve falhar");
        assert!(
            errors.iter().any(|e| e.path == path),
            "esperado erro em {path}, obtido {errors:?}"
        );
    }
}

#[test]
fn validacao_estrita_continua_rejeitando_data_ingenua() {
    let mut v = canonical_snapshot();
    v["metadata"]["createdAt"] = json!("2026-11-01T12:00:00");
    assert!(validate_snapshot(&v).is_err());
    // ...mas a importação legada explícita aceita normalizando.
    assert!(import_legacy_snapshot(&v).is_ok());
}

#[test]
fn relatorio_legado_completo_identico_ao_fixture_compartilhado() {
    // Mesmo fixture e mesmo relatório esperado do espelho TS
    // (src/test/legacy-import.test.ts): ordem, contagem e descrições exatas,
    // incluindo forma canônica de float integral (1e0 -> "1.0 -> 1") e o
    // valor removido de campos desconhecidos serializado canonicamente.
    let text = std::fs::read_to_string("../../fixtures/legacy/legacy_snapshot_1_0.json")
        .expect("fixture legado compartilhado");
    let value: Value = serde_json::from_str(&text).unwrap();
    let imported = import_legacy_snapshot(&value).expect("fixture legado deve importar");
    let expected: Value = serde_json::from_str(
        &std::fs::read_to_string("../../fixtures/legacy/legacy_snapshot_1_0.normalizations.json")
            .expect("relatório esperado compartilhado"),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(&imported.normalizations).unwrap(),
        expected,
        "relatório de normalizações deve ser idêntico ao pinado (TS×Rust)"
    );
}

#[test]
fn hasci_igualdade_por_valor_json() {
    // hasCI=1 e hasCi=1.0 são o mesmo valor JSON: alias removido sem erro de
    // conflito; a validação estrita rejeita o não-booleano nos dois lados.
    let text = serde_json::to_string(&canonical_snapshot())
        .unwrap()
        .replace("\"hasCI\":true", "\"hasCI\":1,\"hasCi\":1.0");
    let value: Value = serde_json::from_str(&text).unwrap();
    let errors = import_legacy_snapshot(&value).expect_err("hasCI não-booleano deve falhar");
    assert!(
        errors.iter().all(|e| !e.message.contains("divergentes")),
        "1 e 1.0 são o mesmo valor JSON, sem conflito: {errors:?}"
    );
    assert!(
        errors
            .iter()
            .any(|e| e.path == "repositories[0].treeSignals.hasCI"),
        "esperado erro tipado em hasCI: {errors:?}"
    );
}
