# Developing Sibawayh

Sibawayh is a [Tauri 2](https://tauri.app) app. A Rust core reads the lexicon and books from SQLite and answers an
HTTP API. A Svelte 5 frontend draws the window from that API.

## The stack

**The core, in Rust** (edition 2021):
- [rusqlite](https://github.com/rusqlite/rusqlite) 0.43, with SQLite bundled: the dbs, opened read-only; FTS5 with
  the trigram tokenizer for the full-text search; the user's data in its own user.db.
- [axum](https://github.com/tokio-rs/axum) 0.8 on [tokio](https://tokio.rs): the `/v1` HTTP API.
- [utoipa](https://github.com/juhaku/utoipa) 6 and utoipa-swagger-ui 10: the OpenAPI spec and its Swagger page, served
  from the app itself, with no network.
- [zstd](https://github.com/gyscos/zstd-rs): the packed dbs. sha2 and uuid (v5): the checksums and the stable ids.

**The shell:** [Tauri 2](https://tauri.app), with tauri-plugin-dialog for the save dialogs. The window is the
system's web view (WebView2 on Windows, WKWebView on macOS, WebKitGTK 4.1 on Linux), and it reaches the API through
the `sibawayh://` scheme, not the network.

**The frontend:** [Svelte 5](https://svelte.dev) (runes) and TypeScript, built with [Vite](https://vite.dev) 6. The
Arabic fonts are Amiri, Scheherazade New, Lateef and Harmattan, bundled through Fontsource, so nothing loads from the
web.

**The checks:**
- Rust: rustfmt, clippy, the tests with cargo-llvm-cov for coverage, cargo-audit, cargo-deny and cargo-machete.
- Frontend: svelte-check, [Vitest](https://vitest.dev) 4, and [Playwright](https://playwright.dev) for the end-to-end
  tests.
- Scripts: shellcheck.

**The packages:** Tauri's bundler (NSIS, dmg, deb, rpm, AppImage), makepkg for Arch, and GitHub Actions.

## The code

```
crates/sibawayh-db/   the dbs: lookup, pages, the user's data (user.db), the first-run build (firstrun.rs),
                      the stable ids (keys.rs), and sibawayh-pack, which packs the dbs for the installers
crates/sibawayh-api/  the /v1 API (axum): routes, the OpenAPI spec and its Swagger page at /docs, the loopback server
src-tauri/            the Tauri shell: serves the API on the sibawayh:// scheme, runs the first-run build
src/, index.html      the frontend (Svelte 5, TypeScript)
e2e/                  Playwright tests against the API on the test db (tests/), and the app window's own test (window/)
testdata/             a small test db, cut from the real ones by tools/cut-test-db.sh
data/                 lexicon.db and books.db (not in git); SOURCE.md gives their sha256
tools/                ci.sh (every check), pack.sh, package.sh, window-test.sh; data/ holds the fixes applied to the dbs
packaging/aur/        the Arch package, the .deb repacked
.github/workflows/    packages.yml: every package, built on GitHub
```

## The data

`lexicon.db` and `books.db` are built by a separate project and copied into `data/`, read-only: the app never writes
them. `data/SOURCE.md` gives their sha256. The packages carry them packed: zstd, without the indexes, the full-text
search and the derived columns. The app rebuilds those at its first start.

The packed dbs are published as the release named `data`. To run the app without the source dbs, download them:

```sh
gh release download data --repo studentofknowledge1/sibawayh-app --dir target/packed
```

## Build and run

You need Rust, Node with npm, and on Linux webkit2gtk-4.1 and gtk3. From the repo's root:

```sh
npm install                                                                   # once
cargo run --release -p sibawayh-db --bin sibawayh-pack -- data target/packed  # only with data/, after it changes (~2 min)
npx tauri build --no-bundle                                                   # the release app
SIBAWAYH_PACKED=$PWD/target/packed target/release/sibawayh-app                # run it
SIBAWAYH_PACKED=$PWD/target/packed npx tauri dev                              # or the dev app, which reloads on changes
```

## Test

```sh
tools/ci.sh                                          # every check, in order; logs in target/ci/
cargo test --release -- --ignored --test-threads=2   # the full-data tests, which need data/
tools/window-test.sh [deb|rpm|appimage|arch]         # a Linux package's own window, with the network blocked
```

`tools/ci.sh` runs the formatters, the linters, the Rust tests with their coverage, svelte-check, Vitest and the
Playwright tests. Read it for the tools it needs.

The window test unpacks a package and drives its window through `tauri-driver`: the first start, a lookup, a page of
a book, a copy with its citation, the export. Any packet other than loopback fails it. It needs `tauri-driver`,
WebKitWebDriver, `tcpdump`, `xdotool`, `unshare` and an X11 display.

## Packages

**On GitHub,** `.github/workflows/packages.yml` builds every package: Windows (NSIS), macOS (a universal dmg), Linux
(.deb, .rpm, AppImage) and Arch.
- Run it by hand (Actions → packages → Run workflow): the packages are the run's artifacts.
- Push a version tag (`git tag v1.0.1 && git push origin v1.0.1`): they are published as that tag's release, a
  pre-release when the version has a suffix (`v1.1.0-rc.1`), its notes the version's section of `CHANGELOG.md`.

The workflow takes the packed dbs from the `data` release and checks them against `data/SOURCE.md`. When `data/`
changes, update both:

```sh
tools/pack.sh
gh release upload data target/packed/{lexicon.db.zst,books.db.zst,manifest.json} --clobber
```

**Locally,** `tools/package.sh` builds the four Linux packages and prints their sizes. The Arch package needs
`makepkg`.

**On the AUR,** `sibawayh-bin` is `packaging/aur/PKGBUILD` with the release .deb's sha256. `tools/aur.sh` copies it
into a clone of the AUR repo, writes `.SRCINFO` and commits; you push. It is not automatic: pushing from GitHub
would mean keeping the AUR's SSH key in the repo's secrets.

Once, with your SSH key added to your AUR account:

```sh
git clone ssh://aur@aur.archlinux.org/sibawayh-bin.git ../sibawayh-bin
```

Every release:

1. Bump the version (`Cargo.toml`, `package.json`, `src-tauri/tauri.conf.json`, `_ver` in the PKGBUILD; then
   `cargo update --workspace` and `npm install` refresh the lockfiles) and write its section in `CHANGELOG.md`
   (`## 1.0.2 — date`, what changed since the last version: the release's notes; without it the workflow stops),
   commit, and push a tag (`git tag v1.0.2 && git push origin main v1.0.2`).
2. Wait for the packages workflow to publish the release (about 30 minutes): the script reads its `SHA256SUMS`.
3. From the repo's root:
   ```sh
   tools/aur.sh ../sibawayh-bin && git -C ../sibawayh-bin push
   ```
4. Update the version in the README's download links.

AUR users get it with their next update (`yay -Syu`). To fix only the package for the same version, raise `pkgrel`
in the PKGBUILD and run step 3 again.

## The API

The window reaches the API through the `sibawayh://` scheme. `GET /v1/status` reports the first-run build's progress.
The Swagger page is at `/docs`.

Other programs can reach the same API on 127.0.0.1 once the user turns it on in the settings, or with
`POST /v1/settings` `{"loopback": {"enabled": true}}`. The port is 28461 by default.

`GET /v1/trail` gives what a bug report needs: the last 100 calls, the version and the dbs' sha256. Replaying those
calls on the same release returns the same bytes.
