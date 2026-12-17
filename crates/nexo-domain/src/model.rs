use crate::annotations::UserAnnotations;
use crate::relations::Relationship;
use serde::ser::{Error as _, SerializeSeq, SerializeStruct};
use serde::{Deserialize, Serialize, Serializer};
use std::collections::BTreeMap;

/// Tipo de afiliação do usuário com o repositório no GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Affiliation {
    Owner,
    Collaborator,
    OrganizationMember,
}

/// Tipo de proprietário do repositório (usuário ou organização).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum OwnerType {
    User,
    Organization,
}

/// Proprietário de um repositório no GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryOwner {
    pub login: String,
    pub id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(rename = "type")]
    pub type_: OwnerType,
}

/// Sinais extraídos da inspeção da árvore de arquivos de um repositório.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TreeSignals {
    pub has_tests: bool,
    #[serde(default)]
    pub test_evidence: Vec<String>,
    #[serde(rename = "hasCI", alias = "hasCi")]
    pub has_ci: bool,
    #[serde(default)]
    pub ci_evidence: Vec<String>,
    pub has_documentation: bool,
    #[serde(default)]
    pub documentation_evidence: Vec<String>,
    pub readme_found: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub readme_path: Option<String>,
    pub contributing_found: bool,
    pub license_file_found: bool,
    #[serde(default)]
    pub package_json_found: bool,
    #[serde(default)]
    pub is_empty_repo: bool,
    pub tree_truncated: bool,
    pub tree_inspected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspection_error: Option<String>,
}

/// Resumo de uma organização do GitHub no snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Organization {
    pub id: u64,
    pub login: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    /// Obrigatório e anulável no contrato 1.0 (ausência é rejeitada).
    pub description: Option<String>,
    pub repository_count: u64,
}

/// Metadados do Snapshot do portfólio (Schema 1.0/1.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotMetadata {
    pub version: String,
    pub created_at: String,
    pub reference_date: String,
    pub authenticated_user: String,
    pub total_repositories: u64,
    #[serde(default)]
    pub incomplete_sync: bool,
    #[serde(default)]
    pub sync_warnings: Vec<String>,
}

/// Modelo completo de Repositório conforme especificação Snapshot 1.0/1.1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    pub id: u64,
    pub node_id: String,
    pub name: String,
    pub full_name: String,
    pub owner: RepositoryOwner,
    pub is_private: bool,
    pub html_url: String,
    /// Obrigatório e anulável no contrato 1.0 (ausência é rejeitada).
    pub description: Option<String>,
    pub fork: bool,
    /// Snapshot 1.1 (ADR 0004): ID imutável do pai imediato. Obrigatório-
    /// anulável em 1.1; ausente em 1.0 (internamente `None`). A presença em
    /// 1.0 e a ausência em 1.1 são erros da validação estrita, que conhece a
    /// versão. Nunca deduzido de nome/fullName. Na serialização isolada do
    /// repositório, `None` é omitido; quem garante null explícito em 1.1 (e
    /// ausência em 1.0) é o `Serialize` de [`Snapshot`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<u64>,
    /// Snapshot 1.1 (ADR 0004): ID imutável da raiz da rede de forks.
    /// Mesmas regras de presença de `parent_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<u64>,
    pub created_at: String,
    pub updated_at: String,
    pub pushed_at: String,
    pub size_kb: u64,
    pub stargazers_count: u64,
    pub watchers_count: u64,
    pub open_issues_count: u64,
    pub forks_count: u64,
    /// Obrigatório e anulável no contrato 1.0 (ausência é rejeitada).
    pub primary_language: Option<String>,
    #[serde(default)]
    pub languages: BTreeMap<String, u64>,
    pub archived: bool,
    pub disabled: bool,
    pub default_branch: String,
    pub affiliation: Affiliation,
    pub tree_signals: TreeSignals,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indicators: Option<crate::indicators::RepositoryIndicators>,
}

impl Repository {
    /// Construtor de conveniência para modelos de teste e integração com valores válidos.
    pub fn new(id: u64, name: impl Into<String>, full_name: impl Into<String>) -> Self {
        let name = name.into();
        let full_name = full_name.into();
        let owner_login = full_name
            .split('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("owner")
            .to_string();

        Self {
            id,
            node_id: format!("node_{id}"),
            name: name.clone(),
            full_name: full_name.clone(),
            owner: RepositoryOwner {
                login: owner_login,
                id: 1,
                avatar_url: None,
                type_: OwnerType::User,
            },
            is_private: false,
            html_url: format!("https://github.com/{full_name}"),
            description: None,
            fork: false,
            parent_id: None,
            source_id: None,
            created_at: "2025-01-01T00:00:00Z".into(),
            updated_at: "2025-01-01T00:00:00Z".into(),
            pushed_at: "2025-01-01T00:00:00Z".into(),
            size_kb: 0,
            stargazers_count: 0,
            watchers_count: 0,
            open_issues_count: 0,
            forks_count: 0,
            primary_language: None,
            languages: BTreeMap::new(),
            archived: false,
            disabled: false,
            default_branch: "main".into(),
            affiliation: Affiliation::Owner,
            tree_signals: TreeSignals::default(),
            indicators: None,
        }
    }
}

/// Snapshot completo contendo metadados, organizações, repositórios, relacionamentos e anotações.
///
/// A serialização depende da versão (ADR 0004): 1.0 SEM
/// `parentId`/`sourceId`; 1.1 COM ambos (null explícito quando `None`).
/// Espelho TS: `serializeSnapshot` em `src/shared/types.ts`. Um snapshot 1.0
/// com parentId/sourceId não-nulos é estado inconsistente e falha a
/// serialização em vez de descartar os campos silenciosamente.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub metadata: SnapshotMetadata,
    pub organizations: Vec<Organization>,
    pub repositories: Vec<Repository>,
    pub relationships: Vec<Relationship>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_annotations: Option<UserAnnotations>,
}

/// Visão de serialização de um repositório dentro de um snapshot: inclui ou
/// omite `parentId`/`sourceId` conforme a versão, preservando a ordem
/// canônica dos demais campos.
struct RepositorySnapshotView<'a> {
    repo: &'a Repository,
    include_origin: bool,
}

impl Serialize for RepositorySnapshotView<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let repo = self.repo;
        let mut state = serializer.serialize_struct("Repository", 27)?;
        state.serialize_field("id", &repo.id)?;
        state.serialize_field("nodeId", &repo.node_id)?;
        state.serialize_field("name", &repo.name)?;
        state.serialize_field("fullName", &repo.full_name)?;
        state.serialize_field("owner", &repo.owner)?;
        state.serialize_field("isPrivate", &repo.is_private)?;
        state.serialize_field("htmlUrl", &repo.html_url)?;
        state.serialize_field("description", &repo.description)?;
        state.serialize_field("fork", &repo.fork)?;
        if self.include_origin {
            state.serialize_field("parentId", &repo.parent_id)?;
            state.serialize_field("sourceId", &repo.source_id)?;
        }
        state.serialize_field("createdAt", &repo.created_at)?;
        state.serialize_field("updatedAt", &repo.updated_at)?;
        state.serialize_field("pushedAt", &repo.pushed_at)?;
        state.serialize_field("sizeKb", &repo.size_kb)?;
        state.serialize_field("stargazersCount", &repo.stargazers_count)?;
        state.serialize_field("watchersCount", &repo.watchers_count)?;
        state.serialize_field("openIssuesCount", &repo.open_issues_count)?;
        state.serialize_field("forksCount", &repo.forks_count)?;
        state.serialize_field("primaryLanguage", &repo.primary_language)?;
        state.serialize_field("languages", &repo.languages)?;
        state.serialize_field("archived", &repo.archived)?;
        state.serialize_field("disabled", &repo.disabled)?;
        state.serialize_field("defaultBranch", &repo.default_branch)?;
        state.serialize_field("affiliation", &repo.affiliation)?;
        state.serialize_field("treeSignals", &repo.tree_signals)?;
        if repo.indicators.is_some() {
            state.serialize_field("indicators", &repo.indicators)?;
        } else {
            state.skip_field("indicators")?;
        }
        state.end()
    }
}

impl Serialize for Snapshot {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let include_origin = self.metadata.version != "1.0";
        if !include_origin {
            for (i, repo) in self.repositories.iter().enumerate() {
                if repo.parent_id.is_some() || repo.source_id.is_some() {
                    return Err(S::Error::custom(format!(
                        "snapshot 1.0 não pode serializar parentId/sourceId não-nulos (repositories[{i}])"
                    )));
                }
            }
        }
        let mut state = serializer.serialize_struct("Snapshot", 5)?;
        state.serialize_field("metadata", &self.metadata)?;
        state.serialize_field("organizations", &self.organizations)?;
        // Repositórios via visão dependente da versão (ver RepositorySnapshotView).
        struct RepositoriesView<'a> {
            repos: &'a [Repository],
            include_origin: bool,
        }
        impl Serialize for RepositoriesView<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut seq = serializer.serialize_seq(Some(self.repos.len()))?;
                for repo in self.repos {
                    seq.serialize_element(&RepositorySnapshotView {
                        repo,
                        include_origin: self.include_origin,
                    })?;
                }
                seq.end()
            }
        }
        state.serialize_field(
            "repositories",
            &RepositoriesView {
                repos: &self.repositories,
                include_origin,
            },
        )?;
        state.serialize_field("relationships", &self.relationships)?;
        if self.user_annotations.is_some() {
            state.serialize_field("userAnnotations", &self.user_annotations)?;
        } else {
            state.skip_field("userAnnotations")?;
        }
        state.end()
    }
}
