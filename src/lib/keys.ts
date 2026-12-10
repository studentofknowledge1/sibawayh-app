// The virtual Arabic keyboard's keys: the letters in the rows of the usual Arabic layout, then the hamzas and alifs
// it has on its shifted keys with the alif wasla (ٱ) of vocalized texts; the harakat, then the rarer marks of
// vocalized texts. Each is in every bundled font (src/lib/fonts.test.ts); the search folds them (أ إ آ ٱ as ا, the
// marks off).
export const LETTERS = ["ضصثقفغعهخحجد", "شسيبلاتنمكط", "ئءؤرىةوزظذ", "أإآٱ"].map((r) => [...r]);

/** Each mark by its label's name in the interface's `keys`. */
export const MARKS = [
  ["fatha", "َ"],
  ["damma", "ُ"],
  ["kasra", "ِ"],
  ["sukun", "ْ"],
  ["shadda", "ّ"],
  ["fathatan", "ً"],
  ["dammatan", "ٌ"],
  ["kasratan", "ٍ"],
  ["daggerAlif", "ٰ"],
  ["madda", "ٓ"],
  ["hamzaAbove", "ٔ"],
  ["hamzaBelow", "ٕ"],
] as const;
