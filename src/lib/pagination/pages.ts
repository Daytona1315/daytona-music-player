/**
 * Pure pagination token builder for Daytona Music Player's paginated library.
 * Uses 1-based page numbers for readability.
 */

export type PageToken =
  | { kind: 'page'; page: number }
  | { kind: 'ellipsis'; id: 'left' | 'right' };

/**
 * Generates compact page items matching the Daytona pagination specification:
 * - Always shows `1` and `totalPages`
 * - Page 1 (total=14):  [1, 2, '..', 14]
 * - Page 2 (total=14):  [1, 2, 3, '..', 14]  (no dots between 1 and 2, shows 3, then dots, then last)
 * - Page 3 (total=14):  [1, '..', 3, '..', 14]  (dots before current when not page 2)
 * - Page 13 (total=14): [1, '..', 12, 13, 14]
 * - Page 14 (total=14): [1, '..', 13, 14]
 * - Small totals (<= 5): shows all pages without ellipsis
 */
export function buildPaginationTokens(currentPage: number, totalPages: number): PageToken[] {
  const total = Math.max(1, Math.floor(totalPages));
  const current = Math.max(1, Math.min(total, Math.floor(currentPage)));

  if (total <= 5) {
    return Array.from({ length: total }, (_, idx) => ({
      kind: 'page' as const,
      page: idx + 1,
    }));
  }

  const tokens: PageToken[] = [{ kind: 'page', page: 1 }];

  if (current === 1) {
    tokens.push({ kind: 'page', page: 2 });
    tokens.push({ kind: 'ellipsis', id: 'right' });
    tokens.push({ kind: 'page', page: total });
    return tokens;
  }

  if (current === 2) {
    tokens.push({ kind: 'page', page: 2 });
    tokens.push({ kind: 'page', page: 3 });
    tokens.push({ kind: 'ellipsis', id: 'right' });
    tokens.push({ kind: 'page', page: total });
    return tokens;
  }

  if (current === total - 1) {
    tokens.push({ kind: 'ellipsis', id: 'left' });
    tokens.push({ kind: 'page', page: total - 2 });
    tokens.push({ kind: 'page', page: total - 1 });
    tokens.push({ kind: 'page', page: total });
    return tokens;
  }

  if (current === total) {
    tokens.push({ kind: 'ellipsis', id: 'left' });
    tokens.push({ kind: 'page', page: total - 1 });
    tokens.push({ kind: 'page', page: total });
    return tokens;
  }

  // Interior pages (3 .. total - 2): 1  ..  current  ..  total
  tokens.push({ kind: 'ellipsis', id: 'left' });
  tokens.push({ kind: 'page', page: current });
  tokens.push({ kind: 'ellipsis', id: 'right' });
  tokens.push({ kind: 'page', page: total });

  return tokens;
}

/**
 * Parses and clamps a user-entered 1-based page number. Returns null if invalid.
 */
export function parseJumpPage(rawInput: string, totalPages: number): number | null {
  const trimmed = rawInput.trim();
  if (!/^\d+$/.test(trimmed)) {
    return null;
  }
  const parsed = Number.parseInt(trimmed, 10);
  if (!Number.isFinite(parsed) || parsed < 1 || parsed > totalPages) {
    return null;
  }
  return parsed;
}
