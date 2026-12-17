//! Importação/migração explícita de snapshots 1.0/1.1 históricos para a forma
//! canônica estrita (ADR 0003, §12). Espelho TS:
//! `src/shared/legacy-import.ts` — mesmas normalizações, mesmos caminhos,
//! mesmas descrições e mesma ordem de relatório.
//!
//! A validação estrita ([`crate::validation::validate_snapshot`]) NÃO é
//! afrouxada: ela continua sendo o padrão para dados canônicos. Esta função
//! é a única porta de entrada para dados legados e só aplica normalizações
//! seguras e auditáveis, relatando cada uma com caminho e descrição — sem
//! perda silenciosa. O que não é normalizável com segurança (data em
//! formato livre ambíguo, float não-integral onde inteiro é exigido,
//! id=0/ausente, versão desconhecida, hasCI×hasCi divergentes,
//! parentId/sourceId em snapshot 1.0 ou ausentes em 1.1) continua
//! rejeitado com erro tipado no mesmo formato da validação.
//!
//! Normalizações seguras aplicadas:
//! - datetimes ingênuos `YYYY-MM-DDTHH:MM:SS[.fff]` assumidos UTC e
//!   reescritos em RFC 3339 com `Z` (somente em campos de data do contrato;
//!   separador espaço, `t`/`z` minúsculos e formatos livres NÃO são
//!   normalizados — são rejeitados);
//! - floats integrais em campos inteiros convertidos para inteiros
//!   (o `serde_json::Value` preserva a distinção `5.0` × `5`);
//! - coleções opcionais ausentes (e defaults booleanos do contrato)
//!   preenchidas com os defaults do contrato;
//! - alias legado `hasCi` renomeado para `hasCI` (se ambos presentes com o
//!   mesmo valor, o alias é removido e registrado; divergentes = erro);
//! - campos desconhecidos removidos da forma canônica e registrados
//!   (a validação estrita os descartaria; aqui a remoção nunca é silenciosa).

use crate::annotations::is_valid_date;
use crate::model::Snapshot;
use crate::validation::{ValidationErrorDetail, validate_snapshot};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// Uma normalização aplicada na importação legada, com caminho e descrição.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyNormalization {
    pub path: String,
    pub description: String,
}

/// Resultado de uma importação legada bem-sucedida: snapshot canônico
/// validado + relatório completo das normalizações aplicadas.
#[derive(Debug, Clone, PartialEq)]
pub struct LegacyImport {
    pub snapshot: Snapshot,
    pub normalizations: Vec<LegacyNormalization>,
}

struct Ctx {
    normalizations: Vec<LegacyNormalization>,
    errors: Vec<ValidationErrorDetail>,
}

impl Ctx {
    fn report(&mut self, path: String, description: String) {
        self.normalizations
            .push(LegacyNormalization { path, description });
    }
}

/// Serialização JSON canônica para o relatório: chaves ordenadas
/// recursivamente e floats integrais na forma inteira — idêntica nos dois
/// lados (espelho de `canonicalJson` em `src/shared/legacy-import.ts`).
fn canonical_json(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .iter()
                .map(|k| {
                    format!(
                        "{}:{}",
                        serde_json::to_string(k).unwrap(),
                        canonical_json(&map[*k])
                    )
                })
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(canonical_json).collect();
            format!("[{}]", parts.join(","))
        }
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() && f.fract() == 0.0 && f.abs() <= 9007199254740991.0 => {
                format!("{}", f as i64)
            }
            _ => n.to_string(),
        },
        other => other.to_string(),
    }
}

fn report_unknown_fields(
    ctx: &mut Ctx,
    obj: &mut Map<String, Value>,
    known: &[&str],
    prefix: &str,
) {
    let mut unknown: Vec<String> = obj
        .keys()
        .filter(|k| !known.contains(&k.as_str()))
        .cloned()
        .collect();
    unknown.sort();
    for key in unknown {
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        let removed = canonical_json(&obj[&key]);
        ctx.report(
            path,
            format!(
                "campo desconhecido removido na forma canônica (sem equivalente no contrato 1.0/1.1): valor removido: {removed}"
            ),
        );
        obj.remove(&key);
    }
}

/// Forma ingênua exata `YYYY-MM-DDTHH:MM:SS[.fff]` (sem fuso).
fn is_naive_datetime(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() < 19 {
        return false;
    }
    let digit = |i: usize| b[i].is_ascii_digit();
    let form_ok = digit(0)
        && digit(1)
        && digit(2)
        && digit(3)
        && b[4] == b'-'
        && digit(5)
        && digit(6)
        && b[7] == b'-'
        && digit(8)
        && digit(9)
        && b[10] == b'T'
        && digit(11)
        && digit(12)
        && b[13] == b':'
        && digit(14)
        && digit(15)
        && b[16] == b':'
        && digit(17)
        && digit(18);
    if !form_ok {
        return false;
    }
    if b.len() == 19 {
        return true;
    }
    b[19] == b'.' && b.len() > 20 && b[20..].iter().all(|c| c.is_ascii_digit())
}

fn normalize_date_field(ctx: &mut Ctx, obj: &mut Map<String, Value>, field: &str, path: &str) {
    let Some(Value::String(v)) = obj.get(field) else {
        return;
    };
    if !is_naive_datetime(v) {
        return;
    }
    let original = v.clone();
    let rewritten = format!("{original}Z");
    // Só normaliza se o resultado é uma data de calendário/hora real;
    // caso contrário deixa o original para a validação estrita rejeitar.
    if !is_valid_date(&rewritten) {
        return;
    }
    obj.insert(field.to_string(), Value::String(rewritten.clone()));
    ctx.report(
        path.to_string(),
        format!(
            "data ingênua assumida como UTC e reescrita em RFC 3339: \"{original}\" -> \"{rewritten}\""
        ),
    );
}

fn normalize_int_field(ctx: &mut Ctx, obj: &mut Map<String, Value>, field: &str, path: &str) {
    let Some(Value::Number(n)) = obj.get(field) else {
        return;
    };
    // Só floats (5.0, 1e2) são normalização; inteiros já são canônicos.
    let Some(f) = n.as_f64().filter(|_| n.is_f64()) else {
        return;
    };
    if f.fract() != 0.0 {
        return; // não-integral: a validação estrita rejeita.
    }
    let converted = if f >= 0.0 {
        Value::from(f as u64)
    } else {
        Value::from(f as i64)
    };
    let display = converted.to_string();
    obj.insert(field.to_string(), converted);
    ctx.report(
        path.to_string(),
        // Forma canônica única nos dois lados (a notação original, ex. 1e0,
        // não é preservada): sempre "<inteiro>.0 -> <inteiro>".
        format!("float integral convertido para inteiro: {display}.0 -> {display}"),
    );
}

fn normalize_default(
    ctx: &mut Ctx,
    obj: &mut Map<String, Value>,
    field: &str,
    path: &str,
    default_value: Value,
    kind: &str,
) {
    if obj.contains_key(field) {
        return;
    }
    let display = default_value.to_string();
    obj.insert(field.to_string(), default_value);
    let participle = if kind == "coleção" {
        "preenchida"
    } else {
        "preenchido"
    };
    ctx.report(
        path.to_string(),
        format!("{kind} opcional ausente {participle} com default do contrato: {display}"),
    );
}

const ROOT_KEYS: &[&str] = &[
    "metadata",
    "organizations",
    "repositories",
    "relationships",
    "userAnnotations",
];
const METADATA_KEYS: &[&str] = &[
    "version",
    "createdAt",
    "referenceDate",
    "authenticatedUser",
    "totalRepositories",
    "incompleteSync",
    "syncWarnings",
];
const REPOSITORY_KEYS: &[&str] = &[
    "id",
    "nodeId",
    "name",
    "fullName",
    "owner",
    "isPrivate",
    "htmlUrl",
    "description",
    "fork",
    "parentId",
    "sourceId",
    "createdAt",
    "updatedAt",
    "pushedAt",
    "sizeKb",
    "stargazersCount",
    "watchersCount",
    "openIssuesCount",
    "forksCount",
    "primaryLanguage",
    "languages",
    "archived",
    "disabled",
    "defaultBranch",
    "affiliation",
    "treeSignals",
    "indicators",
];
const OWNER_KEYS: &[&str] = &["login", "id", "avatarUrl", "type"];
const TREE_KEYS: &[&str] = &[
    "hasTests",
    "testEvidence",
    "hasCI",
    "hasCi",
    "ciEvidence",
    "hasDocumentation",
    "documentationEvidence",
    "readmeFound",
    "readmePath",
    "contributingFound",
    "licenseFileFound",
    "packageJsonFound",
    "isEmptyRepo",
    "treeTruncated",
    "treeInspected",
    "inspectionError",
];
const INDICATORS_KEYS: &[&str] = &[
    "testInfrastructure",
    "ciConfiguration",
    "documentation",
    "activityRecency",
    "maintenanceSignals",
    "overallQualityScore",
];
const INDICATOR_DETAIL_KEYS: &[&str] = &[
    "id",
    "name",
    "status",
    "score",
    "summary",
    "inputs",
    "calculation",
    "limitations",
];
const ORGANIZATION_KEYS: &[&str] = &[
    "id",
    "login",
    "name",
    "avatarUrl",
    "description",
    "repositoryCount",
];
const RELATIONSHIP_KEYS: &[&str] = &[
    "id",
    "source",
    "target",
    "sourceType",
    "targetType",
    "type",
    "provenance",
    "verified",
    "evidence",
    "description",
    "createdAt",
    "updatedAt",
];
const TOMBSTONE_KEYS: &[&str] = &["id", "source", "target", "type", "deletedAt"];
const ANNOTATIONS_KEYS: &[&str] = &[
    "schemaVersion",
    "exportedAt",
    "authenticatedUser",
    "manualRelationships",
    "deletedRelationships",
    "potentialAssessments",
];
const ASSESSMENT_KEYS: &[&str] = &[
    "repositoryId",
    "strategicValue",
    "commercialPotential",
    "targetAudience",
    "notes",
    "tags",
    "updatedAt",
];

fn normalize_tree_signals(ctx: &mut Ctx, base: &str, tree: &mut Map<String, Value>) {
    let p = format!("{base}.treeSignals");
    report_unknown_fields(ctx, tree, TREE_KEYS, &p);
    normalize_default(
        ctx,
        tree,
        "testEvidence",
        &format!("{p}.testEvidence"),
        json!([]),
        "coleção",
    );
    if let Some(alias) = tree.remove("hasCi") {
        match tree.get("hasCI") {
            None => {
                tree.insert("hasCI".to_string(), alias);
                ctx.report(
                    format!("{p}.hasCI"),
                    "alias legado hasCi renomeado para hasCI".to_string(),
                );
            }
            Some(canonical) if canonical_json(canonical) == canonical_json(&alias) => {
                ctx.report(
                    format!("{p}.hasCI"),
                    "alias legado hasCi removido (hasCI canônico já presente com o mesmo valor)"
                        .to_string(),
                );
            }
            Some(_) => {
                ctx.errors.push(ValidationErrorDetail {
                    path: format!("{p}.hasCI"),
                    message:
                        "hasCI e hasCi divergentes no snapshot legado (conflito não normalizável)"
                            .to_string(),
                });
            }
        }
    }
    normalize_default(
        ctx,
        tree,
        "ciEvidence",
        &format!("{p}.ciEvidence"),
        json!([]),
        "coleção",
    );
    normalize_default(
        ctx,
        tree,
        "documentationEvidence",
        &format!("{p}.documentationEvidence"),
        json!([]),
        "coleção",
    );
    normalize_default(
        ctx,
        tree,
        "packageJsonFound",
        &format!("{p}.packageJsonFound"),
        json!(false),
        "campo",
    );
    normalize_default(
        ctx,
        tree,
        "isEmptyRepo",
        &format!("{p}.isEmptyRepo"),
        json!(false),
        "campo",
    );
}

fn normalize_indicators(ctx: &mut Ctx, base: &str, ind: &mut Map<String, Value>) {
    let p = format!("{base}.indicators");
    report_unknown_fields(ctx, ind, INDICATORS_KEYS, &p);
    for name in [
        "testInfrastructure",
        "ciConfiguration",
        "documentation",
        "activityRecency",
        "maintenanceSignals",
    ] {
        if let Some(Value::Object(detail)) = ind.get_mut(name) {
            report_unknown_fields(ctx, detail, INDICATOR_DETAIL_KEYS, &format!("{p}.{name}"));
            normalize_int_field(ctx, detail, "score", &format!("{p}.{name}.score"));
        }
    }
    normalize_int_field(
        ctx,
        ind,
        "overallQualityScore",
        &format!("{p}.overallQualityScore"),
    );
}

fn normalize_repository(ctx: &mut Ctx, i: usize, repo: &mut Map<String, Value>) {
    let base = format!("repositories[{i}]");
    report_unknown_fields(ctx, repo, REPOSITORY_KEYS, &base);
    normalize_int_field(ctx, repo, "id", &format!("{base}.id"));
    // parentId/sourceId são campos conhecidos do contrato 1.1: nunca removidos
    // como desconhecidos, nunca inventados para 1.0 (presença em 1.0 e ausência
    // em 1.1 são erros da validação estrita). Float integral é normalizado.
    normalize_int_field(ctx, repo, "parentId", &format!("{base}.parentId"));
    normalize_int_field(ctx, repo, "sourceId", &format!("{base}.sourceId"));
    if let Some(Value::Object(owner)) = repo.get_mut("owner") {
        report_unknown_fields(ctx, owner, OWNER_KEYS, &format!("{base}.owner"));
        normalize_int_field(ctx, owner, "id", &format!("{base}.owner.id"));
    }
    for field in ["createdAt", "updatedAt", "pushedAt"] {
        normalize_date_field(ctx, repo, field, &format!("{base}.{field}"));
    }
    for field in [
        "sizeKb",
        "stargazersCount",
        "watchersCount",
        "openIssuesCount",
        "forksCount",
    ] {
        normalize_int_field(ctx, repo, field, &format!("{base}.{field}"));
    }
    if !repo.contains_key("languages") {
        normalize_default(
            ctx,
            repo,
            "languages",
            &format!("{base}.languages"),
            json!({}),
            "coleção",
        );
    } else if let Some(Value::Object(languages)) = repo.get_mut("languages") {
        let mut langs: Vec<String> = languages.keys().cloned().collect();
        langs.sort();
        for lang in langs {
            normalize_int_field(ctx, languages, &lang, &format!("{base}.languages.{lang}"));
        }
    }
    if let Some(Value::Object(tree)) = repo.get_mut("treeSignals") {
        normalize_tree_signals(ctx, &base, tree);
    }
    if let Some(Value::Object(ind)) = repo.get_mut("indicators") {
        normalize_indicators(ctx, &base, ind);
    }
}

fn normalize_relationship(ctx: &mut Ctx, prefix: &str, i: usize, rel: &mut Map<String, Value>) {
    let base = format!("{prefix}[{i}]");
    report_unknown_fields(ctx, rel, RELATIONSHIP_KEYS, &base);
    normalize_date_field(ctx, rel, "createdAt", &format!("{base}.createdAt"));
    // updatedAt vazio equivale a ausente no contrato: não é normalizado.
    let updated_nonempty = matches!(rel.get("updatedAt"), Some(Value::String(s)) if !s.is_empty());
    if updated_nonempty {
        normalize_date_field(ctx, rel, "updatedAt", &format!("{base}.updatedAt"));
    }
}

fn normalize_annotations(ctx: &mut Ctx, prefix: &str, obj: &mut Map<String, Value>) {
    let p = |field: &str| {
        if prefix.is_empty() {
            field.to_string()
        } else {
            format!("{prefix}.{field}")
        }
    };
    report_unknown_fields(ctx, obj, ANNOTATIONS_KEYS, prefix);
    normalize_date_field(ctx, obj, "exportedAt", &p("exportedAt"));

    if !obj.contains_key("manualRelationships") {
        normalize_default(
            ctx,
            obj,
            "manualRelationships",
            &p("manualRelationships"),
            json!([]),
            "coleção",
        );
    } else if let Some(Value::Array(rels)) = obj.get_mut("manualRelationships") {
        for (i, rel) in rels.iter_mut().enumerate() {
            if let Value::Object(rel) = rel {
                normalize_relationship(ctx, &p("manualRelationships"), i, rel);
            }
        }
    }
    if !obj.contains_key("deletedRelationships") {
        normalize_default(
            ctx,
            obj,
            "deletedRelationships",
            &p("deletedRelationships"),
            json!([]),
            "coleção",
        );
    } else if let Some(Value::Array(tombstones)) = obj.get_mut("deletedRelationships") {
        for (i, t) in tombstones.iter_mut().enumerate() {
            if let Value::Object(t) = t {
                let base = format!("{}[{i}]", p("deletedRelationships"));
                report_unknown_fields(ctx, t, TOMBSTONE_KEYS, &base);
                normalize_date_field(ctx, t, "deletedAt", &format!("{base}.deletedAt"));
            }
        }
    }
    if !obj.contains_key("potentialAssessments") {
        normalize_default(
            ctx,
            obj,
            "potentialAssessments",
            &p("potentialAssessments"),
            json!({}),
            "coleção",
        );
    } else if let Some(Value::Object(assessments)) = obj.get_mut("potentialAssessments") {
        let mut keys: Vec<String> = assessments.keys().cloned().collect();
        keys.sort();
        for key in keys {
            if let Some(Value::Object(assess)) = assessments.get_mut(&key) {
                let base = format!("{}.{key}", p("potentialAssessments"));
                report_unknown_fields(ctx, assess, ASSESSMENT_KEYS, &base);
                normalize_int_field(ctx, assess, "repositoryId", &format!("{base}.repositoryId"));
                normalize_default(
                    ctx,
                    assess,
                    "tags",
                    &format!("{base}.tags"),
                    json!([]),
                    "coleção",
                );
                normalize_date_field(ctx, assess, "updatedAt", &format!("{base}.updatedAt"));
            }
        }
    }
}

fn normalize_snapshot(ctx: &mut Ctx, root: &mut Map<String, Value>) {
    report_unknown_fields(ctx, root, ROOT_KEYS, "");

    if let Some(Value::Object(metadata)) = root.get_mut("metadata") {
        report_unknown_fields(ctx, metadata, METADATA_KEYS, "metadata");
        normalize_date_field(ctx, metadata, "createdAt", "metadata.createdAt");
        normalize_date_field(ctx, metadata, "referenceDate", "metadata.referenceDate");
        normalize_int_field(
            ctx,
            metadata,
            "totalRepositories",
            "metadata.totalRepositories",
        );
        normalize_default(
            ctx,
            metadata,
            "incompleteSync",
            "metadata.incompleteSync",
            json!(false),
            "campo",
        );
        normalize_default(
            ctx,
            metadata,
            "syncWarnings",
            "metadata.syncWarnings",
            json!([]),
            "coleção",
        );
    }

    if let Some(Value::Array(repos)) = root.get_mut("repositories") {
        for (i, repo) in repos.iter_mut().enumerate() {
            if let Value::Object(repo) = repo {
                normalize_repository(ctx, i, repo);
            }
        }
    }

    if let Some(Value::Array(orgs)) = root.get_mut("organizations") {
        for (i, org) in orgs.iter_mut().enumerate() {
            if let Value::Object(org) = org {
                let base = format!("organizations[{i}]");
                report_unknown_fields(ctx, org, ORGANIZATION_KEYS, &base);
                normalize_int_field(ctx, org, "id", &format!("{base}.id"));
                normalize_int_field(
                    ctx,
                    org,
                    "repositoryCount",
                    &format!("{base}.repositoryCount"),
                );
            }
        }
    }

    if let Some(Value::Array(rels)) = root.get_mut("relationships") {
        for (i, rel) in rels.iter_mut().enumerate() {
            if let Value::Object(rel) = rel {
                normalize_relationship(ctx, "relationships", i, rel);
            }
        }
    }

    if let Some(Value::Object(annotations)) = root.get_mut("userAnnotations") {
        normalize_annotations(ctx, "userAnnotations", annotations);
    }
}

/// Importa um snapshot 1.0/1.1 histórico, normalizando para a forma canônica
/// estrita sem perda silenciosa. Retorna o snapshot validado + relatório de
/// normalizações, ou os erros tipados da validação estrita. A entrada não é
/// mutada.
pub fn import_legacy_snapshot(
    value: &Value,
) -> std::result::Result<LegacyImport, Vec<ValidationErrorDetail>> {
    let mut normalized = value.clone();
    let mut ctx = Ctx {
        normalizations: Vec::new(),
        errors: Vec::new(),
    };
    if let Value::Object(root) = &mut normalized {
        normalize_snapshot(&mut ctx, root);
    }

    match validate_snapshot(&normalized) {
        Ok(snapshot) if ctx.errors.is_empty() => Ok(LegacyImport {
            snapshot,
            normalizations: ctx.normalizations,
        }),
        Ok(_) => Err(ctx.errors),
        Err(validation_errors) => {
            ctx.errors.extend(validation_errors);
            Err(ctx.errors)
        }
    }
}
