# ADR 0004 — Snapshot 1.1 com `parentId`/`sourceId` numéricos

- **Data:** 2026-12-16
- **Status:** Aprovada pelo mantenedor (decisão `parentId` numérico, não `parentFullName`) e implementada na branch `muse/snapshot-1-1-parent-id`, a partir da Etapa 1 (`fad0b9a`).
- **Relação com o ADR 0003:** este documento resolve o item §11.5 do ADR 0003 (`fork_of` bloqueado por contrato). O ADR 0003 continua sendo a referência de paridade; aqui fica o contrato 1.1.

---

## 1. Decisão: ID numérico, não nome

O Snapshot 1.0 só tinha o booleano `fork`, sem campo de origem — nenhuma aresta `fork_of` podia ser extraída sem fabricar evidência (ADR 0003, §11.5). A proposta original era `parentFullName: string | null`. O mantenedor decidiu por **IDs numéricos imutáveis do GitHub**:

- `parentId`: ID do **pai imediato** do fork (equivalente a `parent.id` da API do GitHub);
- `sourceId`: ID da **raiz** da rede de forks (equivalente a `source.id`).

Motivos: `fullName` muda em renomeação e em transferência entre organizações; o ID não. Casar pai por nome quebraria exatamente nos casos que o grafo precisa sobreviver (rename/transferência, cobertos por teste nos dois lados). Parentesco **nunca** é deduzido de nome/`fullName`.

## 2. Contrato 1.1

1. `metadata.version` aceita `"1.0"` e `"1.1"`; qualquer outra é rejeitada com erro tipado em `metadata.version`: `versão incompatível do schema: esperado 1.0 ou 1.1, encontrado <v>` (a mensagem mudou em relação à Etapa 1, que dizia `esperado 1.0`; o golden `unknown_version` foi regenerado por isso).
2. `Repository.parentId` e `Repository.sourceId` são numéricos anuláveis:
   - **Em 1.1:** obrigatórios-anuláveis — presentes, como `null` ou inteiro positivo `≤ 2^53 - 1` (float integral em JSON, ex. `50.0`, é lido como inteiro, como no resto do contrato). Ausência é erro tipado (`campo obrigatório ausente`).
   - **Em 1.0:** ausentes. A leitura legada é preservada (internamente `null`/`None`); a **presença** de qualquer um dos dois em snapshot 1.0 é erro tipado (`<campo> não é permitido no snapshot 1.0 (campo introduzido na versão 1.1)`), nunca remoção silenciosa.
   - Versão desconhecida/ausente já gera o erro de versão e **não** cascateia erros de presença de `parentId`/`sourceId`.
3. Serialização estável por versão, nos dois lados (TS `serializeSnapshot` em `src/shared/types.ts`; Rust `Serialize` de `Snapshot` em `crates/nexo-domain/src/model.rs`):
   - 1.0 serializa **sem** `parentId`/`sourceId`;
   - 1.1 serializa **com** ambos, `null` explícito quando null;
   - round-trip idempotente nas duas versões;
   - um snapshot 1.0 com `parentId`/`sourceId` não-nulos em memória é estado inconsistente: a serialização **falha** em vez de descartar os campos silenciosamente.
   - No TS, a forma interna de 1.0 é a ausência das chaves (semanticamente `null`); no Rust, `parent_id: Option<u64>` com `None`. A serialização isolada de um `Repository` Rust omite `None` — quem garante null explícito em 1.1 é a serialização do `Snapshot`, que conhece a versão.

## 3. Validação (espelhada TS/Rust, mesmas mensagens/caminhos/ordem)

Ordem por repositório: `parentId` depois `sourceId`, logo após a checagem de `fork`; a regra cruzada vem por último. Regras:

| Caso | Resultado |
|---|---|
| `parentId`/`sourceId` = 0, negativo, float não-integral, acima de `2^53 - 1`, string, booleano | `ID inválido` |
| `parentId == id` próprio | `parentId não pode referenciar o próprio repositório` |
| `sourceId == id` próprio | `sourceId não pode referenciar o próprio repositório` |
| `parentId` não-nulo com `fork=false` | `parentId não-nulo exige fork=true` |
| `sourceId` não-nulo com `fork=false` | `sourceId não-nulo exige fork=true` |
| `sourceId` não-nulo com `parentId` explicitamente `null` | `sourceId não-nulo exige parentId não-nulo` |
| `parentId` não-nulo com `sourceId` null | **aceito** (pai imediato conhecido, raiz desconhecida; a extração só usa o pai) |
| `parentId == sourceId` | aceito (fork direto da raiz) |
| `fork=true` com ambos null | aceito (fork sem pai comprovado; zero `fork_of`) |
| IDs de repositório duplicados | rejeitados, como em 1.0 |

Decisões registradas: rejeitar os dois casos de `fork=false` com origem não-nula (origem sem ser fork é contradição, não dado parcial), e rejeitar `sourceId` sem `parentId` (raiz sem pai imediato não faz sentido; quem é fork direto da raiz tem `parentId == sourceId`). Não há checagem de ancestralidade de `sourceId` (a cadeia pode estar fora do snapshot) nem de existência do pai na validação — pai ausente é dado válido, só não gera aresta.

## 4. Extração `fork_of`

Idêntica nos dois lados (`src/shared/relations.ts` × `crates/nexo-domain/src/relations.rs`), como etapa final da extração (após `belongs_to`/`references`/`depends_on`), em ordem de entrada dos repositórios, com a deduplicação final por ID já existente:

- Somente com `fork=true`, `parentId` explícito não-nulo, `parentId != id` próprio **e pai presente no snapshot casado por ID**;
- aresta fork → **pai imediato** (`rel_fork_<id>_<parentId>`), proveniência `automatic`, `verified: true`, evidência citando o `parentId` explícito;
- **nunca** aresta via `sourceId` para a raiz (cadeia A←B←C gera só C→B e B→A);
- pai ausente → nenhuma relação inventada;
- snapshot 1.0 nunca gera `fork_of` por esta via (não tem `parentId`).

## 5. Compatibilidade e importação legada

- Snapshots 1.0 existentes continuam lidos e válidos sem alteração; fixtures 1.0 da matriz de paridade não mudaram de golden.
- A importação legada (ADR 0003, §12) continua funcionando para 1.0 e aceita 1.1 canônico **sem normalizações espúrias** (`parentId`/`sourceId` são campos conhecidos; float integral neles é normalizado e registrado, como nos demais inteiros). Legado 1.0 **não** ganha `parentId` inventado, e 1.0 com `parentId` presente é erro tipado também na importação (não é removido como "campo desconhecido").

## 6. Matriz de paridade (23 → 27 cenários)

- `fork_with_proven_origin` foi **convertida para 1.1**: antes (1.0) carregava a relação `fork_of` pré-gravada em `relationships`; agora declara `parentId`/`sourceId` numéricos, `relationships` vazio, e a aresta é **extraída** — o golden mudou intencionalmente.
- Novos cenários obrigatórios: `fork_chain_1_1` (cadeia A←B←C, só arestas imediatas), `fork_parent_absent_1_1` (pai imediato ausente com `sourceId` presente → zero `fork_of`) e `legacy_1_0_no_fork_of` (fork 1.0 sem origem → zero `fork_of` inventado); depois, `invalid_snapshot_1_1` (`sourceId` sem `parentId` → rejeitado nos dois lados com o mesmo erro tipado). A lista tem fonte única em `fixtures/scenarios.json`.
- `REQUIRED_SCENARIOS` (TS) e `ALL_SCENARIOS` (Rust) crescem juntos; goldens gerados via `npm run test:parity:generate` e verificados nos dois lados. Único outro golden alterado: `unknown_version` (mensagem de versão, §2.1).

## 7. Produtor (`src/cli/sync.ts`)

Evidência do código atual: a sincronização lista repositórios com `listForAuthenticatedUser` (GET /user/repos), que **não** retorna `parent`/`source` — esses campos só vêm no detalhe `GET /repos/{owner}/{repo}`. Em vez de documentar a lacuna, foi viável fechá-la de forma somente-leitura e testável:

- Para cada repositório com `fork=true` (e só para esses), o sync busca o detalhe via `fetchForkOrigin` (`octokit.rest.repos.get`) e grava `parent.id`/`source.id` validados (inteiro positivo ≤ `2^53 - 1`; inválido/ausente vira `null`, nunca deduzido por nome; `sourceId` sem `parentId` não é emitido; autorreferência é descartada).
- Falha na busca do detalhe ou fork sem `parent.id` válido → `parentId`/`sourceId` null, `incompleteSync=true` e aviso em `syncWarnings` (honesto, sem relação inventada).
- Não-forks recebem `null`/`null` sem chamada extra.
- O sync emite `metadata.version: "1.1"` e grava o arquivo via `serializeSnapshot` (null explícito). A leitura de snapshots 1.0 não muda. A exportação JSON do dashboard (`src/App.tsx`) também passa por `serializeSnapshot`.
- Testes com payload sintético e cliente injetável (`SyncOptions.octokit`): `fetchForkOrigin` com/sem parent, e `runSync` ponta a ponta assertando versão 1.1, detalhe buscado só para o fork, `fork_of` extraída por ID e arquivo gravado válido.

Custo aceito: uma chamada extra de leitura por fork sincronizado (rate limit do GitHub é do token do usuário; a sincronização já faz chamadas por repositório para árvore/README/manifesto).

## 8. Testes

Espelhados TS (`src/test/snapshot-1-1.test.ts`) e Rust (`crates/nexo-domain/tests/snapshot_1_1_tests.rs`), 13 casos cada: 1.1 válido com/sem pai e versões rejeitadas; cadeia de forks; renomeação; transferência entre organizações; pai ausente; legado 1.0 sem `fork_of` e round-trip sem campos novos; serialização 1.1 com null explícito e round-trip idempotente; ausência em 1.1; presença em 1.0; autorreferência/`fork=false`/`sourceId` sem pai; valores inválidos e float integral; IDs duplicados em 1.1; importação legada 1.1 canônica e 1.0 sem invenção.
