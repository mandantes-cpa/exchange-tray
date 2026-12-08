# Exchange Tray

One exchange rate, docked in the Windows 11 taskbar next to the clock.

A single portable `.exe` (about 650 KB, ~3 MB resident) that puts e.g. `PHP 64.09 ↗` beside the
notification area, with the source, quote time and staleness details in its tooltip. A small MSI
installs it like any other program, or run the exe on its own: no runtime, no telemetry, no
background services beyond its own tiny thread.

- **Source:** Wise's mid-market rate (no account needed) or the ECB's daily reference rates.
- **Optional token:** a free Wise personal token switches to the official `api.wise.com` endpoint.
  It is stored in Windows Credential Manager, never in a config file.
- **Small:** single window docked to the taskbar, one worker thread, one WinHTTP request per
  refresh, no GUI framework, no async runtime, no C dependencies.
- **Set like the clock:** Segoe UI Variable Text at the taskbar's own size and regular weight,
  smoothed in grayscale so it sits in the notification area like the date and time.

```
PHP 64.09 ↗          ← the whole UI, in the notification area
```

## Requirements

- Windows 11 (x64). Built and tested on Windows 11; Windows 10 is untested.
- Nothing else at runtime: no .NET, no VC++ redistributable, no services.
- Only to *build* it: Rust and a mingw-w64 toolchain (see [Build from source](#build-from-source)).

## Install

### With the installer

1. Take `ExchangeTray-<version>-x64.msi` from a release. `<version>` is the release tag's number,
   which is also the `version` in `Cargo.toml`.
2. Double-click it. It installs for your account only: no administrator prompt, no UAC.
3. You get a Start menu shortcut, an entry in Settings → Apps, and **Start with Windows** switched
   on, so the widget is back after a reboot. Turn that off from the widget's menu if you would
   rather start it yourself.
4. Remove it the way any other program is removed: see [Uninstall](#uninstall).

Scripted install: `msiexec /i ExchangeTray-<version>-x64.msi /qn`.

### Portable

1. Build the executable (see [Build from source](#build-from-source)) or take
   `exchange-tray.exe` from a release.
2. Put it somewhere permanent, e.g. `%LOCALAPPDATA%\Programs\Exchange Tray\exchange-tray.exe`.
   The app reads its settings from `%APPDATA%`, so the folder does not matter — but if you enable
   autostart, the registry entry points at this exact path, so move the file *before* enabling it.
3. Run it. The widget appears next to the clock, left of the notification area.
4. Optional: right-click the tray icon → **Start with Windows**.

The release binaries are not code-signed yet, so Windows calls the publisher unknown: SmartScreen may
show "Windows protected your PC" on first run (**More info → Run anyway**), and the install prompt
names no publisher. Signing is what puts a name there, and it is set up but needs a certificate —
see [Signing](#signing). Until then [Verifying a download](#verifying-a-download) is the check that
does not depend on the publisher's reputation.

## First run

On first start the app writes `%APPDATA%\ExchangeTray\config.toml` and picks the pair from your
Windows locale — the locale's currency as the quote side, against USD (or against EUR if your locale
*is* USD). So `en-PH` gives `USD → PHP`, `en-US` gives `EUR → USD`, `de-DE` gives `USD → EUR`.
Change it any time from the menu.

## Using it

Click the readout in the taskbar, or click the tray icon (either button) — same menu:

| Menu item | What it does |
| --- | --- |
| **Refresh now** | Fetch immediately instead of waiting for the interval. |
| **Swap to PHP/USD** | Flip base and quote. |
| **From: USD** / **To: PHP** | Currency pickers. Each opens with the current pair and the majors at the top, a separator, then every currency the source knows. ECB offers what the ECB publishes; Wise offers Wise's own list. |
| **Source: Wise / ECB** | Switch data source. Wise is the default; the submenu names the two feeds in full. |
| **Show currency signs** | `$/₱ 64.09` instead of `USD/PHP 64.09` (the `symbols` setting). |
| **Wise token… (set / not set / rejected)** | Paste or clear a Wise personal token. `rejected` means Wise refused the stored token on the last fetch. |
| **How to get a Wise token…** | Opens Wise's API token page in your browser. |
| **Copy USD/PHP** | Copies the full tooltip line (rate, source, date, quote time) to the clipboard. |
| **Open config.toml** | Opens the settings file in your editor. |
| **Start with Windows** | Toggles an `HKCU\...\CurrentVersion\Run` entry for this executable. |
| **About** | Version, sources, file locations. |
| **Exit** | Quit. |

Hovering the readout shows the detail: pair, rate, what the number is ("Wise mid-market rate",
"ECB rate", either of those inverted, or a cross via EUR), the quote date and time, when it was
fetched, whether it is stale, and any error or refused-token note. A trailing `·` on the taskbar
line means stale.

The arrow compares against the previous *reference day*, so it changes once a day, not hourly.

With taskbars on more than one display, the widget docks to the taskbar of the display you launched
it from — the display the pointer is on at startup, or the primary one if the pointer is not over a
taskbar. It stays on that taskbar while running; a display change makes it pick again.

## Wise token (optional)

Wise's documented rate API needs a free personal token; without one the app reads Wise's public rate
feed, which needs no account. The token only decides which of the two is used.

1. Open `https://wise.com/settings/api-tokens` (you must be signed in, with 2-step verification on).
2. Create a token, copy it — it is a long string starting `eyJ…`.
3. Menu → **Wise token…**, paste, **Save**.

The token is written to **Windows Credential Manager** as the generic credential
`ExchangeTray/WiseToken` (local-machine persistence, encrypted for your account by DPAPI). It is
never written to `config.toml`, a cache file or a log. Remove it by saving an empty box, or:
Control Panel → Credential Manager → Windows Credentials → `ExchangeTray/WiseToken`, or
`cmdkey /delete:ExchangeTray/WiseToken`.

For a one-off run without storing anything, set `WISE_TOKEN` in the environment; it wins over the
credential store.

If Wise refuses the token (expired, revoked, wrong account), the widget keeps working from Wise's
public feed, the menu says `Wise token… (rejected)` and the tooltip says why.

## Settings

`%APPDATA%\ExchangeTray\config.toml` — created on first run, rewritten whenever you change something
from the menu (which drops its comments; make a copy if you like them).

| Key | Default | Meaning |
| --- | --- | --- |
| `from` | `"USD"` | Base currency, an ISO 4217 code. |
| `to` | `"PHP"` | Quote currency: how many units of `to` one `from` is worth. |
| `decimals` | `2` | Decimal places in the taskbar (0–8). |
| `show_pair` | `false` | `USD/PHP 64.09` instead of `PHP 64.09`. |
| `symbols` | `false` | `$/₱ 64.09` instead of `USD/PHP 64.09`. Signs come from CLDR for all 69 currencies that have one of their own (`PLN` → zł, `THB` → ฿, `CHF` → Fr.); a sign CLDR shares between currencies (`kr`, `Rs`, `$`) is not used, and a pair gets signs only when both sides have one. Menu: **Show currency signs**. |
| `show_delta` | `true` | Show ↗/↘ against the previous reference day. |
| `refresh_minutes` | `60` | Refresh interval, clamped to 5–1440. Failed fetches back off 5 → 30 minutes. |
| `source` | `"wise"` | `"wise"` (live mid-market) or `"ecb"` (daily reference rates). |

If the file cannot be read, the app says so in the tooltip, runs on defaults, and logs the reason —
it never silently shows a different pair than the file asks for.

## Files it touches

| Path | Contents |
| --- | --- |
| `%APPDATA%\ExchangeTray\config.toml` | Settings, in clear text. No secrets. |
| `%LOCALAPPDATA%\ExchangeTray\cache.json` | Last rate and the previous day's, so a restart shows a number before the first fetch. |
| `%LOCALAPPDATA%\ExchangeTray\currencies.json` | Wise's currency list, refreshed weekly. |
| `%LOCALAPPDATA%\ExchangeTray\exchange-tray.log` | Timestamped lines for failed fetches, refused tokens, unreadable config and panics. Capped at 128 KB. |
| `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\ExchangeTray` | Autostart entry: written by the MSI, or by the widget's **Start with Windows** toggle. |
| Windows Credential Manager, `ExchangeTray/WiseToken` | Only if you save a token. |
| `%LOCALAPPDATA%\Programs\Exchange Tray\` | The installed program, if you used the MSI. |
| `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Exchange Tray\` | Start menu shortcut, if you used the MSI. |
| Windows Installer's own records (`HKLM\...\Uninstall\{...}`, `HKCU\Software\Microsoft\Installer`) | Written by Windows Installer on install; this is what Settings → Apps lists. |

## Uninstall

### Installed with the MSI

1. Settings → Apps → **Exchange Tray** → **Uninstall**. A running widget is closed for you, and its
   files, Start menu shortcut and autostart entry go with it. From a script:
   `msiexec /x ExchangeTray-<version>-x64.msi`.
2. Your settings and cache are deliberately left alone, so a reinstall keeps your pair. Delete
   `%APPDATA%\ExchangeTray` and `%LOCALAPPDATA%\ExchangeTray` to be rid of them.
3. Delete the Wise token if you saved one: Control Panel → Credential Manager → Windows
   Credentials → `ExchangeTray/WiseToken`, or `cmdkey /delete:ExchangeTray/WiseToken`.
4. If you created a token on Wise's site, revoke it there.

### Portable

1. Menu → **Exit**.
2. Turn off **Start with Windows** first (or delete the `ExchangeTray` value under
   `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
3. Delete `exchange-tray.exe`.
4. Delete `%APPDATA%\ExchangeTray` and `%LOCALAPPDATA%\ExchangeTray`.
5. Delete the credential as above.
6. If you created a token on Wise's site, revoke it there.

Nothing else is installed either way — no services, no drivers, no scheduled tasks.

## Build from source

The project targets **`x86_64-pc-windows-gnu`**, pinned in `rust-toolchain.toml`, and links with
mingw-w64's `gcc`. That is why the Win32 layer is hand-declared in `src/win32.rs` instead of pulling
in a crate that needs MSVC tooling.

Prerequisites:

- [Rust](https://rustup.rs) (rustup installs the pinned toolchain automatically on first build).
- A mingw-w64 toolchain on `PATH` — MSYS2's `mingw-w64-x86_64-gcc`, or `scoop install gcc`, or the
  compiler that ships with Git for Windows' MSYS2. Without it the build stops at the linker.

```bash
cargo build --release          # → target/release/exchange-tray.exe
cargo test                     # 48 unit tests: parsers, date maths, config, credential store, taskbar geometry, currency signs
cargo clippy --all-targets -- -D warnings
```

The release profile uses `opt-level = "s"`, fat LTO, `panic = "abort"` and `strip`:

| | |
| --- | --- |
| Executable | ~650 KB |
| Private memory | ~3 MB |
| Threads | two of its own (UI and worker); the rest belong to the network stack, so Task Manager reads 5–11, and the count settles without growing |
| Idle CPU | below 0.05 % — the 2 s tick reads no registry and builds no strings unless the worker's state or the stale mark changed, and repaints only when the pixels would differ |

CI starts the portable exe on a runner, requires it to keep its host window, stay under 15 MB
private and not grow its threads over 30 s, then closes it through its own window and fails if
it does not exit cleanly.

### Building the installer

`installer/build.ps1` builds the MSI with [WiX](https://wixtoolset.org) 5, which it installs into
`.tools/` on first run so your global .NET tools are left alone:

```powershell
./installer/build.ps1              # exe + msi + SHA256SUMS.txt in target/dist
./installer/build.ps1 -SkipBuild   # reuse the exe already in target/release
./installer/build.ps1 -Thumbprint <cert>   # build, sign before packaging, then checksum
```

The build runs `wix msi validate`, so the Windows Installer ICE checks have to pass; the two
remaining warnings (ICE61, ICE91) are inherent to a per-user package that replaces itself at the
same version. `installer/exchange-tray.ico` and `installer/license.rtf` are checked in rather than
generated: the icon is the Start menu and Add/Remove mark, and the licence page is the MIT text from
`LICENSE` — update that copy by hand if `LICENSE` ever changes.

`./installer/verify.ps1` is the acceptance test, one phase at a time, in the order
`install`, `repair`, `upgrade`, `uninstall`; CI runs all four against the MSI the build job just
made. `-Phase install` and `-Phase uninstall` install the package, assert the files, shortcut,
uninstall entry and autostart value that Windows records, then remove it and assert every trace is
gone (including that a running widget is closed). `-Phase repair` and `-Phase upgrade` hold the
repair and upgrade claims above to what Windows Installer actually does, and leave the package under
test installed.

### Source layout

| File | Role |
| --- | --- |
| `src/main.rs` | Startup: single-instance check, config, panic logging, worker + window. |
| `src/win.rs` | Host and docked widget windows, painting, tray icon, menu, token dialog. |
| `src/widget.rs` | Taskbar geometry: finds the bar, the notification area and any other docked widget, then places ours. |
| `src/worker.rs` | Background thread: fetch, cache, staleness, currency list, retry/backoff. |
| `src/rates.rs` | ECB and Wise parsers, pair maths, formatting, date arithmetic. |
| `src/fetch.rs` | One HTTPS GET via WinHTTP. |
| `src/config.rs` | Settings, locale-aware first run, migration from older builds. |
| `src/token.rs` | Wise token in Windows Credential Manager. |
| `src/log.rs` | The bounded log file. |
| `src/symbols.rs` | Currency signs from the CLDR data; `examples/gen_symbols.rs` regenerates the table. |
| `tests/fixtures/` | Recorded ECB and CLDR responses the parser and sign tests run against. |
| `src/win32.rs` | Hand-written Win32/GDI/shell/registry/WinHTTP declarations. |
| `installer/ExchangeTray.wxs` | The MSI: files, shortcut, autostart value, uninstall entry, upgrade rules. |
| `installer/build.ps1` | Builds the exe, the MSI and the checksums, and validates the package. |
| `installer/wix.ps1` | The one pinned WiX build, shared by build.ps1, verify.ps1 and CI. |
| `installer/sign.ps1` | Authenticode signing, verification of what it produced, and a self-test. |
| `installer/signature.ps1` | The signature rules shared by `sign.ps1`, `verify-signature.ps1` and the build. |
| `installer/verify-signature.ps1` | Asserts files are signed, timestamped and from the expected publisher. |
| `installer/verify.ps1` | Installs, repairs, upgrades and uninstalls the package, asserting what Windows records. |

## Signing

Signing is wired through the build, the acceptance test and the release; what is missing is a
certificate, and a certificate is an identity, not a checkbox. What each option actually does:

| Identity | What a user sees on a first download | What it takes |
| --- | --- | --- |
| None (today) | "Windows protected your PC", no publisher anywhere | — |
| Self-signed | The same warning, plus `UnknownError` on every machine not told to trust it | Nothing, and it fixes nothing |
| Public CA, OV | Warning may still appear for a new publisher, but the prompt names the publisher and reputation carries to later releases | A verified person or company, ~$200–400/year, key on a hardware token or cloud HSM |
| Public CA, EV | The same as OV | More money for no extra SmartScreen benefit |
| Azure Artifact Signing (ex-Trusted Signing) | The same as OV | ~$10/month; organizations in the US, Canada, EU, UK — individuals only in the US and Canada |
| SignPath Foundation | The same as OV | Free for a **public**, OSI-licensed, actively maintained project; approval takes weeks |
| Microsoft Store (MSIX) | No warning at all | Store submission; the Store re-signs the package |

Microsoft removed the EV shortcut in 2024: no certificate type skips the warning on a brand-new
file, because reputation is built from clean downloads and is attached to the signing identity.
Signing is still the difference between a nameless prompt and one that names the publisher, between
starting at zero on every release and building on the last one, and between an installer whose
origin can be checked and one whose origin cannot. Of the free routes, SignPath Foundation needs a
public, OSI-licensed project maintained in the open, with approval taking weeks; Azure Artifact
Signing depends on where you are; an OV certificate from a public CA works from anywhere.

With a certificate at hand (PFX, or installed in `Cert:\CurrentUser\My`):

```powershell
./installer/build.ps1 -PfxPath ~/secrets/exchange-tray.pfx -ExpectPublisher "Your Name"
```

The order matters and is not cosmetic. `build.ps1` signs the exe **before** WiX packages it, so the
copy inside the MSI is signed too, then signs the MSI, then asks `installer/verify-signature.ps1`
whether Windows accepts both. Signing only the files in `target/dist` after packaging leaves the
installed exe unsigned, which is the file a user actually runs.

In CI, add the secrets `CERT_PFX_BASE64` (the PFX, base64-encoded) and `CERT_PFX_PASSWORD`, and the
repository variable `SIGNING_PUBLISHER` (a substring of the certificate subject, e.g.
`mandantes-cpa`). Then the build job fails unless both artifacts are `Valid`, timestamped and from
that publisher; the installer job checks the exe the MSI installed; and the release job — with the
variable `SIGNING_REQUIRED` set to `true` — refuses to publish anything unsigned, and after
uploading downloads the assets back and verifies the bytes GitHub actually serves.

Without those secrets every check still runs, in `-AllowUnsigned` mode: the workflow shows a warning
naming the consequence and the release notes say the binaries are not signed. Nothing claims a
signature that is not there, and setting the secrets later needs no code change.

The pipeline can be proven without buying anything:

```powershell
./installer/sign.ps1 -SelfTest
```

It mints a throwaway code-signing certificate, signs copies of the built files, requires the
signature to be present and timestamped, changes one byte of code, requires the same check to reject
it, then deletes the certificate and the copies. The step it cannot prove is the one that needs a
public CA: Windows calling the publisher known. `Get-AuthenticodeSignature` — what UAC, Explorer and
SmartScreen read — is the judge either way:

```powershell
./installer/verify-signature.ps1 -Path target/dist -ExpectPublisher "Your Name"
```

## Verifying a download

Every release ships `SHA256SUMS.txt` beside the exe and the MSI:

```powershell
Get-FileHash .\ExchangeTray-<version>-x64.msi -Algorithm SHA256
# compare the hash with the line for that file in SHA256SUMS.txt
```

That catches a truncated or swapped file from a mirror or a stale download. It cannot help if the
whole release was replaced, because the checksum comes from the same place as the file; only a
signature closes that gap.

A signed release is checked with the same API Windows and SmartScreen use:

```powershell
Get-AuthenticodeSignature .\ExchangeTray-<version>-x64.msi |
    Format-List Status, SignerCertificate, TimeStamperCertificate
```

`Status` must be `Valid`, the signer must be the publisher the release names, and
the timestamp is what keeps an old release installable after the certificate expires.

## Data sources

- **Wise** — `api.wise.com/v1/rates` with a token, otherwise Wise's public site feed
  `wise.com/rates/history+live`. The number is the **mid-market rate**: the rate before any fee, not
  what a transfer would fetch. These calls are unofficial uses of Wise's endpoints; this project is
  not affiliated with Wise and the public feed may change or disappear, in which case the tooltip
  shows the error and ECB remains available.
- **ECB** — `eurofxref-daily.xml`, published around 16:00 CET on TARGET working days. Reference
  rates only; the ECB discourages using them for transactions. Pairs that do not involve the euro
  are crosses via EUR. Source: European Central Bank.

## Privacy

The app talks to `www.ecb.europa.eu`, `api.wise.com` and `wise.com` and nothing else — no analytics,
no crash reporting, no update check. Your token never leaves the machine except as the
`Authorization` header on your own requests to `api.wise.com`.

## Known limitations

- One pair at a time. No history, charts, alerts or multiple widgets.
- Docks to one taskbar: with taskbars on several displays it uses the one where you started it, and
  it does not move to another display while running (a display change re-picks it).
- Needs the taskbar visible; not designed for auto-hide edge cases.
- Repair from Settings → Apps restores a missing or older copy of `exchange-tray.exe`, but not a
  changed copy whose timestamp is newer: Windows Installer's default file rules compare dates for an
  unversioned file. `msiexec /fa` (or deleting the exe first) forces the copy back. The uninstall
  entry survives every repair, reinstall and in-place upgrade.
- Not Authenticode-signed *yet*: no certificate is in CI, so SmartScreen warns on first run and the
  file properties show no publisher. A certificate from a public CA is the only fix — a self-signed
  one is worse than nothing — and the build signs, verifies and gates the release as soon as it is
  configured ([Signing](#signing)). Until then, check the published SHA-256
  ([Verifying a download](#verifying-a-download)).
- No file version resource: the exe carries no `VERSIONINFO`, so Explorer's Details tab and the
  install prompt show no product name, and the MSI cannot compare versions of the packaged file.
  Signing would name the publisher; it would not fill in these fields.
- The MSI is per-user, but Windows Installer records the product under `HKLM` for its own
  bookkeeping, so other accounts see it in Settings → Apps while the files stay in the installing
  account's profile. That is also why that entry has no icon.
- The readout is smoothed in grayscale, because a window that is transparent between its glyphs
  has no opaque pixels for ClearType to fringe against. Beside the clock's ClearType date it can
  read a shade softer at 125 %, even though both use the same face, size and weight.
- Verified on one Windows 11 machine (125 % DPI, light and dark); 100 %/200 % DPI, other locales and
  long-running behaviour are not covered by tests.

## License

MIT — see [LICENSE](LICENSE). Use it, fork it, ship it; keep the copyright notice.

The data is not covered by that licence: ECB reference rates come from the European Central Bank and
Wise rates from Wise, each under their own terms. Exchange Tray is not affiliated with either.
