# KeySwitch 0.94.1

## Русский

В Firefox под Windows первое слово новой строки исправляется верно. Выпуск только с исправлениями: в остальных местах слова исправляются так же, как в 0.94.0.

### Файлы выпуска

- `KeySwitch-Setup-0.94.1-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.94.1-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.94.1-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.94.1-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.94.1-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.94.1-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.94.1_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.94.1-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.94.1-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Firefox под Windows: первое слово новой строки — отдельное слово. В чатах и редакторах, где каждая строка хранится отдельным абзацем, Firefox сообщает текст строк слитно, и слово после Enter считалось продолжением последнего слова строки выше. Под строкой, которая заканчивается словом `docker`, набранные по-русски `я`, `и` и `в` превращались в `z`, `b` и `d`, а `z` вместо `я` так и оставалось. То же исправлено для слова в конце строки, под которой уже есть текст.
- Если стереть исправление внутри слова и набрать буквы заново, они остаются как набраны. Раньше программа исправляла их снова и предлагала запомнить обрывок слова как правило.

### Если нужно вернуться на 0.94.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.94.0-<архитектура>.exe` со [страницы выпуска 0.94.0](https://github.com/olegius88/keyswitch/releases/tag/v0.94.0). Переносимую копию замените архивом 0.94.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.94.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.94.0.

### Модель

- Модели те же, что в 0.94.0: `context-v3-c019a1e1fcb5`, `prefix-v6-29042135167d` и `intent-v1-8bccdf50b028`. Слова исправляются так же.

## English

In Firefox on Windows the first word of a new line is corrected as it should be. This release only fixes: everywhere else words are corrected as in 0.94.0.

### Release files

- `KeySwitch-Setup-0.94.1-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.94.1-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.94.1-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.94.1-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.94.1-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.94.1-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.94.1_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.94.1-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.94.1-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Firefox on Windows: the first word of a new line is a word of its own. In chats and editors that keep each line as a paragraph, Firefox gives the text of the lines without a break between them, and a word typed after Enter passed for the end of the last word above. Under a line ending with `docker`, a Russian `я`, `и` or `в` was turned into `z`, `b` or `d`, and `z` typed for `я` stayed as it was. The same is fixed for a word at the end of a line that has text below it.
- Letters inside a word stay as typed when their correction is erased and they are typed again. The program used to correct them once more and offered to remember a piece of a word as a rule.

### Going back to 0.94.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.94.0-<architecture>.exe` from the [0.94.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.94.0) over it. Replace a portable copy with the 0.94.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.94.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.94.0 archive.

### Model

- The models are the same as in 0.94.0: `context-v3-c019a1e1fcb5`, `prefix-v6-29042135167d` and `intent-v1-8bccdf50b028`. Words are corrected the same way.
