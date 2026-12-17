import { describe, it, expect } from 'vitest';
import { validateSnapshot } from '../shared/validation.js';
import { extractExplicitRelationships } from '../shared/relations.js';
import { importLegacySnapshot } from '../shared/legacy-import.js';
import { serializeSnapshot } from '../shared/types.js';

// Snapshot 1.1 com parentId/sourceId numéricos (ADR 0004). Espelho Rust:
// crates/nexo-domain/tests/snapshot_1_1_tests.rs — mesmos casos e mensagens.

function repo(id: number, fullName: string, extra: Record<string, unknown> = {}) {
  const [ownerLogin, name] = fullName.split('/');
  return {
    id,
    nodeId: `R_synth_${id}`,
    name,
    fullName,
    owner: { login: ownerLogin, id: 900, type: 'Organization' },
    isPrivate: false,
    htmlUrl: `https://github.com/${fullName}`,
    description: null,
    fork: false,
    createdAt: '2025-01-01T00:00:00.000Z',
    updatedAt: '2026-10-20T00:00:00.000Z',
    pushedAt: '2026-10-20T00:00:00.000Z',
    sizeKb: 100,
    stargazersCount: 0,
    watchersCount: 0,
    openIssuesCount: 0,
    forksCount: 0,
    primaryLanguage: 'TypeScript',
    languages: {},
    archived: false,
    disabled: false,
    defaultBranch: 'main',
    affiliation: 'owner',
    treeSignals: {
      hasTests: false,
      testEvidence: [],
      hasCI: false,
      ciEvidence: [],
      hasDocumentation: false,
      documentationEvidence: [],
      readmeFound: false,
      contributingFound: false,
      licenseFileFound: false,
      packageJsonFound: false,
      isEmptyRepo: false,
      treeTruncated: false,
      treeInspected: true,
    },
    ...extra,
  };
}

function snapshot(version: string, repositories: unknown[]) {
  return {
    metadata: {
      version,
      createdAt: '2026-11-01T12:00:00.000Z',
      referenceDate: '2026-11-01T12:00:00.000Z',
      authenticatedUser: 'synthetic-tester',
      totalRepositories: repositories.length,
      incompleteSync: false,
      syncWarnings: [],
    },
    organizations: [],
    repositories,
    relationships: [],
  };
}

/** Cadeia A(100) <- B(200) <- C(300) em 1.1. */
function chain11() {
  return snapshot('1.1', [
    repo(100, 'org-a/raiz', { parentId: null, sourceId: null }),
    repo(200, 'org-b/meio', { fork: true, parentId: 100, sourceId: 100 }),
    repo(300, 'org-c/ponta', { fork: true, parentId: 200, sourceId: 100 }),
  ]);
}

function errorsOf(value: unknown): string[] {
  const result = validateSnapshot(value);
  expect(result.success).toBe(false);
  return result.success ? [] : result.errors;
}

describe('snapshot 1.1 parentId numérico (ADR 0004)', () => {
  it('aceita 1.1 válido com e sem pai; rejeita outras versões', () => {
    expect(validateSnapshot(chain11()).success).toBe(true);
    const semPai = snapshot('1.1', [
      repo(100, 'org-a/raiz', { parentId: null, sourceId: null }),
      repo(200, 'org-b/orfao', { fork: true, parentId: null, sourceId: null }),
    ]);
    expect(validateSnapshot(semPai).success).toBe(true);
    for (const v of ['1.2', '2.0', '']) {
      const errs = errorsOf(snapshot(v, []));
      expect(errs).toContain(
        `metadata.version: versão incompatível do schema: esperado 1.0 ou 1.1, encontrado ${v}`
      );
    }
  });

  it('fork de outro fork: arestas só C->B e B->A, nenhuma C->A', () => {
    const result = validateSnapshot(chain11());
    expect(result.success).toBe(true);
    if (!result.success) return;
    const forks = extractExplicitRelationships(
      result.data.repositories,
      result.data.organizations
    ).filter((r) => r.type === 'fork_of');
    expect(forks.map((r) => `${r.source}->${r.target}`)).toEqual(['200->100', '300->200']);
    expect(forks[1].id).toBe('rel_fork_300_200');
    expect(forks[1].provenance).toBe('automatic');
    expect(forks[1].verified).toBe(true);
    expect(forks[1].evidence).toContain('parentId explícito 200');
  });

  it('repositório renomeado: mesmo ID, fullName novo, fork_of intacta', () => {
    const snap = chain11();
    (snap.repositories[2] as any).name = 'ponta-renomeada';
    (snap.repositories[2] as any).fullName = 'org-c/ponta-renomeada';
    (snap.repositories[1] as any).name = 'meio-renomeado';
    (snap.repositories[1] as any).fullName = 'org-b/meio-renomeado';
    const result = validateSnapshot(snap);
    expect(result.success).toBe(true);
    if (!result.success) return;
    const forks = extractExplicitRelationships(result.data.repositories, []).filter(
      (r) => r.type === 'fork_of'
    );
    expect(forks.map((r) => `${r.source}->${r.target}`)).toEqual(['200->100', '300->200']);
  });

  it('transferência entre organizações: owner muda, ID e pai intactos', () => {
    const snap = chain11();
    (snap.repositories[2] as any).owner = { login: 'outra-org', id: 901, type: 'Organization' };
    (snap.repositories[2] as any).fullName = 'outra-org/ponta';
    const result = validateSnapshot(snap);
    expect(result.success).toBe(true);
    if (!result.success) return;
    const forks = extractExplicitRelationships(result.data.repositories, []).filter(
      (r) => r.type === 'fork_of'
    );
    expect(forks.map((r) => `${r.source}->${r.target}`)).toEqual(['200->100', '300->200']);
  });

  it('pai ausente do snapshot: zero fork_of (nunca via sourceId)', () => {
    const snap = snapshot('1.1', [
      repo(100, 'org-a/raiz', { parentId: null, sourceId: null }),
      // Pai imediato 999 ausente; sourceId 100 presente não gera aresta.
      repo(300, 'org-c/ponta', { fork: true, parentId: 999, sourceId: 100 }),
    ]);
    const result = validateSnapshot(snap);
    expect(result.success).toBe(true);
    if (!result.success) return;
    const forks = extractExplicitRelationships(result.data.repositories, []).filter(
      (r) => r.type === 'fork_of'
    );
    expect(forks).toEqual([]);
  });

  it('legado 1.0: lido, válido, sem fork_of inventado, round-trip sem campos novos', () => {
    const snap = snapshot('1.0', [
      repo(100, 'org-a/raiz'),
      repo(200, 'org-b/fork-legado', { fork: true }),
    ]);
    const result = validateSnapshot(snap);
    expect(result.success).toBe(true);
    if (!result.success) return;
    expect(result.data.repositories[1].parentId ?? null).toBeNull();
    const forks = extractExplicitRelationships(result.data.repositories, []).filter(
      (r) => r.type === 'fork_of'
    );
    expect(forks).toEqual([]);
    const serialized = serializeSnapshot(result.data) as any;
    expect('parentId' in serialized.repositories[0]).toBe(false);
    expect('sourceId' in serialized.repositories[1]).toBe(false);
    const again = validateSnapshot(JSON.parse(JSON.stringify(serialized)));
    expect(again.success).toBe(true);
    if (again.success) {
      expect(serializeSnapshot(again.data)).toEqual(serialized);
    }
  });

  it('serialização 1.1 com null explícito e round-trip idempotente', () => {
    const result = validateSnapshot(chain11());
    expect(result.success).toBe(true);
    if (!result.success) return;
    const serialized = serializeSnapshot(result.data) as any;
    expect(serialized.repositories[0].parentId).toBeNull();
    expect(serialized.repositories[0].sourceId).toBeNull();
    expect(serialized.repositories[2].parentId).toBe(200);
    expect(serialized.repositories[2].sourceId).toBe(100);
    const again = validateSnapshot(JSON.parse(JSON.stringify(serialized)));
    expect(again.success).toBe(true);
    if (again.success) {
      expect(serializeSnapshot(again.data)).toEqual(serialized);
    }
  });

  it('1.1 inválido: parentId/sourceId ausentes', () => {
    const snap = snapshot('1.1', [repo(100, 'org-a/raiz', { sourceId: null })]);
    expect(errorsOf(snap)).toContain('repositories[0].parentId: campo obrigatório ausente');
    const snap2 = snapshot('1.1', [repo(100, 'org-a/raiz', { parentId: null })]);
    expect(errorsOf(snap2)).toContain('repositories[0].sourceId: campo obrigatório ausente');
  });

  it('1.0 com parentId/sourceId presentes é erro tipado', () => {
    const snap = snapshot('1.0', [
      repo(100, 'org-a/raiz', { parentId: null, sourceId: 100 }),
    ]);
    const errs = errorsOf(snap);
    expect(errs).toContain(
      'repositories[0].parentId: parentId não é permitido no snapshot 1.0 (campo introduzido na versão 1.1)'
    );
    expect(errs).toContain(
      'repositories[0].sourceId: sourceId não é permitido no snapshot 1.0 (campo introduzido na versão 1.1)'
    );
  });

  it('autorreferência, fork=false com pai/raiz e sourceId sem parentId rejeitados', () => {
    const self = snapshot('1.1', [
      repo(100, 'org-a/raiz', { fork: true, parentId: 100, sourceId: null }),
    ]);
    expect(errorsOf(self)).toContain(
      'repositories[0].parentId: parentId não pode referenciar o próprio repositório'
    );
    const selfSource = snapshot('1.1', [
      repo(100, 'org-a/raiz', { fork: true, parentId: 50, sourceId: 100 }),
    ]);
    expect(errorsOf(selfSource)).toContain(
      'repositories[0].sourceId: sourceId não pode referenciar o próprio repositório'
    );
    const naoFork = snapshot('1.1', [
      repo(100, 'org-a/raiz', { fork: false, parentId: 50, sourceId: 50 }),
    ]);
    const errs = errorsOf(naoFork);
    expect(errs).toContain('repositories[0].parentId: parentId não-nulo exige fork=true');
    expect(errs).toContain('repositories[0].sourceId: sourceId não-nulo exige fork=true');
    const semPai = snapshot('1.1', [
      repo(100, 'org-a/raiz', { fork: true, parentId: null, sourceId: 50 }),
    ]);
    expect(errorsOf(semPai)).toContain(
      'repositories[0].sourceId: sourceId não-nulo exige parentId não-nulo'
    );
  });

  it('parentId=0, float não-integral, acima do teto e não-número rejeitados; float integral aceito', () => {
    for (const bad of [0, -1, 1.5, 9007199254740992, '100', true]) {
      const snap = snapshot('1.1', [
        repo(100, 'org-a/raiz', { fork: true, parentId: bad, sourceId: null }),
      ]);
      expect(errorsOf(snap)).toContain('repositories[0].parentId: ID inválido');
    }
    const ok = snapshot('1.1', [
      repo(100, 'org-a/raiz', { fork: true, parentId: 50.0, sourceId: 50.0 }),
    ]);
    const result = validateSnapshot(ok);
    expect(result.success).toBe(true);
    if (result.success) expect(result.data.repositories[0].parentId).toBe(50);
  });

  it('identidades duplicadas continuam rejeitadas em 1.1', () => {
    const snap = snapshot('1.1', [
      repo(100, 'org-a/raiz', { parentId: null, sourceId: null }),
      repo(100, 'org-a/copia', { parentId: null, sourceId: null }),
    ]);
    expect(errorsOf(snap)).toContain('repositories[1].id: ID de repositório duplicado: 100');
  });

  it('importação legada: 1.1 canônico sem normalizações; 1.0 não ganha parentId inventado', () => {
    const canonical11 = chain11();
    const imported = importLegacySnapshot(JSON.stringify(canonical11));
    expect(imported.success).toBe(true);
    if (imported.success) {
      expect(imported.normalizations).toEqual([]);
      expect(imported.snapshot.repositories[2].parentId).toBe(200);
    }
    const legacy10 = snapshot('1.0', [repo(100, 'org-a/raiz')]);
    const imported10 = importLegacySnapshot(JSON.stringify(legacy10));
    expect(imported10.success).toBe(true);
    if (imported10.success) {
      expect(imported10.snapshot.repositories[0].parentId ?? null).toBeNull();
      const serialized = serializeSnapshot(imported10.snapshot) as any;
      expect('parentId' in serialized.repositories[0]).toBe(false);
    }
    // 1.0 com parentId não é "normalizado" para fora: erro tipado.
    const bad = snapshot('1.0', [repo(100, 'org-a/raiz', { parentId: null })]);
    const importedBad = importLegacySnapshot(JSON.stringify(bad));
    expect(importedBad.success).toBe(false);
    if (!importedBad.success) {
      expect(
        importedBad.errors.some((e) => e.startsWith('repositories[0].parentId:'))
      ).toBe(true);
    }
  });
});
