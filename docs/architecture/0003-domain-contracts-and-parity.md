# ADR 0003 — Contratos de Domínio, Interoperabilidade JSON 1.0 e Matriz de Paridade Rust/TypeScript

- **Data:** 2026-11-10
- **Status:** Aprovada e implementada (Issue #3 / Milestone M1)
- **Contexto:** Fundação nativa Rust do domínio do NEXO (`crates/nexo-domain`), garantindo substituição determinística, pura e formalmente verificada da camada de modelos, validações, indicadores e relações anteriormente implementada em TypeScript.
- **Branch de implementação:** `feat/m1-rust-domain-parity`

---

## 1. Contexto e Decisão

O NEXO foi concebido como um observatório local-first de portfólios GitHub. Conforme definido no [ADR 0001](0001-rune-native-rebuild.md) e planejado no [ROADMAP.md](../../ROADMAP.md), a camada de domínio deve ser integralmente portada para Rust puro, livre de dependências de interface gráfica (Rune), aceleradores de GPU (`wgpu`) ou acoplamentos de rede/I-O.

A **Issue #3** estabeleceu o requisito de construir uma biblioteca Rust (`nexo-domain`) sem concessões ou simplificações ("zero TODOs, zero mocks"), garantindo **100% de paridade semântica**, **interoperabilidade exata com o formato Snapshot 1.0 e UserAnnotations 1.0** e **equivalência matemática comprovável contra a implementação de referência TypeScript**.

### Decisões Arquiteturais Fundamentais:
1. **Crate de Domínio Pura (`nexo-domain`):** Cobre exclusivamente modelos, tipos, validação de integridade, cálculo determinístico de indicadores técnicos, extração de relacionamentos com rastreamento estrito de proveniência e mesclagem de anotações com reconciliação Last-Write-Wins (LWW) e tombstones.
2. **Determinismo Temporal:** Qualquer cálculo dependente de tempo (ex: recência de commits/pushes) recebe explicitamente um carimbo `referenceDate` em formato ISO 8601 / RFC 3339. Relógios de sistema locais (`Utc::now()`) são proibidos nos cálculos de domínio, assegurando que o mesmo snapshot produza idênticos resultados em qualquer máquina e época.
3. **Não-Fabricação e Evidência Rigorosa:** Relações jamais são inferidas por similaridade fonética ou textual de nomes de repositórios. Forks sem repositório pai presente no snapshot nunca geram nós ou arestas artificiais.
4. **Isolamento de Dados Subjetivos:** Avaliações de negócio (`PotentialAssessment`) e curadoria de arestas manuais residem em `UserAnnotations`, estritamente segregadas dos fatos técnicos do snapshot.
5. **Oráculo de Testes Cruzados (Cross-Language Equivalence):** Uma suíte com 27 cenários sintéticos (23 originais + 4 do Snapshot 1.1, ADR 0004) de teste é executada concorrentemente no TypeScript e no Rust, comparando saídas normalizadas e garantindo divergência zero.

---

## 2. Inventário Completo TypeScript ↔ Rust

A correspondência de módulos, estruturas de dados, enums e funções entre a camada TypeScript legado (`src/shared/`) e a biblioteca Rust (`crates/nexo-domain/src/`) é mapeada a seguir:

| Responsabilidade | Módulo TypeScript | Módulo Rust | Tipos e Funções Equivalentes |
|---|---|---|---|
| **Modelos de Entidades** | `src/shared/types.ts` | `crates/nexo-domain/src/model.rs` | `Repository` ↔ `Repository`<br>`RepositoryOwner` ↔ `RepositoryOwner`<br>`OwnerType` ↔ `OwnerType`<br>`Affiliation` ↔ `Affiliation`<br>`TreeSignals` ↔ `TreeSignals`<br>`Organization` ↔ `Organization`<br>`SnapshotMetadata` ↔ `SnapshotMetadata`<br>`Snapshot` ↔ `Snapshot` |
| **Indicadores Técnicos** | `src/shared/indicators.ts` | `crates/nexo-domain/src/indicators.rs` | `IndicatorStatus` ↔ `IndicatorStatus`<br>`IndicatorDetail` ↔ `IndicatorDetail`<br>`RepositoryIndicators` ↔ `RepositoryIndicators`<br>`computeIndicators(repo, refDate)` ↔ `compute_indicators(repo, ref_date)` |
| **Relações de Grafo** | `src/shared/relations.ts` | `crates/nexo-domain/src/relations.rs` | `RelationType` ↔ `RelationType`<br>`RelationshipProvenance` ↔ `RelationshipProvenance`<br>`NodeType` ↔ `NodeType`<br>`Relationship` ↔ `Relationship`<br>`RelationshipTombstone` ↔ `RelationshipTombstone`<br>`extractExplicitRelationships(...)` ↔ `extract_explicit_relationships(...)` |
| **Anotações e Curadoria** | `src/shared/annotations.ts` | `crates/nexo-domain/src/annotations.rs` | `StrategicValue` ↔ `StrategicValue`<br>`CommercialPotential` ↔ `CommercialPotential`<br>`PotentialAssessment` ↔ `PotentialAssessment`<br>`UserAnnotations` ↔ `UserAnnotations`<br>`mergeUserAnnotations(...)` ↔ `merge_user_annotations(...)`<br>`mergeManualRelationships(...)` ↔ `merge_manual_relationships(...)`<br>`mergePotentialAssessments(...)` ↔ `merge_potential_assessments(...)`<br>`getRelationshipLogicalKey(...)` ↔ `get_relationship_logical_key(...)` |
| **Validação e Integridade** | `src/shared/validation.ts` | `crates/nexo-domain/src/validation.rs` | `ValidationResult<T>` ↔ `Result<T, Vec<ValidationErrorDetail>>`<br>`validateSnapshot(value)` ↔ `validate_snapshot(value)`<br>`validateAnnotations(value)` ↔ `validate_annotations(value)`<br>`ValidationErrorDetail` |
| **Importação Legada** | `src/shared/legacy-import.ts` | `crates/nexo-domain/src/legacy_import.rs` | `importLegacySnapshot(input)` ↔ `import_legacy_snapshot(value)`<br>`LegacyNormalization {path, description}` (§12) |
| **Erros e Resultados** | N/A (Exceções soltas) | `crates/nexo-domain/src/error.rs` | `NexoError` (`thiserror`), `Result<T>` |
| **Estado e Visão** | `src/shared/types.ts` | `crates/nexo-domain/src/types.rs` | `ViewMode` (Dashboard, Graph, Table)<br>`NexoState` (estado de visualização reativo) |

---

## 3. Mapeamentos de Campos, Tipagem e Estratégia Serde

A serialização e desserialização em Rust utiliza o ecossistema `serde` e `serde_json`, obedecendo rigorosamente à convenção de nomenclatura do JSON 1.0 legado:

### 3.1 Convenção de Cases
- **Structs e Campos JSON:** Regra global `#[serde(rename_all = "camelCase")]`. Campos como `fullName`, `isPrivate`, `sizeKb`, `createdAt`, `openIssuesCount` mantêm compatibilidade com o formato TypeScript.
- **Enums de Domínio:** Regra `#[serde(rename_all = "snake_case")]` para a maioria dos identificadores textuais serializados:
  - `Affiliation`: `"owner"`, `"collaborator"`, `"organization_member"`
  - `IndicatorStatus`: `"passed"`, `"failed"`, `"unknown"`, `"partial"`
  - `RelationType`: `"belongs_to"`, `"references"`, `"depends_on"`, `"fork_of"`, `"custom"`
  - `RelationshipProvenance`: `"automatic"`, `"manual"`
  - `NodeType`: `"repository"`, `"organization"`
  - `StrategicValue`: `"low"`, `"medium"`, `"high"`, `"critical"`
  - `CommercialPotential`: `"none"`, `"experimental"`, `"viable"`, `"production_ready"`
- **Enum de Tipo de Proprietário:** `OwnerType` utiliza `#[serde(rename_all = "PascalCase")]`, gerando `"User"` e `"Organization"`.

### 3.2 Casos Especiais de Serialização
- **Campo `hasCI`:** No schema original TypeScript, o campo foi emitido ora como `hasCI` (acrônimo maiúsculo) ora como `hasCi`. A struct `TreeSignals` em Rust acomoda essa variação via:
  ```rust
  #[serde(rename = "hasCI", alias = "hasCi")]
  pub has_ci: bool,
  ```
- **Campo Reservado `type`:** O campo JSON `"type"` mapeia para `type_` em Rust via `#[serde(rename = "type")]`.
- **Identificadores de 64 bits:** Identificadores do GitHub (como IDs de repositório e organização) são modelados explicitamente como `u64`. Isso previne truncamento e overflow que ocorrem em linguagens ou parsers que utilizam inteiros de 32 bits assinados, mantendo precisão exata para repositórios com IDs elevados (como `8589934592` testado na suíte).
- **Tratamento de Nulos e Omissão:** Campos opcionais como `description`, `primary_language`, `avatar_url`, `readme_path` utilizam `Option<T>` com `#[serde(default, skip_serializing_if = "Option::is_none")]`. Coleções ausentes recebem automaticamente `Vec::new()` ou `BTreeMap::new()` através de `#[serde(default)]`.
- **Determinismo em Mapas:** Dicionários e coleções associativas utilizam `std::collections::BTreeMap` em vez de `HashMap`, assegurando que a serialização JSON ordene as chaves de forma lexicográfica consistente.

---

## 4. Validação Invariante e Relatório com Caminho Tipado

A validação em Rust (`validation.rs`) não depende do runtime do Zod, mas implementa um motor de validação estático e não destrutivo que inspeciona referências `&serde_json::Value` e emite `ValidationErrorDetail`:

```rust
pub struct ValidationErrorDetail {
    pub path: String,
    pub message: String,
}
```

### 4.1 Invariantes Verificados:
1. **Contrato de Versão:**
   - `metadata.version` deve ser `"1.0"` ou `"1.1"` (ADR 0004). Qualquer outro valor (ex: `"2.0"`) é rejeitado com mensagem no caminho `metadata.version`.
   - `userAnnotations.schemaVersion` deve ser estritamente `"1.0"`.
2. **Campos Obrigatórios:** Ausência de campos indispensáveis (`metadata`, `authenticatedUser`, `name`, `fullName`, `owner`, `id`) emite mensagens no formato `<caminho>: campo obrigatório ausente`.
3. **Formatação de Datas:** `createdAt`, `updatedAt`, `pushedAt`, `referenceDate`, `exportedAt`, `deletedAt`, `relationships[].createdAt`/`updatedAt` e `potentialAssessments[].updatedAt` são validados contra a gramática estrita de RFC 3339 / ISO 8601. Strings arbitrárias ou timestamps corrompidos são rejeitados com `data inválida (esperado formato ISO 8601 / RFC 3339)`.
4. **Limites de Escores:** Escores de indicadores pré-computados devem residir no intervalo `[0, 100]`.
5. **Unicidade de Identidades:** Repositórios e organizações com identificadores (`id`) duplicados geram erro de validação imediato, prevenindo estados corrompidos no grafo e no armazenamento.
6. **Consistência de Metadados:** Se `metadata.totalRepositories` divergir da contagem de elementos na lista `repositories`, a validação aponta a incongruência no caminho `metadata.totalRepositories`.

---

## 5. Indicadores Técnicos: Fórmulas, Pesos e Exclusão Dinâmica de Unknown

O NEXO avalia a maturidade técnica de cada repositório através de 5 indicadores determinísticos com pesos fixos:

```text
Indicador                    Peso Base
--------------------------------------
Infraestrutura de Testes        25%
Configuração de CI              20%
Documentação do Projeto         25%
Recência de Atividade           15%
Sinais de Manutenção            15%
--------------------------------------
Soma Total                     100%
```

### 5.1 Fórmulas e Regras de Avaliação

#### 1. Infraestrutura de Testes (25%)
- **Evidências:** Diretórios e arquivos de teste detectados (`test_evidence`).
- **Pontuação:**
  - `hasTests && test_evidence.len() >= 2`: Score 100 (`passed`).
  - `hasTests && test_evidence.len() == 1`: Score 70 (`partial`).
  - Sem `hasTests` ou sem evidências: Score 0 (`failed`); árvore truncada sem testes: `unknown`.

#### 2. Configuração de CI (20%)
- **Evidências:** Workflows de CI detectados (`ci_evidence`), tais como `.github/workflows/` ou `.gitlab-ci.yml`.
- **Pontuação:**
  - `hasCI == true`: Score 100 (`passed`), sem gradação por contagem de evidências.
  - `hasCI == false`: Score 0 (`failed`); com árvore truncada, `unknown`.

#### 3. Documentação do Projeto (25%)
- **Pontuação Cumulativa (máx 100):**
  - README encontrado: +40 pontos.
  - Descrição do repositório preenchida: +20 pontos.
  - Documentação adicional (`docs/`, etc.): +20 pontos.
  - Guia de contribuição (`CONTRIBUTING.md`): +10 pontos.
  - Arquivo de licença (`LICENSE`): +10 pontos.
- **Status:** `>= 70` → `passed`; `>= 40` → `partial`; `< 40` → `failed`.

#### 4. Recência de Atividade (15%)
Calculada exclusivamente a partir da diferença em dias corridos entre `referenceDate` e `pushedAt`:
- $\le 30$ dias: Score 100 (`passed`)
- $\le 90$ dias: Score 80 (`passed`)
- $\le 180$ dias: Score 60 (`partial`)
- $\le 365$ dias: Score 40 (`partial`)
- $> 365$ dias: Score 15 (`failed`)
- `pushedAt` ou `referenceDate` inválidos: `unknown`, Score 0 (ausência de evidência não reprova nem aprova).

#### 5. Sinais de Manutenção (15%)
- **Repositório Arquivado (`archived == true`):** Score fixo de 10 (`failed`).
- **Repositório Ativo:** Base de 80 pontos:
  - Repositório desativado (`disabled == true`): base 0.
  - Repositório vazio (`sizeKb == 0`): penalidade de -20 pontos.
  - Branch padrão é `"main"`: bônus de +10 pontos.
  - Arquivo de licença presente: bônus de +10 pontos.
  - Clampar para o intervalo `[0, 100]`. Status `>= 70` → `passed`; senão `partial`.

### 5.2 Exclusão Dinâmica de Unknown na Média Ponderada
Quando um indicador possui status `Unknown`, ele é **completamente excluído do numerador e do denominador** no cálculo da média ponderada:

$$\text{OverallQualityScore} = \text{round}\left( \frac{\sum_{i \notin \text{Unknown}} (\text{score}_i \times \text{peso}_i)}{\sum_{i \notin \text{Unknown}} \text{peso}_i} \right)$$

Se **todos** os indicadores resultarem em `Unknown` (ex: repositório com árvore não inspecionada e sem datas válidas), o peso total é 0 e o `OverallQualityScore` resultante é fixado em `0`.

---

## 6. Tratamento de Evidência Insuficiente e Incerteza

O NEXO segue o princípio da **transparência e honestidade epistemológica**: a ausência de prova técnica não autoriza penalizar um repositório como reprovado.

1. **Árvore de Arquivos Não Inspecionada (`tree_inspected == false`):**
   - Os indicadores de Teste e CI retornam `status: IndicatorStatus::Unknown`, `score: 0`.
   - Limitações explicitam: *"A ausência de acesso à árvore impede checar arquivos. Não foi presumido resultado negativo."*
   - O indicador de Documentação retorna Score 40 com status `Unknown` se houver descrição pública válida (> 5 unidades UTF-16 após trim), ou 0/`Unknown` sem descrição.
2. **Árvore Truncada pelo GitHub (`tree_truncated == true`):**
   - Se nenhuma evidência positiva de testes for localizada, o status retornado é `Unknown` (e não `Failed`), pois arquivos de teste podem ter sido omitidos em subdiretórios profundos além do limite da API.
3. **Erros de Inspeção (`inspection_error`):**
   - Erros reportados pela API (como rate limit, timeout ou permissões) são capturados nos inputs estruturados do indicador para auditoria.

---

## 7. Relações do Grafo, Proveniência e Não-Fabricação

O grafo de portfólio suporta 5 tipos de relação (`RelationType`):
- `belongs_to`: Vínculo entre repositório e organização.
- `references`: Citação explícita de outro repositório em documentação (`README.md`).
- `depends_on`: Dependência de manifesto (`package.json`) com especificação de repositório git/github.
- `fork_of`: Derivação de código com repositório de origem comprovado.
- `custom`: Relação inserida manualmente pelo usuário.

### 7.1 Regras de Proveniência Estrita (`extract_explicit_relationships`)
1. **Proibição de Inferência Heurística por Nomes:** Jamais são criadas arestas com base em similaridade fonética, prefixos ou sufixos comuns (ex: `nexo-core` e `nexo-ui` não formam relação a menos que haja citação explícita).
2. **Isolamento de Forks Sem Origem Provada:**
   - Se um repositório estiver marcado com `fork: true`, mas o repositório pai não constar no snapshot e não houver metadado inequívoco de origem, **nenhuma relação `fork_of` é fabricada**.
   - O repositório permanece no grafo com seu badge de fork, sem arestas direcionadas a alvos fantasmas.
3. **Dependências em Manifestos:**
   - Ao inspecionar `package.json`, apenas declarações de dependência que apontam expressamente para URLs ou especificadores de repositório (`git+https://github.com/...`, `github:org/repo`) geram `depends_on`.
   - Pacotes de registros públicos padrão (ex: `react`, `lodash`, `serde`) são ignorados para evitar arestas falsas em repositórios que meramente compartilham o mesmo pacote externo.
4. **Referências em Documentação:**
   - Citações em links Markdown `[texto](...full_name...)` ou URLs explícitas `github.com/org/repo` no `README.md` geram relações do tipo `references` com proveniência `automatic` e `verified: true`.
   - Auto-referências (repositório referenciando a si mesmo) são filtradas.

---

## 8. Anotações do Usuário, LWW e Prevenção de Ressurreição

As anotações manuais representam o conhecimento subjetivo do desenvolvedor sobre seu portfólio. A reconciliação entre estados locais e importados segue regras estritas:

### 8.1 Resolução de Conflitos Last-Write-Wins (LWW)
- Ao mesclar duas anotações para o mesmo repositório ou aresta, os timestamps ISO 8601 (`updated_at` / `deleted_at`) são convertidos para milissegundos UTC.
- **Regra de Empate:** Se `incoming_timestamp > local_timestamp`, o valor de `incoming` é aceito. Se `incoming_timestamp <= local_timestamp` ou se a data de incoming for inválida, **o registro local é preservado** (*tie favors local*).

### 8.2 Chave Lógica Direcionada
A identidade de relacionamentos manuais e tombstones é consolidada através da chave estável:
$$\text{logical\_key} = \text{source} \mathbin{::} \text{target} \mathbin{::} \text{type}$$
Arestas direcionadas em sentidos opostos (`A -> B` e `B -> A`) produzem chaves diferentes e são mantidas isoladamente.

### 8.3 Tombstones e Prevenção de Ressurreição
- Exclusões manuais geram `RelationshipTombstone` contendo a chave lógica e o timestamp `deleted_at`.
- Durante importações, sincronizações ou mesclagens, se uma relação existir mas seu carimbo de modificação for $\le \text{deleted\_at}$, a relação é descartada, impedindo a ressurreição de dados já apagados pelo usuário.
- Uma relação pode ser re-criada legitimamente no futuro se e somente se o seu timestamp de criação/atualização for **estritamente posterior** ao `deleted_at` do tombstone.

---

## 9. Matriz de Equivalência Transversal (26 Cenários)

Para verificar a paridade entre TypeScript e Rust, foi construída uma matriz executável de 27 cenários sintéticos em `fixtures/domain/` (comparação integral de saídas; bordas unicode/regex documentadas na §11):

| ID | Cenário / Fixture | Tipo | Invariante Comprovado |
|---|---|---|---|
| 01 | `valid_complete_snapshot.json` | Válido | Snapshot canônico com repositórios, orgs, relações e anotações completas. |
| 02 | `valid_with_defaults_and_optionals_missing.json` | Válido | Campos opcionais ausentes e coleções omitidas com defaults seguros (`null` em opcional é rejeitado). |
| 03 | `empty_snapshot.json` | Válido | Snapshot com 0 repositórios, 0 organizações e 0 relações. |
| 04 | `archived_repository.json` | Válido | Repositório arquivado recebe score 10 em manutenção (`failed`). |
| 05 | `disabled_repository.json` | Válido | Repositório desativado recebe score 0 na base de manutenção (`partial`). |
| 06 | `uninspected_tree.json` | Válido | Árvore inacessível resulta em `unknown` nos indicadores sem penalizar falsamente. |
| 07 | `truncated_tree.json` | Válido | Árvore truncada pelo GitHub emite `unknown` para ausência de testes. |
| 08 | `inspection_error.json` | Válido | Erros de inspeção de árvore são registrados estruturadamente nos inputs. |
| 09 | `different_affiliations.json` | Válido | Exercício completo de `owner`, `collaborator` e `organization_member`. |
| 10 | `large_ids_and_renamed_entities.json` | Válido | Identificadores grandes (`> 2^31 - 1`, até o teto do contrato `2^53 - 1`) sem perda de precisão; acima do teto, rejeitado nos dois lados. |
| 11 | `precomputed_indicators.json` | Válido | Paridade de serde para snapshots que já contêm indicadores calculados. |
| 12 | `unknown_and_partial_indicators.json` | Válido | Normalização ponderada com múltiplos indicadores `partial` e `unknown`. |
| 13 | `belongs_to_relations.json` | Válido | Extração estrita de relações de afiliação e pertencimento a organizações. |
| 14 | `explicit_readme_references.json` | Válido | Extração de referências verificadas via links Markdown e URLs no README. |
| 15 | `explicit_manifest_dependencies.json` | Válido | Extração de dependências em `package.json` com URLs explícitas de repositórios. |
| 16 | `manual_and_automatic_relations.json` | Válido | Coexistência ordenada de arestas automáticas (verificadas) e manuais (curadoria). |
| 17 | `fork_with_proven_origin.json` | Válido | Snapshot **1.1** (convertida na Etapa 2, ADR 0004): `fork_of` **extraída** de `parentId` numérico com pai presente. |
| 18 | `fork_without_proven_origin.json` | Válido | Garantia de **zero** arestas fabricadas quando o pai do fork não existe no snapshot. |
| 19 | `annotations_and_tombstones.json` | Válido | Mesclagem LWW de avaliações, reconciliação de tombstones e não-ressurreição. |
| 20 | `unknown_version.json` | Inválido | Rejeição imediata de snapshots com versão de schema `"2.0"`. |
| 21 | `missing_mandatory_fields.json` | Inválido | Rejeição por ausência de campos obrigatórios (`name`, `authenticatedUser`). |
| 22 | `invalid_types_and_malformed_dates.json` | Inválido | Rejeição por IDs em formato string e carimbos de data ISO malformados. |
| 23 | `inconsistent_identities.json` | Inválido | Rejeição por IDs duplicados e divergência na contagem de `totalRepositories`. |
| 24 | `fork_chain_1_1.json` | Válido | Cadeia A←B←C em 1.1: só arestas imediatas C→B e B→A, nenhuma C→A via `sourceId` (ADR 0004). |
| 25 | `fork_parent_absent_1_1.json` | Válido | Pai imediato ausente com `sourceId` presente: zero `fork_of` inventada (ADR 0004). |
| 26 | `legacy_1_0_no_fork_of.json` | Válido | Fork legado 1.0 sem campo de origem: lido e válido, zero `fork_of` inventada (ADR 0004). |
| 27 | `invalid_snapshot_1_1.json` | Inválido | Snapshot 1.1 com `sourceId` não-nulo e `parentId` nulo: rejeitado nos dois lados com o mesmo erro tipado (ADR 0004). |

### 9.1 Comandos de Execução e Reprodução
- **Referência TypeScript:** `npm run test:parity` **verifica** a saída TS contra os goldens commitados e falha (exit != 0) em divergência, se qualquer dos 27 cenários obrigatórios estiver ausente (fixture ou golden), ou se a pasta de fixtures estiver vazia/inexistente — nunca passa avaliando menos cenários. A lista obrigatória tem fonte única em `fixtures/scenarios.json`, lida pelo harness TS (`REQUIRED_SCENARIOS`) e pelo `equivalence_runner.rs` — sem lista espelhada para dessincronizar. Golden órfão em `expected/` (sem fixture correspondente) também falha na verificação. Regenerar goldens é explícito e separado: `npm run test:parity:generate` (`--write`), sempre com revisão do diff; o modo `--write` também falha sem fixture obrigatória e, nesse caso, não gera golden algum (geração parcial não mascara a ausência). Testes negativos do harness: `src/test/parity-harness.test.ts`.
- **Oráculo Rust:** `cargo test -p nexo-domain --test equivalence_runner` compara a saída Rust **integral** com o golden: indicadores incl. `inputs`, relações incl. `evidence`/`description`/`createdAt`, anotações incl. `authenticatedUser` e assessments completos, e erros de validação com caminho e mensagem.
- **Suíte Completa:**
  ```bash
  npm run test:parity && cargo test -p nexo-domain --test equivalence_runner
  ```

---

## 10. Interfaces para as Próximas Issues do Milestone

A crate `nexo-domain` atua como o alicerce estável para todo o roadmap subsequente:

```text
nexo-domain (Crate de Domínio Pura)
  │
  ├──► Issue #4: nexo-storage (Persistência segura, CRUD de anotações, exportação)
  │      └── Consome: Snapshot, UserAnnotations, merge_user_annotations, validate_snapshot
  │
  ├──► Issue #5: nexo-desktop Dashboard (Visualização de métricas e filtros)
  │      └── Consome: Repository, RepositoryIndicators, compute_indicators, IndicatorStatus
  │
  ├──► Issue #6: nexo-desktop Grafo Rune (Layout e renderização nativa de nós/arestas)
  │      └── Consome: Relationship, RelationType, RelationshipTombstone, get_relationship_logical_key
  │
  └──► Issue #7: nexo-github (Cliente assíncrono de sincronização em Rust)
         └── Consome: Repository, TreeSignals, Organization, SnapshotMetadata, extract_explicit_relationships
```

---

## 11. Divergências Justificadas e Evolução de Versões

Correções da revisão da issue #12 (branch `muse/m1-domain-parity-fixes`) alinharam TS e Rust; os itens abaixo são as divergências **em relação ao TS histórico**, aplicadas igualmente nos dois lados e registradas como divergência versionada do contrato 1.0 (sem mudança de formato):

1. **Validação estrita idêntica nos dois lados:** datas na gramática única RFC 3339 com fuso ou `YYYY-MM-DD` (UTC) — datetimes ingênuos, formatos livres, separador espaço, `t`/`z` minúsculos e leap second rejeitados; IDs positivos e únicos (repositórios e organizações) até o teto `2^53 - 1`; contagens/`sizeKb`/`languages` inteiros não-negativos (float integral em JSON, ex. `5.0`, é lido como inteiro nos dois lados); escores inteiros 0–100; `name`/`fullName`/`login`/`authenticatedUser` não-vazios. Erros com caminho tipado e mensagens idênticas nos dois validadores.
2. **Null × ausente conforme o contrato:** campos anuláveis obrigatórios (`description`, `primaryLanguage`, `Organization.description`) devem estar presentes; campos opcionais rejeitam `null` e são omitidos na serialização quando ausentes. Coleções de anotações ausentes usam default; `null` é rejeitado. Round-trip é idempotente: opcionais sem default ausentes continuam omitidos, e campos com default do contrato (`languages`, evidências, coleções de anotações etc.) são materializados na saída. Campos desconhecidos são descartados nos dois lados (zod/serde), de forma documentada.
3. **Determinismo:** merge de anotações ordenado por chave lógica, assessments em ordem numérica de chave, `authenticatedUser` vazio equivale a ausente, `exportedAt` gerado em ISO 8601 com milissegundos `Z`; extração de relações sem relógio de parede, duplicatas de `fullName` colapsam num único alvo e a evidência de manifesto é escolhida em ordem alfabética de pacote. Descrição conta unidades UTF-16 nos dois lados.
4. **Aliasing Permissivo para `hasCI`:** arquivos gravados por versões antigas da CLI Node continuam legíveis: `hasCi` é aceito na entrada e normalizado para `hasCI` na saída, nos dois lados.
5. **`fork_of` — resolvido pelo Snapshot 1.1 (ADR 0004):** o Snapshot 1.0 não possuía campo de origem do fork (`parent`/`source`); só o booleano `fork`, e nenhuma aresta `fork_of` era extraída sem evidência explícita. A proposta original (`parentFullName`) foi substituída pela decisão do mantenedor (2026-12-16) por **`parentId`/`sourceId` numéricos** (IDs imutáveis do GitHub, obrigatórios-anuláveis em 1.1, proibidos em 1.0), implementada na branch `muse/snapshot-1-1-parent-id`: extração somente com `parentId` explícito e pai imediato presente no snapshot (casado por ID, nunca via `sourceId`), produtor buscando `parent.id`/`source.id` no detalhe só para forks, e matriz de paridade ampliada para 27 cenários. Contrato completo, regras de validação/serialização e justificativas no [ADR 0004](0004-snapshot-1-1-parent-id.md). Snapshots 1.0 continuam legíveis e nunca geram `fork_of` inventada.
6. **`report.ts` fora do escopo da #3:** `generateMarkdownReport` é responsabilidade da issue #4 (persistência, importação/exportação e relatórios completos em Rust); não foi portado na #3 e permanece apenas no TS legado até lá.
7. **Evolução de Esquema:** O formato Snapshot 1.0 é imutável; o schema 1.1 (ADR 0004) foi introduzido preservando a leitura de arquivos 1.0. Versões futuras devem seguir o mesmo caminho: contrato explícito, retrocompatibilidade de leitura e matriz de paridade ampliada.

### 11.1 Tabela antes/depois — TS histórico × contrato estrito atual

"Antes" é o TS histórico pré-validação-estrita: `validateSnapshot` era só o schema zod (`z.string()` para datas e strings-chave, `z.number()` para IDs/contagens/escores), sem checagens semânticas adicionais. "Depois" é o validador estrito espelhado atual (`src/shared/validation.ts` × `crates/nexo-domain/src/validation.rs`, gramática de datas em `src/shared/annotations.ts` × `crates/nexo-domain/src/annotations.rs`). Cada linha é conferível contra esse código e contra `src/test/parity-fixes.test.ts` / `crates/nexo-domain/tests/parity_fixes_tests.rs`.

**Datas** — campos: `metadata.createdAt`, `metadata.referenceDate`, `repositories[].createdAt/updatedAt/pushedAt`, `relationships[].createdAt` (+ `updatedAt` opcional), `userAnnotations.manualRelationships[].createdAt` (+ `updatedAt` opcional), `deletedRelationships[].deletedAt`, `userAnnotations.exportedAt`, `potentialAssessments[].updatedAt`:

| Forma | Exemplo | Antes (TS histórico) | Depois (estrito TS/Rust) |
|---|---|---|---|
| RFC 3339 com `Z` | `2026-11-01T12:00:00.000Z` | aceita | aceita (fração de segundos de qualquer tamanho, ex. `.5`, `.123456789`) |
| RFC 3339 com offset | `2026-11-01T12:00:00-04:00` | aceita | aceita |
| Somente data | `2026-11-01` | aceita | aceita (meia-noite UTC) |
| Datetime ingênuo (sem fuso) | `2026-11-01T12:00:00` | aceita (interpretada no fuso local ao converter) | **rejeitada** (só via importação legada, §12, assumindo UTC) |
| Separador espaço | `2026-11-01 12:00:00Z` | aceita | **rejeitada** |
| `t`/`z` minúsculos | `2026-11-01t12:00:00z` | aceita | **rejeitada** |
| Leap second | `2026-11-01T12:00:60Z` | aceita | **rejeitada** (segundos `00`–`59`) |
| Formato livre | `Nov 1 2026`, `01/11/2026`, `2026/11/01` | aceita (qualquer string) | **rejeitada** |
| Data de calendário inexistente | `2026-13-01`, `2026-02-30` | aceita | **rejeitada** |
| String vazia | `""` | aceita | **rejeitada**, exceto `relationships[].updatedAt: ""`, que equivale a ausente |
| Não-string (número/null/ausente) | `123`, `null` | rejeitada (zod) | rejeitada, com caminho e mensagem tipados |

**Valores numéricos:**

| Campo(s) | Antes (TS histórico) | Depois (estrito TS/Rust) |
|---|---|---|
| IDs: `repositories[].id`, `owner.id`, `organizations[].id`, `potentialAssessments[].repositoryId` | qualquer número: `0`, negativo, float não-integral (ex. `1.5`) e acima de `2^53 - 1` (com perda de precisão no `JSON.parse`) eram aceitos | inteiro positivo `1..=9007199254740991` (`2^53 - 1`); `id = 0`, negativo, não-integral e acima do teto **rejeitados** |
| Contagens/tamanhos: `metadata.totalRepositories`, `sizeKb`, `stargazersCount`, `watchersCount`, `openIssuesCount`, `forksCount`, `organizations[].repositoryCount`, valores de `languages` | qualquer número, incl. negativo e float não-integral | inteiro não-negativo até `2^53 - 1`; negativo/não-integral/acima do teto **rejeitados** |
| Float integral em campo inteiro | aceito (ex. `sizeKb: 100.0`) | aceito como o inteiro correspondente (`100`) nos dois lados — o `JSON.parse` não distingue `100.0` de `100`, e o Rust faz a mesma leitura |
| Escores: `indicators.*.score`, `overallQualityScore` | qualquer número em `[0, 100]`, incl. float não-integral (`85.5`) | inteiro em `[0, 100]`; `85.5` **rejeitado**, `85.0` aceito como `85`; fora de `[0, 100]` rejeitado nos dois |
| IDs duplicados de repositórios/organizações / `totalRepositories` divergente da lista | aceitos (sem checagem semântica) | **rejeitados** com caminho tipado (duplicidade só é checada para repositórios e organizações; relações/assessments não têm essa checagem) |

**Strings-chave e null × ausente:**

| Caso | Antes (TS histórico) | Depois (estrito TS/Rust) |
|---|---|---|
| Strings-chave vazias/só-espaços: `metadata.authenticatedUser`, `repositories[].name/fullName`, `owner.login`, `organizations[].login`, `id/source/target` de relações e tombstones | aceitas (`z.string()` sem mínimo) | **rejeitadas** (vazio após trim — whitespace Unicode e BOM; NEL `U+0085` não é trimado nos dois lados) |
| Demais strings obrigatórias (`nodeId`, `htmlUrl`, `defaultBranch`, `id/name/summary/calculation` de indicadores etc.) | vazia aceita | vazia continua aceita (só o tipo é exigido) |
| Anulável obrigatório (`description`, `primaryLanguage`, `organizations[].description`) | presente como string ou `null`; ausente rejeitado | **sem mudança de aceitação**; ausente rejeitado, `null` aceito |
| Opcional sem default (`avatarUrl`, `readmePath`, `inspectionError`, `evidence`, `name` de org, `userAnnotations`, `indicators`, `relationships[].updatedAt` etc.) | ausente aceito, `null` rejeitado | **sem mudança de aceitação**; ausente aceito e omitido na saída, `null` rejeitado |
| Com default do contrato (`syncWarnings`, `languages`, evidências de `treeSignals`, coleções de anotações, `tags`, `incompleteSync`, `packageJsonFound`, `isEmptyRepo`) | ausente → default, `null` rejeitado (os dois booleanos de `treeSignals` foram adicionados depois, com default `false`, para arquivos antigos continuarem legíveis) | **sem mudança de aceitação**; ausente → default materializado na saída, `null` rejeitado |
| Obrigatório não-anulável (`metadata`, `repositories`, `organizations`, `relationships`, campos escalares obrigatórios) | ausente ou `null` rejeitados | rejeitados nos dois casos, com caminho e mensagem tipados idênticos TS/Rust |
| `hasCi` em vez de `hasCI` | rejeitado (campo desconhecido descartado e `hasCI` ausente) | aceito como alias e normalizado para `hasCI` na saída |
| Campos desconhecidos | descartados silenciosamente (zod) | descartados na validação estrita (zod/serde); na importação legada (§12) a remoção é registrada no relatório |
| `metadata.version` ∉ {`"1.0"`, `"1.1"`} / `schemaVersion` ≠ `"1.0"` | rejeitado (literal zod) | rejeitado com mensagem tipada; versão desconhecida não é migrável (§12); 1.1 aceita desde o ADR 0004 |

---

## 12. Importação/migração de snapshots 1.0 históricos

Snapshots gravados antes da validação estrita podem conter formas legadas. A maioria já é aceita pela validação estrita (float integral em campo inteiro, defaults ausentes materializados, alias `hasCi` — inclusive divergente, em que o canônico vence — e campos desconhecidos descartados); a única forma aceita **somente** pela importação legada é o datetime ingênuo sem fuso. A importação existe para tornar explícito e auditável o que a validação estrita faria em silêncio, além de normalizar a data ingênua. A migração é **explícita e auditável**, nunca um afrouxamento do validador:

- **API espelhada:** `importLegacySnapshot(input)` em `src/shared/legacy-import.ts` (aceita o texto JSON ou um objeto já analisado) e `import_legacy_snapshot(value)` em `crates/nexo-domain/src/legacy_import.rs` (recebe `&serde_json::Value`). Ambas retornam o snapshot canônico **validado pela validação estrita** mais a lista de normalizações aplicadas (`{path, description}` por item, mesma ordem nos dois lados), ou os erros tipados da validação (`caminho: mensagem` no TS, `ValidationErrorDetail` no Rust). A entrada não é mutada.
- **Normalizações seguras (somente em campos conhecidos do contrato, nunca em strings/números arbitrários como `indicators.*.inputs`):**
  1. Datetimes ingênuos `YYYY-MM-DDTHH:MM:SS[.fração]` (fração de segundos de qualquer tamanho) em campos de data — incluindo `manualRelationships[].createdAt/updatedAt` são assumidos **UTC** e reescritos em RFC 3339 com `Z`, desde que sejam data/hora de calendário real. Separador espaço, `t`/`z` minúsculos e formatos livres **não** são normalizados (ambíguos quanto a fuso/formato) e continuam rejeitados.
  2. Floats integrais em campos inteiros (incl. escores) são convertidos para inteiros e registrados na forma canônica única `<inteiro>.0 -> <inteiro>` nos dois lados (a notação original, ex. `1e0`, não é preservada no relatório). No Rust o `Value` preserva a distinção `5.0` × `5`; no TS a detecção usa a notação original quando a entrada é o texto JSON — se a entrada já é um objeto JS, o `JSON.parse` já apagou a distinção, o valor já é o inteiro e não há o que converter nem registrar (sem perda).
  3. Coleções opcionais ausentes (e os defaults booleanos `incompleteSync`, `packageJsonFound`, `isEmptyRepo`) são preenchidas com os defaults do contrato e registradas. Estruturas opcionais inteiras ausentes (`userAnnotations`, `indicators`) **não** são fabricadas.
  4. Alias `hasCi` é renomeado para `hasCI`; se ambos estiverem presentes com o mesmo valor, o alias é removido e registrado; valores divergentes são conflito e a importação falha com erro tipado em `treeSignals.hasCI` (não se chuta um dos dois).
  5. Campos desconhecidos são removidos da forma canônica **e registrados** no relatório — a perda nunca é silenciosa; quem importa decide se persiste o resultado.
- **Não normalizável com segurança (continua rejeitado, mesmo formato de erro da validação):** data em formato livre ambíguo ou de calendário inexistente, float não-integral onde inteiro é exigido, `id = 0`/ausente/negativo/acima de `2^53 - 1`, versão desconhecida (`∉ {"1.0", "1.1"}`), strings-chave vazias/só-espaços, `null` onde o contrato exige ausência, IDs duplicados e `totalRepositories` divergente. Nenhum valor é arredondado, truncado ou inventado.
- **Snapshot já canônico** (defaults explícitos, `hasCI`, datas RFC 3339/só-data, inteiros em notação inteira, sem campos desconhecidos) importa com **zero normalizações** e saída idêntica à entrada.
- **Validação estrita inalterada:** `validateSnapshot`/`validate_snapshot` continuam rejeitando a data ingênua (única forma exclusiva da importação legada) e aceitando float integral, defaults ausentes, alias `hasCi` e descartando campos desconhecidos — sem relatar nada disso. A importação é a porta auditável que normaliza a data ingênua e registra cada ajuste; o resultado dela sempre passa na validação estrita.
- **Testes espelhados:** `src/test/legacy-import.test.ts` × `crates/nexo-domain/tests/legacy_import_tests.rs` (fixture legado compartilhado `fixtures/legacy/legacy_snapshot_1_0.json` com o relatório completo pinado em `legacy_snapshot_1_0.normalizations.json` — ordem, contagem e descrições exatas idênticas nos dois lados —, canônico com zero normalizações, irrecuperáveis por categoria, validação estrita não afrouxada).
