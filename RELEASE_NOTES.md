# KeySwitch 0.83.2

## Русский

В Telegram название, вставленное из буфера сразу после кавычки, остаётся в кавычках, а не превращается в `@название`.

### Файлы выпуска

- `KeySwitch-Setup-0.83.2-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.83.2-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.83.2-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.83.2-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.83.2-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.83.2-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.83.2_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.83.2-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.83.2-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Telegram: кавычка в начале слова показывается как «@», чтобы открылся список участников, и вставка из буфера сразу после неё раньше давала `@Война и мир` вместо `"Война и мир"` — кавычку приходилось возвращать руками. Теперь вставка ждёт, пока KeySwitch прочитает буфер: имя пользователя Telegram (латиница, цифры, подчёркивание, без пробелов) оставляет «@» и становится упоминанием, а любой другой текст — название, фраза, русские слова, пустой буфер — сначала возвращает кавычку, и только потом программа получает вставку. Работает для Ctrl+V, Ctrl+Shift+V и Shift+Insert на Windows и в Linux с X11, для Cmd+V и Cmd+Shift+V на Mac. Если держать Ctrl или Cmd дольше двух секунд, вставка уходит сразу, с «@». В сеансе Wayland буфер не читается, и вставка идёт сразу, как раньше. Backspace и кавычка снова, как и раньше, открывают список участников.

### Если нужно вернуться на 0.83.1

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.83.1-<архитектура>.exe` со [страницы выпуска 0.83.1](https://github.com/olegius88/keyswitch/releases/tag/v0.83.1).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.83.1`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.83.1.

### Модель

- Модели те же, что в 0.83.1: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.

## English

In Telegram a title pasted right after a quote stays in quotes instead of turning into `@title`.

### Release files

- `KeySwitch-Setup-0.83.2-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.83.2-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.83.2-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.83.2-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.83.2-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.83.2-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.83.2_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.83.2-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.83.2-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Telegram: the quote at the start of a word shows as «@» so that Telegram opens its list of people, and a paste right after it gave `@Война и мир` where `"Война и мир"` was meant, so the quote had to be put back by hand. Now the paste waits until KeySwitch has read the clipboard: a Telegram username (Latin letters, digits and underscores, no spaces) keeps the «@» and makes a mention, any other text (a title, a phrase, Russian words, an empty clipboard) gets the quote back first, and then the program gets the paste. For Ctrl+V, Ctrl+Shift+V and Shift+Insert on Windows and Linux with X11, Cmd+V and Cmd+Shift+V on a Mac. Ctrl or Cmd held for longer than two seconds lets the paste go at once, with the «@». In a Wayland session the clipboard cannot be read, and the paste goes in at once, as before. Backspace and the quote again still open the list of people.

### Going back to 0.83.1

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings and install `KeySwitch-Setup-0.83.1-<architecture>.exe` from the [0.83.1 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.83.1) over it.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.83.1`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.83.1 archive.

### Model

- The models are the same as in 0.83.1: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
