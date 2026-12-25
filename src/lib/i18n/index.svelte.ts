import { en, type TranslationKey } from './en';
import { ru } from './ru';

export type SupportedLocale = 'en' | 'ru';
export type TranslationParams = Record<string, string | number>;

const dictionaries: Record<SupportedLocale, Record<TranslationKey, string>> = {
  en,
  ru,
};

/**
 * Pure translation helper for tests and non-reactive contexts.
 */
export function translate(
  locale: SupportedLocale,
  key: TranslationKey,
  params?: TranslationParams,
): string {
  const template = dictionaries[locale][key];
  if (!params) {
    return template;
  }

  return template.replace(/\{(\w+)\}/g, (match, token: string) => {
    const replacement = params[token];
    return replacement !== undefined ? String(replacement) : match;
  });
}

let activeLocale = $state<SupportedLocale>('en');

export function setLocale(locale: SupportedLocale): void {
  activeLocale = locale;
}

export function getLocale(): SupportedLocale {
  return activeLocale;
}

/**
 * Reactive translation function driven by Svelte 5 Runes.
 */
export function t(key: TranslationKey, params?: TranslationParams): string {
  return translate(activeLocale, key, params);
}

export type { TranslationKey };
