import { describe, expect, it } from 'vitest';
import { buildPaginationTokens, parseJumpPage } from './pages';

function formatTokens(current: number, total: number): string[] {
  return buildPaginationTokens(current, total).map((token) =>
    token.kind === 'page' ? String(token.page) : '..',
  );
}

describe('pagination token builder', () => {
  it('lists all pages when total <= 5', () => {
    expect(formatTokens(1, 1)).toEqual(['1']);
    expect(formatTokens(2, 4)).toEqual(['1', '2', '3', '4']);
    expect(formatTokens(3, 5)).toEqual(['1', '2', '3', '4', '5']);
  });

  it('matches exact specification for first, second, middle, and last pages', () => {
    expect(formatTokens(1, 14)).toEqual(['1', '2', '..', '14']);
    expect(formatTokens(2, 14)).toEqual(['1', '2', '3', '..', '14']);
    expect(formatTokens(3, 14)).toEqual(['1', '..', '3', '..', '14']);
    expect(formatTokens(7, 14)).toEqual(['1', '..', '7', '..', '14']);
    expect(formatTokens(13, 14)).toEqual(['1', '..', '12', '13', '14']);
    expect(formatTokens(14, 14)).toEqual(['1', '..', '13', '14']);
  });

  it('validates jump-to-page input strictly within bounds', () => {
    expect(parseJumpPage('5', 14)).toBe(5);
    expect(parseJumpPage(' 14 ', 14)).toBe(14);
    expect(parseJumpPage('0', 14)).toBeNull();
    expect(parseJumpPage('15', 14)).toBeNull();
    expect(parseJumpPage('abc', 14)).toBeNull();
  });
});
