import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {
  REQUIRED_SCENARIOS,
  runParityCheck,
  runScenario,
  main,
} from '../../scripts/run-parity-check.js';

// Testes negativos do harness de paridade (Etapa 1): cenário obrigatório
// ausente, golden ausente, pasta vazia e divergência devem FALHAR — nunca
// passar silenciosamente com menos cenários avaliados.

const emptySnapshot = {
  metadata: {
    version: '1.0',
    createdAt: '2026-11-01T12:00:00.000Z',
    referenceDate: '2026-11-01T12:00:00.000Z',
    authenticatedUser: 'synthetic-tester',
    totalRepositories: 0,
    incompleteSync: false,
    syncWarnings: [],
  },
  organizations: [],
  repositories: [],
  relationships: [],
};

let root: string;
let fixturesDir: string;
let expectedDir: string;

function writeFixture(name: string, value: unknown = emptySnapshot) {
  fs.writeFileSync(path.join(fixturesDir, `${name}.json`), JSON.stringify(value, null, 2));
}

function writeGolden(name: string, value: unknown = emptySnapshot) {
  const formatted = JSON.stringify(runScenario(name, value), null, 2) + '\n';
  fs.writeFileSync(path.join(expectedDir, `${name}.expected.json`), formatted);
}

beforeEach(() => {
  root = fs.mkdtempSync(path.join(os.tmpdir(), 'nexo-parity-'));
  fixturesDir = path.join(root, 'fixtures');
  expectedDir = path.join(fixturesDir, 'expected');
  fs.mkdirSync(expectedDir, { recursive: true });
});

afterEach(() => {
  fs.rmSync(root, { recursive: true, force: true });
  vi.restoreAllMocks();
});

describe('parity harness (runParityCheck)', () => {
  it('expõe a lista explícita dos 23 cenários obrigatórios', () => {
    expect(REQUIRED_SCENARIOS).toHaveLength(23);
    expect(new Set(REQUIRED_SCENARIOS).size).toBe(23);
    expect(REQUIRED_SCENARIOS).toContain('valid_complete_snapshot');
    expect(REQUIRED_SCENARIOS).toContain('inconsistent_identities');
  });

  it('caminho feliz mínimo: fixture e golden presentes e idênticos passam', () => {
    writeFixture('empty_snapshot');
    writeGolden('empty_snapshot');
    const result = runParityCheck({
      fixturesDir,
      expectedDir,
      requiredScenarios: ['empty_snapshot'],
    });
    expect(result.ok).toBe(true);
    expect(result.failures).toEqual([]);
    expect(result.summary).toHaveLength(1);
    expect(result.summary[0].status).toBe('PASS');
  });

  it('falha se cenário obrigatório estiver ausente (fixture faltante)', () => {
    writeFixture('empty_snapshot');
    writeGolden('empty_snapshot');
    const result = runParityCheck({
      fixturesDir,
      expectedDir,
      requiredScenarios: ['empty_snapshot', 'archived_repository'],
    });
    expect(result.ok).toBe(false);
    expect(result.failures.some((f) => f.includes('archived_repository'))).toBe(true);
    expect(result.failures.some((f) => f.includes('fixture'))).toBe(true);
  });

  it('falha se golden de cenário obrigatório estiver ausente', () => {
    writeFixture('empty_snapshot');
    const result = runParityCheck({
      fixturesDir,
      expectedDir,
      requiredScenarios: ['empty_snapshot'],
    });
    expect(result.ok).toBe(false);
    expect(result.failures.some((f) => f.includes('empty_snapshot') && f.includes('golden'))).toBe(
      true
    );
  });

  it('falha com pasta vazia / sem cenários', () => {
    const result = runParityCheck({ fixturesDir, expectedDir, requiredScenarios: [] });
    expect(result.ok).toBe(false);
    expect(result.failures.length).toBeGreaterThan(0);
  });

  it('falha com pasta de fixtures inexistente', () => {
    const result = runParityCheck({
      fixturesDir: path.join(root, 'nao-existe'),
      expectedDir,
      requiredScenarios: ['empty_snapshot'],
    });
    expect(result.ok).toBe(false);
    expect(result.failures.length).toBeGreaterThan(0);
  });

  it('falha em divergência de conteúdo entre saída e golden', () => {
    writeFixture('empty_snapshot');
    fs.writeFileSync(
      path.join(expectedDir, 'empty_snapshot.expected.json'),
      '{"scenario":"empty_snapshot","valid":false}\n'
    );
    const result = runParityCheck({
      fixturesDir,
      expectedDir,
      requiredScenarios: ['empty_snapshot'],
    });
    expect(result.ok).toBe(false);
    expect(result.failures.some((f) => f.includes('diverge'))).toBe(true);
  });

  it('modo --write não mascara fixture obrigatória ausente e não gera goldens', () => {
    writeFixture('empty_snapshot');
    const result = runParityCheck({
      fixturesDir,
      expectedDir,
      write: true,
      requiredScenarios: ['empty_snapshot', 'archived_repository'],
    });
    expect(result.ok).toBe(false);
    expect(result.failures.some((f) => f.includes('archived_repository'))).toBe(true);
    // Nenhum golden foi gerado: a ausência não é mascarada por geração parcial.
    expect(fs.readdirSync(expectedDir)).toEqual([]);
  });

  it('modo --write com todos os obrigatórios gera goldens e passa', () => {
    writeFixture('empty_snapshot');
    const generated = runParityCheck({
      fixturesDir,
      expectedDir,
      write: true,
      requiredScenarios: ['empty_snapshot'],
    });
    expect(generated.ok).toBe(true);
    expect(fs.existsSync(path.join(expectedDir, 'empty_snapshot.expected.json'))).toBe(true);
    const verified = runParityCheck({
      fixturesDir,
      expectedDir,
      requiredScenarios: ['empty_snapshot'],
    });
    expect(verified.ok).toBe(true);
  });

  it('main traduz falha para exit code != 0 e sucesso para 0', () => {
    vi.spyOn(console, 'log').mockImplementation(() => {});
    vi.spyOn(console, 'error').mockImplementation(() => {});
    vi.spyOn(console, 'table').mockImplementation(() => {});

    const failing = main([], {
      fixturesDir,
      expectedDir,
      requiredScenarios: ['empty_snapshot'],
    });
    expect(failing).not.toBe(0);

    writeFixture('empty_snapshot');
    writeGolden('empty_snapshot');
    const passing = main([], {
      fixturesDir,
      expectedDir,
      requiredScenarios: ['empty_snapshot'],
    });
    expect(passing).toBe(0);
  });
  it('falha com golden órfão em expected/ (sem fixture correspondente)', () => {
    writeFixture('empty_snapshot');
    writeGolden('empty_snapshot');
    fs.writeFileSync(
      path.join(expectedDir, 'cenario_removido.expected.json'),
      '{"scenario":"cenario_removido"}\n'
    );
    const result = runParityCheck({
      fixturesDir,
      expectedDir,
      requiredScenarios: ['empty_snapshot'],
    });
    expect(result.ok).toBe(false);
    expect(
      result.failures.some((f) => f.includes('cenario_removido') && f.includes('órfão'))
    ).toBe(true);
  });

});
