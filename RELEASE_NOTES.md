# KeySwitch 0.88.1

## Русский

Окно настроек на Windows больше не размазывает строки при прокрутке и не мигает белым.

### Файлы выпуска

- `KeySwitch-Setup-0.88.1-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.88.1-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.88.1-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.88.1-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.88.1-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.88.1-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.88.1_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.88.1-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.88.1-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Windows: строки на страницах настроек больше не размазываются при прокрутке. Раньше, пока крутилось колесо, одна и та же строка повторялась до нижнего края окна, а страница дорисовывалась, только когда колесо останавливалось.
- Windows: окно настроек и его страницы появляются сразу нарисованными. Раньше окно на мгновение открывалось белым даже в тёмной теме, а с фоном Mica или «Стекло» белым мигала и каждая страница, открытая в первый раз.
- Windows: в тёмной теме названия столбцов в истории, правилах и сокращениях теперь светлые на тёмном. Раньше это была белая полоса с чёрными буквами.
- На Linux и Mac эта версия ничего не меняет.

### Если нужно вернуться на 0.88.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.88.0-<архитектура>.exe` со [страницы выпуска 0.88.0](https://github.com/olegius88/keyswitch/releases/tag/v0.88.0). Переносимую копию замените архивом 0.88.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.88.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.88.0.

### Модель

- Модели те же, что в 0.88.0: `context-v3-debe2a593049`, `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.

## English

The settings window on Windows no longer smears its lines while it is scrolled, and no longer flashes white.

### Release files

- `KeySwitch-Setup-0.88.1-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.88.1-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.88.1-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.88.1-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.88.1-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.88.1-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.88.1_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.88.1-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.88.1-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Windows: the lines of the settings pages no longer smear while a page is scrolled. As long as the wheel turned, one line stood repeated down to the lower edge of the window, and the page was drawn to the end only when the wheel stopped.
- Windows: the settings window and its pages come up drawn. The window used to open white for a moment even in the dark scheme, and with the Mica or glass background every page opened for the first time flashed white too.
- Windows: in the dark scheme the names of the columns of the history, the rules and the abbreviations are light on dark. They used to be a white strip with black letters.
- This version changes nothing on Linux and Mac.

### Going back to 0.88.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.88.0-<architecture>.exe` from the [0.88.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.88.0) over it. Replace a portable copy with the 0.88.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.88.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.88.0 archive.

### Model

- The models are the same as in 0.88.0: `context-v3-debe2a593049`, `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
