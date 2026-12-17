//! Snapshot 1.1 com parentId/sourceId numéricos (ADR 0004). Espelho TS:
//! `src/test/snapshot-1-1.test.ts` — mesmos casos e mensagens.

use nexo_domain::legacy_import::import_legacy_snapshot;
use nexo_domain::relations::{RelationType, extract_explicit_relationships};
use nexo_domain::validation::validate_snapshot;
use serde_json::{Value, json};
use std::collections::HashMap;

fn repo(id: u64, full_name: &str, extra: Value) -> Value {
    let (owner_login, name) = full_name.split_once('/').unwrap();
    let mut value = json!({
        "id": id,
        "nodeId": format!("R_synth_{id}"),
        "name": name,
        "fullName": full_name,
        "owner": { "login": owner_login, "id": 900, "type": "Organization" },
        "isPrivate": false,
        "htmlUrl": format!("https://github.com/{full_name}"),
        "description": null,
        "fork": false,
        "createdAt": "2025-01-01T00:00:00.000Z",
        "updatedAt": "2026-10-20T00:00:00.000Z",
        "pushedAt": "2026-10-20T00:00:00.000Z",
        "sizeKb": 100,
        "stargazersCount": 0,
        "watchersCount": 0,
        "openIssuesCount": 0,
        "forksCount": 0,
        "primaryLanguage": "TypeScript",
        "languages": {},
        "archived": false,
        "disabled": false,
        "defaultBranch": "main",
        "affiliation": "owner",
        "treeSignals": {
            "hasTests": false,
            "testEvidence": [],
            "hasCI": false,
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
    });
    if let (Value::Object(base), Value::Object(extra)) = (&mut value, extra) {
        base.extend(extra);
    }
    value
}

fn snapshot(version: &str, repositories: Vec<Value>) -> Value {
    json!({
        "metadata": {
            "version": version,
            "createdAt": "2026-11-01T12:00:00.000Z",
            "referenceDate": "2026-11-01T12:00:00.000Z",
            "authenticatedUser": "synthetic-tester",
            "totalRepositories": repositories.len(),
            "incompleteSync": false,
            "syncWarnings": []
        },
        "organizations": [],
        "repositories": repositories,
        "relationships": []
    })
}

/// Cadeia A(100) <- B(200) <- C(300) em 1.1.
fn chain_11() -> Value {
    snapshot(
        "1.1",
        vec![
            repo(
                100,
                "org-a/raiz",
                json!({"parentId": null, "sourceId": null}),
            ),
            repo(
                200,
                "org-b/meio",
                json!({"fork": true, "parentId": 100, "sourceId": 100}),
            ),
            repo(
                300,
                "org-c/ponta",
                json!({"fork": true, "parentId": 200, "sourceId": 100}),
            ),
        ],
    )
}

fn errors_of(value: &Value) -> Vec<String> {
    validate_snapshot(value)
        .unwrap_err()
        .iter()
        .map(|e| format!("{}: {}", e.path, e.message))
        .collect()
}

fn fork_edges(value: &Value) -> Vec<String> {
    let snap = validate_snapshot(value).expect("snapshot válido");
    extract_explicit_relationships(
        &snap.repositories,
        &snap.organizations,
        &HashMap::new(),
        &HashMap::new(),
    )
    .iter()
    .filter(|r| r.type_ == RelationType::ForkOf)
    .map(|r| format!("{}->{}", r.source, r.target))
    .collect()
}

#[test]
fn accepts_valid_1_1_with_and_without_parent_and_rejects_other_versions() {
    assert!(validate_snapshot(&chain_11()).is_ok());
    let sem_pai = snapshot(
        "1.1",
        vec![
            repo(
                100,
                "org-a/raiz",
                json!({"parentId": null, "sourceId": null}),
            ),
            repo(
                200,
                "org-b/orfao",
                json!({"fork": true, "parentId": null, "sourceId": null}),
            ),
        ],
    );
    assert!(validate_snapshot(&sem_pai).is_ok());
    for v in ["1.2", "2.0", ""] {
        let errs = errors_of(&snapshot(v, vec![]));
        assert!(
            errs.contains(&format!(
                "metadata.version: versão incompatível do schema: esperado 1.0 ou 1.1, encontrado {v}"
            )),
            "versão {v}: {errs:?}"
        );
    }
}

#[test]
fn fork_of_fork_chain_only_immediate_edges() {
    assert_eq!(fork_edges(&chain_11()), vec!["200->100", "300->200"]);
    let snap = validate_snapshot(&chain_11()).unwrap();
    let rels = extract_explicit_relationships(
        &snap.repositories,
        &snap.organizations,
        &HashMap::new(),
        &HashMap::new(),
    );
    let ponta = rels.iter().find(|r| r.id == "rel_fork_300_200").unwrap();
    assert!(
        ponta
            .evidence
            .as_deref()
            .unwrap()
            .contains("parentId explícito 200")
    );
}

#[test]
fn renamed_repository_keeps_fork_of_by_id() {
    let mut snap = chain_11();
    snap["repositories"][2]["name"] = json!("ponta-renomeada");
    snap["repositories"][2]["fullName"] = json!("org-c/ponta-renomeada");
    snap["repositories"][1]["name"] = json!("meio-renomeado");
    snap["repositories"][1]["fullName"] = json!("org-b/meio-renomeado");
    assert_eq!(fork_edges(&snap), vec!["200->100", "300->200"]);
}

#[test]
fn transfer_between_orgs_keeps_fork_of_by_id() {
    let mut snap = chain_11();
    snap["repositories"][2]["owner"] =
        json!({"login": "outra-org", "id": 901, "type": "Organization"});
    snap["repositories"][2]["fullName"] = json!("outra-org/ponta");
    assert_eq!(fork_edges(&snap), vec!["200->100", "300->200"]);
}

#[test]
fn absent_parent_yields_no_fork_of_never_via_source() {
    let snap = snapshot(
        "1.1",
        vec![
            repo(
                100,
                "org-a/raiz",
                json!({"parentId": null, "sourceId": null}),
            ),
            repo(
                300,
                "org-c/ponta",
                json!({"fork": true, "parentId": 999, "sourceId": 100}),
            ),
        ],
    );
    assert_eq!(fork_edges(&snap), Vec::<String>::new());
}

#[test]
fn legacy_1_0_reads_without_invented_fork_of_and_round_trips_without_new_fields() {
    let snap = snapshot(
        "1.0",
        vec![
            repo(100, "org-a/raiz", json!({})),
            repo(200, "org-b/fork-legado", json!({"fork": true})),
        ],
    );
    let parsed = validate_snapshot(&snap).expect("1.0 válido");
    assert_eq!(parsed.repositories[1].parent_id, None);
    assert_eq!(parsed.repositories[1].source_id, None);
    assert_eq!(fork_edges(&snap), Vec::<String>::new());
    let serialized = serde_json::to_value(&parsed).unwrap();
    assert!(serialized["repositories"][0].get("parentId").is_none());
    assert!(serialized["repositories"][1].get("sourceId").is_none());
    let again = validate_snapshot(&serialized).expect("round-trip 1.0 válido");
    assert_eq!(serde_json::to_value(&again).unwrap(), serialized);
}

#[test]
fn serialization_1_1_explicit_null_and_idempotent_round_trip() {
    let parsed = validate_snapshot(&chain_11()).unwrap();
    let serialized = serde_json::to_value(&parsed).unwrap();
    assert_eq!(serialized["repositories"][0]["parentId"], Value::Null);
    assert_eq!(serialized["repositories"][0]["sourceId"], Value::Null);
    assert_eq!(serialized["repositories"][2]["parentId"], json!(200));
    assert_eq!(serialized["repositories"][2]["sourceId"], json!(100));
    let again = validate_snapshot(&serialized).expect("round-trip 1.1 válido");
    assert_eq!(serde_json::to_value(&again).unwrap(), serialized);
}

#[test]
fn missing_parent_or_source_in_1_1_is_typed_error() {
    let snap = snapshot(
        "1.1",
        vec![repo(100, "org-a/raiz", json!({"sourceId": null}))],
    );
    assert!(
        errors_of(&snap)
            .contains(&"repositories[0].parentId: campo obrigatório ausente".to_string())
    );
    let snap = snapshot(
        "1.1",
        vec![repo(100, "org-a/raiz", json!({"parentId": null}))],
    );
    assert!(
        errors_of(&snap)
            .contains(&"repositories[0].sourceId: campo obrigatório ausente".to_string())
    );
}

#[test]
fn parent_fields_present_in_1_0_are_typed_errors() {
    let snap = snapshot(
        "1.0",
        vec![repo(
            100,
            "org-a/raiz",
            json!({"parentId": null, "sourceId": 100}),
        )],
    );
    let errs = errors_of(&snap);
    assert!(errs.contains(
        &"repositories[0].parentId: parentId não é permitido no snapshot 1.0 (campo introduzido na versão 1.1)"
            .to_string()
    ));
    assert!(errs.contains(
        &"repositories[0].sourceId: sourceId não é permitido no snapshot 1.0 (campo introduzido na versão 1.1)"
            .to_string()
    ));
}

#[test]
fn self_reference_non_fork_and_source_without_parent_rejected() {
    let self_ref = snapshot(
        "1.1",
        vec![repo(
            100,
            "org-a/raiz",
            json!({"fork": true, "parentId": 100, "sourceId": null}),
        )],
    );
    assert!(
        errors_of(&self_ref).contains(
            &"repositories[0].parentId: parentId não pode referenciar o próprio repositório"
                .to_string()
        )
    );
    let self_source = snapshot(
        "1.1",
        vec![repo(
            100,
            "org-a/raiz",
            json!({"fork": true, "parentId": 50, "sourceId": 100}),
        )],
    );
    assert!(
        errors_of(&self_source).contains(
            &"repositories[0].sourceId: sourceId não pode referenciar o próprio repositório"
                .to_string()
        )
    );
    let nao_fork = snapshot(
        "1.1",
        vec![repo(
            100,
            "org-a/raiz",
            json!({"fork": false, "parentId": 50, "sourceId": 50}),
        )],
    );
    let errs = errors_of(&nao_fork);
    assert!(
        errs.contains(&"repositories[0].parentId: parentId não-nulo exige fork=true".to_string())
    );
    assert!(
        errs.contains(&"repositories[0].sourceId: sourceId não-nulo exige fork=true".to_string())
    );
    let sem_pai = snapshot(
        "1.1",
        vec![repo(
            100,
            "org-a/raiz",
            json!({"fork": true, "parentId": null, "sourceId": 50}),
        )],
    );
    assert!(errors_of(&sem_pai).contains(
        &"repositories[0].sourceId: sourceId não-nulo exige parentId não-nulo".to_string()
    ));
}

#[test]
fn invalid_parent_id_values_rejected_integral_float_accepted() {
    for bad in [
        json!(0),
        json!(-1),
        json!(1.5),
        json!(9007199254740992u64),
        json!("100"),
        json!(true),
    ] {
        let snap = snapshot(
            "1.1",
            vec![repo(
                100,
                "org-a/raiz",
                json!({"fork": true, "parentId": bad, "sourceId": null}),
            )],
        );
        assert!(
            errors_of(&snap).contains(&"repositories[0].parentId: ID inválido".to_string()),
            "valor {bad}"
        );
    }
    // Float integral em JSON (50.0): mesma leitura do JSON.parse do TS.
    let text = serde_json::to_string(&snapshot(
        "1.1",
        vec![repo(
            100,
            "org-a/raiz",
            json!({"fork": true, "parentId": 50, "sourceId": 50}),
        )],
    ))
    .unwrap()
    .replace("\"parentId\":50", "\"parentId\":50.0")
    .replace("\"sourceId\":50", "\"sourceId\":50.0");
    let value: Value = serde_json::from_str(&text).unwrap();
    let parsed = validate_snapshot(&value).expect("float integral aceito");
    assert_eq!(parsed.repositories[0].parent_id, Some(50));
}

#[test]
fn duplicate_identities_still_rejected_in_1_1() {
    let snap = snapshot(
        "1.1",
        vec![
            repo(
                100,
                "org-a/raiz",
                json!({"parentId": null, "sourceId": null}),
            ),
            repo(
                100,
                "org-a/copia",
                json!({"parentId": null, "sourceId": null}),
            ),
        ],
    );
    assert!(
        errors_of(&snap)
            .contains(&"repositories[1].id: ID de repositório duplicado: 100".to_string())
    );
}

#[test]
fn legacy_import_accepts_canonical_1_1_and_never_invents_parent_for_1_0() {
    let imported = import_legacy_snapshot(&chain_11()).expect("1.1 canônico importa");
    assert!(
        imported.normalizations.is_empty(),
        "{:?}",
        imported.normalizations
    );
    assert_eq!(imported.snapshot.repositories[2].parent_id, Some(200));

    let legacy = snapshot("1.0", vec![repo(100, "org-a/raiz", json!({}))]);
    let imported = import_legacy_snapshot(&legacy).expect("1.0 importa");
    assert_eq!(imported.snapshot.repositories[0].parent_id, None);
    let serialized = serde_json::to_value(&imported.snapshot).unwrap();
    assert!(serialized["repositories"][0].get("parentId").is_none());

    // 1.0 com parentId não é removido silenciosamente: erro tipado.
    let bad = snapshot(
        "1.0",
        vec![repo(100, "org-a/raiz", json!({"parentId": null}))],
    );
    let errs = import_legacy_snapshot(&bad).unwrap_err();
    assert!(errs.iter().any(|e| e.path == "repositories[0].parentId"));
}
