import { Snapshot } from './types.js';
import { validateSnapshot } from './validation.js';
import { isValidDate } from './annotations.js';

/**
 * Importação/migração explícita de snapshots 1.0/1.1 históricos para a forma
 * canônica estrita (ADR 0003, §12). Espelho Rust:
 * `crates/nexo-domain/src/legacy_import.rs` — mesmas normalizações, mesmos
 * caminhos, mesmas descrições e mesma ordem de relatório.
 *
 * A validação estrita (`validateSnapshot`) NÃO é afrouxada: ela continua
 * sendo o padrão para dados canônicos. Esta função é a única porta de
 * entrada para dados legados e só aplica normalizações seguras e
 * auditáveis, relatando cada uma com caminho e descrição — sem perda
 * silenciosa. O que não é normalizável com segurança (data em formato
 * livre ambíguo, float não-integral onde inteiro é exigido, id=0/ausente,
 * versão desconhecida, hasCI×hasCi divergentes, parentId/sourceId em snapshot 1.0 ou ausentes em 1.1) continua rejeitado com
 * erro tipado no mesmo formato da validação (`caminho: mensagem`).
 *
 * Normalizações seguras aplicadas:
 * - datetimes ingênuos `YYYY-MM-DDTHH:MM:SS[.fff]` assumidos UTC e
 *   reescritos em RFC 3339 com `Z` (somente em campos de data do contrato;
 *   separador espaço, `t`/`z` minúsculos e formatos livres NÃO são
 *   normalizados — são rejeitados);
 * - floats integrais em campos inteiros convertidos para inteiros
 *   (detectável quando a entrada é o texto JSON, via notação original
 *   `5.0`/`1e2`; quando a entrada já é um objeto JS, `JSON.parse` já
 *   apagou a distinção e o valor já é o inteiro — nada a converter nem a
 *   relatar, sem perda);
 * - coleções opcionais ausentes (e defaults booleanos do contrato)
 *   preenchidas com os defaults do contrato;
 * - alias legado `hasCi` renomeado para `hasCI` (se ambos presentes com o
 *   mesmo valor, o alias é removido e registrado; divergentes = erro);
 * - campos desconhecidos removidos da forma canônica e registrados
 *   (a validação estrita os descartaria; aqui a remoção nunca é silenciosa).
 */
export interface LegacyNormalization {
  path: string;
  description: string;
}

export type LegacyImportResult =
  | { success: true; snapshot: Snapshot; normalizations: LegacyNormalization[] }
  | { success: false; errors: string[] };

type Obj = Record<string, unknown>;

const isObj = (v: unknown): v is Obj =>
  typeof v === 'object' && v !== null && !Array.isArray(v);

const NAIVE_DATETIME_RE = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?$/;

interface Ctx {
  normalizations: LegacyNormalization[];
  errors: string[];
  /** Notação numérica original por caminho (só quando a entrada é texto). */
  numberSources: Map<string, string>;
}

function report(ctx: Ctx, path: string, description: string) {
  ctx.normalizations.push({ path, description });
}

/**
 * Serialização JSON canônica para o relatório: chaves ordenadas
 * recursivamente e floats integrais na forma inteira — idêntica nos dois
 * lados (espelho de `canonical_json` em `legacy_import.rs`).
 */
function canonicalJson(value: unknown): string {
  if (Array.isArray(value)) {
    return `[${value.map(canonicalJson).join(',')}]`;
  }
  if (isObj(value)) {
    const parts = Object.keys(value)
      .sort()
      .map((k) => `${JSON.stringify(k)}:${canonicalJson(value[k])}`);
    return `{${parts.join(',')}}`;
  }
  if (typeof value === 'number' && Number.isInteger(value)) {
    return String(value);
  }
  return JSON.stringify(value) ?? 'null';
}

function reportUnknownFields(ctx: Ctx, obj: Obj, known: ReadonlySet<string>, prefix: string) {
  for (const key of Object.keys(obj).sort()) {
    if (!known.has(key)) {
      const path = prefix ? `${prefix}.${key}` : key;
      report(
        ctx,
        path,
        'campo desconhecido removido na forma canônica (sem equivalente no contrato 1.0/1.1): ' +
          `valor removido: ${canonicalJson(obj[key])}`
      );
      delete obj[key];
    }
  }
}

function normalizeDateField(ctx: Ctx, obj: Obj, field: string, path: string) {
  const v = obj[field];
  if (typeof v !== 'string' || !NAIVE_DATETIME_RE.test(v)) return;
  const rewritten = `${v}Z`;
  // Só normaliza se o resultado é uma data de calendário/hora real;
  // caso contrário deixa o original para a validação estrita rejeitar.
  if (!isValidDate(rewritten)) return;
  obj[field] = rewritten;
  report(
    ctx,
    path,
    `data ingênua assumida como UTC e reescrita em RFC 3339: "${v}" -> "${rewritten}"`
  );
}

function normalizeIntField(ctx: Ctx, obj: Obj, field: string, path: string) {
  const v = obj[field];
  if (typeof v !== 'number' || !Number.isInteger(v)) return;
  const source = ctx.numberSources.get(path);
  if (source !== undefined && /[.eE]/.test(source)) {
    // Forma canônica única nos dois lados (a notação original, ex. 1e0,
    // não é preservada): sempre "<inteiro>.0 -> <inteiro>".
    report(ctx, path, `float integral convertido para inteiro: ${v}.0 -> ${v}`);
  }
}

function normalizeDefault(
  ctx: Ctx,
  obj: Obj,
  field: string,
  path: string,
  defaultValue: unknown,
  kind: 'coleção' | 'campo'
) {
  if (obj[field] !== undefined) return;
  obj[field] = defaultValue;
  report(
    ctx,
    path,
    `${kind} opcional ausente preenchid${kind === 'coleção' ? 'a' : 'o'} com default do contrato: ${JSON.stringify(defaultValue)}`
  );
}

const ROOT_KEYS = new Set([
  'metadata',
  'organizations',
  'repositories',
  'relationships',
  'userAnnotations',
]);
const METADATA_KEYS = new Set([
  'version',
  'createdAt',
  'referenceDate',
  'authenticatedUser',
  'totalRepositories',
  'incompleteSync',
  'syncWarnings',
]);
const REPOSITORY_KEYS = new Set([
  'id',
  'nodeId',
  'name',
  'fullName',
  'owner',
  'isPrivate',
  'htmlUrl',
  'description',
  'fork',
  'parentId',
  'sourceId',
  'createdAt',
  'updatedAt',
  'pushedAt',
  'sizeKb',
  'stargazersCount',
  'watchersCount',
  'openIssuesCount',
  'forksCount',
  'primaryLanguage',
  'languages',
  'archived',
  'disabled',
  'defaultBranch',
  'affiliation',
  'treeSignals',
  'indicators',
]);
const OWNER_KEYS = new Set(['login', 'id', 'avatarUrl', 'type']);
const TREE_KEYS = new Set([
  'hasTests',
  'testEvidence',
  'hasCI',
  'hasCi',
  'ciEvidence',
  'hasDocumentation',
  'documentationEvidence',
  'readmeFound',
  'readmePath',
  'contributingFound',
  'licenseFileFound',
  'packageJsonFound',
  'isEmptyRepo',
  'treeTruncated',
  'treeInspected',
  'inspectionError',
]);
const INDICATORS_KEYS = new Set([
  'testInfrastructure',
  'ciConfiguration',
  'documentation',
  'activityRecency',
  'maintenanceSignals',
  'overallQualityScore',
]);
const INDICATOR_DETAIL_KEYS = new Set([
  'id',
  'name',
  'status',
  'score',
  'summary',
  'inputs',
  'calculation',
  'limitations',
]);
const ORGANIZATION_KEYS = new Set([
  'id',
  'login',
  'name',
  'avatarUrl',
  'description',
  'repositoryCount',
]);
const RELATIONSHIP_KEYS = new Set([
  'id',
  'source',
  'target',
  'sourceType',
  'targetType',
  'type',
  'provenance',
  'verified',
  'evidence',
  'description',
  'createdAt',
  'updatedAt',
]);
const TOMBSTONE_KEYS = new Set(['id', 'source', 'target', 'type', 'deletedAt']);
const ANNOTATIONS_KEYS = new Set([
  'schemaVersion',
  'exportedAt',
  'authenticatedUser',
  'manualRelationships',
  'deletedRelationships',
  'potentialAssessments',
]);
const ASSESSMENT_KEYS = new Set([
  'repositoryId',
  'strategicValue',
  'commercialPotential',
  'targetAudience',
  'notes',
  'tags',
  'updatedAt',
]);

function normalizeTreeSignals(ctx: Ctx, base: string, tree: Obj) {
  const p = `${base}.treeSignals`;
  reportUnknownFields(ctx, tree, TREE_KEYS, p);
  normalizeDefault(ctx, tree, 'testEvidence', `${p}.testEvidence`, [], 'coleção');
  if (tree['hasCi'] !== undefined) {
    if (tree['hasCI'] === undefined) {
      tree['hasCI'] = tree['hasCi'];
      delete tree['hasCi'];
      report(ctx, `${p}.hasCI`, 'alias legado hasCi renomeado para hasCI');
    } else if (canonicalJson(tree['hasCI']) === canonicalJson(tree['hasCi'])) {
      delete tree['hasCi'];
      report(
        ctx,
        `${p}.hasCI`,
        'alias legado hasCi removido (hasCI canônico já presente com o mesmo valor)'
      );
    } else {
      delete tree['hasCi'];
      ctx.errors.push(
        `${p}.hasCI: hasCI e hasCi divergentes no snapshot legado (conflito não normalizável)`
      );
    }
  }
  normalizeDefault(ctx, tree, 'ciEvidence', `${p}.ciEvidence`, [], 'coleção');
  normalizeDefault(
    ctx,
    tree,
    'documentationEvidence',
    `${p}.documentationEvidence`,
    [],
    'coleção'
  );
  normalizeDefault(ctx, tree, 'packageJsonFound', `${p}.packageJsonFound`, false, 'campo');
  normalizeDefault(ctx, tree, 'isEmptyRepo', `${p}.isEmptyRepo`, false, 'campo');
}

function normalizeIndicators(ctx: Ctx, base: string, ind: Obj) {
  const p = `${base}.indicators`;
  reportUnknownFields(ctx, ind, INDICATORS_KEYS, p);
  for (const name of [
    'testInfrastructure',
    'ciConfiguration',
    'documentation',
    'activityRecency',
    'maintenanceSignals',
  ]) {
    const detail = ind[name];
    if (isObj(detail)) {
      reportUnknownFields(ctx, detail, INDICATOR_DETAIL_KEYS, `${p}.${name}`);
      normalizeIntField(ctx, detail, 'score', `${p}.${name}.score`);
    }
  }
  normalizeIntField(ctx, ind, 'overallQualityScore', `${p}.overallQualityScore`);
}

function normalizeRepository(ctx: Ctx, i: number, repo: Obj) {
  const base = `repositories[${i}]`;
  reportUnknownFields(ctx, repo, REPOSITORY_KEYS, base);
  normalizeIntField(ctx, repo, 'id', `${base}.id`);
  // parentId/sourceId são campos conhecidos do contrato 1.1: nunca removidos
  // como desconhecidos, nunca inventados para 1.0 (presença em 1.0 e ausência
  // em 1.1 são erros da validação estrita). Float integral é normalizado.
  normalizeIntField(ctx, repo, 'parentId', `${base}.parentId`);
  normalizeIntField(ctx, repo, 'sourceId', `${base}.sourceId`);
  if (isObj(repo['owner'])) {
    reportUnknownFields(ctx, repo['owner'], OWNER_KEYS, `${base}.owner`);
    normalizeIntField(ctx, repo['owner'], 'id', `${base}.owner.id`);
  }
  for (const field of ['createdAt', 'updatedAt', 'pushedAt']) {
    normalizeDateField(ctx, repo, field, `${base}.${field}`);
  }
  for (const field of [
    'sizeKb',
    'stargazersCount',
    'watchersCount',
    'openIssuesCount',
    'forksCount',
  ]) {
    normalizeIntField(ctx, repo, field, `${base}.${field}`);
  }
  if (repo['languages'] === undefined) {
    normalizeDefault(ctx, repo, 'languages', `${base}.languages`, {}, 'coleção');
  } else if (isObj(repo['languages'])) {
    for (const lang of Object.keys(repo['languages']).sort()) {
      normalizeIntField(ctx, repo['languages'], lang, `${base}.languages.${lang}`);
    }
  }
  if (isObj(repo['treeSignals'])) normalizeTreeSignals(ctx, base, repo['treeSignals']);
  if (isObj(repo['indicators'])) normalizeIndicators(ctx, base, repo['indicators']);
}

function normalizeRelationship(ctx: Ctx, prefix: string, i: number, rel: Obj) {
  const base = `${prefix}[${i}]`;
  reportUnknownFields(ctx, rel, RELATIONSHIP_KEYS, base);
  normalizeDateField(ctx, rel, 'createdAt', `${base}.createdAt`);
  // updatedAt vazio equivale a ausente no contrato: não é normalizado.
  if (typeof rel['updatedAt'] === 'string' && rel['updatedAt'] !== '') {
    normalizeDateField(ctx, rel, 'updatedAt', `${base}.updatedAt`);
  }
}

function normalizeAnnotations(ctx: Ctx, prefix: string, obj: Obj) {
  const p = (field: string) => (prefix ? `${prefix}.${field}` : field);
  reportUnknownFields(ctx, obj, ANNOTATIONS_KEYS, prefix);
  normalizeDateField(ctx, obj, 'exportedAt', p('exportedAt'));

  if (obj['manualRelationships'] === undefined) {
    normalizeDefault(ctx, obj, 'manualRelationships', p('manualRelationships'), [], 'coleção');
  } else if (Array.isArray(obj['manualRelationships'])) {
    obj['manualRelationships'].forEach((rel, i) => {
      if (isObj(rel)) normalizeRelationship(ctx, p('manualRelationships'), i, rel);
    });
  }
  if (obj['deletedRelationships'] === undefined) {
    normalizeDefault(ctx, obj, 'deletedRelationships', p('deletedRelationships'), [], 'coleção');
  } else if (Array.isArray(obj['deletedRelationships'])) {
    obj['deletedRelationships'].forEach((t, i) => {
      if (isObj(t)) {
        const base = `${p('deletedRelationships')}[${i}]`;
        reportUnknownFields(ctx, t, TOMBSTONE_KEYS, base);
        normalizeDateField(ctx, t, 'deletedAt', `${base}.deletedAt`);
      }
    });
  }
  if (obj['potentialAssessments'] === undefined) {
    normalizeDefault(ctx, obj, 'potentialAssessments', p('potentialAssessments'), {}, 'coleção');
  } else if (isObj(obj['potentialAssessments'])) {
    for (const key of Object.keys(obj['potentialAssessments']).sort()) {
      const assess = obj['potentialAssessments'][key];
      if (!isObj(assess)) continue;
      const base = `${p('potentialAssessments')}.${key}`;
      reportUnknownFields(ctx, assess, ASSESSMENT_KEYS, base);
      normalizeIntField(ctx, assess, 'repositoryId', `${base}.repositoryId`);
      normalizeDefault(ctx, assess, 'tags', `${base}.tags`, [], 'coleção');
      normalizeDateField(ctx, assess, 'updatedAt', `${base}.updatedAt`);
    }
  }
}

function normalizeSnapshot(ctx: Ctx, root: Obj) {
  reportUnknownFields(ctx, root, ROOT_KEYS, '');

  if (isObj(root['metadata'])) {
    const metadata = root['metadata'];
    reportUnknownFields(ctx, metadata, METADATA_KEYS, 'metadata');
    normalizeDateField(ctx, metadata, 'createdAt', 'metadata.createdAt');
    normalizeDateField(ctx, metadata, 'referenceDate', 'metadata.referenceDate');
    normalizeIntField(ctx, metadata, 'totalRepositories', 'metadata.totalRepositories');
    normalizeDefault(ctx, metadata, 'incompleteSync', 'metadata.incompleteSync', false, 'campo');
    normalizeDefault(ctx, metadata, 'syncWarnings', 'metadata.syncWarnings', [], 'coleção');
  }

  if (Array.isArray(root['repositories'])) {
    root['repositories'].forEach((repo, i) => {
      if (isObj(repo)) normalizeRepository(ctx, i, repo);
    });
  }

  if (Array.isArray(root['organizations'])) {
    root['organizations'].forEach((org, i) => {
      if (!isObj(org)) return;
      const base = `organizations[${i}]`;
      reportUnknownFields(ctx, org, ORGANIZATION_KEYS, base);
      normalizeIntField(ctx, org, 'id', `${base}.id`);
      normalizeIntField(ctx, org, 'repositoryCount', `${base}.repositoryCount`);
    });
  }

  if (Array.isArray(root['relationships'])) {
    root['relationships'].forEach((rel, i) => {
      if (isObj(rel)) normalizeRelationship(ctx, 'relationships', i, rel);
    });
  }

  if (isObj(root['userAnnotations'])) {
    normalizeAnnotations(ctx, 'userAnnotations', root['userAnnotations']);
  }
}

/**
 * Analisa o texto JSON preservando a notação original dos números
 * (`5.0`, `1e2`) por caminho, para relatar floats integrais convertidos.
 * Sem isso, o `JSON.parse` apagaria a distinção antes da normalização.
 */
function parseJsonText(text: string): { value: unknown; numberSources: Map<string, string> } {
  const records: Array<{ holder: unknown; key: string; source: string }> = [];
  const value = JSON.parse(text, function (this: unknown, key: string, val: unknown, context?: { source?: string }) {
    if (typeof val === 'number' && context?.source !== undefined) {
      records.push({ holder: this, key, source: context.source });
    }
    return val;
  });

  const pathByNode = new Map<unknown, string>();
  const walk = (node: unknown, path: string) => {
    if (typeof node !== 'object' || node === null) return;
    pathByNode.set(node, path);
    if (Array.isArray(node)) {
      node.forEach((item, i) => walk(item, `${path}[${i}]`));
    } else {
      for (const [k, v] of Object.entries(node as Obj)) {
        walk(v, path ? `${path}.${k}` : k);
      }
    }
  };
  walk(value, '');

  const numberSources = new Map<string, string>();
  for (const { holder, key, source } of records) {
    if (key === '') {
      numberSources.set('', source);
      continue;
    }
    const holderPath = pathByNode.get(holder);
    if (holderPath === undefined) continue;
    const path = Array.isArray(holder)
      ? `${holderPath}[${key}]`
      : holderPath
        ? `${holderPath}.${key}`
        : key;
    numberSources.set(path, source);
  }
  return { value, numberSources };
}

/**
 * Importa um snapshot 1.0/1.1 histórico (texto JSON ou objeto já analisado),
 * normalizando para a forma canônica estrita sem perda silenciosa.
 * Retorna o snapshot validado + relatório de normalizações, ou os erros
 * tipados da validação estrita (`caminho: mensagem`). A entrada não é mutada.
 */
export function importLegacySnapshot(input: unknown): LegacyImportResult {
  let value: unknown;
  let numberSources = new Map<string, string>();
  if (typeof input === 'string') {
    try {
      ({ value, numberSources } = parseJsonText(input));
    } catch (e) {
      const message = e instanceof Error ? e.message : String(e);
      return { success: false, errors: [`: JSON inválido (${message})`] };
    }
  } else {
    // Clone profundo: a entrada do chamador nunca é mutada.
    value = input === undefined ? undefined : JSON.parse(JSON.stringify(input));
  }

  const ctx: Ctx = { normalizations: [], errors: [], numberSources };
  if (isObj(value)) normalizeSnapshot(ctx, value);

  const validation = validateSnapshot(value);
  if (!validation.success || ctx.errors.length > 0) {
    return {
      success: false,
      errors: [...ctx.errors, ...(validation.success ? [] : validation.errors)],
    };
  }
  return { success: true, snapshot: validation.data, normalizations: ctx.normalizations };
}
