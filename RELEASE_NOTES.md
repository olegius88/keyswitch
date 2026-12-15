# KeySwitch 0.82.2

## Русский

Исправления для Linux Mint, GNOME, KDE, окна настроек в Windows и команд выделения на Mac.

### Файлы выпуска

- `KeySwitch-Setup-0.82.2-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.82.2-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.82.2-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.82.2-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.82.2-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.82.2-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.82.2_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.82.2-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.82.2-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Linux Mint (Cinnamon) и GNOME в сеансе X11: при быстром наборе замена больше не теряет и не путает буквы. Раскладка там меняется вместе с методом ввода, на это уходит несколько десятых секунды, и клавиши, набранные за это время, стирались вместо букв слова: из «раскладка» получалось `hрасладка`. Теперь KeySwitch на время замены придерживает клавиатуру и печатает набранное сразу после слова.
- GNOME в сеансе X11: слова снова переключаются. GNOME Shell сразу возвращал прежнюю раскладку, и ни одно слово не менялось. Теперь раскладку меняет расширение KeySwitch из того же пакета; программа включает его сама.
- Linux Mint и GNOME в сеансе X11: слово, набранное сразу после ручной смены раскладки, считается набранным в новой раскладке.
- Windows: окно настроек, закрытое в трей развёрнутым или свёрнутым, больше не открывается пустым и белым.
- Linux, Wayland: KeySwitch переключает и то, что набирают через RustDesk.
- KDE Plasma: если скрыть индикатор в настройках, в панели больше не остаётся пустого места.
- Mac: после команды для выделенного текста в Chrome, Firefox и программах на Electron клавиша Fn больше не остаётся «нажатой». Это случалось примерно один раз из семнадцати.

### Спасибо

- @adnmsk — рассказал, что на Linux Mint 22.3 при быстрой замене теряется первая буква (#61).
- @SpIvanM — нашёл причину пустого окна настроек и предложил исправление (#81).
- @Goodfella86 — исправил пустые места в панели KDE (#82) и добавил клавиатуру RustDesk (#83).

### Если нужно вернуться на 0.82.1

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.82.1-<архитектура>.exe` со [страницы выпуска 0.82.1](https://github.com/olegius88/keyswitch/releases/tag/v0.82.1).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.82.1`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.82.1.

### Модель

- Модели те же, что в 0.82.1: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.

## English

Fixes for Linux Mint, GNOME, KDE, the settings window on Windows and the selection commands on the Mac.

### Release files

- `KeySwitch-Setup-0.82.2-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.82.2-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.82.2-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.82.2-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.82.2-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.82.2-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.82.2_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.82.2-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.82.2-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Linux Mint (Cinnamon) and GNOME on X11: a replacement made while typing fast no longer loses or mixes up letters. The layout changes there together with the input method, which takes a few tenths of a second, and the keys typed meanwhile were erased instead of the letters of the word: «раскладка» came out as `hрасладка`. KeySwitch now holds the keyboard for the time of a replacement and types those keys right after the word.
- GNOME on X11: words are converted again. GNOME Shell put the old layout back at once, and no word was changed. The layout is switched now by the KeySwitch extension of the same package; the program turns it on itself.
- Linux Mint and GNOME on X11: a word typed right after the layout was switched by hand is taken for one typed in the new layout.
- Windows: the settings window closed to the tray maximized or minimized no longer opens empty and white.
- Linux, Wayland: KeySwitch converts what is typed through RustDesk too.
- KDE Plasma: hiding the indicator in the settings no longer leaves an empty place on the panel.
- Mac: after a command for selected text in Chrome, Firefox and the programs built on Electron the Fn key no longer stays “pressed”. It did about once in seventeen times.

### Thanks

- @adnmsk told that a fast replacement lost its first letter on Linux Mint 22.3 (#61).
- @SpIvanM found why the settings window was empty and proposed a fix (#81).
- @Goodfella86 fixed the empty places on the KDE panel (#82) and added the keyboard of RustDesk (#83).

### Going back to 0.82.1

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings and install `KeySwitch-Setup-0.82.1-<architecture>.exe` from [the page of release 0.82.1](https://github.com/olegius88/keyswitch/releases/tag/v0.82.1) over it.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.82.1`, then `sudo apt-mark hold keyswitch` so that the system does not update it again.
- Mac: replace the program with the archive of 0.82.1.

### Model

- The models are those of 0.82.1: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
