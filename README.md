# موسوعة سيبويه للعربية الفصحى — The Sibawayh Encyclopedia of Classical Arabic

https://github.com/user-attachments/assets/e2896259-c04b-44d1-b723-d7e3253eb9dc

A desktop app for Windows, macOS and Linux that takes you straight to a word's meaning in the classical Arabic
lexicons, instead of learning each book's order and reading its pages whole.

Type a word, with or without harakat. The app gives:
- its root (or noun, or particle);
- the scholars' meanings, verbatim, each with its book, volume and page;
- that page of the book, one click away, with the quote highlighted.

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

## Contact

Bugs and ideas: open an issue on this repo, or write to iresearch@tutanota.com.

## Licence

GPL-3.0-or-later.
