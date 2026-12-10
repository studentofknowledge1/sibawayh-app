// The Arabic interface; en.ts has the same keys (its type is this one's).
import { counted, digits, numeral } from "./count";

// The counted nouns by their number's plural category; `zero` left out takes `other`.
const count = {
  words: counted("ar", { one: "كلمة واحدة", two: "كلمتان", few: "# كلمات", many: "# كلمةً", other: "# كلمة" }),
  meanings: counted("ar", { one: "معنى واحد", two: "معنيان", few: "# معانٍ", many: "# معنًى", other: "# معنى" }),
  authors: counted("ar", { one: "مؤلف واحد", two: "مؤلفان", few: "# مؤلفين", many: "# مؤلفًا", other: "# مؤلف" }),
  books: counted("ar", { one: "كتاب واحد", two: "كتابان", few: "# كتب", many: "# كتابًا", other: "# كتاب" }),
  pages: counted("ar", { one: "صفحة واحدة", two: "صفحتان", few: "# صفحات", many: "# صفحةً", other: "# صفحة" }),
  /** the places where the db finds a word (its attestations): several can fall on one page */
  places: counted("ar", { one: "موضع واحد", two: "موضعان", few: "# مواضع", many: "# موضعًا", other: "# موضع" }),
};

// the numbers it writes, and the db's volumes and pages, in Arabic digits
const num = numeral("ar");
const arabic = digits("ar");

// what an import skipped, as already there: its pronoun agrees with the count
const present = counted("ar", { one: "لوجوده", two: "لوجودهما", other: "لوجودها" });

// the roots («مواد») a word is listed under, after «في»: genitive, as the count agrees
const roots = counted("ar", { one: "مادة واحدة", two: "مادتين", few: "# مواد", many: "# مادةً", other: "# مادة" });

/** the app's name, wherever it is shown */
const app = "موسوعة سيبويه للعربية الفصحى";

/** a welcome screen: its title, the line under it, and its points, a paragraph each */
export type Screen = { title: string; subtitle?: string; points: string[] };

const welcome: Screen[] = [
  {
    title: app,
    subtitle: "أمهات كتب اللغة بنصوص أصحابها، وكل معنى إلى صفحته",
    points: [
      "من الكلمة إلى معناها مباشرة: قُرئت الكتب كلها من قبل، وفُصل كل معنى ووُضع تحت كلمته ومادته؛ فلا حاجة إلى معرفة ترتيب كل كتاب، ولا إلى تقليب الصفحات وقراءتها كاملة بحثًا عن معنى قد لا يكون فيها.",
      "أمانة للنص: نُقل كل نص كما هو في النسخ المطبوعة، حتى ما فيه تصحيف أو خطأ طباعي، مُعلَّمًا مع صوابه؛ لا يُدمج شيء ولا يُخمَّن، فلا يُجمع معنيان إلا إذا تطابق نصّاهما، والكلمة المذكورة في مادتين تُعلَّم ومع كلٍّ دليله.",
    ],
  },
  {
    title: "من الكلمة إلى الصفحة",
    points: [
      "كلام العلماء بنصّه: كل معنى كما كتبه صاحبه، بكتابه وجزئه وصفحته، ونقرة تفتح الصفحة المطبوعة وموضعه بارز فيها.",
      "معجم من ٢٧ كتابًا (١٨ معجمًا و٩ من كتب الغريب والمعاني): ٨٬٢٢٥ مادةً و٧٤٨ ألف كلمة؛ ومكتبة من ٣٨ كتابًا في ٨٥ ألف صفحة تُقرأ كاملة.",
      "المادة مروحةً: تتفرّع إلى كلماتها، والكلمة إلى معانيها، والمعنى إلى الكتب التي ذكرته؛ وغِلَظ كل معنى بعدد المؤلفين الذين ذكروه.",
    ],
  },
  {
    title: "معجمك أنت",
    points: ["على جهازك وحده: يعمل بلا شبكة، بلا تتبّع ولا حساب؛ وترجماتك وعلاماتك في ملف تصدّره متى شئت."],
  },
];

export const ar = {
  app,
  search: "ابحث",
  searchLabel: "الكلمة",
  toWord: "إلى الكلمة",
  placeholder: "اكتب الكلمة كاملة ثم اضغط Enter",
  language: "English",
  languageLabel: "Switch the interface to English",
  font: "الخط",
  lexicon: "المعجم",
  close: "أغلق",
  preparing: "يجهّز التطبيق بياناته",
  failed: "تعذّر تجهيز البيانات",
  steps: {
    decompress: "فكّ الضغط",
    indexes: "بناء الفهارس",
    search: "بناء البحث",
    ids: "بناء فهرس المواد والكلمات",
  },
  kinds: {
    root: "مادة",
    noun: "اسم",
    particle: "حرف",
    unused: "مادة مهملة",
    held: "محجوز",
  },
  count,
  /** a number the interface writes, in its digits */
  number: num,
  /** an item's counts; with no words branch, no words count (a noun, a particle) */
  counts: (c: { words: number; meanings: number; books: number }, words: boolean) =>
    `${words ? `${count.words(c.words)} · ` : ""}${count.meanings(c.meanings)} · ${count.books(c.books)}`,
  rootMeaning: "معنى المادة",
  variants: "ويُكتب أيضًا",
  searched: "بحثك",
  ofSearched: "من كلمة بحثك",
  /** the flag of a written word the scholars list under `n` roots, after the word and before their names:
   * «راح في مادتين: روح وريح» */
  exception: (n: number) => `في ${roots(n)}`,
  /** what joins the `i`th of `n` names (i from 1) to the one before it: روح وريح، أبد وبدد وبدو */
  and: (_n: number, _i: number) => " و",
  unused: "مادة مهملة لم تستعملها العرب",
  notFound: (q: string) => `لا توجد «${q}» في المعجم ولا في الكتب.`,
  /** the word typed is not in the lexicon, the word without its attached particles is */
  foundAs: (q: string, found: string) => `لا توجد «${q}» في المعجم؛ هذه «${found}».`,
  tooShort: "الكلمة قصيرة جدًا للبحث في الكتب (ثلاثة أحرف على الأقل).",
  inBooks: (q: string) => `«${q}» غير مشروحة في المعجم؛ هذه مواضعها في الكتب.`,
  more: "المزيد",
  loading: "…",
  noMeaning: "لا معنى لها في المعجم",
  noMeaningItem: "لا معنى له في المعجم",
  found: "مواضعها في الكتب",
  misprint: "تصحيف",
  correction: "صوابه",
  open: "افتحها",
  wordsOf: (s: string) => `كلمات «${s}»`,
  cardsOf: (s: string) => `معاني «${s}» وما يتصل بها`,
  refsOf: (s: string) => `مراجع «${s}»`,
  closeCard: "أغلق البطاقة",
  openTab: "افتح الصفحة في تبويب",
  copyQuote: "انسخ النص مع مرجعه",
  cite: "نقلًا عن",
  links: {
    synonym: "مرادف",
    plural: "جمع",
    singular: "مفرد",
    masdar: "مصدر",
    feminine: "مؤنث",
    diminutive: "تصغير",
    other: "",
  },
  page: (volume: string | null | undefined, page: string | null | undefined) =>
    arabic(volume && page ? `${volume}/${page}` : page ? `ص ${page}` : volume ? `الجزء ${volume}` : ""),
  prev: "الصفحة السابقة",
  next: "الصفحة التالية",
  footnotes: "الحواشي",
  error: (m: string) => `خطأ: ${m}`,
  historyError: (m: string) => `لم يُحفظ البحث في السجل: ${m}`,
  settings: "الإعدادات",
  menu: "القائمة",
  library: "المكتبة",
  /** the library's two groups, by books.db's kind */
  dictionaries: "المعاجم",
  gharibBooks: "كتب الغريب والمعاني (القرآن والحديث)",
  /** after a book's author, the author's year of death as books.db holds it, Hijri, in the interface's digits;
   * nothing when it holds none */
  died: (year?: number | null) => (year == null ? "" : `(ت ${num(year)} هـ)`),
  languageSetting: "اللغة",
  languages: { ar: "العربية", en: "English" },
  fontSize: "حجم الخط",
  /** the top bar's theme button, named by the theme it switches to */
  theme: { light: "المظهر الفاتح", reading: "وضع القراءة", dark: "المظهر الداكن" },
  view: "العرض",
  views: { simple: "مبسّط", advanced: "متقدّم" },
  settingsError: (m: string) => `لم تُحفظ الإعدادات: ${m}`,
  settingsLoadError: (m: string) => `تعذّر تحميل الإعدادات: ${m}`,
  fontSizeRange: (min: number, max: number) => `حجم الخط عدد صحيح من ${num(min)} إلى ${num(max)}.`,
  /** the loopback API */
  loopback: "الواجهة البرمجية للبرامج الأخرى على 127.0.0.1",
  loopbackOn: "مشغّلة",
  loopbackPort: "المنفذ",
  loopbackAt: (port: number) => `تعمل على http://127.0.0.1:${port}/v1، ووثائقها على /docs`,
  portRange: "المنفذ عدد صحيح من ١ إلى ٦٥٥٣٥.",
  portInUse: (p: number) => `المنفذ ${num(p)} يستعمله برنامج آخر`,
  translations: "الترجمات",
  translationsOf: "ترجمات",
  translationLang: "رمز اللغة (en، fr، pt-br)",
  translationText: "الترجمة",
  add: "أضف",
  duplicate: "هذه الترجمة موجودة بهذه اللغة من قبل؛ لم تُضف.",
  noTranslations: "لا ترجمة بعد.",
  gone: "لم تعد في هذا المعجم",
  history: "السجل",
  clearHistory: "امسح السجل",
  noHistory: "السجل فارغ.",
  bookmarks: "العلامات",
  /** a node's "+" and "☆", the root's apart from its words' */
  translationsOfNode: (kind: "item" | "word", label: string) =>
    kind === "word" ? `ترجمات الكلمة «${label}»` : `ترجمات «${label}»`,
  bookmark: (kind: "item" | "word", label: string) =>
    kind === "word" ? `ضع علامة على الكلمة «${label}»` : `ضع علامة على «${label}»`,
  bookmarkPage: "ضع علامة على هذه الصفحة",
  bookmarked: "وُضعت العلامة.",
  alreadyBookmarked: "عليها علامة من قبل.",
  unbookmarked: "أُزيلت العلامة.",
  remove: (label: string) => `احذف علامة «${label}»`,
  noBookmarks: "لا علامات بعد.",
  pageMark: (book: string, page: number) => `${book}، الصفحة ${num(page)}`,
  data: "بياناتي",
  parts: { translations: "الترجمات", bookmarks: "العلامات", history: "السجل", settings: "الإعدادات" },
  partLangs: "لغات الترجمات (en,fr)، أو فارغ للكل",
  exportData: "صدّر",
  importData: "استورد",
  savedTo: "حُفظ في: ",
  importFile: "ملف بيانات",
  // what an import added, nothing said so, and what it skipped, left out when nothing was
  tally: (part: string, added: number, skipped: number) =>
    `${part}: ${added ? `أُضيف ${num(added)}` : "لم يُضف شيء"}${skipped ? `، وتُرك ${num(skipped)} ${present(skipped)}` : ""}`,
  nothingToImport: "لا يحمل الملف شيئًا يُستورد",
  notAnExport: "ليس الملف من تصدير هذا التطبيق",
  importRefused: "لم يقبل التطبيق الاستيراد",
  goneBook: "لم تعد في الكتب",
  errors: {
    bad_request: "لم يقبل التطبيق الطلب",
    not_found: "غير موجود",
    conflict: "موجود من قبل",
    starting: "التطبيق يبدأ",
    building: "البيانات قيد التجهيز",
    internal: "خطأ داخلي في التطبيق",
    not_saved: "لم يُحفظ الملف",
    http: "أجاب التطبيق بخطأ",
    unreachable: "لم يُجب التطبيق",
  } as Record<string, string>,
  notJson: "ليس الملف ملف بيانات (JSON)",
  copied: "نُسخ.",
  copyMeaning: (head: string) => `انسخ «${head}» مع مراجعه`,
  copySelection: "انسخ النص المحدّد مع مرجعه",
  selectionMenu: "النص المحدّد",
  copyPlain: "نسخ",
  copyCited: "نسخ مع المرجع",
  nothingSelected: "حدّد نصًا من الصفحة أولًا، ثم انسخه.",
  citation: (title: string, at: string) => (at ? `${title}، ${at}` : title),
  keyboard: "لوحة المفاتيح العربية",
  keyboardKeys: "مفاتيح الحروف العربية",
  keys: {
    space: "مسافة",
    backspace: "احذف ما قبل المؤشر",
    fatha: "فتحة",
    damma: "ضمة",
    kasra: "كسرة",
    sukun: "سكون",
    shadda: "شدة",
    fathatan: "تنوين الفتح",
    dammatan: "تنوين الضم",
    kasratan: "تنوين الكسر",
    daggerAlif: "ألف خنجرية",
    madda: "مدة",
    hamzaAbove: "همزة فوق الحرف",
    hamzaBelow: "همزة تحت الحرف",
  },
  report: "أبلغ عن مشكلة",
  reportHow:
    "هذا سجل آخر ما طلبته من المعجم والكتب، مع إصدار التطبيق وبصمتي قاعدتي البيانات؛ ليس فيه شيء من ترجماتك ولا علاماتك ولا سجل بحثك ولا إعداداتك. انسخه وألصقه في بلاغ جديد (issue) في صفحة المشروع على GitHub، واكتب فوقه ما فعلت وما كنت تنتظر وما ظهر لك.",
  trail: "السجل التقني",
  copyTrail: "انسخ السجل التقني",
  welcome,
  translatedIn: (lang: string) => `مترجمة إلى ${lang}`,
  translationLanguage: "لغة الترجمة المفضلة (تُعلَّم بها المواد والكلمات المترجمة)",
  noTranslationLanguage: "لا شيء",
  welcomeLabel: "الترحيب",
  welcomeStep: (i: number, n: number) => `${num(i)} من ${num(n)}`,
  welcomeNext: "التالي",
  welcomePrev: "السابق",
  welcomeDone: "ابدأ",
};
export type Strings = typeof ar;
