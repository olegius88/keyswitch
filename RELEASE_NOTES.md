# KeySwitch 0.83.1

## Русский

Windows: в Telegram и других программах на Qt после раннего переключения в русском слове больше не остаётся латинская буква.

### Файлы выпуска

- `KeySwitch-Setup-0.83.1-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.83.1-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.83.1-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.83.1-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.83.1-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.83.1-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.83.1_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.83.1-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.83.1-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Windows: в программах на Qt (среди них Telegram Desktop) слово, переключённое на первых буквах, больше не сохраняет букву старой раскладки. Если последнюю букву нажать раньше, чем отпущена предыдущая, а замена набирала слово, пока эта клавиша ещё нажата, такая программа принимала повторное нажатие за автоповтор и печатала символ первого нажатия: `rybuf` получалось `книгf`, а `ckjdj` — `слjво`, потому что третья буква этого слова на той же клавише, что и последняя. Теперь такая клавиша отпускается до того, как замена её наберёт, как уже было в X11.

### Если нужно вернуться на 0.83.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.83.0-<архитектура>.exe` со [страницы выпуска 0.83.0](https://github.com/olegius88/keyswitch/releases/tag/v0.83.0).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.83.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.83.0.

### Модель

- Модели те же, что в 0.83.0: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.

## English

Windows: in Telegram and other programs built on Qt a word switched early no longer keeps a Latin letter.

### Release files

- `KeySwitch-Setup-0.83.1-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.83.1-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.83.1-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.83.1-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.83.1-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.83.1-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.83.1_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.83.1-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.83.1-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Windows: in programs built on Qt (Telegram Desktop among them) a word switched on its first letters no longer keeps a letter of the old layout. When its last letter was pressed before the one before it came up, and the replacement typed the word while that key was still down, such a program took the second press for an auto-repeat and typed the character of the first press: `rybuf` came out as `книгf`, and `ckjdj` as `слjво`, whose third letter is on the key of its last one. Such a key is now let go before the replacement types it, as it already was on X11.

### Going back to 0.83.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings and install `KeySwitch-Setup-0.83.0-<architecture>.exe` from [the page of release 0.83.0](https://github.com/olegius88/keyswitch/releases/tag/v0.83.0) over it.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.83.0`, then `sudo apt-mark hold keyswitch` so that the system does not update it again.
- Mac: replace the program with the archive of 0.83.0.

### Model

- The models are those of 0.83.0: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
