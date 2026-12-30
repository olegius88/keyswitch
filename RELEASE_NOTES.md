# KeySwitch 0.96.5

## Русский

Неудачное обновление на Windows больше не оставляет компьютер без KeySwitch.

### Файлы выпуска

- `KeySwitch-Setup-0.96.5-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.96.5-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.96.5-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.96.5-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.96.5-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.96.5-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.96.5_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.96.5-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.96.5-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Windows: новая версия сначала распаковывается рядом с программой и пробно запускается, а прежняя в это время работает. Раньше программа закрывалась сразу, и если антивирус принимал новый `KeySwitch.exe` за вирус и удалял его, KeySwitch пропадал без единого сообщения.
- Windows: если файл исчез уже после замены, установщик возвращает прежнюю версию, запускает её и показывает окно с причиной и кнопкой «Открыть страницу выпуска». Это действует и при обновлении с любой более ранней версии.
- Windows: версию, которая не установилась, программа сама больше не ставит. Что случилось и что делать, написано на странице «Обновления», а следующую версию она попробует как обычно.
- Windows: копия, запущенная не из папки установки, больше не закрывается через полминуты после старта. Она показывает новую версию и открывает её страницу.

### Спасибо

- @SpIvanM — подробно описал в #99, как автообновление после срабатывания Defender оставляет компьютер без программы.

### Если нужно вернуться на 0.96.4

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.96.4-<архитектура>.exe` со [страницы выпуска 0.96.4](https://github.com/olegius88/keyswitch/releases/tag/v0.96.4). Переносимую копию замените архивом 0.96.4, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.96.4`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.96.4.

### Модель

- Модели те же, что в 0.96.4: `context-v3-c019a1e1fcb5`, `prefix-v6-f4b3707a914a` и `intent-v1-8bccdf50b028`. Слова программа исправляет так же, как 0.96.4.

## English

An update that fails on Windows no longer leaves the computer without KeySwitch.

### Release files

- `KeySwitch-Setup-0.96.5-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.96.5-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.96.5-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.96.5-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.96.5-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.96.5-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.96.5_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.96.5-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.96.5-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Windows: a new version is first unpacked beside the program and started for a trial while the old one works. The program used to quit at once, and when an antivirus took the new `KeySwitch.exe` for a virus and removed it, KeySwitch disappeared without a word.
- Windows: if the file disappears after it has taken the place of the old one, the installer brings the previous version back, starts it and shows a window with the reason and a button that opens the release page. This holds for an update from any earlier version too.
- Windows: a version that did not go in is not installed by itself again. The page «Обновления» (Updates) says what happened and what to do, and the next version is tried as usual.
- Windows: a copy started from another folder than the installed one no longer closes half a minute after its start. It shows the new version and opens its page.

### Thanks

- @SpIvanM, who described in #99 how an automatic update left the computer without the program after Defender had stepped in.

### Going back to 0.96.4

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.96.4-<architecture>.exe` from the [0.96.4 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.96.4) over it. Replace a portable copy with the 0.96.4 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.96.4`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.96.4 archive.

### Model

- The models are those of 0.96.4: `context-v3-c019a1e1fcb5`, `prefix-v6-f4b3707a914a` and `intent-v1-8bccdf50b028`. Words are corrected as in 0.96.4.
