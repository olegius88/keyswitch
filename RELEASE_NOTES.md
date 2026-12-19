# KeySwitch 0.84.1

## Русский

Автоматическое обновление на Windows больше не возвращает удалённый ярлык на рабочем столе.

### Файлы выпуска

- `KeySwitch-Setup-0.84.1-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.84.1-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.84.1-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.84.1-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.84.1-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.84.1-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.84.1_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.84.1-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.84.1-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Windows: автоматическое обновление больше не возвращает удалённый ярлык на рабочем столе. Установщик брал выбор прошлой установки, в том числе ярлык, и каждое тихое обновление создавало ярлык заново. Теперь ярлык создаёт только установщик, запущенный вручную, и только с отмеченной галочкой. Ярлык, который уже есть на рабочем столе, работает как прежде. Обновление до 0.84.1 уже идёт так.

### Если нужно вернуться на 0.84.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.84.0-<архитектура>.exe` со [страницы выпуска 0.84.0](https://github.com/olegius88/keyswitch/releases/tag/v0.84.0).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.84.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.84.0.

### Модель

- Модели те же, что в 0.84.0: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.

## English

An automatic update on Windows no longer puts back a desktop shortcut that was deleted.

### Release files

- `KeySwitch-Setup-0.84.1-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.84.1-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.84.1-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.84.1-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.84.1-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.84.1-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.84.1_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.84.1-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.84.1-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Windows: an automatic update no longer puts back a desktop shortcut that was deleted. The installer reused the choices of the previous installation, the shortcut among them, so every silent update made the shortcut again. Now only an installer started by hand makes it, and only with its box ticked. A shortcut already on the desktop keeps working. The update to 0.84.1 itself already goes this way.

### Going back to 0.84.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.84.0-<architecture>.exe` from the [0.84.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.84.0) over it.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.84.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.84.0 archive.

### Model

- The models are the same as in 0.84.0: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
