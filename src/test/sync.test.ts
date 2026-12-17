import { describe, it, expect } from 'vitest';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { inspectRepositoryTree, fetchForkOrigin, runSync } from '../cli/sync.js';
import { validateSnapshot } from '../shared/validation.js';

describe('CLI Sync Tree Inspection & Error Handling', () => {
  it('handles tree inspection network/auth errors gracefully returning unknown state', async () => {
    const mockOctokit = {
      rest: {
        git: {
          getTree: async () => {
            throw new Error('403 Forbidden: Rate limit exceeded or access denied');
          },
        },
      },
    } as any;

    const signals = await inspectRepositoryTree(mockOctokit, 'owner', 'repo');
    expect(signals.treeInspected).toBe(false);
    expect(signals.hasTests).toBe(false);
    expect(signals.inspectionError).toContain('403 Forbidden');
  });

  it('correctly inspects tree items and extracts test/CI/documentation evidence', async () => {
    const mockOctokit = {
      rest: {
        git: {
          getTree: async () => ({
            data: {
              truncated: false,
              tree: [
                { path: 'README.md', type: 'blob' },
                { path: 'LICENSE', type: 'blob' },
                { path: 'tests/unit.test.ts', type: 'blob' },
                { path: '.github/workflows/ci.yml', type: 'blob' },
                { path: 'docs/architecture.md', type: 'blob' },
              ],
            },
          }),
        },
      },
    } as any;

    const signals = await inspectRepositoryTree(mockOctokit, 'owner', 'repo');
    expect(signals.treeInspected).toBe(true);
    expect(signals.treeTruncated).toBe(false);
    expect(signals.hasTests).toBe(true);
    expect(signals.testEvidence).toContain('tests/unit.test.ts');
    expect(signals.hasCI).toBe(true);
    expect(signals.ciEvidence).toContain('.github/workflows/ci.yml');
    expect(signals.readmeFound).toBe(true);
    expect(signals.licenseFileFound).toBe(true);
    expect(signals.hasDocumentation).toBe(true);
  });
});

  it('detects empty repository correctly and flags incomplete sync on truncated tree', async () => {
    const mockEmptyOctokit = {
      rest: {
        git: {
          getTree: async () => {
            const err: any = new Error('Git Repository is empty');
            err.status = 409;
            throw err;
          },
        },
      },
    } as any;

    const signals = await inspectRepositoryTree(mockEmptyOctokit, 'owner', 'empty-repo');
    expect(signals.treeInspected).toBe(false);
    expect(signals.isEmptyRepo).toBe(true);
  });

  it('detects package.json manifest and marks tree truncated', async () => {
    const mockTruncatedOctokit = {
      rest: {
        git: {
          getTree: async () => ({
            data: {
              truncated: true,
              tree: [
                { path: 'package.json', type: 'blob' },
              ],
            },
          }),
        },
      },
    } as any;

    const signals = await inspectRepositoryTree(mockTruncatedOctokit, 'owner', 'truncated-repo');
    expect(signals.treeInspected).toBe(true);
    expect(signals.treeTruncated).toBe(true);
    expect(signals.packageJsonFound).toBe(true);
  });

describe('CLI Sync Snapshot 1.1 fork origin (ADR 0004)', () => {
  it('fetchForkOrigin lê parent.id/source.id do detalhe do repositório', async () => {
    const calls: unknown[] = [];
    const mockOctokit = {
      rest: {
        repos: {
          get: async (args: unknown) => {
            calls.push(args);
            return {
              data: {
                id: 300,
                fork: true,
                parent: { id: 200, full_name: 'org-b/meio' },
                source: { id: 100, full_name: 'org-a/raiz' },
              },
            };
          },
        },
      },
    } as any;
    const origin = await fetchForkOrigin(mockOctokit, 'org-c', 'ponta');
    expect(origin).toEqual({ parentId: 200, sourceId: 100 });
    expect(calls).toEqual([{ owner: 'org-c', repo: 'ponta' }]);
  });

  it('fetchForkOrigin sem parent/source retorna nulls (nunca deduz por nome)', async () => {
    const mockOctokit = {
      rest: { repos: { get: async () => ({ data: { id: 300, fork: true } }) } },
    } as any;
    expect(await fetchForkOrigin(mockOctokit, 'org-c', 'ponta')).toEqual({
      parentId: null,
      sourceId: null,
    });
  });

  it('runSync emite 1.1, busca detalhe só para forks e extrai fork_of por ID', async () => {
    const raw = (id: number, fullName: string, fork: boolean) => {
      const [login, name] = fullName.split('/');
      return {
        id,
        node_id: `R_synth_${id}`,
        name,
        full_name: fullName,
        owner: { login, id: 900, type: 'User', avatar_url: 'https://example.invalid/a.png' },
        private: false,
        html_url: `https://github.com/${fullName}`,
        description: null,
        fork,
        created_at: '2025-01-01T00:00:00Z',
        updated_at: '2026-10-20T00:00:00Z',
        pushed_at: '2026-10-20T00:00:00Z',
        size: 100,
        stargazers_count: 0,
        watchers_count: 0,
        open_issues_count: 0,
        forks_count: 0,
        language: 'TypeScript',
        archived: false,
        disabled: false,
        default_branch: 'main',
      };
    };
    const detailCalls: string[] = [];
    const mockOctokit = {
      rest: {
        users: { getAuthenticated: async () => ({ data: { login: 'synthetic-tester' } }) },
        repos: {
          listForAuthenticatedUser: async ({ affiliation }: any) => ({
            data:
              affiliation === 'owner'
                ? [raw(100, 'org-a/raiz', false), raw(200, 'org-b/fork', true)]
                : [],
          }),
          get: async ({ owner, repo }: any) => {
            detailCalls.push(`${owner}/${repo}`);
            return {
              data: {
                id: 200,
                fork: true,
                parent: { id: 100, full_name: 'org-a/raiz' },
                source: { id: 100, full_name: 'org-a/raiz' },
              },
            };
          },
        },
        git: {
          getTree: async () => ({
            data: { truncated: false, tree: [{ path: 'src/index.ts', type: 'blob' }] },
          }),
        },
      },
    } as any;
    const outPath = path.join(
      fs.mkdtempSync(path.join(os.tmpdir(), 'nexo-sync-')),
      'snapshot.json'
    );
    const snapshot = await runSync({ octokit: mockOctokit, outputPath: outPath });
    expect(snapshot.metadata.version).toBe('1.1');
    expect(detailCalls).toEqual(['org-b/fork']);
    const forkRepo = snapshot.repositories.find((r) => r.id === 200);
    expect(forkRepo?.parentId).toBe(100);
    expect(forkRepo?.sourceId).toBe(100);
    const rootRepo = snapshot.repositories.find((r) => r.id === 100);
    expect(rootRepo?.parentId).toBeNull();
    expect(
      snapshot.relationships.filter((r) => r.type === 'fork_of').map((r) => r.id)
    ).toEqual(['rel_fork_200_100']);
    const written = JSON.parse(fs.readFileSync(outPath, 'utf-8'));
    expect(written.metadata.version).toBe('1.1');
    expect(written.repositories[0].parentId).toBeNull();
    expect('parentId' in written.repositories[0]).toBe(true);
    expect(validateSnapshot(written).success).toBe(true);
  });
});

describe('CLI Sync 1.1 — falha/404 ao buscar parent/source', () => {
  it('404 no detalhe do fork: nulls + incompleteSync + aviso, sync continua sem fork_of', async () => {
    const raw = (id: number, fullName: string, fork: boolean) => {
      const [login, name] = fullName.split('/');
      return {
        id,
        node_id: `R_synth_${id}`,
        name,
        full_name: fullName,
        owner: { login, id: 900, type: 'User', avatar_url: 'https://example.invalid/a.png' },
        private: false,
        html_url: `https://github.com/${fullName}`,
        description: null,
        fork,
        created_at: '2025-01-01T00:00:00Z',
        updated_at: '2026-10-20T00:00:00Z',
        pushed_at: '2026-10-20T00:00:00Z',
        size: 100,
        stargazers_count: 0,
        watchers_count: 0,
        open_issues_count: 0,
        forks_count: 0,
        language: 'TypeScript',
        archived: false,
        disabled: false,
        default_branch: 'main',
      };
    };
    const mockOctokit = {
      rest: {
        users: { getAuthenticated: async () => ({ data: { login: 'synthetic-tester' } }) },
        repos: {
          listForAuthenticatedUser: async ({ affiliation }: any) => ({
            data:
              affiliation === 'owner'
                ? [raw(100, 'org-a/raiz', false), raw(200, 'org-b/fork', true)]
                : [],
          }),
          get: async () => {
            const err: any = new Error('Not Found');
            err.status = 404;
            throw err;
          },
        },
        git: {
          getTree: async () => ({
            data: { truncated: false, tree: [{ path: 'src/index.ts', type: 'blob' }] },
          }),
        },
      },
    } as any;
    const outPath = path.join(
      fs.mkdtempSync(path.join(os.tmpdir(), 'nexo-sync-404-')),
      'snapshot.json'
    );
    // Não lança: a falha é localizada no fork e o sync conclui.
    const snapshot = await runSync({ octokit: mockOctokit, outputPath: outPath });
    expect(snapshot.metadata.version).toBe('1.1');
    expect(snapshot.repositories).toHaveLength(2);
    const forkRepo = snapshot.repositories.find((r) => r.id === 200);
    expect(forkRepo?.parentId).toBeNull();
    expect(forkRepo?.sourceId).toBeNull();
    expect(snapshot.metadata.incompleteSync).toBe(true);
    expect(
      snapshot.metadata.syncWarnings.some(
        (w) => w.includes('org-b/fork') && w.includes('Not Found')
      )
    ).toBe(true);
    // Sem evidência de pai, nenhuma relação fork_of é inventada.
    expect(snapshot.relationships.filter((r) => r.type === 'fork_of')).toEqual([]);
    const written = JSON.parse(fs.readFileSync(outPath, 'utf-8'));
    expect(validateSnapshot(written).success).toBe(true);
  });
});
