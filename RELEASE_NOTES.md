# KeySwitch 0.96.1

## Русский

Окно настроек Windows растягивается плавнее и больше не двоит текст.

### Файлы выпуска

- `KeySwitch-Setup-0.96.1-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.96.1-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.96.1-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.96.1-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.96.1-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.96.1-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.96.1_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.96.1-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.96.1-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Windows, окно настроек: когда его растягивают, текст выпадающих списков больше не виден дважды. На масштабе экрана 125 % и больше, а на странице «Исключения» на любом, список рисовался на новом месте раньше остальной страницы. Теперь страница меняется целиком, и заголовки таблицы в «Истории» тоже.
- Windows, окно настроек растягивается плавнее. На проверочном ноутбуке один шаг занимает 37 мс вместо 49 на странице «Горячие клавиши» и 48 мс вместо 66 на странице «Автокоррекция».

### Спасибо

- @Frumkin13 — прислал новую запись экрана, на которой видно, что двоится именно текст списков (#59).

### Если нужно вернуться на 0.96.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.96.0-<архитектура>.exe` со [страницы выпуска 0.96.0](https://github.com/olegius88/keyswitch/releases/tag/v0.96.0). Переносимую копию замените архивом 0.96.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.96.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.96.0.

### Модель

- Модели те же, что в 0.96.0: `context-v3-c019a1e1fcb5`, `prefix-v6-f4b3707a914a` и `intent-v1-8bccdf50b028`. Слова исправляются так же.

## English

The settings window of Windows stretches more smoothly and no longer doubles its text.

### Release files

- `KeySwitch-Setup-0.96.1-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.96.1-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.96.1-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.96.1-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.96.1-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.96.1-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.96.1_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.96.1-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.96.1-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Windows, the settings window: while it is stretched, the text of the drop-down lists is no longer seen twice. At a scale of the screen of 125 % and more, and on the «Исключения» (exclusions) page at any, a list was drawn in its new place before the rest of the page. Now the page changes as a whole, and so do the names of the columns on «История» (history).
- Windows, the settings window stretches more smoothly. On the notebook used for the checks a step takes 37 ms instead of 49 on the «Горячие клавиши» (hotkeys) page and 48 ms instead of 66 on «Автокоррекция» (autocorrection).

### Thanks

- @Frumkin13 sent a new recording of the screen that shows it is the text of the lists that doubles (#59).

### Going back to 0.96.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.96.0-<architecture>.exe` from the [0.96.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.96.0) over it. Replace a portable copy with the 0.96.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.96.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.96.0 archive.

### Model

- The same models as in 0.96.0: `context-v3-c019a1e1fcb5`, `prefix-v6-f4b3707a914a` and `intent-v1-8bccdf50b028`. Words are corrected the same way.
