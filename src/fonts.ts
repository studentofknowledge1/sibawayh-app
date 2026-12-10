// The bundled naskh fonts: their files are in the build, none is fetched from a network. Amiri,
// Scheherazade New, Lateef and Harmattan (SIL) under the OFL 1.1, their licences in their @fontsource packages;
// KacstNaskh (KACST, from Arabeyes' collection) under the GPL, as its own name table says; changed here: an empty,
// zero-width glyph added for U+200C, the joiner of src/lib/text.ts, which the others have.
import "@fontsource/amiri/400.css";
import "@fontsource/amiri/700.css";
import "@fontsource/scheherazade-new/400.css";
import "@fontsource/scheherazade-new/700.css";
import "@fontsource/lateef/400.css";
import "@fontsource/lateef/700.css";
import "@fontsource/harmattan/400.css";
import "@fontsource/harmattan/700.css";
import kacst from "./fonts/KacstNaskh.ttf?url";

// KacstNaskh has one weight: the bold is synthesized.
document.fonts.add(new FontFace("KacstNaskh", `url(${kacst}) format("truetype")`, { display: "swap" }));
