# KeySwitch 0.87.0

## Русский

KeySwitch запускается быстрее и занимает меньше памяти. Слова исправляются так же, как в 0.86.2.

### Файлы выпуска

- `KeySwitch-Setup-0.87.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.87.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.87.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.87.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.87.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.87.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.87.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.87.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.87.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Запуск стал легче для процессора. На Windows 11 он занимает 0,14 секунды работы процессора вместо 2,4, на Mac 2017 года — около 0,04 секунды вместо 2,2, на Linux — 0,9 секунды вместо 3,5.
- Программа занимает меньше памяти: на Windows — 3,5 МБ вместо 23,5, на Mac — 8 МБ вместо 33, на Linux — 32 МБ вместо 54.
- Файлы программы занимают на диске 17 МБ вместо 45, а загрузка стала меньше на 1–3 МБ. Раньше программа при каждом запуске разбирала словари и модели из больших текстовых файлов, теперь она читает готовые таблицы.
- Windows: установщик сам удаляет прежние файлы словарей и моделей. Если вы обновляете переносимую копию вручную, удалите в ней папку `resources` перед распаковкой нового архива: иначе прежние файлы останутся лежать без пользы. Папки `config` и `data` не трогайте.

### Если нужно вернуться на 0.86.2

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.86.2-<архитектура>.exe` со [страницы выпуска 0.86.2](https://github.com/olegius88/keyswitch/releases/tag/v0.86.2). Переносимую копию замените архивом 0.86.2, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.86.2`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.86.2.

### Модель

- Модели те же, что в 0.86.2: `context-v3-7da2fbfacec5`, `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.

## English

KeySwitch starts faster and takes less memory. Words are corrected exactly as in 0.86.2.

### Release files

- `KeySwitch-Setup-0.87.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.87.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.87.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.87.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.87.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.87.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.87.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.87.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.87.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- A start asks less of the processor. On Windows 11 it takes 0.14 seconds of processor time instead of 2.4, on a Mac of 2017 about 0.04 seconds instead of 2.2, and on Linux 0.9 seconds instead of 3.5.
- The program takes less memory: 3.5 MB instead of 23.5 on Windows, 8 MB instead of 33 on a Mac, and 32 MB instead of 54 on Linux.
- The files of the program take 17 MB of the disk instead of 45, and the download is 1 to 3 MB smaller. The program used to work through its dictionaries and models in large text files at every start; now it reads tables made in advance.
- Windows: the installer removes the earlier files of the dictionaries and models by itself. If you update a portable copy by hand, delete its `resources` folder before unpacking the new archive, or the earlier files stay there to no use. Leave the `config` and `data` folders as they are.

### Going back to 0.86.2

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.86.2-<architecture>.exe` from the [0.86.2 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.86.2) over it. Replace a portable copy with the 0.86.2 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.86.2`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.86.2 archive.

### Model

- The models are the same as in 0.86.2: `context-v3-7da2fbfacec5`, `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
