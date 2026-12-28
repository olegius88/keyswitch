# KeySwitch 0.96.3

## Русский

На Mac названия страниц в окне настроек видны целиком.

### Файлы выпуска

- `KeySwitch-Setup-0.96.3-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.96.3-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.96.3-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.96.3-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.96.3-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.96.3-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.96.3_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.96.3-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.96.3-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- macOS, окно настроек: страницы теперь выбираются в списке слева, как в Windows и Linux, и их названия видны целиком. Раньше десять вкладок не помещались в верхней панели и обрезались: «Автокоррек…», «О програ…».

### Спасибо

- @nartim88 — сообщил об обрезанных названиях вкладок и прислал снимок (#98).

### Если нужно вернуться на 0.96.2

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.96.2-<архитектура>.exe` со [страницы выпуска 0.96.2](https://github.com/olegius88/keyswitch/releases/tag/v0.96.2). Переносимую копию замените архивом 0.96.2, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.96.2`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.96.2.

### Модель

- Модели те же, что в 0.96.2: `context-v3-c019a1e1fcb5`, `prefix-v6-f4b3707a914a` и `intent-v1-8bccdf50b028`. Слова исправляются так же.

## English

On a Mac the names of the pages of the settings window are seen whole.

### Release files

- `KeySwitch-Setup-0.96.3-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.96.3-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.96.3-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.96.3-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.96.3-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.96.3-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.96.3_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.96.3-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.96.3-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- macOS, the settings window: the pages are chosen in a list at the left now, as on Windows and Linux, and their names are seen whole. The ten tabs did not fit into the strip at the top and were cut short: «Автокоррек…», «О програ…».

### Thanks

- @nartim88 reported the names cut short and sent a picture (#98).

### Going back to 0.96.2

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.96.2-<architecture>.exe` from the [0.96.2 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.96.2) over it. Replace a portable copy with the 0.96.2 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.96.2`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.96.2 archive.

### Model

- The same models as in 0.96.2: `context-v3-c019a1e1fcb5`, `prefix-v6-f4b3707a914a` and `intent-v1-8bccdf50b028`. Words are corrected the same way.
