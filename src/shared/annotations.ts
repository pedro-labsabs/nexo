import {
  UserAnnotations,
  PotentialAssessment,
  Relationship,
  RelationshipTombstone,
} from './types.js';

/**
 * Gramática de datas do contrato 1.0, idêntica nos dois lados (TS/Rust):
 * RFC 3339 com fuso (`Z` ou offset) ou somente data `YYYY-MM-DD` (UTC).
 * Datetimes ingênuos e formatos livres são rejeitados — `Date.parse` aceitaria
 * formatos dependentes de fuso local, quebrando o determinismo.
 */
const RFC3339_RE =
  /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(\.\d+)?(Z|[+-]\d{2}:\d{2})$/;
const DATE_ONLY_RE = /^(\d{4})-(\d{2})-(\d{2})$/;

export function parseStrictDateToMillis(dateStr?: string | null): number | null {
  if (!dateStr || typeof dateStr !== 'string') return null;
  let m = DATE_ONLY_RE.exec(dateStr);
  if (m) {
    const [, y, mo, d] = m;
    const dt = new Date(0);
    dt.setUTCFullYear(+y, +mo - 1, +d);
    dt.setUTCHours(0, 0, 0, 0);
    const t = dt.getTime();
    // Rejeita datas de calendário inexistentes (ex.: 2026-13-01, 2026-02-30).
    if (dt.getUTCFullYear() !== +y || dt.getUTCMonth() !== +mo - 1 || dt.getUTCDate() !== +d) {
      return null;
    }
    return t;
  }
  m = RFC3339_RE.exec(dateStr);
  if (!m) return null;
  const [, y, mo, d, h, mi, sec] = m;
  if (+h > 23 || +mi > 59 || +sec > 59) return null;
  const dayCheck = new Date(0);
  dayCheck.setUTCFullYear(+y, +mo - 1, +d);
  dayCheck.setUTCHours(0, 0, 0, 0);
  if (
    dayCheck.getUTCFullYear() !== +y ||
    dayCheck.getUTCMonth() !== +mo - 1 ||
    dayCheck.getUTCDate() !== +d
  ) {
    return null;
  }
  const t = Date.parse(dateStr);
  return isNaN(t) ? null : t;
}

export function isValidDate(dateStr?: string | null): boolean {
  return parseStrictDateToMillis(dateStr) !== null;
}

/**
 * Extracts a comparable timestamp from an ISO date string, falling back to 0 if invalid.
 */
export function getTimestamp(dateStr?: string | null): number {
  return parseStrictDateToMillis(dateStr) ?? 0;
}

/**
 * Generates the stable directed logical key for a manual relationship: (source, target, type)
 */
export function getRelationshipLogicalKey(rel: Pick<Relationship, 'source' | 'target' | 'type'>): string {
  return `${rel.source}::${rel.target}::${rel.type}`;
}

/**
 * Merges two PotentialAssessment records deterministically using Last-Write-Wins (LWW).
 * In case of timestamp tie or invalid timestamp, the local assessment takes precedence.
 */
export function mergePotentialAssessments(
  localAssessments: Record<string, PotentialAssessment> = {},
  incomingAssessments: Record<string, PotentialAssessment> = {}
): Record<string, PotentialAssessment> {
  const merged: Record<string, PotentialAssessment> = { ...localAssessments };

  for (const [key, incoming] of Object.entries(incomingAssessments)) {
    const local = localAssessments[key];
    if (!local) {
      merged[key] = incoming;
      continue;
    }

    const localTime = getTimestamp(local.updatedAt);
    const incomingTime = getTimestamp(incoming.updatedAt);

    // If incoming is strictly newer than local, incoming wins. Otherwise local wins (tie goes to local).
    if (incomingTime > localTime) {
      merged[key] = incoming;
    } else {
      merged[key] = local;
    }
  }

  // Ordem determinística de saída: chaves numéricas em ordem numérica,
  // demais em ordem lexicográfica depois — igual à serialização do Rust.
  const sorted: Record<string, PotentialAssessment> = {};
  for (const key of Object.keys(merged).sort(compareAssessmentKeys)) {
    sorted[key] = merged[key];
  }
  return sorted;
}

function compareAssessmentKeys(a: string, b: string): number {
  const na = /^\d+$/.test(a) ? Number(a) : null;
  const nb = /^\d+$/.test(b) ? Number(b) : null;
  if (na !== null && nb !== null) return na - nb || (a < b ? -1 : a > b ? 1 : 0);
  if (na !== null) return -1;
  if (nb !== null) return 1;
  return a < b ? -1 : a > b ? 1 : 0;
}

/**
 * Merges manual relationships deterministically using:
 * 1. Stable identifier `id` and logical directed tuple `(source, target, type)`
 * 2. Tombstones (`deletedRelationships`) to prevent resurrection of deleted relations
 * 3. `updatedAt` (or `createdAt` if updatedAt is missing) using Last-Write-Wins, with ties favoring local
 */
export function mergeManualRelationships(
  localRelationships: Relationship[] = [],
  incomingRelationships: Relationship[] = [],
  localTombstones: RelationshipTombstone[] = [],
  incomingTombstones: RelationshipTombstone[] = []
): {
  mergedRelationships: Relationship[];
  mergedTombstones: RelationshipTombstone[];
} {
  // 1. Merge tombstones deterministically by logical key and id (LWW)
  const tombstoneMap = new Map<string, RelationshipTombstone>();

  const processTombstone = (t: RelationshipTombstone) => {
    const key = getRelationshipLogicalKey(t);
    const existing = tombstoneMap.get(key);
    if (!existing) {
      tombstoneMap.set(key, t);
      return;
    }
    const existingTime = getTimestamp(existing.deletedAt);
    const incomingTime = getTimestamp(t.deletedAt);
    if (incomingTime > existingTime) {
      tombstoneMap.set(key, t);
    }
  };

  for (const t of localTombstones) processTombstone(t);
  for (const t of incomingTombstones) processTombstone(t);

  // 2. Index active relationships by logical key (and stable id)
  const relationMap = new Map<string, Relationship>();

  // Helper to determine last modified time
  const getModTime = (r: Relationship): number => {
    return getTimestamp(r.updatedAt || r.createdAt);
  };

  // Add local relations first
  for (const r of localRelationships) {
    const key = getRelationshipLogicalKey(r);
    const tombstone = tombstoneMap.get(key);
    if (tombstone) {
      const deletedTime = getTimestamp(tombstone.deletedAt);
      const modTime = getModTime(r);
      if (deletedTime >= modTime) {
        // Relation was deleted
        continue;
      }
    }
    relationMap.set(key, r);
  }

  // Merge incoming relations
  for (const r of incomingRelationships) {
    const key = getRelationshipLogicalKey(r);
    const tombstone = tombstoneMap.get(key);
    const incomingModTime = getModTime(r);

    if (tombstone) {
      const deletedTime = getTimestamp(tombstone.deletedAt);
      if (deletedTime >= incomingModTime) {
        // Relation was deleted by tombstone
        continue;
      }
    }

    const localRel = relationMap.get(key);
    if (!localRel) {
      relationMap.set(key, r);
    } else {
      const localModTime = getModTime(localRel);
      // Strictly newer incoming wins; tie or older keeps local
      if (incomingModTime > localModTime) {
        relationMap.set(key, r);
      }
    }
  }

  // Deduplicate by ID as well (if an ID was used across different tuples, preserve latest),
  // preservando a ordem determinística por chave lógica — igual ao Rust.
  const byLogicalKey = (a: Relationship, b: Relationship) => {
    const ka = getRelationshipLogicalKey(a);
    const kb = getRelationshipLogicalKey(b);
    return ka < kb ? -1 : ka > kb ? 1 : 0;
  };
  const mergedRelationships: Relationship[] = [];
  for (const rel of Array.from(relationMap.values()).sort(byLogicalKey)) {
    const idx = mergedRelationships.findIndex((r) => r.id === rel.id);
    if (idx === -1) {
      mergedRelationships.push(rel);
    } else if (getModTime(rel) > getModTime(mergedRelationships[idx])) {
      mergedRelationships[idx] = rel;
    }
  }

  return {
    mergedRelationships,
    mergedTombstones: Array.from(tombstoneMap.values()).sort((a, b) => {
      const ka = getRelationshipLogicalKey(a);
      const kb = getRelationshipLogicalKey(b);
      return ka < kb ? -1 : ka > kb ? 1 : 0;
    }),
  };
}

/**
 * Deterministically merges two UserAnnotations objects.
 */
export function mergeUserAnnotations(
  local: UserAnnotations,
  incoming: UserAnnotations,
  exportedAtOverride?: string
): UserAnnotations {
  const mergedAssessments = mergePotentialAssessments(
    local.potentialAssessments,
    incoming.potentialAssessments
  );

  const { mergedRelationships, mergedTombstones } = mergeManualRelationships(
    local.manualRelationships || [],
    incoming.manualRelationships || [],
    local.deletedRelationships || [],
    incoming.deletedRelationships || []
  );

  return {
    schemaVersion: '1.0',
    exportedAt: exportedAtOverride || new Date().toISOString(),
    authenticatedUser: local.authenticatedUser || incoming.authenticatedUser || undefined,
    manualRelationships: mergedRelationships,
    deletedRelationships: mergedTombstones,
    potentialAssessments: mergedAssessments,
  };
}
