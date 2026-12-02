// The numbers the interface writes, in its language's digits, and a count that agrees with its number:
// its noun takes the form of the number's plural category, as the webview's Intl.PluralRules gives it.
import type { Language } from "../api";

/** Each interface's digits, named in its locale (`-u-nu-`) so that no engine's default for the language decides:
 * Arabic ٠١٢٣٤٥٦٧٨٩, English 0123456789. */
const DIGITS: Record<Language, string> = { ar: "ar-u-nu-arab", en: "en-u-nu-latn" };

/** A number in `lang`'s digits, whole: no grouping, as the db's numbers are written (674 → ٦٧٤, 1340 → ١٣٤٠). */
export function numeral(lang: Language): (n: number) => string {
  const format = new Intl.NumberFormat(DIGITS[lang], { useGrouping: false });
  return (n) => format.format(n);
}

/** A db string's digits 0-9 (a volume, a page: "5", "368") in `lang`'s, its other characters as they are. */
export function digits(lang: Language): (s: string) => string {
  const num = numeral(lang);
  const by = Array.from({ length: 10 }, (_, d) => num(d));
  return (s) => s.replace(/[0-9]/g, (d) => by[Number(d)]);
}

/** A counted noun's forms in one language by plural category, `#` standing for the number; a category left out takes
 * `other`'s form. */
export type Forms = Partial<Record<Intl.LDMLPluralRule, string>> & { other: string };

/** The noun counted: `n`, in `lang`'s digits, with the form its plural category takes in `lang`. */
export function counted(lang: Language, forms: Forms): (n: number) => string {
  const rules = new Intl.PluralRules(lang);
  const num = numeral(lang);
  return (n) => (forms[rules.select(n)] ?? forms.other).replace("#", num(n));
}
