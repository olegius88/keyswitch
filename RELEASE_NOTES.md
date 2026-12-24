# KeySwitch 0.88.2

## Русский

Окно настроек с фоном Mica или «Стекло» пропускает фон целиком: его видно и через карточки, и через кнопки.

### Файлы выпуска

- `KeySwitch-Setup-0.88.2-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.88.2-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.88.2-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.88.2-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.88.2-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.88.2-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.88.2_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.88.2-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.88.2-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Windows: с фоном Mica или «Стекло» окно настроек пропускает фон и через карточки, кнопки, поля, списки и таблицы. Раньше они лежали поверх него глухими плитами, а кнопки и поля были в светлых рамках. Теперь у кнопок и полей скруглённые углы, кнопка под мышью подсвечивается, текст остался чётким, а серые подписи на «Стекле» стали заметнее. Сплошной фон выглядит как раньше. Фон выбирается на странице «Внешний вид и система» в строке «Фон окна», для него нужна Windows 11 22H2 или новее.
- Windows: стрелки у чисел в настройках меняют число в ту сторону, куда показывают. Начиная с 0.70.0 верхняя уменьшала его, а нижняя увеличивала.
- Windows: второй из двух быстрых щелчков по флажку в настройках больше не теряется.
- На Linux и Mac эта версия ничего не меняет.

### Если нужно вернуться на 0.88.1

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.88.1-<архитектура>.exe` со [страницы выпуска 0.88.1](https://github.com/olegius88/keyswitch/releases/tag/v0.88.1). Переносимую копию замените архивом 0.88.1, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.88.1`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.88.1.

### Модель

- Модели те же, что в 0.88.1: `context-v3-debe2a593049`, `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.

## English

The settings window with the Mica or glass background lets the background through all of it: through its cards and its buttons too.

### Release files

- `KeySwitch-Setup-0.88.2-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.88.2-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.88.2-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.88.2-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.88.2-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.88.2-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.88.2_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.88.2-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.88.2-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Windows: with the Mica or glass background the settings window lets the background through its cards, buttons, fields, lists and tables too. They used to lie over it as solid slabs, the buttons and the fields in light frames. The buttons and the fields have round corners now, a button is lit under the pointer, the text stays sharp, and the grey text is stronger over glass. The plain background looks as before. The background is chosen on the page «Внешний вид и система» (look and system), in the row «Фон окна» (window background), and needs Windows 11 22H2 or newer.
- Windows: the arrows of a number in the settings change it the way they point. Since 0.70.0 the upper one lowered it and the lower one raised it.
- Windows: the second of two quick clicks on a check box in the settings is no longer lost.
- This version changes nothing on Linux and Mac.

### Going back to 0.88.1

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.88.1-<architecture>.exe` from the [0.88.1 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.88.1) over it. Replace a portable copy with the 0.88.1 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.88.1`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.88.1 archive.

### Model

- The models are the same as in 0.88.1: `context-v3-debe2a593049`, `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
