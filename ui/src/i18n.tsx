import { language, translate, type MessageKey } from './lang';

/** A translate function: a key and its placeholders in, the English text out. */
export type Translate = (key: MessageKey, vars?: Record<string, string | number>) => string;

/** useT returns the translate function. Fall is English only, so it needs no
 *  provider; the hook stays so every call site reads the same. */
export function useT(): Translate {
    return translate;
}

/** useLanguage returns the interface language and its translator, for the
 *  number and date formatters that take a language. */
export function useLanguage(): { language: string; t: Translate } {
    return { language, t: translate };
}
