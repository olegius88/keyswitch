# KeySwitch

[Русский](README.md) · [**English**](README.en.md)

[![GitHub release](https://img.shields.io/github/v/release/olegius88/keyswitch)](https://github.com/olegius88/keyswitch/releases/latest)
[![License: GPL v3+](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)

**KeySwitch** corrects a word typed in the wrong keyboard layout: `ghbdtn` becomes «привет», `руддщ` becomes “hello”,
and the layout switches by itself. It runs on **Windows** (10/11 x64, Windows 11 on Arm, 32-bit Windows 10), **macOS**
13 or newer and **Linux** (Ubuntu, X11 and Wayland). It is a free, open-source alternative to Punto Switcher, Caramba
Switcher and EveryLang, and unlike them it also runs on Linux. Recognition runs on your computer; typed text is never
sent anywhere.

[Website](https://olegius88.github.io/keyswitch/) ·
[User guide](docs/user-guide.en.md) ·
[Input troubleshooting](docs/troubleshooting.md) ·
[Documentation map](docs/README.md) (guides other than the user guide are in Russian)

The latest published stable release is
[0.104.0](https://github.com/olegius88/keyswitch/releases/tag/v0.104.0).
The changes are listed in [CHANGELOG.md](CHANGELOG.md) and the known defects
of the release in [RELEASE_NOTES.md](RELEASE_NOTES.md).

---

## Features

- **Automatic correction.** A word in the wrong layout is corrected after a space, a punctuation mark or a pause in
  typing (0.7 seconds, configurable), and the layout switches to the right one. Capitalization is kept:
  `Ghbdtn` → `Привет`.
- **Early switching.** When the first letters already show that a word is being typed in the wrong layout, KeySwitch
  corrects it without waiting for the end: `ghbd` → `прив`.
- **An English word in a Russian phrase.** The English layout is on for that word alone: after `docker` in
  `поставь docker на сервер` the Russian one is back. It can be turned off in the settings.
- **Trained models decide.** Small models run on your computer, look at the word, the phrase around it and the
  application, and leave the word alone when in doubt. Links, paths, code and abbreviations stay as typed.
- **Manual conversion.** `Pause` converts the last word or takes back a correction, and with no word, the selected
  text. Selected text can be retyped in the other layout, have its case changed or be transliterated.
- **One-key switching.** `Shift` pressed and released alone switches the layout, a double tap converts the last word
  or the selection, and both `Shift` keys together turn automatic switching off and on. The key can be changed, on
  Windows also to `Caps Lock`.
- **TWo capitals:** `ПРивет` becomes `Привет`.
- **The letter ё** (turned on in the settings): `еще` becomes `ещё`; words with two spellings (`все`, `всё`) stay.
- **Undo** of the last correction within 10 seconds, even when more words have been typed after it.
- **Abbreviations.** A short word such as `;sig`, followed by a space or a sign, is replaced with its text, which may
  have several lines, today's date (`{date}`) or the text on the clipboard (`{clipboard}`).
- **Switching rules.** A double press of `Pause` after a word offers a rule to convert it or to keep it. A word erased
  after a correction and typed again as it was is remembered by itself.
- **Exclusions.** Applications KeySwitch stays out of: picked by aiming at a window, from the list of installed
  applications or by hand. The KeePassXC, 1Password and Bitwarden password managers are excluded by default.
- **Notification-area icon** showing the layout (`EN/RU` or a flag); its menu has pause, correction history,
  exclusions and settings. The settings window has a test field.
- **Updates:** they install themselves on Windows and macOS and come through APT on Ubuntu.

Every feature and setting is described in detail in the [user guide](docs/user-guide.en.md).

## Default keys

| Action | Windows and Linux | macOS |
| --- | --- | --- |
| Convert the last word or take back a correction, with no word the selected text | `Pause` | `Control+Option+K` |
| Offer a rule for the last word | `Pause` twice | `Control+Option+K` twice |
| Retype the selection in the other layout | `Shift+Pause` | `Control+Option+L` |
| Change the case of the selection | `Alt+Pause` | `Control+Option+U` |
| Transliterate the selection | `Alt+Scroll Lock` | `Control+Option+T` |
| Undo the last correction | `Ctrl+Alt+Z` | `Control+Option+Z` |
| Pause automatic switching | `Ctrl+Alt+P` | `Control+Option+P` |
| Switch the layout | `Shift` pressed and released | `Shift` pressed and released |
| Convert the last word or the selection | `Shift` twice | `Shift` twice |
| Turn automatic switching off or on | both `Shift` keys together | both `Shift` keys together |

The last three rows apply to a new installation; an installation updated from an earlier version keeps these settings
as they were. Every key can be changed on the «Горячие клавиши» (hotkeys) page of the settings window. Converting the
last word and retyping the selection may share one combination: it then converts the word, and with no word, the
selected text. More in
[Which keys switch the layout](docs/user-guide.en.md#which-keys-switch-the-layout).

## Privacy

KeySwitch processes keystrokes, words and model features on the computer where
it runs. Typed text, switching rules, history and logs are not sent anywhere.

The only network requests KeySwitch makes are update checks against the GitHub
Releases of this repository: `api.github.com`, plus `github.com` and
`release-assets.githubusercontent.com` when a Windows installer or a macOS archive
is downloaded. The
requests identify only the installed KeySwitch version
(`User-Agent: KeySwitch/<version>`). GitHub receives the IP address, as with any
web request, and the
[GitHub privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)
applies. Automatic checking and automatic installation are described in the user guide
([Windows](docs/user-guide.en.md#windows-tray-icon-and-updates), [macOS](docs/user-guide.en.md#macos-permission-and-updates))
and can be turned off on the Updates
page; a check then runs only on the Check now («Проверить сейчас») button. The
Debian package adds an APT source for <https://olegius88.github.io/keyswitch/>,
which the system package manager contacts on its own schedule
([Updates through APT](#updates-through-apt)).

KeySwitch does not record the complete keystroke stream. The technical log, which records evaluated words, is off by
default; what it writes and how it hides passwords is in [Settings and data](docs/user-guide.en.md#settings-and-data)
in the user guide.

LogCourier, a separate application in this repository that is not included in
KeySwitch packages, sends only the log files the user selects, only to the
Telegram group the user configures, and only after sending is enabled in its
settings. The [Telegram privacy policy](https://telegram.org/privacy) applies to
that transfer.

## Install

The files are on the page of the
[published 0.104.0 release](https://github.com/olegius88/keyswitch/releases/tag/v0.104.0).
Exactly one file for your system is needed:

| System | File | How to install |
| --- | --- | --- |
| Windows 10/11 x64 | `KeySwitch-Setup-0.104.0-x64.exe` | Run the installer |
| Windows on Arm | `KeySwitch-Setup-0.104.0-arm64.exe` | Run the installer |
| 32-bit Windows 10 | `KeySwitch-Setup-0.104.0-x86.exe` | Run the installer |
| macOS 13+ with Apple silicon (M1 and later) | `KeySwitch-0.104.0-macos-arm64.zip` | Unpack and move `KeySwitch.app` to Applications |
| macOS 13+ with an Intel processor | `KeySwitch-0.104.0-macos-x86_64.zip` | Unpack and move `KeySwitch.app` to Applications |
| Ubuntu, amd64 | `keyswitch_0.104.0_amd64.deb` | `sudo apt install ./keyswitch_0.104.0_amd64.deb` |

### Install on Windows

The per-user installation goes to `%LOCALAPPDATA%\Programs\KeySwitch` and does not require administrator privileges.
Each architecture also has a portable archive: `KeySwitch-0.104.0-windows-x64.zip`,
`KeySwitch-0.104.0-windows-arm64.zip`, `KeySwitch-0.104.0-windows-x86.zip`. The x64 installer installs on an Arm computer
too, but the program then runs under emulation. Each installed build updates itself with the installer of its own
architecture.

The program from a portable archive keeps its settings and data next to itself, in the `config` and `data` folders, so
it can be carried on a USB stick. The `portable.txt` file next to `KeySwitch.exe` turns this on; without it the program
keeps everything in the user profile, as the installed one does. On its first start a portable copy takes a copy of the
settings and data the profile holds, if there are any. If the program's folder cannot be written, the settings and data
stay in the profile, and the log says why. A portable copy is not updated by the installer: it tells of a new version,
and the archive of the new version is unpacked over its folder with KeySwitch closed; the `config` and `data` folders are
kept.

After launch, KeySwitch appears in the notification area. Windows 11 hides the icons of new programs behind the Show
hidden icons arrow; only the user can bring `EN/RU` onto the taskbar: Settings → Personalization → Taskbar → Other
system tray icons, the KeySwitch switch. If the laptop keyboard has no `Pause` key, assign the manual conversion to
another key or chord (for example `Ctrl+Alt+K`) on the «Горячие клавиши» (hotkeys) page, item «Преобразовать последнее
слово» (convert the last word).

### Install on macOS

The application is signed with a Developer ID certificate and notarized by Apple, so it opens with an ordinary double
click. On its first start KeySwitch asks for the Accessibility permission: without it the program cannot see the
keyboard. It shows the system prompt itself and opens the settings pane where the switch lives. KeySwitch appears in
the menu bar and from then on updates itself, as on Windows.

### Install on Linux

The package installs the required system dependencies and adds KeySwitch to the application menu. The application in
the package is one Rust executable and needs no interpreter. The `amd64` package cannot be installed on another
architecture. The verified environment is Ubuntu 26.04.1 LTS; the system needs the `us,ru` layout pair in exactly this
order ([why](docs/user-guide.en.md#system-dependencies)).

### Updates through APT

Along with the application, the package adds the signed repository <https://olegius88.github.io/keyswitch/>, and from
then on KeySwitch is updated with the rest of the system (`sudo apt upgrade`, Software Updater). To install KeySwitch
straight from the repository, without downloading a `.deb`:

```bash
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://olegius88.github.io/keyswitch/keyswitch-archive-keyring.asc \
  | sudo tee /etc/apt/keyrings/keyswitch-archive-keyring.asc >/dev/null
sudo tee /etc/apt/sources.list.d/keyswitch.sources <<'EOF'
Types: deb
URIs: https://olegius88.github.io/keyswitch/
Suites: stable
Components: main
Architectures: amd64
Signed-By: /etc/apt/keyrings/keyswitch-archive-keyring.asc
EOF
sudo apt update && sudo apt install keyswitch
```

How the source and the key work and how to turn these updates off is in the
[user guide](docs/user-guide.en.md#updates-through-apt).

### Wayland

In a Wayland session GNOME Shell 45–51, KDE Plasma 6, Cinnamon 6.8 or newer (Linux Mint 27) and sway are supported.
KeySwitch does not take access to the keyboards itself, and the package does not grant it: an administrator enables it once.

```bash
sudo keyswitch --enable-wayland-input
```

**This means any program of that user can read every key, passwords included, and type keys of its own** — as any
program can on X11 and Windows. To take it back: `sudo keyswitch --disable-wayland-input`. On GNOME, log out and back
in after the first installation: the shell finds a new extension only at login.
[How it works](docs/user-guide.en.md#wayland).

## Settings and data

| What | Windows | macOS and Linux |
| --- | --- | --- |
| Settings | `%APPDATA%\KeySwitch\config.json` | `~/.config/keyswitch/config.json` |
| History, switching rules, user dictionaries, log | `%LOCALAPPDATA%\KeySwitch` | `~/.local/share/keyswitch` |

A portable copy for Windows keeps the same in the `config` and `data` folders next to `KeySwitch.exe`.
`KEYSWITCH_CONFIG_DIR` and `KEYSWITCH_DATA_DIR` override these folders. The full list of files, what the log records
and how switching rules work are in [Settings and data](docs/user-guide.en.md#settings-and-data) in the user guide.
The Linux commands and data paths are also in the `man keyswitch` page.

## Limitations

- On Wayland, GNOME Shell, KDE Plasma 6, Cinnamon 6.8 or newer and sway are supported (see [Wayland](#wayland));
  KeySwitch does not start in other compositors. It does not work on Wayland
  together with programs that grab the keyboard themselves (keyd, kanata,
  xremap, input-remapper): only one program can grab a keyboard.
- The default automatic language models target the EN/RU layout pair.
- Applications with custom input handling and remote desktops may process
  synthetic events differently; these applications can be added to the
  exclusions list.
- On Windows, UIPI prevents a regular process from injecting input into a
  window running at a higher integrity level. KeySwitch needs a matching level
  for that target window.
- Typing through TeamViewer and other remote-access programs is corrected by
  KeySwitch on the computer the user types on; on the controlled computer such
  input does not count as typing (the setting «Ввод от других программ»).
- The 32-bit Windows build is tested, keystrokes included, on 64-bit Windows,
  where 32-bit programs run through WOW64: CI has no machine with 32-bit Windows.
- The published Windows 0.104.0 Setup EXE is not signed with a publisher certificate.
- macOS: the spelling autocorrection (in TextEdit, for example) can change a word
  at the space before KeySwitch does; KeySwitch then does not write over that
  edit and the word stays as it is. Turning autocorrection off in such an
  application avoids it.

## Build from source

All the code is Rust, a Cargo workspace in `crates/`. Rust is installed with [rustup](https://rustup.rs).

**Linux.** A C compiler and the GTK 4 and libadwaita development files are needed:

```bash
sudo apt install build-essential libgtk-4-dev libadwaita-1-dev
git clone https://github.com/olegius88/keyswitch.git
cd keyswitch
./run.sh
```

`run.sh` builds the program and starts it, passing its own arguments on; the program takes its resources and word
lists from the source tree. When something the build needs is missing, the script names the package to install.
`./packaging/build-rust-deb.sh dist` builds the Debian package.

**Windows.** Rust with its MSVC target is needed:

```powershell
$env:KEYSWITCH_MODEL_PATH = "$PWD\model\intent_v1\sources"
cargo run --release -p ks-win
```

`KEYSWITCH_MODEL_PATH` points to the exact frozen `en_US.lm` and `ru_RU.lm` the model was trained with; the installer
and the archive carry them as ready dictionaries. `packaging/build-rust.ps1` builds the installer and the ZIP (Inno Setup is
needed).

**macOS.** `./packaging/build-rust-macos.sh dist` builds the application.

Tests, model checks, package builds and releases are in the Russian [verification guide](docs/verification.md), the
architecture in [DESIGN.md](DESIGN.md), model training in the Russian [training cycle](docs/model-cycle.md), and how the
baseline recognizer and the KSLM model work in the [technical details](docs/technical.en.md).

## Repository layout

- `crates/ks-engine` — the correction engine: key handling and the decisions on what to correct and when;
- `crates/ks-lang`, `crates/ks-context`, `crates/ks-hunspell` — recognizing the language of a word, the context model
  and the Hunspell dictionaries;
- `crates/ks-stored` — the models and word lists of a package: ready tables the program maps into memory;
- `crates/ks-text`, `crates/ks-cast` — text operations and number conversions shared by all the crates;
- `crates/ks-config` — settings, history, switching rules and the log;
- `crates/ks-backend` — what the engine and the platforms share: keys, the backend contract, field readings;
- `crates/ks-ui` — what the settings window and the icon show, apart from any interface toolkit;
- `crates/ks-updates` — checking GitHub releases and downloading them with SHA-256 verification;
- `crates/ks-win`, `crates/ks-mac`, `crates/ks-linux` — the program for Windows, macOS and Linux;
- `crates/ks-train`, `crates/ks-replay` — training and checking the models, running the engine over recorded behaviour;
- `crates/logcourier` — [LogCourier](crates/logcourier/README.md), a separate Windows/Linux application that sends
  selected log files to a private Telegram group. Its UI accepts your bot token and group ID. Uploading is opt-in and
  disabled by default; it is not built into the KeySwitch input engine;
- `model/` — the models with their corpora, seals and reports; `docs/` — the documentation.

## Code signing policy

Windows releases are not signed yet (see [Limitations](#limitations)). Signing,
once enabled, follows these rules:

- Only files produced from a tagged commit of this repository by the
  [CI and release](.github/workflows/ci.yml) workflow on GitHub-hosted
  runners are signed: the KeySwitch executables and the Setup EXE. Nothing built
  on a developer machine is signed.
- Every signing request is approved manually.
- Team roles:
  - committers and reviewers: [Oleg Shevchuk (@olegius88)](https://github.com/olegius88);
  - approvers: [Oleg Shevchuk (@olegius88)](https://github.com/olegius88).
- Team members use multi-factor authentication for GitHub and for the signing
  service.
- Privacy policy: [Privacy](#privacy).

## License

KeySwitch is distributed under the
[GNU General Public License 3.0 or later](LICENSE).
The bundled model is built from a frozen snapshot of Onboard `models/*` from
`onboard-data` `1.4.3+git20260213+ds-2`. Its original declaration records
GPL-3+ and credits marmuta (2013, 2014) and Francesco Fumanti (2011, 2012).
The exact `.lm` files, `SHA256SUMS` and unchanged `COPYRIGHT.onboard-data` live
under `model/intent_v1/sources`; the copyright file is included in both the
Debian and Windows license bundles.
