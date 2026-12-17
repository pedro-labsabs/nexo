import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { validateSnapshot } from '../src/shared/validation.js';
import { computeIndicators } from '../src/shared/indicators.js';
import { extractExplicitRelationships } from '../src/shared/relations.js';
import { mergeUserAnnotations } from '../src/shared/annotations.js';
import { UserAnnotations } from '../src/shared/types.js';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const projectRoot = path.resolve(__dirname, '..');
const defaultFixturesDir = path.join(projectRoot, 'fixtures', 'domain');
const defaultExpectedDir = path.join(defaultFixturesDir, 'expected');

/**
 * Cenários obrigatórios da matriz de paridade (27).
 *
 * FONTE ÚNICA: `fixtures/scenarios.json`, lida também pelo
 * `equivalence_runner.rs` — não existe lista espelhada para dessincronizar.
 * Ao adicionar/remover um cenário, atualize esse arquivo (e o ADR 0003, §9)
 * no mesmo commit. O harness FALHA se qualquer cenário obrigatório estiver
 * ausente (fixture ou golden): passar com menos cenários avaliados
 * mascararia uma regressão de cobertura.
 */
export const REQUIRED_SCENARIOS: readonly string[] = JSON.parse(
  fs.readFileSync(path.join(projectRoot, 'fixtures', 'scenarios.json'), 'utf-8')
) as string[];

export interface ParityScenarioResult {
  scenario: string;
  valid: boolean;
  validationErrors: string[];
  indicators: Array<{
    repositoryId: number;
    repositoryName: string;
    overallQualityScore: number;
    indicators: ReturnType<typeof computeIndicators>;
  }>;
  extractedRelationships: ReturnType<typeof extractExplicitRelationships>;
  mergedAnnotations: UserAnnotations | null;
}

export function runScenario(scenarioName: string, rawJson: any): ParityScenarioResult {
  const validation = validateSnapshot(rawJson);

  if (!validation.success) {
    return {
      scenario: scenarioName,
      valid: false,
      validationErrors: validation.errors,
      indicators: [],
      extractedRelationships: [],
      mergedAnnotations: null,
    };
  }

  const snapshot = validation.data;
  const refDate = snapshot.metadata.referenceDate;

  // 1. Indicators computation
  const indicators = snapshot.repositories.map((repo) => {
    const computed = computeIndicators(repo, refDate);
    return {
      repositoryId: repo.id,
      repositoryName: repo.name,
      overallQualityScore: computed.overallQualityScore,
      indicators: computed,
    };
  });

  // 2. Explicit relationships extraction
  const readmeMap = (rawJson.readmeContents as Record<number, string>) || {};
  const manifestMap = (rawJson.manifestContents as Record<number, string>) || {};
  const extractedRelationships = extractExplicitRelationships(
    snapshot.repositories,
    snapshot.organizations,
    readmeMap,
    manifestMap
  );

  // 3. Annotations merge if incoming annotations are provided
  let mergedAnnotations: UserAnnotations | null = null;
  if (rawJson.incomingAnnotations) {
    const defaultLocal: UserAnnotations = {
      schemaVersion: '1.0',
      exportedAt: refDate,
      authenticatedUser: snapshot.metadata.authenticatedUser,
      manualRelationships: [],
      deletedRelationships: [],
      potentialAssessments: {},
    };
    const local = snapshot.userAnnotations || defaultLocal;
    mergedAnnotations = mergeUserAnnotations(local, rawJson.incomingAnnotations, refDate);
  } else if (snapshot.userAnnotations) {
    mergedAnnotations = snapshot.userAnnotations;
  }

  return {
    scenario: scenarioName,
    valid: true,
    validationErrors: [],
    indicators,
    extractedRelationships,
    mergedAnnotations,
  };
}

export interface ParityCheckOptions {
  fixturesDir: string;
  expectedDir: string;
  /** true = regenera goldens (`--write`); false/ausente = verifica. */
  write?: boolean;
  /**
   * Cenários obrigatórios a exigir. Padrão: {@link REQUIRED_SCENARIOS} (27).
   * Sobrescritível apenas para testes unitários com diretórios temporários;
   * o CLI sempre usa a lista completa.
   */
  requiredScenarios?: readonly string[];
}

export interface ParityCheckSummaryEntry {
  scenario: string;
  valid: boolean;
  repos: number;
  extractedRels: number;
  hasAnnotations: boolean;
  status: string;
}

export interface ParityCheckResult {
  ok: boolean;
  failures: string[];
  summary: ParityCheckSummaryEntry[];
  /** Quantidade de fixtures `.json` encontradas em `fixturesDir`. */
  scenariosFound: number;
}

/**
 * Núcleo testável do harness de paridade.
 *
 * Por padrão VERIFICA: compara a saída TS de cada cenário com o golden em
 * `expectedDir` e falha (`ok: false`) em qualquer divergência. Com
 * `write: true`, regenera os goldens (uso explícito e revisado).
 *
 * Falha — nunca passa silenciosamente — quando:
 * - `fixturesDir` não existe ou não contém nenhum cenário;
 * - qualquer cenário obrigatório está ausente (fixture faltante);
 * - no modo verificação, qualquer golden está ausente;
 * - a saída diverge do golden, ou uma fixture é JSON inválido.
 *
 * No modo `write`, fixture obrigatória ausente também falha e NENHUM golden
 * é gerado (geração parcial mascararia a ausência).
 */
export function runParityCheck(options: ParityCheckOptions): ParityCheckResult {
  const { fixturesDir, expectedDir } = options;
  const write = options.write ?? false;
  const requiredScenarios = options.requiredScenarios ?? REQUIRED_SCENARIOS;
  const failures: string[] = [];
  const summary: ParityCheckSummaryEntry[] = [];

  if (!fs.existsSync(fixturesDir) || !fs.statSync(fixturesDir).isDirectory()) {
    failures.push(
      `pasta de fixtures inexistente ou inválida: ${fixturesDir} ` +
        `(esperados ${requiredScenarios.length} cenários obrigatórios)`
    );
    return { ok: false, failures, summary, scenariosFound: 0 };
  }

  const files = fs
    .readdirSync(fixturesDir)
    .filter((f) => f.endsWith('.json') && !f.endsWith('.expected.json'))
    .sort();
  const present = new Set(files.map((f) => path.basename(f, '.json')));

  if (files.length === 0) {
    failures.push(
      `nenhum cenário encontrado em ${fixturesDir} (pasta vazia ou sem fixtures .json); ` +
        `esperados ${requiredScenarios.length} cenários obrigatórios`
    );
  }

  // Golden órfão (sem fixture correspondente) na verificação: cenário
  // removido/renomeado não pode deixar resíduo silencioso em expected/.
  if (!write && fs.existsSync(expectedDir)) {
    for (const golden of fs.readdirSync(expectedDir).sort()) {
      if (!golden.endsWith('.expected.json')) continue;
      const scenario = golden.slice(0, -'.expected.json'.length);
      if (!present.has(scenario)) {
        failures.push(
          `${scenario}: golden órfão em ${path.join(expectedDir, golden)} (sem fixture correspondente)`
        );
      }
    }
  }

  const missingRequired = requiredScenarios.filter((s) => !present.has(s));
  for (const scenario of missingRequired) {
    failures.push(
      `${scenario}: fixture obrigatória ausente em ${path.join(fixturesDir, `${scenario}.json`)}`
    );
  }

  // Geração não pode mascarar ausência: sem todas as fixtures obrigatórias,
  // falha sem escrever golden algum.
  if (write && failures.length > 0) {
    return { ok: false, failures, summary, scenariosFound: files.length };
  }

  if (write && !fs.existsSync(expectedDir)) {
    fs.mkdirSync(expectedDir, { recursive: true });
  }

  for (const file of files) {
    const scenarioName = path.basename(file, '.json');
    const filePath = path.join(fixturesDir, file);
    const expectedPath = path.join(expectedDir, `${scenarioName}.expected.json`);

    let result: ParityScenarioResult;
    try {
      const rawJson = JSON.parse(fs.readFileSync(filePath, 'utf-8'));
      result = runScenario(scenarioName, rawJson);
    } catch (e) {
      const message = e instanceof Error ? e.message : String(e);
      failures.push(`${scenarioName}: fixture inválida ou erro ao avaliar (${message})`);
      summary.push({
        scenario: scenarioName,
        valid: false,
        repos: 0,
        extractedRels: 0,
        hasAnnotations: false,
        status: 'FAIL (fixture inválida)',
      });
      continue;
    }
    const formatted = JSON.stringify(result, null, 2) + '\n';

    let status = 'PASS';
    if (write) {
      fs.writeFileSync(expectedPath, formatted, 'utf-8');
      status = 'WRITTEN';
    } else if (!fs.existsSync(expectedPath)) {
      status = 'FAIL (golden ausente)';
      failures.push(`${scenarioName}: golden ausente em ${expectedPath}`);
    } else {
      const expected = fs.readFileSync(expectedPath, 'utf-8');
      if (expected !== formatted) {
        status = 'FAIL (divergência)';
        failures.push(
          `${scenarioName}: saída TS diverge do golden commitado. ` +
            `Se a mudança for intencional, regenere com "npm run test:parity:generate" e revise o diff.`
        );
      }
    }

    summary.push({
      scenario: scenarioName,
      valid: result.valid,
      repos: result.indicators.length,
      extractedRels: result.extractedRelationships.length,
      hasAnnotations: result.mergedAnnotations !== null,
      status,
    });
  }

  return { ok: failures.length === 0, failures, summary, scenariosFound: files.length };
}

/**
 * CLI: traduz o resultado de {@link runParityCheck} para exit code
 * (0 = ok, 1 = qualquer falha). `options` só é sobrescrito em testes.
 */
export function main(
  argv: string[] = process.argv.slice(2),
  options?: Partial<ParityCheckOptions>
): number {
  const write = argv.includes('--write');
  const fixturesDir = options?.fixturesDir ?? defaultFixturesDir;
  const expectedDir = options?.expectedDir ?? defaultExpectedDir;
  const requiredScenarios = options?.requiredScenarios ?? REQUIRED_SCENARIOS;

  console.log(`\n===============================================================`);
  console.log(
    ` NEXO Domain TS Reference Parity Harness (${write ? 'GENERATE' : 'VERIFY'})`
  );
  console.log(
    ` Cenários obrigatórios: ${requiredScenarios.length} (fixtures em ${fixturesDir})`
  );
  console.log(`===============================================================\n`);

  const result = runParityCheck({ fixturesDir, expectedDir, write, requiredScenarios });

  if (result.summary.length > 0) {
    console.table(result.summary);
  }

  if (!result.ok) {
    console.error(`\n✘ Parity check FAILED (${result.failures.length} falha(s)):`);
    for (const failure of result.failures) console.error(`  - ${failure}`);
    return 1;
  }

  console.log(
    write
      ? `\n✔ ${result.scenariosFound} golden outputs generated in ${expectedDir}`
      : `\n✔ All ${result.scenariosFound} scenarios match the committed golden outputs`
  );
  return 0;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  process.exit(main());
}
