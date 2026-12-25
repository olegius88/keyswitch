# KeySwitch 0.90.0

## Русский

Окно настроек в Windows стало плавнее: страницы сменяются без рывков, полосы прокрутки тонкие, а цвет акцента можно выбрать свой.

### Файлы выпуска

- `KeySwitch-Setup-0.90.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.90.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.90.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.90.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.90.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.90.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.90.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.90.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.90.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Windows: страницы окна настроек сменяются плавно, за десятую долю секунды. Раньше новая страница появлялась рывком, а повторный щелчок по открытой вкладке перерисовывал её целиком, и текст на ней дёргался. Если анимация в Windows выключена, страница меняется сразу.
- Windows: вкладка под указателем подсвечивается, а пунктирной рамки после щелчка больше нет. Рамка видна, только когда вы управляете окном с клавиатуры.
- Windows: с фоном Mica или «Стекло» полосы прокрутки стали тонкими и без подложки. В тёмной теме полосы у текстов и длинных списков теперь тёмные, раньше они были белыми.
- Windows: меню у значка возле часов в тёмной теме тоже тёмное.
- Windows: новая настройка «Цвет акцента» на странице «Внешний вид и система»: синий KeySwitch, цвет из параметров Windows или любой другой. По умолчанию цвет прежний.
- На Linux и Mac эта версия ничего не меняет.

### Спасибо

- @Frumkin13 — прислал записи экрана и подробно описал, что в окне настроек дёргается и чего не хватает (#59).

### Если нужно вернуться на 0.89.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.89.0-<архитектура>.exe` со [страницы выпуска 0.89.0](https://github.com/olegius88/keyswitch/releases/tag/v0.89.0). Переносимую копию замените архивом 0.89.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.89.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.89.0.

### Модель

- Модели те же, что в 0.89.0: `context-v3-e606900141be`, `prefix-v6-304155168d4c` и `intent-v1-8bccdf50b028`.

## English

The settings window on Windows is smoother: its pages change without jumps, the scroll bars are thin, and the accent colour can be your own.

### Release files

- `KeySwitch-Setup-0.90.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.90.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.90.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.90.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.90.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.90.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.90.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.90.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.90.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Windows: the pages of the settings window change smoothly, in a tenth of a second. A new page used to jump in, and another click on the open tab painted the whole page anew, so its text twitched. With the animations of Windows turned off a page changes at once.
- Windows: the tab under the pointer is lit, and the dotted frame a click left is gone. A frame shows only while the window is used with the keyboard.
- Windows: with the Mica or glass background the scroll bars are thin and have no strip under them. In the dark scheme the bars of the texts and of the long lists are dark now; they were white.
- Windows: the menu of the icon by the clock is dark in the dark scheme too.
- Windows: a new setting «Цвет акцента» (accent colour) on the page «Внешний вид и система» (look and system): the blue of KeySwitch, the colour chosen in Windows, or any other. The default is the colour as before.
- On Linux and Mac this version changes nothing.

### Thanks

- @Frumkin13 sent recordings of the screen and told in detail what twitched in the settings window and what it lacked (#59).

### Going back to 0.89.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.89.0-<architecture>.exe` from the [0.89.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.89.0) over it. Replace a portable copy with the 0.89.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.89.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.89.0 archive.

### Model

- The models are the same as in 0.89.0: `context-v3-e606900141be`, `prefix-v6-304155168d4c` and `intent-v1-8bccdf50b028`.
