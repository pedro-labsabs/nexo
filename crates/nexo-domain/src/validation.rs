use crate::annotations::{UserAnnotations, is_valid_date};
use crate::model::Snapshot;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;

/// Detalhe estruturado de erro de validação com caminho exato do campo e mensagem descritiva.
/// A gramática de caminhos e as mensagens são idênticas às do validador TypeScript
/// (`src/shared/validation.ts`), para paridade verificável de erros.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationErrorDetail {
    pub path: String,
    pub message: String,
}

impl std::fmt::Display for ValidationErrorDetail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}

type Errors = Vec<ValidationErrorDetail>;

fn err(errors: &mut Errors, path: String, message: &str) {
    errors.push(ValidationErrorDetail {
        path,
        message: message.to_string(),
    });
}

fn build_path(prefix: &str, field: &str) -> String {
    if prefix.is_empty() {
        field.to_string()
    } else {
        format!("{}.{}", prefix, field)
    }
}

/// Campo obrigatório presente e não-nulo; registra erro e retorna None caso contrário.
fn required<'a>(
    obj: &'a Map<String, Value>,
    field: &str,
    path: &str,
    errors: &mut Errors,
) -> Option<&'a Value> {
    match obj.get(field) {
        None | Some(Value::Null) => {
            err(errors, path.to_string(), "campo obrigatório ausente");
            None
        }
        Some(v) => Some(v),
    }
}

fn req_string(obj: &Map<String, Value>, field: &str, path: &str, errors: &mut Errors) {
    if let Some(v) = required(obj, field, path, errors)
        && !v.is_string()
    {
        err(errors, path.to_string(), "esperada string");
    }
}

fn req_nonempty_string(obj: &Map<String, Value>, field: &str, path: &str, errors: &mut Errors) {
    match obj.get(field) {
        Some(Value::String(s))
            if !s
                .trim_matches(|c: char| (c.is_whitespace() && c != '\u{0085}') || c == '\u{feff}')
                .is_empty() => {}
        _ => err(errors, path.to_string(), "campo obrigatório ausente"),
    }
}

/// Campo opcional: ausente é aceito; `null` é rejeitado (contrato 1.0 distingue os dois).
fn opt_string(obj: &Map<String, Value>, field: &str, path: &str, errors: &mut Errors) {
    match obj.get(field) {
        None => {}
        Some(Value::String(_)) => {}
        Some(_) => err(errors, path.to_string(), "esperada string"),
    }
}

/// Campo obrigatório e anulável: deve estar presente, como string ou null.
fn req_nullable_string(obj: &Map<String, Value>, field: &str, path: &str, errors: &mut Errors) {
    match obj.get(field) {
        None => err(errors, path.to_string(), "campo obrigatório ausente"),
        Some(Value::Null) | Some(Value::String(_)) => {}
        Some(_) => err(errors, path.to_string(), "esperada string ou null"),
    }
}

fn req_bool(obj: &Map<String, Value>, field: &str, path: &str, errors: &mut Errors) {
    if let Some(v) = required(obj, field, path, errors)
        && !v.is_boolean()
    {
        err(errors, path.to_string(), "esperado booleano");
    }
}

fn opt_bool(obj: &Map<String, Value>, field: &str, path: &str, errors: &mut Errors) {
    match obj.get(field) {
        None => {}
        Some(Value::Bool(_)) => {}
        Some(_) => err(errors, path.to_string(), "esperado booleano"),
    }
}

/// Teto numérico do contrato: maior inteiro seguro do JS (2^53 - 1).
/// Acima disso o TS perde precisão; os dois lados rejeitam.
pub const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

fn as_contract_int(v: &Value) -> Option<u64> {
    if let Some(n) = v.as_u64() {
        return (n <= MAX_SAFE_INTEGER).then_some(n);
    }
    // Float integral em JSON (5.0, 1e2): o JSON.parse do TS o lê como inteiro.
    let f = v.as_f64()?;
    if f.fract() == 0.0 && f >= 0.0 && f <= MAX_SAFE_INTEGER as f64 {
        Some(f as u64)
    } else {
        None
    }
}

fn req_nonneg_int(
    obj: &Map<String, Value>,
    field: &str,
    path: &str,
    errors: &mut Errors,
) -> Option<u64> {
    let v = required(obj, field, path, errors)?;
    match as_contract_int(v) {
        Some(n) => Some(n),
        None => {
            err(errors, path.to_string(), "número inteiro esperado");
            None
        }
    }
}

fn req_positive_id(
    obj: &Map<String, Value>,
    field: &str,
    path: &str,
    errors: &mut Errors,
) -> Option<u64> {
    match obj.get(field) {
        None => {
            err(errors, path.to_string(), "campo obrigatório ausente");
            None
        }
        Some(v) => match as_contract_int(v) {
            Some(id) if id > 0 => Some(id),
            _ => {
                err(errors, path.to_string(), "ID inválido");
                None
            }
        },
    }
}

fn req_date(obj: &Map<String, Value>, field: &str, path: &str, errors: &mut Errors) {
    match obj.get(field) {
        None | Some(Value::Null) => err(errors, path.to_string(), "campo obrigatório ausente"),
        Some(Value::String(s)) => {
            if !is_valid_date(s) {
                err(
                    errors,
                    path.to_string(),
                    "data inválida (esperado formato ISO 8601 / RFC 3339)",
                );
            }
        }
        Some(_) => err(errors, path.to_string(), "esperada string de data"),
    }
}

fn opt_string_array(obj: &Map<String, Value>, field: &str, path: &str, errors: &mut Errors) {
    match obj.get(field) {
        None => {}
        Some(Value::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                if !item.is_string() {
                    err(errors, format!("{}[{}]", path, i), "esperada string");
                }
            }
        }
        Some(_) => err(errors, path.to_string(), "esperado array"),
    }
}

fn req_enum(
    obj: &Map<String, Value>,
    field: &str,
    path: &str,
    allowed: &[&str],
    message: &str,
    errors: &mut Errors,
) {
    match obj.get(field).and_then(|v| v.as_str()) {
        Some(s) if allowed.contains(&s) => {}
        _ => err(errors, path.to_string(), message),
    }
}

/// Valida um Snapshot 1.0/1.1 a partir de uma referência a `serde_json::Value`,
/// garantindo integridade de schema, datas ISO, limites de escores e ausência de duplicatas.
pub fn validate_snapshot(
    value: &Value,
) -> std::result::Result<Snapshot, Vec<ValidationErrorDetail>> {
    let mut errors = Vec::new();

    let root_obj = match value.as_object() {
        Some(obj) => obj,
        None => {
            err(&mut errors, "".to_string(), "esperado objeto JSON na raiz");
            return Err(errors);
        }
    };

    // 1. Metadata
    let mut declared_total_repos: Option<u64> = None;
    // Versão conhecida governa as regras de presença de parentId/sourceId
    // (ADR 0004); versão desconhecida/ausente já gera erro próprio e não
    // cascateia erros de presença.
    let mut snapshot_version: Option<&str> = None;
    match root_obj.get("metadata") {
        None | Some(Value::Null) => {
            err(&mut errors, "metadata".into(), "campo obrigatório ausente");
        }
        Some(Value::Object(m)) => {
            match m.get("version") {
                None | Some(Value::Null) => {
                    err(
                        &mut errors,
                        "metadata.version".into(),
                        "campo obrigatório ausente",
                    );
                }
                Some(Value::String(v)) => {
                    if v == "1.0" || v == "1.1" {
                        snapshot_version = Some(if v == "1.0" { "1.0" } else { "1.1" });
                    } else {
                        err(
                            &mut errors,
                            "metadata.version".into(),
                            &format!(
                                "versão incompatível do schema: esperado 1.0 ou 1.1, encontrado {}",
                                v
                            ),
                        );
                    }
                }
                Some(_) => err(
                    &mut errors,
                    "metadata.version".into(),
                    "versão deve ser uma string",
                ),
            }
            req_date(m, "createdAt", "metadata.createdAt", &mut errors);
            req_date(m, "referenceDate", "metadata.referenceDate", &mut errors);
            req_nonempty_string(
                m,
                "authenticatedUser",
                "metadata.authenticatedUser",
                &mut errors,
            );
            declared_total_repos = req_nonneg_int(
                m,
                "totalRepositories",
                "metadata.totalRepositories",
                &mut errors,
            );
            opt_bool(m, "incompleteSync", "metadata.incompleteSync", &mut errors);
            opt_string_array(m, "syncWarnings", "metadata.syncWarnings", &mut errors);
        }
        Some(_) => err(&mut errors, "metadata".into(), "esperado objeto JSON"),
    }

    // 2. Repositórios
    let mut actual_repos_count = 0;
    match root_obj.get("repositories") {
        None | Some(Value::Null) => {
            err(
                &mut errors,
                "repositories".into(),
                "campo obrigatório ausente",
            );
        }
        Some(Value::Array(repos)) => {
            actual_repos_count = repos.len();
            let mut seen_repo_ids = HashSet::new();
            for (i, repo_val) in repos.iter().enumerate() {
                validate_repository_entry(
                    i,
                    repo_val,
                    &mut seen_repo_ids,
                    snapshot_version,
                    &mut errors,
                );
            }
        }
        Some(_) => err(
            &mut errors,
            "repositories".into(),
            "esperado array de repositórios",
        ),
    }

    if let Some(declared) = declared_total_repos.filter(|&d| d != actual_repos_count as u64) {
        err(
            &mut errors,
            "metadata.totalRepositories".into(),
            &format!(
                "total de repositórios diverge do tamanho da lista de repositórios (declarado: {}, encontrado: {})",
                declared, actual_repos_count
            ),
        );
    }

    // 3. Organizações
    match root_obj.get("organizations") {
        None | Some(Value::Null) => {
            err(
                &mut errors,
                "organizations".into(),
                "campo obrigatório ausente",
            );
        }
        Some(Value::Array(orgs)) => {
            let mut seen_org_ids = HashSet::new();
            for (i, org_val) in orgs.iter().enumerate() {
                validate_organization_entry(i, org_val, &mut seen_org_ids, &mut errors);
            }
        }
        Some(_) => err(
            &mut errors,
            "organizations".into(),
            "esperado array de organizações",
        ),
    }

    // 4. Relacionamentos
    match root_obj.get("relationships") {
        None | Some(Value::Null) => {
            err(
                &mut errors,
                "relationships".into(),
                "campo obrigatório ausente",
            );
        }
        Some(Value::Array(rels)) => {
            for (i, rel_val) in rels.iter().enumerate() {
                validate_relationship_entry("relationships", i, rel_val, &mut errors);
            }
        }
        Some(_) => err(
            &mut errors,
            "relationships".into(),
            "esperado array de relacionamentos",
        ),
    }

    // 5. UserAnnotations aninhadas (opcional; null é rejeitado)
    match root_obj.get("userAnnotations") {
        None => {}
        Some(Value::Null) => {
            err(
                &mut errors,
                "userAnnotations".into(),
                "esperado objeto JSON",
            );
        }
        Some(v) => validate_annotations_structure("userAnnotations", v, &mut errors),
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    let mut normalized = value.clone();
    normalize_for_deserialize(&mut normalized);
    serde_json::from_value::<Snapshot>(normalized).map_err(|e| {
        vec![ValidationErrorDetail {
            path: "".to_string(),
            message: format!("falha na desserialização do snapshot: {}", e),
        }]
    })
}

/// Estado de parentId/sourceId para a regra cruzada sourceId-sem-parentId:
/// `ExplicitNull` só quando presente e explicitamente null (ausente/inválido
/// já geraram erro próprio e não cascateiam).
enum ForkOriginState {
    Value,
    ExplicitNull,
    Other,
}

/// parentId/sourceId (ADR 0004): obrigatórios-anuláveis em 1.1, proibidos em
/// 1.0. Espelho TS: `validateForkOriginField` em `src/shared/validation.ts`.
fn validate_fork_origin_field(
    repo: &Map<String, Value>,
    field: &str,
    base: &str,
    version: Option<&str>,
    own_id: Option<u64>,
    fork: Option<bool>,
    errors: &mut Errors,
) -> ForkOriginState {
    let path = format!("{base}.{field}");
    match version {
        None => ForkOriginState::Other,
        Some("1.0") => {
            if repo.contains_key(field) {
                err(
                    errors,
                    path,
                    &format!(
                        "{field} não é permitido no snapshot 1.0 (campo introduzido na versão 1.1)"
                    ),
                );
            }
            ForkOriginState::Other
        }
        Some(_) => match repo.get(field) {
            None => {
                err(errors, path, "campo obrigatório ausente");
                ForkOriginState::Other
            }
            Some(Value::Null) => ForkOriginState::ExplicitNull,
            Some(v) => match as_contract_int(v) {
                Some(id) if id > 0 => {
                    if own_id == Some(id) {
                        err(
                            errors,
                            path.clone(),
                            &format!("{field} não pode referenciar o próprio repositório"),
                        );
                    }
                    if fork == Some(false) {
                        err(errors, path, &format!("{field} não-nulo exige fork=true"));
                    }
                    ForkOriginState::Value
                }
                _ => {
                    err(errors, path, "ID inválido");
                    ForkOriginState::Other
                }
            },
        },
    }
}

fn validate_repository_entry(
    i: usize,
    repo_val: &Value,
    seen_repo_ids: &mut HashSet<u64>,
    snapshot_version: Option<&str>,
    errors: &mut Errors,
) {
    let base = format!("repositories[{}]", i);
    let repo = match repo_val.as_object() {
        Some(obj) => obj,
        None => {
            err(errors, base, "esperado objeto JSON");
            return;
        }
    };

    let own_id = req_positive_id(repo, "id", &format!("{}.id", base), errors);
    if let Some(id) = own_id
        && !seen_repo_ids.insert(id)
    {
        err(
            errors,
            format!("{}.id", base),
            &format!("ID de repositório duplicado: {}", id),
        );
    }
    req_string(repo, "nodeId", &format!("{}.nodeId", base), errors);
    req_nonempty_string(repo, "name", &format!("{}.name", base), errors);
    req_nonempty_string(repo, "fullName", &format!("{}.fullName", base), errors);

    match repo.get("owner") {
        Some(Value::Object(owner)) => {
            req_nonempty_string(owner, "login", &format!("{}.owner.login", base), errors);
            req_positive_id(owner, "id", &format!("{}.owner.id", base), errors);
            opt_string(
                owner,
                "avatarUrl",
                &format!("{}.owner.avatarUrl", base),
                errors,
            );
            req_enum(
                owner,
                "type",
                &format!("{}.owner.type", base),
                &["User", "Organization"],
                "tipo de proprietário inválido",
                errors,
            );
        }
        _ => err(
            errors,
            format!("{}.owner", base),
            "campo obrigatório ausente",
        ),
    }

    req_bool(repo, "isPrivate", &format!("{}.isPrivate", base), errors);
    req_string(repo, "htmlUrl", &format!("{}.htmlUrl", base), errors);
    req_nullable_string(
        repo,
        "description",
        &format!("{}.description", base),
        errors,
    );
    req_bool(repo, "fork", &format!("{}.fork", base), errors);
    let fork = repo.get("fork").and_then(|v| v.as_bool());
    let parent_state = validate_fork_origin_field(
        repo,
        "parentId",
        &base,
        snapshot_version,
        own_id,
        fork,
        errors,
    );
    let source_state = validate_fork_origin_field(
        repo,
        "sourceId",
        &base,
        snapshot_version,
        own_id,
        fork,
        errors,
    );
    // Raiz sem pai imediato não faz sentido: fork direto da raiz tem
    // parentId == sourceId (ADR 0004).
    if matches!(source_state, ForkOriginState::Value)
        && matches!(parent_state, ForkOriginState::ExplicitNull)
    {
        err(
            errors,
            format!("{base}.sourceId"),
            "sourceId não-nulo exige parentId não-nulo",
        );
    }
    for field in ["createdAt", "updatedAt", "pushedAt"] {
        req_date(repo, field, &format!("{}.{}", base, field), errors);
    }
    for field in [
        "sizeKb",
        "stargazersCount",
        "watchersCount",
        "openIssuesCount",
        "forksCount",
    ] {
        req_nonneg_int(repo, field, &format!("{}.{}", base, field), errors);
    }
    req_nullable_string(
        repo,
        "primaryLanguage",
        &format!("{}.primaryLanguage", base),
        errors,
    );

    match repo.get("languages") {
        None => {}
        Some(Value::Object(langs)) => {
            for (lang, bytes) in langs {
                if as_contract_int(bytes).is_none() {
                    err(
                        errors,
                        format!("{}.languages.{}", base, lang),
                        "número inteiro esperado",
                    );
                }
            }
        }
        Some(_) => err(errors, format!("{}.languages", base), "esperado objeto"),
    }

    req_bool(repo, "archived", &format!("{}.archived", base), errors);
    req_bool(repo, "disabled", &format!("{}.disabled", base), errors);
    req_string(
        repo,
        "defaultBranch",
        &format!("{}.defaultBranch", base),
        errors,
    );
    req_enum(
        repo,
        "affiliation",
        &format!("{}.affiliation", base),
        &["owner", "collaborator", "organization_member"],
        "afiliação inválida",
        errors,
    );

    match repo.get("treeSignals") {
        Some(Value::Object(tree)) => validate_tree_signals(&base, tree, errors),
        _ => err(
            errors,
            format!("{}.treeSignals", base),
            "campo obrigatório ausente",
        ),
    }

    match repo.get("indicators") {
        None => {}
        Some(Value::Object(ind)) => validate_indicators(&base, ind, errors),
        Some(_) => err(
            errors,
            format!("{}.indicators", base),
            "esperado objeto JSON",
        ),
    }
}

fn validate_tree_signals(base: &str, tree: &Map<String, Value>, errors: &mut Errors) {
    let p = format!("{}.treeSignals", base);
    req_bool(tree, "hasTests", &format!("{}.hasTests", p), errors);
    opt_string_array(tree, "testEvidence", &format!("{}.testEvidence", p), errors);
    // hasCI canônico; alias legado hasCi aceito (saída sempre hasCI).
    match tree.get("hasCI").or_else(|| tree.get("hasCi")) {
        Some(Value::Bool(_)) => {}
        Some(_) => err(errors, format!("{}.hasCI", p), "esperado booleano"),
        None => err(errors, format!("{}.hasCI", p), "campo obrigatório ausente"),
    }
    opt_string_array(tree, "ciEvidence", &format!("{}.ciEvidence", p), errors);
    req_bool(
        tree,
        "hasDocumentation",
        &format!("{}.hasDocumentation", p),
        errors,
    );
    opt_string_array(
        tree,
        "documentationEvidence",
        &format!("{}.documentationEvidence", p),
        errors,
    );
    req_bool(tree, "readmeFound", &format!("{}.readmeFound", p), errors);
    opt_string(tree, "readmePath", &format!("{}.readmePath", p), errors);
    req_bool(
        tree,
        "contributingFound",
        &format!("{}.contributingFound", p),
        errors,
    );
    req_bool(
        tree,
        "licenseFileFound",
        &format!("{}.licenseFileFound", p),
        errors,
    );
    opt_bool(
        tree,
        "packageJsonFound",
        &format!("{}.packageJsonFound", p),
        errors,
    );
    opt_bool(tree, "isEmptyRepo", &format!("{}.isEmptyRepo", p), errors);
    req_bool(
        tree,
        "treeTruncated",
        &format!("{}.treeTruncated", p),
        errors,
    );
    req_bool(
        tree,
        "treeInspected",
        &format!("{}.treeInspected", p),
        errors,
    );
    opt_string(
        tree,
        "inspectionError",
        &format!("{}.inspectionError", p),
        errors,
    );
}

fn validate_score(obj: &Map<String, Value>, field: &str, path: &str, errors: &mut Errors) {
    match obj.get(field) {
        None => err(errors, path.to_string(), "campo obrigatório ausente"),
        // Float integral (85.0, 1e2) é inteiro no JSON.parse do TS: mesma leitura.
        Some(v) => match v
            .as_i64()
            .or_else(|| v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64))
        {
            Some(score) if (0..=100).contains(&score) => {}
            Some(_) => err(
                errors,
                path.to_string(),
                "escore fora dos limites permitidos (0-100)",
            ),
            None => err(errors, path.to_string(), "escore deve ser numérico"),
        },
    }
}

fn validate_indicators(base: &str, ind: &Map<String, Value>, errors: &mut Errors) {
    let p = format!("{}.indicators", base);
    for name in [
        "testInfrastructure",
        "ciConfiguration",
        "documentation",
        "activityRecency",
        "maintenanceSignals",
    ] {
        match ind.get(name) {
            Some(Value::Object(detail)) => {
                let dp = format!("{}.{}", p, name);
                req_string(detail, "id", &format!("{}.id", dp), errors);
                req_string(detail, "name", &format!("{}.name", dp), errors);
                req_enum(
                    detail,
                    "status",
                    &format!("{}.status", dp),
                    &["passed", "failed", "unknown", "partial"],
                    "status de indicador inválido",
                    errors,
                );
                validate_score(detail, "score", &format!("{}.score", dp), errors);
                req_string(detail, "summary", &format!("{}.summary", dp), errors);
                match detail.get("inputs") {
                    Some(Value::Object(_)) => {}
                    None => err(
                        errors,
                        format!("{}.inputs", dp),
                        "campo obrigatório ausente",
                    ),
                    Some(_) => err(errors, format!("{}.inputs", dp), "esperado objeto"),
                }
                req_string(
                    detail,
                    "calculation",
                    &format!("{}.calculation", dp),
                    errors,
                );
                match detail.get("limitations") {
                    Some(Value::Array(_)) => opt_string_array(
                        detail,
                        "limitations",
                        &format!("{}.limitations", dp),
                        errors,
                    ),
                    None => err(
                        errors,
                        format!("{}.limitations", dp),
                        "campo obrigatório ausente",
                    ),
                    Some(_) => err(errors, format!("{}.limitations", dp), "esperado array"),
                }
            }
            _ => err(
                errors,
                format!("{}.{}", p, name),
                "campo obrigatório ausente",
            ),
        }
    }
    validate_score(
        ind,
        "overallQualityScore",
        &format!("{}.overallQualityScore", p),
        errors,
    );
}

fn validate_organization_entry(
    i: usize,
    org_val: &Value,
    seen_org_ids: &mut HashSet<u64>,
    errors: &mut Errors,
) {
    let base = format!("organizations[{}]", i);
    let org = match org_val.as_object() {
        Some(obj) => obj,
        None => {
            err(errors, base, "esperado objeto JSON");
            return;
        }
    };
    if let Some(id) = req_positive_id(org, "id", &format!("{}.id", base), errors)
        && !seen_org_ids.insert(id)
    {
        err(
            errors,
            format!("{}.id", base),
            &format!("ID de organização duplicado: {}", id),
        );
    }
    req_nonempty_string(org, "login", &format!("{}.login", base), errors);
    opt_string(org, "name", &format!("{}.name", base), errors);
    opt_string(org, "avatarUrl", &format!("{}.avatarUrl", base), errors);
    req_nullable_string(org, "description", &format!("{}.description", base), errors);
    req_nonneg_int(
        org,
        "repositoryCount",
        &format!("{}.repositoryCount", base),
        errors,
    );
}

fn validate_relationship_entry(prefix: &str, i: usize, rel_val: &Value, errors: &mut Errors) {
    let base = format!("{}[{}]", prefix, i);
    let rel = match rel_val.as_object() {
        Some(obj) => obj,
        None => {
            err(errors, base, "esperado objeto JSON");
            return;
        }
    };
    for field in ["id", "source", "target"] {
        req_nonempty_string(rel, field, &format!("{}.{}", base, field), errors);
    }
    req_enum(
        rel,
        "sourceType",
        &format!("{}.sourceType", base),
        &["repository", "organization"],
        "tipo de nó de origem inválido",
        errors,
    );
    req_enum(
        rel,
        "targetType",
        &format!("{}.targetType", base),
        &["repository", "organization"],
        "tipo de nó de destino inválido",
        errors,
    );
    req_enum(
        rel,
        "type",
        &format!("{}.type", base),
        &[
            "belongs_to",
            "references",
            "depends_on",
            "fork_of",
            "custom",
        ],
        "tipo de relacionamento inválido",
        errors,
    );
    req_enum(
        rel,
        "provenance",
        &format!("{}.provenance", base),
        &["automatic", "manual"],
        "proveniência de relacionamento inválida",
        errors,
    );
    req_bool(rel, "verified", &format!("{}.verified", base), errors);
    opt_string(rel, "evidence", &format!("{}.evidence", base), errors);
    opt_string(rel, "description", &format!("{}.description", base), errors);
    req_date(rel, "createdAt", &format!("{}.createdAt", base), errors);
    // updatedAt opcional; string vazia equivale a ausente (regra do merge).
    match rel.get("updatedAt") {
        None => {}
        Some(Value::String(s)) if s.is_empty() || is_valid_date(s) => {}
        Some(Value::String(_)) => err(
            errors,
            format!("{}.updatedAt", base),
            "data inválida (esperado formato ISO 8601 / RFC 3339)",
        ),
        Some(_) => err(
            errors,
            format!("{}.updatedAt", base),
            "esperada string de data",
        ),
    }
}

fn validate_tombstone_entry(prefix: &str, i: usize, t_val: &Value, errors: &mut Errors) {
    let base = format!("{}[{}]", prefix, i);
    let t = match t_val.as_object() {
        Some(obj) => obj,
        None => {
            err(errors, base, "esperado objeto JSON");
            return;
        }
    };
    for field in ["id", "source", "target"] {
        req_nonempty_string(t, field, &format!("{}.{}", base, field), errors);
    }
    req_enum(
        t,
        "type",
        &format!("{}.type", base),
        &[
            "belongs_to",
            "references",
            "depends_on",
            "fork_of",
            "custom",
        ],
        "tipo de relacionamento inválido",
        errors,
    );
    req_date(t, "deletedAt", &format!("{}.deletedAt", base), errors);
}

fn validate_potential_assessment_entry(
    prefix: &str,
    key: &str,
    assess_val: &Value,
    errors: &mut Errors,
) {
    let base = format!("{}.{}", prefix, key);
    let assess = match assess_val.as_object() {
        Some(obj) => obj,
        None => {
            err(errors, base, "esperado objeto de avaliação");
            return;
        }
    };
    match assess.get("repositoryId").and_then(as_contract_int) {
        Some(id) if id > 0 => {}
        None if !assess.contains_key("repositoryId") => err(
            errors,
            format!("{}.repositoryId", base),
            "campo obrigatório ausente",
        ),
        _ => err(
            errors,
            format!("{}.repositoryId", base),
            "ID de repositório inválido",
        ),
    }
    req_enum(
        assess,
        "strategicValue",
        &format!("{}.strategicValue", base),
        &["low", "medium", "high", "critical"],
        "valor estratégico inválido",
        errors,
    );
    req_enum(
        assess,
        "commercialPotential",
        &format!("{}.commercialPotential", base),
        &["none", "experimental", "viable", "production_ready"],
        "potencial comercial inválido",
        errors,
    );
    opt_string(
        assess,
        "targetAudience",
        &format!("{}.targetAudience", base),
        errors,
    );
    opt_string(assess, "notes", &format!("{}.notes", base), errors);
    opt_string_array(assess, "tags", &format!("{}.tags", base), errors);
    req_date(assess, "updatedAt", &format!("{}.updatedAt", base), errors);
}

fn validate_annotations_structure(prefix: &str, val: &Value, errors: &mut Errors) {
    let obj = match val.as_object() {
        Some(o) => o,
        None => {
            err(errors, prefix.to_string(), "esperado objeto JSON");
            return;
        }
    };

    match obj.get("schemaVersion") {
        None | Some(Value::Null) => {
            err(
                errors,
                build_path(prefix, "schemaVersion"),
                "campo obrigatório ausente",
            );
        }
        Some(Value::String(s)) => {
            if s != "1.0" {
                err(
                    errors,
                    build_path(prefix, "schemaVersion"),
                    &format!(
                        "versão incompatível do schema: esperado 1.0, encontrado {}",
                        s
                    ),
                );
            }
        }
        Some(_) => err(
            errors,
            build_path(prefix, "schemaVersion"),
            "esperada string",
        ),
    }

    req_date(obj, "exportedAt", &build_path(prefix, "exportedAt"), errors);
    opt_string(
        obj,
        "authenticatedUser",
        &build_path(prefix, "authenticatedUser"),
        errors,
    );

    // Coleções: ausentes usam default; null é rejeitado.
    match obj.get("manualRelationships") {
        None => {}
        Some(Value::Array(arr)) => {
            let p = build_path(prefix, "manualRelationships");
            for (i, rel_val) in arr.iter().enumerate() {
                validate_relationship_entry(&p, i, rel_val, errors);
            }
        }
        Some(_) => err(
            errors,
            build_path(prefix, "manualRelationships"),
            "esperado array",
        ),
    }
    match obj.get("deletedRelationships") {
        None => {}
        Some(Value::Array(arr)) => {
            let p = build_path(prefix, "deletedRelationships");
            for (i, t_val) in arr.iter().enumerate() {
                validate_tombstone_entry(&p, i, t_val, errors);
            }
        }
        Some(_) => err(
            errors,
            build_path(prefix, "deletedRelationships"),
            "esperado array",
        ),
    }
    match obj.get("potentialAssessments") {
        None => {}
        Some(Value::Object(pa)) => {
            let p = build_path(prefix, "potentialAssessments");
            for (k, assess_val) in pa {
                validate_potential_assessment_entry(&p, k, assess_val, errors);
            }
        }
        Some(_) => err(
            errors,
            build_path(prefix, "potentialAssessments"),
            "esperado objeto",
        ),
    }
}

/// Normalizações de leitura idênticas ao TS: floats integrais viram inteiros
/// (JSON.parse não distingue 5.0 de 5) e o alias legado `hasCi` é removido
/// quando `hasCI` também está presente (o canônico vence).
fn normalize_for_deserialize(value: &mut Value) {
    match value {
        Value::Object(obj) => {
            if obj.contains_key("hasCI") {
                obj.remove("hasCi");
            }
            for v in obj.values_mut() {
                normalize_for_deserialize(v);
            }
        }
        Value::Array(items) => {
            for v in items {
                normalize_for_deserialize(v);
            }
        }
        Value::Number(n) => {
            if let Some(f) = n.as_f64()
                && f.fract() == 0.0
                && f >= 0.0
                && f <= MAX_SAFE_INTEGER as f64
            {
                *value = Value::from(f as u64);
            }
        }
        _ => {}
    }
}

/// Valida anotações do usuário (`UserAnnotations 1.0`) a partir de uma referência a `serde_json::Value`.
/// Coleções ausentes assumem padrões vazios; `null` é rejeitado, igual ao TS.
pub fn validate_annotations(
    value: &Value,
) -> std::result::Result<UserAnnotations, Vec<ValidationErrorDetail>> {
    let mut errors = Vec::new();

    if value.as_object().is_none() {
        err(&mut errors, "".to_string(), "esperado objeto JSON na raiz");
        return Err(errors);
    }

    validate_annotations_structure("", value, &mut errors);

    if !errors.is_empty() {
        return Err(errors);
    }

    let mut normalized = value.clone();
    normalize_for_deserialize(&mut normalized);
    serde_json::from_value::<UserAnnotations>(normalized).map_err(|e| {
        vec![ValidationErrorDetail {
            path: "".to_string(),
            message: format!("falha na desserialização de anotações: {}", e),
        }]
    })
}
