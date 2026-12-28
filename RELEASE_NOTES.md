# KeySwitch 0.96.2

## Русский

Слова заглавными исправляются сразу и тогда, когда Shift держат до конца слова.

### Файлы выпуска

- `KeySwitch-Setup-0.96.2-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.96.2-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.96.2-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.96.2-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.96.2-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.96.2-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.96.2_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.96.2-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.96.2-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Слово заглавными, набранное в русской раскладке, исправляется на первых буквах, даже если вы держите Shift до конца слова: `SELECT`, `HTML`, `README`, `MAX_VALUE`. Раньше программа узнавала такое слово так же рано, но ждала, пока вы отпустите Shift, и до пробела на экране стояло `ЫУДУСЕ`. Поэтому ускорение, о котором говорилось в заметке к 0.96.0, замечали только те, кто набирает заглавные с Caps Lock. Так теперь на Windows, macOS и Linux.
- Русские слова и сокращения заглавными (`СССР`, `ВНИМАНИЕ`) остаются как набраны: проверено на 10 тысячах таких слов, разницы с 0.96.1 нет.

### Если нужно вернуться на 0.96.1

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.96.1-<архитектура>.exe` со [страницы выпуска 0.96.1](https://github.com/olegius88/keyswitch/releases/tag/v0.96.1). Переносимую копию замените архивом 0.96.1, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.96.1`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.96.1.

### Модель

- Модели те же, что в 0.96.1: `context-v3-c019a1e1fcb5`, `prefix-v6-f4b3707a914a` и `intent-v1-8bccdf50b028`. Слова исправляются так же.

## English

Words in capitals are put right at once also while Shift is held to the end of the word.

### Release files

- `KeySwitch-Setup-0.96.2-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.96.2-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.96.2-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.96.2-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.96.2-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.96.2-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.96.2_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.96.2-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.96.2-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- A word in capitals typed with the Russian layout on is put right at its first letters even when you hold Shift to the end of the word: `SELECT`, `HTML`, `README`, `MAX_VALUE`. The program knew such a word as early before, but waited for Shift to come up, and `ЫУДУСЕ` stood on the screen until the space. So the improvement the notes of 0.96.0 spoke of was seen only by those who type capitals with Caps Lock. It is so now on Windows, macOS and Linux.
- Russian words and abbreviations in capitals (`СССР`, `ВНИМАНИЕ`) stay as typed: ten thousand of them were tried, and none comes out another way than in 0.96.1.

### Going back to 0.96.1

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.96.1-<architecture>.exe` from the [0.96.1 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.96.1) over it. Replace a portable copy with the 0.96.1 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.96.1`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.96.1 archive.

### Model

- The same models as in 0.96.1: `context-v3-c019a1e1fcb5`, `prefix-v6-f4b3707a914a` and `intent-v1-8bccdf50b028`. Words are corrected the same way.
