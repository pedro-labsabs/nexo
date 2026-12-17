use crate::model::{Organization, Repository};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Tipos de relação suportados no grafo de portfólio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationType {
    BelongsTo,
    References,
    DependsOn,
    ForkOf,
    Custom,
}

impl RelationType {
    pub fn as_str(&self) -> &'static str {
        match self {
            RelationType::BelongsTo => "belongs_to",
            RelationType::References => "references",
            RelationType::DependsOn => "depends_on",
            RelationType::ForkOf => "fork_of",
            RelationType::Custom => "custom",
        }
    }
}

impl std::fmt::Display for RelationType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// Proveniência da relação: automática (inferida por evidência explícita) ou manual (anotação do usuário).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationshipProvenance {
    Automatic,
    Manual,
}

/// Tipo do nó no relacionamento (repositório ou organização).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeType {
    Repository,
    Organization,
}

/// Modelo completo de Relacionamento no grafo com proveniência estrita.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Relationship {
    pub id: String,
    pub source: String,
    pub target: String,
    pub source_type: NodeType,
    pub target_type: NodeType,
    #[serde(rename = "type")]
    pub type_: RelationType,
    pub provenance: RelationshipProvenance,
    pub verified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

/// Registro de exclusão lógica (tombstone) de relacionamento excluído manualmente.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RelationshipTombstone {
    pub id: String,
    pub source: String,
    pub target: String,
    #[serde(rename = "type")]
    pub type_: RelationType,
    pub deleted_at: String,
}

/// Extrai relacionamentos explícitos e verificáveis a partir do conjunto de repositórios,
/// organizações, conteúdos de README e manifestos (ex: package.json).
///
/// Regra estrita de proveniência:
/// - Apenas evidências inequívocas geram relacionamentos automáticos.
/// - Forks sem pai explicitamente comprovado NUNCA geram relações fabricadas.
/// - Nomes de pacotes compartilhados sem URLs git/github NUNCA geram depends_on.
pub fn extract_explicit_relationships(
    repos: &[Repository],
    orgs: &[Organization],
    readme_contents_map: &HashMap<u64, String>,
    manifest_contents_map: &HashMap<u64, String>,
) -> Vec<Relationship> {
    let mut relationships = Vec::new();

    // Índice por fullName (minúsculas): duplicatas colapsam num único alvo,
    // última ocorrência vence, ordem da primeira inserção — igual ao Map do TS.
    let mut known_repos: Vec<&Repository> = Vec::new();
    for repo in repos {
        let key = repo.full_name.to_lowercase();
        match known_repos
            .iter_mut()
            .find(|r| r.full_name.to_lowercase() == key)
        {
            Some(slot) => *slot = repo,
            None => known_repos.push(repo),
        }
    }

    // Fonte com createdAt inválido/vazio não gera relações: emitir
    // createdAt inválido violaria o próprio contrato (snapshots validados
    // sempre têm createdAt válido, então nada se perde no caminho normal).
    let valid_source = |repo: &Repository| crate::annotations::is_valid_date(&repo.created_at);

    // 1. Relações de Pertencimento (belongs_to): Repo -> Org/Owner
    for repo in repos.iter().filter(|r| valid_source(r)) {
        let owner_login = &repo.owner.login;
        if let Some(org_match) = orgs
            .iter()
            .find(|o| o.login.to_lowercase() == owner_login.to_lowercase())
        {
            relationships.push(Relationship {
                id: format!("rel_belongs_{}_{}", repo.id, org_match.id),
                source: repo.id.to_string(),
                target: org_match.id.to_string(),
                source_type: NodeType::Repository,
                target_type: NodeType::Organization,
                type_: RelationType::BelongsTo,
                provenance: RelationshipProvenance::Automatic,
                verified: true,
                evidence: Some(format!(
                    "Repositório {} pertence à organização {}",
                    repo.full_name, org_match.login
                )),
                description: Some(format!("Membro da organização {}", org_match.login)),
                created_at: repo.created_at.clone(),
                updated_at: None,
            });
        }
    }

    // 2. Relações Verificadas entre Repositórios a partir de documentação (README)
    for repo in repos.iter().filter(|r| valid_source(r)) {
        let readme = match readme_contents_map.get(&repo.id) {
            Some(content) if !content.is_empty() => content,
            _ => continue,
        };

        for target_repo in &known_repos {
            if target_repo.id == repo.id {
                continue;
            }

            let escaped_full_name = regex::escape(&target_repo.full_name);
            let url_regex_str = format!(r"(?i)github\.com/{escaped_full_name}(\b|/|#)");
            let md_regex_str = format!(r"(?i)\[[^\]]+\]\([^)]*{escaped_full_name}[^)]*\)");

            let matches_url = Regex::new(&url_regex_str)
                .map(|re| re.is_match(readme))
                .unwrap_or(false);
            let matches_md = Regex::new(&md_regex_str)
                .map(|re| re.is_match(readme))
                .unwrap_or(false);

            if matches_url || matches_md {
                relationships.push(Relationship {
                    id: format!("rel_ref_{}_{}", repo.id, target_repo.id),
                    source: repo.id.to_string(),
                    target: target_repo.id.to_string(),
                    source_type: NodeType::Repository,
                    target_type: NodeType::Repository,
                    type_: RelationType::References,
                    provenance: RelationshipProvenance::Automatic,
                    verified: true,
                    evidence: Some(format!(
                        "Citação explícita encontrada no README de {} apontando para {}",
                        repo.full_name, target_repo.full_name
                    )),
                    description: Some(format!("Referenciado em documentação de {}", repo.name)),
                    created_at: repo.created_at.clone(),
                    updated_at: None,
                });
            }
        }
    }

    // 3. Relações Verificadas entre Repositórios a partir de manifestos (ex: package.json)
    // REGRA ESTRITA: apenas referências explícitas verificáveis (URLs github/git),
    // sem inferir por mero nome do pacote no registro npm.
    for repo in repos.iter().filter(|r| valid_source(r)) {
        let manifest_str = match manifest_contents_map.get(&repo.id) {
            Some(s) if !s.is_empty() => s,
            _ => continue,
        };

        let manifest: serde_json::Value = match serde_json::from_str(manifest_str) {
            Ok(v) => v,
            Err(_) => continue,
        };

        let dep_section_names = [
            "dependencies",
            "devDependencies",
            "peerDependencies",
            "optionalDependencies",
        ];

        for section_name in dep_section_names {
            let section_obj = match manifest.get(section_name).and_then(|v| v.as_object()) {
                Some(obj) => obj,
                None => continue,
            };

            let mut dep_entries: Vec<(&String, &serde_json::Value)> = section_obj.iter().collect();
            dep_entries.sort_by(|a, b| a.0.cmp(b.0));
            for (dep_pkg_name, dep_target_val) in dep_entries {
                let dep_target = match dep_target_val.as_str() {
                    Some(s) => s,
                    None => continue,
                };

                for target_repo in &known_repos {
                    if target_repo.id == repo.id {
                        continue;
                    }

                    let escaped_full_name = regex::escape(&target_repo.full_name);
                    let dep_regex_str = format!(
                        r"(?i)(github\.com[/:#]|git\+https?://github\.com/|github:){escaped_full_name}(\.git)?(#|/|$)"
                    );

                    let matches_dep = Regex::new(&dep_regex_str)
                        .map(|re| re.is_match(dep_target))
                        .unwrap_or(false);

                    if matches_dep {
                        let rel_id = format!("rel_dep_{}_{}", repo.id, target_repo.id);

                        // Evita duplicar se declarado em mais de uma seção de dependências
                        if !relationships.iter().any(|r| r.id == rel_id) {
                            relationships.push(Relationship {
                                id: rel_id,
                                source: repo.id.to_string(),
                                target: target_repo.id.to_string(),
                                source_type: NodeType::Repository,
                                target_type: NodeType::Repository,
                                type_: RelationType::DependsOn,
                                provenance: RelationshipProvenance::Automatic,
                                verified: true,
                                evidence: Some(format!(
                                    "package.json: dependência \"{}\": \"{}\" aponta inequivocamente para {}",
                                    dep_pkg_name, dep_target, target_repo.full_name
                                )),
                                description: Some(format!(
                                    "Dependência declarada em manifesto ({})",
                                    dep_pkg_name
                                )),
                                created_at: repo.created_at.clone(),
                                updated_at: None,
                            });
                        }
                    }
                }
            }
        }
    }

    // 4. Forks com origem comprovada (Snapshot 1.1, ADR 0004): somente com
    // parentId numérico explícito E pai imediato presente no snapshot
    // (casado por ID imutável, nunca por nome/fullName e nunca via sourceId
    // para a raiz). Pai ausente -> nenhuma relação inventada. Snapshot 1.0
    // não tem parentId, logo nunca gera fork_of por esta via.
    let mut repos_by_id: HashMap<u64, &Repository> = HashMap::new();
    for repo in repos {
        repos_by_id.entry(repo.id).or_insert(repo);
    }
    for repo in repos.iter().filter(|r| valid_source(r)) {
        if !repo.fork {
            continue;
        }
        let Some(parent_id) = repo.parent_id else {
            continue;
        };
        if parent_id == repo.id {
            continue;
        }
        let Some(parent) = repos_by_id.get(&parent_id) else {
            continue;
        };
        relationships.push(Relationship {
            id: format!("rel_fork_{}_{}", repo.id, parent.id),
            source: repo.id.to_string(),
            target: parent.id.to_string(),
            source_type: NodeType::Repository,
            target_type: NodeType::Repository,
            type_: RelationType::ForkOf,
            provenance: RelationshipProvenance::Automatic,
            verified: true,
            evidence: Some(format!(
                "parentId explícito {} no snapshot 1.1 aponta para {} (ID {})",
                parent_id, parent.full_name, parent.id
            )),
            description: Some(format!("Fork de {}", parent.full_name)),
            created_at: repo.created_at.clone(),
            updated_at: None,
        });
    }

    // Deduplicação final por id estável (primeira ocorrência vence).
    let mut seen_ids = std::collections::HashSet::new();
    relationships.retain(|r| seen_ids.insert(r.id.clone()));
    relationships
}
