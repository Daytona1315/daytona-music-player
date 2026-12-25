import { describe, expect, it } from 'vitest';
import { en } from './en';
import { ru } from './ru';
import { translate } from './index.svelte';

describe('i18n dictionaries', () => {
  it('keeps identical key sets across EN and RU', () => {
    const enKeys = Object.keys(en).sort();
    const ruKeys = Object.keys(ru).sort();
    expect(ruKeys).toEqual(enKeys);
  });

  it('has non-empty translations for every key', () => {
    for (const [key, value] of Object.entries(en)) {
      expect(value.trim().length, `en.${key} must not be empty`).toBeGreaterThan(0);
    }
    for (const [key, value] of Object.entries(ru)) {
      expect(value.trim().length, `ru.${key} must not be empty`).toBeGreaterThan(0);
    }
  });

  it('interpolates parameters cleanly in both languages', () => {
    expect(translate('en', 'tile.library.demoArtist', { index: 4 })).toBe('Demo Artist 4');
    expect(translate('ru', 'tile.library.demoArtist', { index: 4 })).toBe('Демо-исполнитель 4');
  });
});
