import { describe, it, expect } from 'vitest';
import fs from 'node:fs';
import path from 'node:path';
import { validateSnapshot, validateAnnotations } from '../shared/validation.js';
import { computeIndicators } from '../shared/indicators.js';
import { isValidDate, mergeUserAnnotations } from '../shared/annotations.js';
import { extractExplicitRelationships } from '../shared/relations.js';

// Testes de regressão das correções da revisão da issue #12 (paridade TS/Rust).
const fixture = () =>
  JSON.parse(
    fs.readFileSync(
      path.resolve(process.cwd(), 'fixtures/domain/valid_complete_snapshot.json'),
      'utf-8'
    )
  );

describe('parity fixes (issue #12 review)', () => {
  it('invalid referenceDate yields unknown recency, not passed/failed', () => {
    const snap = fixture();
    const ind = computeIndicators(snap.repositories[0], 'data-invalida');
    expect(ind.activityRecency.status).toBe('unknown');
    expect(ind.activityRecency.score).toBe(0);
  });

  it('strict date grammar: RFC3339 or date-only', () => {
    expect(isValidDate('2026-11-01T12:00:00.000Z')).toBe(true);
    expect(isValidDate('2026-11-01T12:00:00-04:00')).toBe(true);
    expect(isValidDate('2026-11-01')).toBe(true);
    expect(isValidDate('2026-11-01T12:00:00')).toBe(false);
    expect(isValidDate('Nov 1 2026')).toBe(false);
    expect(isValidDate('2026/11/01')).toBe(false);
    expect(isValidDate('2026-13-01')).toBe(false);
    expect(isValidDate('2026-11-01 12:00:00Z')).toBe(false);
    expect(isValidDate('2026-11-01t12:00:00z')).toBe(false);
    expect(isValidDate('2026-11-01T12:00:60Z')).toBe(false);
    expect(isValidDate('0099-01-01')).toBe(true);
  });

  it('rejects null where contract is optional, requires nullable fields', () => {
    const a = fixture();
    a.userAnnotations = null;
    expect(validateSnapshot(a).success).toBe(false);

    const b = fixture();
    b.repositories[0].indicators = null;
    expect(validateSnapshot(b).success).toBe(false);

    const c = fixture();
    delete c.repositories[0].description;
    expect(validateSnapshot(c).success).toBe(false);

    const d = fixture();
    delete c.repositories[0].primaryLanguage;
    d.repositories[0].primaryLanguage = undefined;
    delete d.repositories[0].primaryLanguage;
    expect(validateSnapshot(d).success).toBe(false);

    expect(
      validateAnnotations({
        schemaVersion: '1.0',
        exportedAt: '2026-11-01T12:00:00.000Z',
        manualRelationships: null,
      }).success
    ).toBe(false);
  });

  it('strict numbers and non-empty strings with typed paths', () => {
    const cases: Array<[string, (v: any) => void]> = [
      ['repositories[0].sizeKb', (v) => (v.repositories[0].sizeKb = -1)],
      ['repositories[0].languages.Rust', (v) => (v.repositories[0].languages = { Rust: 1.5 })],
      [
        'repositories[0].indicators.overallQualityScore',
        (v) => (v.repositories[0].indicators = { overallQualityScore: 85.5 }),
      ],
      ['repositories[0].name', (v) => (v.repositories[0].name = '   ')],
      ['metadata.authenticatedUser', (v) => (v.metadata.authenticatedUser = '')],
      ['repositories[0].id', (v) => (v.repositories[0].id = 0)],
      ['repositories[0].id', (v) => (v.repositories[0].id = 9007199254740992)],
    ];
    for (const [pathPrefix, mutate] of cases) {
      const v = fixture();
      mutate(v);
      const result = validateSnapshot(v);
      expect(result.success).toBe(false);
      if (!result.success) {
        expect(result.errors.some((e) => e.startsWith(`${pathPrefix}:`))).toBe(true);
      }
    }
    const dup = fixture();
    dup.organizations.push({ ...dup.organizations[0] });
    const dupResult = validateSnapshot(dup);
    expect(dupResult.success).toBe(false);
    if (!dupResult.success) {
      expect(dupResult.errors.some((e) => e.startsWith('organizations[1].id:'))).toBe(true);
    }
  });

  it('merge output order is deterministic and empty authenticatedUser is absent', () => {
    const local: any = {
      schemaVersion: '1.0',
      exportedAt: '2026-11-01T12:00:00.000Z',
      authenticatedUser: '',
      manualRelationships: [
        { id: 'r2', source: '2', target: '1', type: 'custom', provenance: 'manual', verified: false, sourceType: 'repository', targetType: 'repository', createdAt: '2026-10-01T00:00:00.000Z' },
        { id: 'r1', source: '1', target: '2', type: 'custom', provenance: 'manual', verified: false, sourceType: 'repository', targetType: 'repository', createdAt: '2026-10-01T00:00:00.000Z' },
      ],
      deletedRelationships: [],
      potentialAssessments: {
        '10': { repositoryId: 10, strategicValue: 'low', commercialPotential: 'none', updatedAt: '2026-10-01T00:00:00.000Z', tags: [] },
        '2': { repositoryId: 2, strategicValue: 'low', commercialPotential: 'none', updatedAt: '2026-10-01T00:00:00.000Z', tags: [] },
      },
    };
    const incoming: any = {
      schemaVersion: '1.0',
      exportedAt: '2026-11-01T12:00:00.000Z',
      authenticatedUser: 'synthetic-tester',
      manualRelationships: [],
      deletedRelationships: [],
      potentialAssessments: {},
    };
    const merged = mergeUserAnnotations(local, incoming, '2026-11-01T12:00:00.000Z');
    expect(merged.manualRelationships.map((r) => r.id)).toEqual(['r1', 'r2']);
    expect(merged.authenticatedUser).toBe('synthetic-tester');
    expect(Object.keys(merged.potentialAssessments)).toEqual(['2', '10']);
  });

  it('relations dedup duplicate fullName and skip invalid createdAt sources', () => {
    const snap = fixture();
    const dup = { ...snap.repositories[1], id: 9999, createdAt: '' };
    const repos = [...snap.repositories, dup];
    repos[0] = { ...repos[0], createdAt: '' };
    const readme = {
      [repos[0].id]: `veja https://github.com/${dup.fullName} para detalhes`,
    };
    const extracted = extractExplicitRelationships(repos, snap.organizations, readme, {});
    const refs = extracted.filter((r) => r.type === 'references');
    // Fonte com createdAt vazio/inválido não gera relações (nunca emitir
    // relação que o próprio validador rejeitaria).
    expect(refs).toHaveLength(0);
    expect(extracted.every((r) => r.createdAt !== '')).toBe(true);
  });
});
