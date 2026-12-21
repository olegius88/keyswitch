# KeySwitch 0.85.0

## Русский

Переносимая версия для Windows хранит настройки рядом с собой, а окна KeySwitch растут вместе с размером текста Windows.

### Файлы выпуска

- `KeySwitch-Setup-0.85.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.85.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.85.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.85.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.85.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.85.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.85.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.85.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.85.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Windows: программа из переносимого архива хранит настройки и данные рядом с собой, в папках `config` и `data` возле `KeySwitch.exe`, а не в `%APPDATA%\KeySwitch` и `%LOCALAPPDATA%\KeySwitch`. Это включает файл `portable.txt` из архива; установленная программа хранит всё там же, где раньше. При первом запуске переносимая копия копирует к себе настройки и данные из профиля, поэтому настройки прежней переносимой версии не теряются; профиль остаётся как был. Если в папку программы нельзя записывать (например, её распаковали в Program Files), настройки и данные остаются в профиле, а журнал говорит почему.
- Windows: переносимая копия больше не обновляется установщиком: он ставил программу в профиль, и переносимая папка оставалась в стороне. Теперь страница «Обновления» сообщает о новой версии и открывает её выпуск, а архив новой версии распаковывают поверх папки программы, закрыв KeySwitch. Папки `config` и `data` при этом сохраняются.
- Windows: окна KeySwitch растут вместе с размером текста Windows (Параметры → Специальные возможности → Размер текста), а не только с масштабом: окно настроек, редактор правил переключения, подсказки и карточка обучения. Раньше их текст оставался мелким, когда текст Windows становился крупнее. Новый размер текста окно настроек берёт при следующем открытии.
- Windows: окно настроек при крупном масштабе или размере текста помещается на экран. Раньше при масштабе 150 % на экране высотой 1080 точек его низ уходил под панель задач. Теперь окно занимает не больше рабочей области экрана, а страницы прокручиваются.

### Спасибо

- @exviper86 — попросил, чтобы переносимая версия хранила настройки рядом с собой, и масштаб окна для больших мониторов (#90).

### Если нужно вернуться на 0.84.1

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.84.1-<архитектура>.exe` со [страницы выпуска 0.84.1](https://github.com/olegius88/keyswitch/releases/tag/v0.84.1). Переносимую копию замените архивом 0.84.1; она снова будет хранить настройки в профиле.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.84.1`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.84.1.

### Модель

- Модели те же, что в 0.84.1: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.

## English

The portable version for Windows keeps its settings next to itself, and the windows of KeySwitch grow with the text size of Windows.

### Release files

- `KeySwitch-Setup-0.85.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.85.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.85.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.85.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.85.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.85.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.85.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.85.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.85.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Windows: the program from a portable archive keeps its settings and data next to itself, in the `config` and `data` folders beside `KeySwitch.exe`, instead of `%APPDATA%\KeySwitch` and `%LOCALAPPDATA%\KeySwitch`. The `portable.txt` file of the archive turns this on; an installed program keeps everything where it was. On its first start a portable copy copies the settings and data of the profile to itself, so the settings of an earlier portable version are not lost; the profile stays as it was. If the program's folder cannot be written (unpacked into Program Files, for example), the settings and data stay in the profile, and the log says why.
- Windows: a portable copy is no longer updated by the installer, which put the program into the profile and left the portable folder aside. The Updates page now tells of the new version and opens its release, and the archive of the new version is unpacked over the program's folder with KeySwitch closed. The `config` and `data` folders are kept.
- Windows: the windows of KeySwitch grow with the text size of Windows (Settings → Accessibility → Text size), not only with its scale: the settings window, the switching rule editor, the hints and the learning card. Before, their text stayed small when the text of Windows grew. The settings window takes a new text size the next time it opens.
- Windows: the settings window fits the screen at a large scale or text size. Before, at 150 % on a screen 1080 pixels high its bottom went under the taskbar. The window now takes no more than the screen's work area, and the pages scroll.

### Thanks

- @exviper86 asked for the portable version to keep its settings next to itself, and for a window scale on large monitors (#90).

### Going back to 0.84.1

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.84.1-<architecture>.exe` from the [0.84.1 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.84.1) over it. Replace a portable copy with the 0.84.1 archive; it keeps its settings in the profile again.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.84.1`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.84.1 archive.

### Model

- The models are the same as in 0.84.1: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
