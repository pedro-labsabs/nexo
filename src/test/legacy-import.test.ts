import { describe, it, expect } from 'vitest';
import fs from 'node:fs';
import path from 'node:path';
import { importLegacySnapshot } from '../shared/legacy-import.js';
import { validateSnapshot } from '../shared/validation.js';

// Testes da importação/migração de snapshots 1.0 históricos (Etapa 1).
// Espelho Rust: crates/nexo-domain/tests/legacy_import_tests.rs — mesmos
// casos, mesmos caminhos e mesmas descrições de normalização.

function canonicalSnapshot(): any {
  return {
    metadata: {
      version: '1.0',
      createdAt: '2026-11-01T12:00:00.000Z',
      referenceDate: '2026-11-01T12:00:00.000Z',
      authenticatedUser: 'synthetic-tester',
      totalRepositories: 1,
      incompleteSync: false,
      syncWarnings: [],
    },
    organizations: [
      {
        id: 902,
        login: 'minimal-org',
        description: null,
        repositoryCount: 1,
      },
    ],
    repositories: [
      {
        id: 1003,
        nodeId: 'R_synth_1003',
        name: 'minimal-repo',
        fullName: 'minimal-org/minimal-repo',
        owner: { login: 'minimal-org', id: 902, type: 'Organization' },
        isPrivate: true,
        htmlUrl: 'https://github.com/minimal-org/minimal-repo',
        description: null,
        fork: false,
        createdAt: '2025-06-01T00:00:00.000Z',
        updatedAt: '2026-10-01T00:00:00.000Z',
        pushedAt: '2026-10-01T00:00:00.000Z',
        sizeKb: 100,
        stargazersCount: 0,
        watchersCount: 0,
        openIssuesCount: 0,
        forksCount: 0,
        primaryLanguage: null,
        languages: { Rust: 42000 },
        archived: false,
        disabled: false,
        defaultBranch: 'main',
        affiliation: 'owner',
        treeSignals: {
          hasTests: false,
          testEvidence: [],
          hasCI: true,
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
      },
    ],
    relationships: [
      {
        id: 'rel_belongs_1003_902',
        source: '1003',
        target: '902',
        sourceType: 'repository',
        targetType: 'organization',
        type: 'belongs_to',
        provenance: 'automatic',
        verified: true,
        createdAt: '2025-06-01T00:00:00.000Z',
      },
    ],
    userAnnotations: {
      schemaVersion: '1.0',
      exportedAt: '2026-11-01T12:00:00.000Z',
      authenticatedUser: 'synthetic-tester',
      manualRelationships: [],
      deletedRelationships: [],
      potentialAssessments: {
        '1003': {
          repositoryId: 1003,
          strategicValue: 'high',
          commercialPotential: 'viable',
          tags: [],
          updatedAt: '2026-11-01T12:00:00.000Z',
        },
      },
    },
  };
}

/** Legado sintético como texto JSON (preserva a notação float integral). */
function legacySnapshotText(): string {
  const legacy = canonicalSnapshot();
  // Datas ingênuas (sem fuso) em vários pontos do contrato.
  legacy.metadata.createdAt = '2026-11-01T12:00:00';
  legacy.metadata.referenceDate = '2026-11-01T12:00:00.000';
  legacy.repositories[0].createdAt = '2025-06-01T00:00:00';
  legacy.repositories[0].pushedAt = '2026-10-01T00:00:00.500';
  legacy.relationships[0].createdAt = '2025-06-01T00:00:00';
  legacy.userAnnotations.exportedAt = '2026-11-01T12:00:00';
  legacy.userAnnotations.potentialAssessments['1003'].updatedAt = '2026-11-01T12:00:00';
  // Coleções opcionais (e defaults booleanos) ausentes.
  delete legacy.metadata.incompleteSync;
  delete legacy.metadata.syncWarnings;
  delete legacy.repositories[0].languages;
  delete legacy.repositories[0].treeSignals.testEvidence;
  delete legacy.repositories[0].treeSignals.ciEvidence;
  delete legacy.repositories[0].treeSignals.documentationEvidence;
  delete legacy.repositories[0].treeSignals.packageJsonFound;
  delete legacy.repositories[0].treeSignals.isEmptyRepo;
  delete legacy.userAnnotations.deletedRelationships;
  delete legacy.userAnnotations.potentialAssessments['1003'].tags;
  // Alias legado hasCi no lugar de hasCI.
  legacy.repositories[0].treeSignals.hasCi = true;
  delete legacy.repositories[0].treeSignals.hasCI;
  // Campo desconhecido de versão antiga da CLI.
  legacy.legacyExtra = 'remover-com-registro';

  return JSON.stringify(legacy, null, 2)
    .replace('"totalRepositories": 1', '"totalRepositories": 1.0')
    .replace('"sizeKb": 100', '"sizeKb": 100.0')
    .replace('"repositoryCount": 1', '"repositoryCount": 1e0');
}

describe('importLegacySnapshot', () => {
  it('importa legado sintético normalizando sem perda silenciosa', () => {
    const result = importLegacySnapshot(legacySnapshotText());
    expect(result.success).toBe(true);
    if (!result.success) return;

    const { snapshot, normalizations } = result;
    // Datas ingênuas assumidas UTC e reescritas em RFC 3339.
    expect(snapshot.metadata.createdAt).toBe('2026-11-01T12:00:00Z');
    expect(snapshot.metadata.referenceDate).toBe('2026-11-01T12:00:00.000Z');
    expect(snapshot.repositories[0].createdAt).toBe('2025-06-01T00:00:00Z');
    expect(snapshot.repositories[0].pushedAt).toBe('2026-10-01T00:00:00.500Z');
    expect(snapshot.relationships[0].createdAt).toBe('2025-06-01T00:00:00Z');
    expect(snapshot.userAnnotations?.exportedAt).toBe('2026-11-01T12:00:00Z');
    // Floats integrais viram inteiros; defaults do contrato materializados.
    expect(snapshot.metadata.totalRepositories).toBe(1);
    expect(snapshot.repositories[0].sizeKb).toBe(100);
    expect(snapshot.metadata.syncWarnings).toEqual([]);
    expect(snapshot.metadata.incompleteSync).toBe(false);
    expect(snapshot.repositories[0].languages).toEqual({});
    expect(snapshot.repositories[0].treeSignals.testEvidence).toEqual([]);
    expect(snapshot.repositories[0].treeSignals.hasCI).toBe(true);
    expect(snapshot.userAnnotations?.deletedRelationships).toEqual([]);
    expect(snapshot.userAnnotations?.potentialAssessments['1003'].tags).toEqual([]);
    // Campo desconhecido não some em silêncio: é removido e registrado.
    expect('legacyExtra' in snapshot).toBe(false);

    const paths = normalizations.map((n) => n.path);
    expect(normalizations.length).toBeGreaterThan(0);
    for (const expectedPath of [
      'legacyExtra',
      'metadata.createdAt',
      'metadata.referenceDate',
      'metadata.totalRepositories',
      'metadata.incompleteSync',
      'metadata.syncWarnings',
      'repositories[0].createdAt',
      'repositories[0].pushedAt',
      'repositories[0].sizeKb',
      'repositories[0].languages',
      'repositories[0].treeSignals.testEvidence',
      'repositories[0].treeSignals.ciEvidence',
      'repositories[0].treeSignals.documentationEvidence',
      'repositories[0].treeSignals.hasCI',
      'repositories[0].treeSignals.packageJsonFound',
      'repositories[0].treeSignals.isEmptyRepo',
      'organizations[0].repositoryCount',
      'relationships[0].createdAt',
      'userAnnotations.exportedAt',
      'userAnnotations.deletedRelationships',
      'userAnnotations.potentialAssessments.1003.tags',
      'userAnnotations.potentialAssessments.1003.updatedAt',
    ]) {
      expect(paths).toContain(expectedPath);
    }
    const byPath = new Map(normalizations.map((n) => [n.path, n.description]));
    expect(byPath.get('metadata.createdAt')).toContain('UTC');
    expect(byPath.get('metadata.totalRepositories')).toContain('float integral');
    expect(byPath.get('repositories[0].treeSignals.hasCI')).toContain('hasCi');
    expect(byPath.get('metadata.syncWarnings')).toContain('default');
    // O resultado é um snapshot canônico: passa na validação estrita.
    expect(validateSnapshot(snapshot).success).toBe(true);
  });

  it('snapshot já canônico importa com zero normalizações', () => {
    const canonical = canonicalSnapshot();
    const fromObject = importLegacySnapshot(canonical);
    expect(fromObject.success).toBe(true);
    if (fromObject.success) {
      expect(fromObject.normalizations).toEqual([]);
      expect(fromObject.snapshot).toEqual(canonical);
    }
    const fromText = importLegacySnapshot(JSON.stringify(canonical));
    expect(fromText.success).toBe(true);
    if (fromText.success) expect(fromText.normalizations).toEqual([]);
  });

  it('não muta a entrada', () => {
    const legacy = JSON.parse(legacySnapshotText());
    const before = JSON.stringify(legacy);
    importLegacySnapshot(legacy);
    expect(JSON.stringify(legacy)).toBe(before);
  });

  it('rejeita legado irrecuperável com erro tipado (caminho: mensagem)', () => {
    const cases: Array<[string, (v: any) => void]> = [
      // Data em formato livre ambíguo: não normalizável com segurança.
      ['metadata.createdAt', (v) => (v.metadata.createdAt = '01/11/2026')],
      ['metadata.createdAt', (v) => (v.metadata.createdAt = 'Nov 1 2026')],
      // Separador espaço e t/z minúsculos também não são normalizados.
      ['metadata.createdAt', (v) => (v.metadata.createdAt = '2026-11-01 12:00:00')],
      ['metadata.createdAt', (v) => (v.metadata.createdAt = '2026-11-01t12:00:00z')],
      // Float não-integral onde inteiro é exigido.
      ['repositories[0].sizeKb', (v) => (v.repositories[0].sizeKb = 100.5)],
      // id=0 e id ausente.
      ['repositories[0].id', (v) => (v.repositories[0].id = 0)],
      ['repositories[0].id', (v) => delete v.repositories[0].id],
      // Versão desconhecida.
      ['metadata.version', (v) => (v.metadata.version = '2.0')],
      // hasCI e hasCi divergentes: conflito, não chute.
      [
        'repositories[0].treeSignals.hasCI',
        (v) => (v.repositories[0].treeSignals.hasCi = false),
      ],
    ];
    for (const [pathPrefix, mutate] of cases) {
      const v = canonicalSnapshot();
      mutate(v);
      const result = importLegacySnapshot(v);
      expect(result.success).toBe(false);
      if (!result.success) {
        expect(result.errors.some((e) => e.startsWith(`${pathPrefix}:`))).toBe(true);
      }
    }
  });

  it('validação estrita continua rejeitando data ingênua (sem afrouxar)', () => {
    const v = canonicalSnapshot();
    v.metadata.createdAt = '2026-11-01T12:00:00';
    expect(validateSnapshot(v).success).toBe(false);
    // ...mas a importação legada explícita aceita normalizando.
    expect(importLegacySnapshot(v).success).toBe(true);
  });

  it('rejeita texto que não é JSON válido', () => {
    const result = importLegacySnapshot('{nao-json');
    expect(result.success).toBe(false);
    if (!result.success) expect(result.errors.length).toBeGreaterThan(0);
  });
});

describe('relatório legado compartilhado (fixture único TS×Rust)', () => {
  it('relatório completo idêntico ao pinado: ordem, contagem e descrições exatas', () => {
    const dir = path.join(process.cwd(), 'fixtures', 'legacy');
    const text = fs.readFileSync(path.join(dir, 'legacy_snapshot_1_0.json'), 'utf-8');
    const expected = JSON.parse(
      fs.readFileSync(path.join(dir, 'legacy_snapshot_1_0.normalizations.json'), 'utf-8')
    );
    const result = importLegacySnapshot(text);
    expect(result.success).toBe(true);
    if (!result.success) return;
    // Inclui forma canônica de float integral (1e0 -> "1.0 -> 1") e o valor
    // removido de campos desconhecidos serializado canonicamente.
    expect(result.normalizations).toEqual(expected);
  });

  it('hasCI×hasCi: igualdade por valor JSON (1 e 1.0 são o mesmo valor)', () => {
    const text = JSON.stringify(canonicalSnapshot()).replace(
      '"hasCI":true',
      '"hasCI":1,"hasCi":1.0'
    );
    const result = importLegacySnapshot(text);
    expect(result.success).toBe(false);
    if (!result.success) {
      expect(result.errors.some((e) => e.includes('divergentes'))).toBe(false);
      expect(
        result.errors.some((e) =>
          e.startsWith('repositories[0].treeSignals.hasCI:')
        )
      ).toBe(true);
    }
  });
});
