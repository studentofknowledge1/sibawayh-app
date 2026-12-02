# موسوعة سيبويه للعربية الفصحى — The Sibawayh Encyclopedia of Classical Arabic

https://github.com/user-attachments/assets/e2896259-c04b-44d1-b723-d7e3253eb9dc

A desktop app for Windows, macOS and Linux that takes you straight to a word's meaning in the classical Arabic
lexicons, instead of learning each book's order and reading its pages whole.

Type a word, with or without harakat. The app gives:
- its root (or noun, or particle);
- the scholars' meanings, verbatim, each with its book, volume and page;
- that page of the book, one click away, with the quote highlighted.

It holds 38 books and 85,031 pages:
- 18 lexicons, from al-Khalil's *al-ʿAyn* (d. 170 AH) to al-Fayyūmī's *al-Miṣbāḥ al-Munīr* (d. 770 AH), with *Lisān
  al-ʿArab*, *Tahdhīb al-Lugha*, *al-Ṣiḥāḥ*, *al-Muḥkam* and *Maqāyīs al-Lugha*;
- 20 books on the rare words (gharīb) of the Quran and hadith, from Abū ʿUbayd (d. 224 AH) to *Majmaʿ Biḥār
  al-Anwār* (d. 986 AH).

Together they give nearly 500,000 meanings under 12,318 roots, nouns and particles. The full list is
[at the end](#the-books).

The books were read beforehand with AI, each meaning separated and placed under its word and root. The texts
themselves are not changed: each is as the printed copy gives it, its misprints too, marked with their correction.

The app works offline, sends nothing anywhere, and has no telemetry.

## Install

Download the package for your system from the
[Releases](https://github.com/studentofknowledge1/sibawayh-app/releases) page. `SHA256SUMS` there lets you check a
download.

| System | File | Install |
|---|---|---|
| Windows 10 and 11 | `Sibawayh_<version>_x64-setup.exe` | Run it. The installer isn't signed: on "Windows protected your PC", choose **More info**, then **Run anyway**. |
| macOS (Apple Silicon and Intel) | `Sibawayh_<version>_universal.dmg` | Open it and drag Sibawayh to Applications. The app isn't signed: the first time, right-click it and choose **Open**, then **Open** again. |
| Debian, Ubuntu | `Sibawayh_<version>_amd64.deb` | `sudo apt install ./Sibawayh_*_amd64.deb` |
| Fedora, openSUSE | `Sibawayh-<version>-1.x86_64.rpm` | `sudo dnf install ./Sibawayh-*.rpm` or `sudo zypper install ./Sibawayh-*.rpm` |
| Arch Linux | `sibawayh-bin-<version>-1-x86_64.pkg.tar.zst` | `sudo pacman -U sibawayh-bin-*.pkg.tar.zst` |
| Any Linux | `Sibawayh_<version>_amd64.AppImage` | `chmod +x Sibawayh_*.AppImage`, then run it. Where FUSE is missing, run it with `--appimage-extract-and-run`. |

The `.deb`, `.rpm` and Arch packages use the system's WebKitGTK 4.1 and GTK 3. The AppImage carries its own, so it is
bigger.

**The first start** builds the app's data folder from the packed lexicon and books, with a progress bar, in about a
minute. Later starts open at once. The folder also holds your translations, bookmarks and settings:
- Windows: `%APPDATA%\org.sibawayh.app`
- macOS: `~/Library/Application Support/org.sibawayh.app`
- Linux: `~/.local/share/org.sibawayh.app`

Export your data from the app before deleting it.

## 1.0.0

- The first release, for Windows, macOS and Linux.
- The search covers the words the books write. An analyzer that finds the root of other words comes later.
- The lexicon's first reading has gaps: some meanings are missed or not yet joined across spellings. A later reading
  will fill them.

## Developers

How to build, test and package the app, and how the code is laid out: [docs/DEVELOPING.md](docs/DEVELOPING.md).

## The books

By the author's year of death (AH).

**The lexicons**

| Book | Author | Died |
|---|---|---|
| العين | الخليل بن أحمد الفراهيدي | 170 |
| جمهرة اللغة | ابن دريد | 321 |
| البارع في اللغة | أبو علي القالي | 356 |
| تهذيب اللغة | الأزهري | 370 |
| الصحاح تاج اللغة وصحاح العربية | أبو نصر الجوهري | 393 |
| مجمل اللغة | ابن فارس | 395 |
| معجم مقاييس اللغة | ابن فارس | 395 |
| المحكم والمحيط الأعظم | ابن سيده | 458 |
| التكملة والذيل والصلة | الصغاني | 650 |
| العباب الزاخر | الصغاني | 650 |
| مختار الصحاح | زين الدين الرازي | 666 |
| لسان العرب | ابن منظور | 711 |
| المصباح المنير في غريب الشرح الكبير | الفيومي | 770 |
| تجديد الصحاح | نديم مرعشلي وأسامة مرعشلي | (modern) |

**Books of words and verbs**

| Book | Author | Died |
|---|---|---|
| التقفية في اللغة | البندنيجي | 284 |
| معجم ديوان الأدب | أبو إبراهيم الفارابي | 350 |
| الأفعال | ابن القوطية | 367 |
| الأفعال | ابن القطاع الصقلي | 515 |

**The rare words of the Quran and hadith**

| Book | Author | Died |
|---|---|---|
| غريب الحديث | أبو عبيد القاسم بن سلام | 224 |
| غريب الحديث | ابن قتيبة | 276 |
| غريب القرآن | ابن قتيبة | 276 |
| غريب الحديث | إبراهيم الحربي | 285 |
| الدلائل في غريب الحديث | قاسم السرقسطي | 302 |
| معاني القرآن وإعرابه | الزجاج | 311 |
| غريب القرآن | ابن عزير السجستاني | 330 |
| ياقوتة الصراط في تفسير غريب القرآن | أبو عمر الزاهد المطرز غلام ثعلب | 345 |
| غريب الحديث | الخطابي | 388 |
| الغريبين في القرآن والحديث | أبو عبيد الهروي | 401 |
| تفسير غريب ما في الصحيحين البخاري ومسلم | أبو عبد الله الحميدي | 488 |
| المفردات في غريب القرآن | الراغب الأصفهاني | 502 |
| مجمع الغرائب ومنبع الرغائب | عبد الغافر الفارسي | 529 |
| مشارق الأنوار على صحاح الآثار | القاضي عياض | 544 |
| المجموع المغيث في غريبي القرآن والحديث | أبو موسى المديني | 581 |
| تذكرة الأريب في تفسير الغريب | ابن الجوزي | 597 |
| النهاية في غريب الحديث والأثر | ابن الأثير | 606 |
| تحفة الأريب بما في القرآن من الغريب | أبو حيان الأندلسي | 745 |
| عمدة الحفاظ في تفسير أشرف الألفاظ | السمين الحلبي | 756 |
| مجمع بحار الأنوار | محمد طاهر الفتني الكجراتي | 986 |

## Contact

Bugs and ideas: open an issue on this repo, or write to iresearch@tutanota.com.

## Licence

GPL-3.0-or-later.
