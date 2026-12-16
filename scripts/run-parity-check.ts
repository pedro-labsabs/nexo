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
const fixturesDir = path.join(projectRoot, 'fixtures', 'domain');
const expectedDir = path.join(fixturesDir, 'expected');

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

/**
 * Por padrão VERIFICA: compara a saída TS de cada cenário com o golden
 * commitado em fixtures/domain/expected/ e sai com código != 0 em qualquer
 * divergência. Com `--write`, regenera os goldens (uso explícito e revisado).
 */
export function main(argv: string[] = process.argv.slice(2)) {
  const write = argv.includes('--write');
  if (write && !fs.existsSync(expectedDir)) {
    fs.mkdirSync(expectedDir, { recursive: true });
  }

  const files = fs
    .readdirSync(fixturesDir)
    .filter((f) => f.endsWith('.json') && !f.endsWith('.expected.json'))
    .sort();

  console.log(`\n===============================================================`);
  console.log(
    ` NEXO Domain TS Reference Parity Harness (${write ? 'GENERATE' : 'VERIFY'})`
  );
  console.log(` Evaluated Scenarios: ${files.length} fixtures in fixtures/domain/`);
  console.log(`===============================================================\n`);

  const summary: Array<{
    scenario: string;
    valid: boolean;
    repos: number;
    extractedRels: number;
    hasAnnotations: boolean;
    status: string;
  }> = [];
  const failures: string[] = [];

  for (const file of files) {
    const scenarioName = path.basename(file, '.json');
    const filePath = path.join(fixturesDir, file);
    const expectedPath = path.join(expectedDir, `${scenarioName}.expected.json`);

    const rawJson = JSON.parse(fs.readFileSync(filePath, 'utf-8'));
    const result = runScenario(scenarioName, rawJson);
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

  console.table(summary);

  if (failures.length > 0) {
    console.error(`\n✘ Parity check FAILED (${failures.length} cenário(s)):`);
    for (const failure of failures) console.error(`  - ${failure}`);
    process.exit(1);
  }

  console.log(
    write
      ? `\n✔ ${files.length} golden outputs generated in fixtures/domain/expected/`
      : `\n✔ All ${files.length} scenarios match the committed golden outputs`
  );
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  main();
}
