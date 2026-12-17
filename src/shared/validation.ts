import { Snapshot, SnapshotSchema, UserAnnotations, UserAnnotationsSchema } from './types.js';
import { isValidDate } from './annotations.js';

/**
 * Validador estrito do contrato 1.0/1.1, espelho exato do validador Rust
 * (`crates/nexo-domain/src/validation.rs`): mesmos caminhos, mesmas
 * mensagens, mesma ordem de erros e mesma aceitação/rejeição.
 * O zod é usado apenas para normalização final (defaults e descarte de
 * campos desconhecidos, igual ao serde).
 */
type Obj = Record<string, unknown>;
type Errors = string[];

const isObj = (v: unknown): v is Obj =>
  typeof v === 'object' && v !== null && !Array.isArray(v);
const err = (errors: Errors, path: string, message: string) =>
  errors.push(`${path}: ${message}`);
const buildPath = (prefix: string, field: string) =>
  prefix ? `${prefix}.${field}` : field;

function required(obj: Obj, field: string, path: string, errors: Errors): unknown {
  const v = obj[field];
  if (v === undefined || v === null) {
    err(errors, path, 'campo obrigatório ausente');
    return undefined;
  }
  return v;
}

function reqString(obj: Obj, field: string, path: string, errors: Errors) {
  const v = required(obj, field, path, errors);
  if (v !== undefined && typeof v !== 'string') err(errors, path, 'esperada string');
}

function reqNonemptyString(obj: Obj, field: string, path: string, errors: Errors) {
  const v = obj[field];
  if (typeof v !== 'string' || v.trim().length === 0) {
    err(errors, path, 'campo obrigatório ausente');
  }
}

/** Opcional: ausente aceito; null rejeitado (contrato distingue os dois). */
function optString(obj: Obj, field: string, path: string, errors: Errors) {
  const v = obj[field];
  if (v !== undefined && typeof v !== 'string') err(errors, path, 'esperada string');
}

/** Obrigatório e anulável: presente como string ou null. */
function reqNullableString(obj: Obj, field: string, path: string, errors: Errors) {
  if (!(field in obj) || obj[field] === undefined) {
    err(errors, path, 'campo obrigatório ausente');
  } else if (obj[field] !== null && typeof obj[field] !== 'string') {
    err(errors, path, 'esperada string ou null');
  }
}

function reqBool(obj: Obj, field: string, path: string, errors: Errors) {
  const v = required(obj, field, path, errors);
  if (v !== undefined && typeof v !== 'boolean') err(errors, path, 'esperado booleano');
}

function optBool(obj: Obj, field: string, path: string, errors: Errors) {
  const v = obj[field];
  if (v !== undefined && typeof v !== 'boolean') err(errors, path, 'esperado booleano');
}

/** Teto numérico do contrato: maior inteiro seguro do JS (2^53 - 1). */
const isNonnegInt = (v: unknown): v is number =>
  typeof v === 'number' &&
  Number.isInteger(v) &&
  v >= 0 &&
  v <= Number.MAX_SAFE_INTEGER;

function reqNonnegInt(
  obj: Obj,
  field: string,
  path: string,
  errors: Errors
): number | undefined {
  const v = required(obj, field, path, errors);
  if (v === undefined) return undefined;
  if (!isNonnegInt(v)) {
    err(errors, path, 'número inteiro esperado');
    return undefined;
  }
  return v;
}

function reqPositiveId(
  obj: Obj,
  field: string,
  path: string,
  errors: Errors
): number | undefined {
  if (!(field in obj) || obj[field] === undefined) {
    err(errors, path, 'campo obrigatório ausente');
    return undefined;
  }
  const v = obj[field];
  if (!isNonnegInt(v) || v === 0) {
    err(errors, path, 'ID inválido');
    return undefined;
  }
  return v;
}

function reqDate(obj: Obj, field: string, path: string, errors: Errors) {
  const v = obj[field];
  if (v === undefined || v === null) {
    err(errors, path, 'campo obrigatório ausente');
  } else if (typeof v === 'string') {
    if (!isValidDate(v)) {
      err(errors, path, 'data inválida (esperado formato ISO 8601 / RFC 3339)');
    }
  } else {
    err(errors, path, 'esperada string de data');
  }
}

function optStringArray(obj: Obj, field: string, path: string, errors: Errors) {
  const v = obj[field];
  if (v === undefined) return;
  if (!Array.isArray(v)) {
    err(errors, path, 'esperado array');
    return;
  }
  v.forEach((item, i) => {
    if (typeof item !== 'string') err(errors, `${path}[${i}]`, 'esperada string');
  });
}

function reqEnum(
  obj: Obj,
  field: string,
  path: string,
  allowed: string[],
  message: string,
  errors: Errors
) {
  const v = obj[field];
  if (typeof v !== 'string' || !allowed.includes(v)) err(errors, path, message);
}

export function validateSnapshot(
  data: unknown
): { success: true; data: Snapshot } | { success: false; errors: string[] } {
  const errors: Errors = [];
  if (!isObj(data)) {
    err(errors, '', 'esperado objeto JSON na raiz');
    return { success: false, errors };
  }
  const root = data;

  // 1. Metadata
  let declaredTotal: number | undefined;
  // Versão conhecida governa as regras de presença de parentId/sourceId
  // (ADR 0004); versão desconhecida/ausente já gera erro próprio e não
  // cascateia erros de presença.
  let snapshotVersion: '1.0' | '1.1' | undefined;
  const metadata = root['metadata'];
  if (metadata === undefined || metadata === null) {
    err(errors, 'metadata', 'campo obrigatório ausente');
  } else if (isObj(metadata)) {
    const version = metadata['version'];
    if (version === undefined || version === null) {
      err(errors, 'metadata.version', 'campo obrigatório ausente');
    } else if (typeof version === 'string') {
      if (version === '1.0' || version === '1.1') {
        snapshotVersion = version;
      } else {
        err(
          errors,
          'metadata.version',
          `versão incompatível do schema: esperado 1.0 ou 1.1, encontrado ${version}`
        );
      }
    } else {
      err(errors, 'metadata.version', 'versão deve ser uma string');
    }
    reqDate(metadata, 'createdAt', 'metadata.createdAt', errors);
    reqDate(metadata, 'referenceDate', 'metadata.referenceDate', errors);
    reqNonemptyString(metadata, 'authenticatedUser', 'metadata.authenticatedUser', errors);
    declaredTotal = reqNonnegInt(
      metadata,
      'totalRepositories',
      'metadata.totalRepositories',
      errors
    );
    optBool(metadata, 'incompleteSync', 'metadata.incompleteSync', errors);
    optStringArray(metadata, 'syncWarnings', 'metadata.syncWarnings', errors);
  } else {
    err(errors, 'metadata', 'esperado objeto JSON');
  }

  // 2. Repositórios
  let actualCount = 0;
  const repositories = root['repositories'];
  if (repositories === undefined || repositories === null) {
    err(errors, 'repositories', 'campo obrigatório ausente');
  } else if (Array.isArray(repositories)) {
    actualCount = repositories.length;
    const seen = new Set<number>();
    repositories.forEach((repo, i) =>
      validateRepositoryEntry(i, repo, seen, snapshotVersion, errors)
    );
  } else {
    err(errors, 'repositories', 'esperado array de repositórios');
  }

  if (declaredTotal !== undefined && declaredTotal !== actualCount) {
    err(
      errors,
      'metadata.totalRepositories',
      `total de repositórios diverge do tamanho da lista de repositórios (declarado: ${declaredTotal}, encontrado: ${actualCount})`
    );
  }

  // 3. Organizações
  const organizations = root['organizations'];
  if (organizations === undefined || organizations === null) {
    err(errors, 'organizations', 'campo obrigatório ausente');
  } else if (Array.isArray(organizations)) {
    const seen = new Set<number>();
    organizations.forEach((org, i) => validateOrganizationEntry(i, org, seen, errors));
  } else {
    err(errors, 'organizations', 'esperado array de organizações');
  }

  // 4. Relacionamentos
  const relationships = root['relationships'];
  if (relationships === undefined || relationships === null) {
    err(errors, 'relationships', 'campo obrigatório ausente');
  } else if (Array.isArray(relationships)) {
    relationships.forEach((rel, i) =>
      validateRelationshipEntry('relationships', i, rel, errors)
    );
  } else {
    err(errors, 'relationships', 'esperado array de relacionamentos');
  }

  // 5. UserAnnotations aninhadas (opcional; null rejeitado)
  const userAnnotations = root['userAnnotations'];
  if (userAnnotations === null) {
    err(errors, 'userAnnotations', 'esperado objeto JSON');
  } else if (userAnnotations !== undefined) {
    validateAnnotationsStructure('userAnnotations', userAnnotations, errors);
  }

  if (errors.length > 0) return { success: false, errors };

  const result = SnapshotSchema.safeParse(data);
  if (!result.success) {
    return {
      success: false,
      errors: result.error.errors.map((e) => `${formatZodPath(e.path)}: ${e.message}`),
    };
  }
  // Forma interna canônica (ADR 0004): 1.0 sem as chaves (semanticamente
  // null), 1.1 com ambas presentes (null explícito quando null).
  for (const repo of result.data.repositories) {
    if (result.data.metadata.version === '1.0') {
      delete repo.parentId;
      delete repo.sourceId;
    } else {
      repo.parentId = repo.parentId ?? null;
      repo.sourceId = repo.sourceId ?? null;
    }
  }
  return { success: true, data: result.data };
}

function formatZodPath(path: (string | number)[]): string {
  let out = '';
  for (const part of path) {
    if (typeof part === 'number') out += `[${part}]`;
    else out += out ? `.${part}` : part;
  }
  return out;
}

/**
 * parentId/sourceId (ADR 0004): obrigatórios-anuláveis em 1.1, proibidos em
 * 1.0. Retorna o estado para a regra cruzada sourceId-sem-parentId:
 * 'null' só quando presente e explicitamente null (ausente/inválido já
 * geraram erro próprio e não cascateiam).
 */
function validateForkOriginField(
  repo: Obj,
  field: 'parentId' | 'sourceId',
  base: string,
  version: '1.0' | '1.1' | undefined,
  ownId: number | undefined,
  fork: boolean | undefined,
  errors: Errors
): number | 'null' | undefined {
  const path = `${base}.${field}`;
  if (version === undefined) return undefined;
  if (version === '1.0') {
    if (field in repo && repo[field] !== undefined) {
      err(
        errors,
        path,
        `${field} não é permitido no snapshot 1.0 (campo introduzido na versão 1.1)`
      );
    }
    return undefined;
  }
  if (!(field in repo) || repo[field] === undefined) {
    err(errors, path, 'campo obrigatório ausente');
    return undefined;
  }
  const v = repo[field];
  if (v === null) return 'null';
  if (!isNonnegInt(v) || v === 0) {
    err(errors, path, 'ID inválido');
    return undefined;
  }
  if (ownId !== undefined && v === ownId) {
    err(errors, path, `${field} não pode referenciar o próprio repositório`);
  }
  if (fork === false) {
    err(errors, path, `${field} não-nulo exige fork=true`);
  }
  return v;
}

function validateRepositoryEntry(
  i: number,
  repoVal: unknown,
  seenRepoIds: Set<number>,
  snapshotVersion: '1.0' | '1.1' | undefined,
  errors: Errors
) {
  const base = `repositories[${i}]`;
  if (!isObj(repoVal)) {
    err(errors, base, 'esperado objeto JSON');
    return;
  }
  const repo = repoVal;

  const id = reqPositiveId(repo, 'id', `${base}.id`, errors);
  if (id !== undefined) {
    if (seenRepoIds.has(id)) {
      err(errors, `${base}.id`, `ID de repositório duplicado: ${id}`);
    }
    seenRepoIds.add(id);
  }
  reqString(repo, 'nodeId', `${base}.nodeId`, errors);
  reqNonemptyString(repo, 'name', `${base}.name`, errors);
  reqNonemptyString(repo, 'fullName', `${base}.fullName`, errors);

  const owner = repo['owner'];
  if (isObj(owner)) {
    reqNonemptyString(owner, 'login', `${base}.owner.login`, errors);
    reqPositiveId(owner, 'id', `${base}.owner.id`, errors);
    optString(owner, 'avatarUrl', `${base}.owner.avatarUrl`, errors);
    reqEnum(owner, 'type', `${base}.owner.type`, ['User', 'Organization'], 'tipo de proprietário inválido', errors);
  } else {
    err(errors, `${base}.owner`, 'campo obrigatório ausente');
  }

  reqBool(repo, 'isPrivate', `${base}.isPrivate`, errors);
  reqString(repo, 'htmlUrl', `${base}.htmlUrl`, errors);
  reqNullableString(repo, 'description', `${base}.description`, errors);
  reqBool(repo, 'fork', `${base}.fork`, errors);
  const fork = typeof repo['fork'] === 'boolean' ? repo['fork'] : undefined;
  const parentState = validateForkOriginField(
    repo,
    'parentId',
    base,
    snapshotVersion,
    id,
    fork,
    errors
  );
  const sourceState = validateForkOriginField(
    repo,
    'sourceId',
    base,
    snapshotVersion,
    id,
    fork,
    errors
  );
  // Raiz sem pai imediato não faz sentido: fork direto da raiz tem
  // parentId == sourceId (ADR 0004).
  if (typeof sourceState === 'number' && parentState === 'null') {
    err(errors, `${base}.sourceId`, 'sourceId não-nulo exige parentId não-nulo');
  }
  for (const field of ['createdAt', 'updatedAt', 'pushedAt']) {
    reqDate(repo, field, `${base}.${field}`, errors);
  }
  for (const field of ['sizeKb', 'stargazersCount', 'watchersCount', 'openIssuesCount', 'forksCount']) {
    reqNonnegInt(repo, field, `${base}.${field}`, errors);
  }
  reqNullableString(repo, 'primaryLanguage', `${base}.primaryLanguage`, errors);

  const languages = repo['languages'];
  if (languages !== undefined) {
    if (isObj(languages)) {
      for (const [lang, bytes] of Object.entries(languages).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) {
        if (!isNonnegInt(bytes)) {
          err(errors, `${base}.languages.${lang}`, 'número inteiro esperado');
        }
      }
    } else {
      err(errors, `${base}.languages`, 'esperado objeto');
    }
  }

  reqBool(repo, 'archived', `${base}.archived`, errors);
  reqBool(repo, 'disabled', `${base}.disabled`, errors);
  reqString(repo, 'defaultBranch', `${base}.defaultBranch`, errors);
  reqEnum(
    repo,
    'affiliation',
    `${base}.affiliation`,
    ['owner', 'collaborator', 'organization_member'],
    'afiliação inválida',
    errors
  );

  const tree = repo['treeSignals'];
  if (isObj(tree)) {
    validateTreeSignals(base, tree, errors);
  } else {
    err(errors, `${base}.treeSignals`, 'campo obrigatório ausente');
  }

  const indicators = repo['indicators'];
  if (indicators !== undefined) {
    if (isObj(indicators)) {
      validateIndicators(base, indicators, errors);
    } else {
      err(errors, `${base}.indicators`, 'esperado objeto JSON');
    }
  }
}

function validateTreeSignals(base: string, tree: Obj, errors: Errors) {
  const p = `${base}.treeSignals`;
  reqBool(tree, 'hasTests', `${p}.hasTests`, errors);
  optStringArray(tree, 'testEvidence', `${p}.testEvidence`, errors);
  const hasCI = tree['hasCI'] !== undefined ? tree['hasCI'] : tree['hasCi'];
  if (hasCI === undefined) {
    err(errors, `${p}.hasCI`, 'campo obrigatório ausente');
  } else if (typeof hasCI !== 'boolean') {
    err(errors, `${p}.hasCI`, 'esperado booleano');
  }
  optStringArray(tree, 'ciEvidence', `${p}.ciEvidence`, errors);
  reqBool(tree, 'hasDocumentation', `${p}.hasDocumentation`, errors);
  optStringArray(tree, 'documentationEvidence', `${p}.documentationEvidence`, errors);
  reqBool(tree, 'readmeFound', `${p}.readmeFound`, errors);
  optString(tree, 'readmePath', `${p}.readmePath`, errors);
  reqBool(tree, 'contributingFound', `${p}.contributingFound`, errors);
  reqBool(tree, 'licenseFileFound', `${p}.licenseFileFound`, errors);
  optBool(tree, 'packageJsonFound', `${p}.packageJsonFound`, errors);
  optBool(tree, 'isEmptyRepo', `${p}.isEmptyRepo`, errors);
  reqBool(tree, 'treeTruncated', `${p}.treeTruncated`, errors);
  reqBool(tree, 'treeInspected', `${p}.treeInspected`, errors);
  optString(tree, 'inspectionError', `${p}.inspectionError`, errors);
}

function validateScore(obj: Obj, field: string, path: string, errors: Errors) {
  const v = obj[field];
  if (v === undefined) {
    err(errors, path, 'campo obrigatório ausente');
  } else if (typeof v === 'number' && Number.isInteger(v)) {
    if (v < 0 || v > 100) err(errors, path, 'escore fora dos limites permitidos (0-100)');
  } else {
    err(errors, path, 'escore deve ser numérico');
  }
}

function validateIndicators(base: string, ind: Obj, errors: Errors) {
  const p = `${base}.indicators`;
  for (const name of [
    'testInfrastructure',
    'ciConfiguration',
    'documentation',
    'activityRecency',
    'maintenanceSignals',
  ]) {
    const detail = ind[name];
    if (isObj(detail)) {
      const dp = `${p}.${name}`;
      reqString(detail, 'id', `${dp}.id`, errors);
      reqString(detail, 'name', `${dp}.name`, errors);
      reqEnum(detail, 'status', `${dp}.status`, ['passed', 'failed', 'unknown', 'partial'], 'status de indicador inválido', errors);
      validateScore(detail, 'score', `${dp}.score`, errors);
      reqString(detail, 'summary', `${dp}.summary`, errors);
      const inputs = detail['inputs'];
      if (inputs === undefined) {
        err(errors, `${dp}.inputs`, 'campo obrigatório ausente');
      } else if (!isObj(inputs)) {
        err(errors, `${dp}.inputs`, 'esperado objeto');
      }
      reqString(detail, 'calculation', `${dp}.calculation`, errors);
      const limitations = detail['limitations'];
      if (limitations === undefined) {
        err(errors, `${dp}.limitations`, 'campo obrigatório ausente');
      } else if (Array.isArray(limitations)) {
        optStringArray(detail, 'limitations', `${dp}.limitations`, errors);
      } else {
        err(errors, `${dp}.limitations`, 'esperado array');
      }
    } else {
      err(errors, `${p}.${name}`, 'campo obrigatório ausente');
    }
  }
  validateScore(ind, 'overallQualityScore', `${p}.overallQualityScore`, errors);
}

function validateOrganizationEntry(
  i: number,
  orgVal: unknown,
  seenOrgIds: Set<number>,
  errors: Errors
) {
  const base = `organizations[${i}]`;
  if (!isObj(orgVal)) {
    err(errors, base, 'esperado objeto JSON');
    return;
  }
  const org = orgVal;
  const id = reqPositiveId(org, 'id', `${base}.id`, errors);
  if (id !== undefined) {
    if (seenOrgIds.has(id)) {
      err(errors, `${base}.id`, `ID de organização duplicado: ${id}`);
    }
    seenOrgIds.add(id);
  }
  reqNonemptyString(org, 'login', `${base}.login`, errors);
  optString(org, 'name', `${base}.name`, errors);
  optString(org, 'avatarUrl', `${base}.avatarUrl`, errors);
  reqNullableString(org, 'description', `${base}.description`, errors);
  reqNonnegInt(org, 'repositoryCount', `${base}.repositoryCount`, errors);
}

function validateRelationshipEntry(
  prefix: string,
  i: number,
  relVal: unknown,
  errors: Errors
) {
  const base = `${prefix}[${i}]`;
  if (!isObj(relVal)) {
    err(errors, base, 'esperado objeto JSON');
    return;
  }
  const rel = relVal;
  for (const field of ['id', 'source', 'target']) {
    reqNonemptyString(rel, field, `${base}.${field}`, errors);
  }
  reqEnum(rel, 'sourceType', `${base}.sourceType`, ['repository', 'organization'], 'tipo de nó de origem inválido', errors);
  reqEnum(rel, 'targetType', `${base}.targetType`, ['repository', 'organization'], 'tipo de nó de destino inválido', errors);
  reqEnum(rel, 'type', `${base}.type`, ['belongs_to', 'references', 'depends_on', 'fork_of', 'custom'], 'tipo de relacionamento inválido', errors);
  reqEnum(rel, 'provenance', `${base}.provenance`, ['automatic', 'manual'], 'proveniência de relacionamento inválida', errors);
  reqBool(rel, 'verified', `${base}.verified`, errors);
  optString(rel, 'evidence', `${base}.evidence`, errors);
  optString(rel, 'description', `${base}.description`, errors);
  reqDate(rel, 'createdAt', `${base}.createdAt`, errors);
  const updatedAt = rel['updatedAt'];
  if (updatedAt !== undefined) {
    if (typeof updatedAt === 'string') {
      if (updatedAt !== '' && !isValidDate(updatedAt)) {
        err(errors, `${base}.updatedAt`, 'data inválida (esperado formato ISO 8601 / RFC 3339)');
      }
    } else {
      err(errors, `${base}.updatedAt`, 'esperada string de data');
    }
  }
}

function validateTombstoneEntry(prefix: string, i: number, tVal: unknown, errors: Errors) {
  const base = `${prefix}[${i}]`;
  if (!isObj(tVal)) {
    err(errors, base, 'esperado objeto JSON');
    return;
  }
  const t = tVal;
  for (const field of ['id', 'source', 'target']) {
    reqNonemptyString(t, field, `${base}.${field}`, errors);
  }
  reqEnum(t, 'type', `${base}.type`, ['belongs_to', 'references', 'depends_on', 'fork_of', 'custom'], 'tipo de relacionamento inválido', errors);
  reqDate(t, 'deletedAt', `${base}.deletedAt`, errors);
}

function validatePotentialAssessmentEntry(
  prefix: string,
  key: string,
  assessVal: unknown,
  errors: Errors
) {
  const base = `${prefix}.${key}`;
  if (!isObj(assessVal)) {
    err(errors, base, 'esperado objeto de avaliação');
    return;
  }
  const assess = assessVal;
  const repoId = assess['repositoryId'];
  if (repoId === undefined) {
    err(errors, `${base}.repositoryId`, 'campo obrigatório ausente');
  } else if (!isNonnegInt(repoId) || repoId === 0) {
    err(errors, `${base}.repositoryId`, 'ID de repositório inválido');
  }
  reqEnum(assess, 'strategicValue', `${base}.strategicValue`, ['low', 'medium', 'high', 'critical'], 'valor estratégico inválido', errors);
  reqEnum(assess, 'commercialPotential', `${base}.commercialPotential`, ['none', 'experimental', 'viable', 'production_ready'], 'potencial comercial inválido', errors);
  optString(assess, 'targetAudience', `${base}.targetAudience`, errors);
  optString(assess, 'notes', `${base}.notes`, errors);
  optStringArray(assess, 'tags', `${base}.tags`, errors);
  reqDate(assess, 'updatedAt', `${base}.updatedAt`, errors);
}

function validateAnnotationsStructure(prefix: string, val: unknown, errors: Errors) {
  if (!isObj(val)) {
    err(errors, prefix, 'esperado objeto JSON');
    return;
  }
  const obj = val;

  const schemaVersion = obj['schemaVersion'];
  if (schemaVersion === undefined || schemaVersion === null) {
    err(errors, buildPath(prefix, 'schemaVersion'), 'campo obrigatório ausente');
  } else if (typeof schemaVersion === 'string') {
    if (schemaVersion !== '1.0') {
      err(
        errors,
        buildPath(prefix, 'schemaVersion'),
        `versão incompatível do schema: esperado 1.0, encontrado ${schemaVersion}`
      );
    }
  } else {
    err(errors, buildPath(prefix, 'schemaVersion'), 'esperada string');
  }

  reqDate(obj, 'exportedAt', buildPath(prefix, 'exportedAt'), errors);
  optString(obj, 'authenticatedUser', buildPath(prefix, 'authenticatedUser'), errors);

  // Coleções: ausentes usam default; null é rejeitado.
  const manual = obj['manualRelationships'];
  if (manual !== undefined) {
    if (Array.isArray(manual)) {
      const p = buildPath(prefix, 'manualRelationships');
      manual.forEach((rel, i) => validateRelationshipEntry(p, i, rel, errors));
    } else {
      err(errors, buildPath(prefix, 'manualRelationships'), 'esperado array');
    }
  }
  const deleted = obj['deletedRelationships'];
  if (deleted !== undefined) {
    if (Array.isArray(deleted)) {
      const p = buildPath(prefix, 'deletedRelationships');
      deleted.forEach((t, i) => validateTombstoneEntry(p, i, t, errors));
    } else {
      err(errors, buildPath(prefix, 'deletedRelationships'), 'esperado array');
    }
  }
  const assessments = obj['potentialAssessments'];
  if (assessments !== undefined) {
    if (isObj(assessments)) {
      const p = buildPath(prefix, 'potentialAssessments');
      for (const [k, v] of Object.entries(assessments).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) {
        validatePotentialAssessmentEntry(p, k, v, errors);
      }
    } else {
      err(errors, buildPath(prefix, 'potentialAssessments'), 'esperado objeto');
    }
  }
}

export function validateAnnotations(
  data: unknown
): { success: true; data: UserAnnotations } | { success: false; errors: string[] } {
  const errors: Errors = [];
  if (!isObj(data)) {
    err(errors, '', 'esperado objeto JSON na raiz');
    return { success: false, errors };
  }
  validateAnnotationsStructure('', data, errors);
  if (errors.length > 0) return { success: false, errors };

  const result = UserAnnotationsSchema.safeParse(data);
  if (!result.success) {
    return {
      success: false,
      errors: result.error.errors.map((e) => `${formatZodPath(e.path)}: ${e.message}`),
    };
  }
  return { success: true, data: result.data };
}
