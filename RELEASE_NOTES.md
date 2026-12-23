# KeySwitch 0.86.1

## Русский

Отмена исправления на Windows больше не забирает лишнее слово.

### Файлы выпуска

- `KeySwitch-Setup-0.86.1-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.86.1-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.86.1-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.86.1-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.86.1-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.86.1-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.86.1_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.86.1-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.86.1-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Windows: отмена исправления (`Ctrl+Alt+Z`) больше не стирает слово перед ним. Изредка после отмены из `он Привет. ` получалось `ПРивет. ` вместо `он ПРивет. `: программа начинала стирать раньше, чем поле узнавало, что `Ctrl` отпущен, а с нажатым `Ctrl` клавиша Backspace стирает слово целиком. В Блокноте так терялось слово при 3 отменах из 178. Чаще это случалось рядом с другой программой, которая тоже следит за клавиатурой. Теперь KeySwitch ждёт, пока `Ctrl`, `Alt` и `Win` действительно отпустятся, а если они остаются нажатыми, не меняет текст. То же ожидание стоит перед любым исправлением и перед вставкой сокращения.

### Если нужно вернуться на 0.86.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.86.0-<архитектура>.exe` со [страницы выпуска 0.86.0](https://github.com/olegius88/keyswitch/releases/tag/v0.86.0). Переносимую копию замените архивом 0.86.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.86.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.86.0.

### Модель

- Модели те же, что в 0.86.0: `context-v3-7da2fbfacec5`, `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.

## English

Undoing a correction on Windows no longer takes one word too many.

### Release files

- `KeySwitch-Setup-0.86.1-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.86.1-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.86.1-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.86.1-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.86.1-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.86.1-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.86.1_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.86.1-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.86.1-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Windows: undoing a correction (`Ctrl+Alt+Z`) no longer deletes the word before it. Now and then `он Привет. ` was undone to `ПРивет. ` instead of `он ПРивет. `: the program began to delete before the field knew that `Ctrl` was up, and with `Ctrl` down Backspace deletes a whole word. In Notepad 3 undos of 178 lost a word so, and more of them beside another program that watches the keyboard. KeySwitch now waits until `Ctrl`, `Alt` and `Win` are really up, and leaves the text as it is if they stay down. The same wait stands before any correction and before an abbreviation is put in.

### Going back to 0.86.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.86.0-<architecture>.exe` from the [0.86.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.86.0) over it. Replace a portable copy with the 0.86.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.86.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.86.0 archive.

### Model

- The models are the same as in 0.86.0: `context-v3-7da2fbfacec5`, `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
