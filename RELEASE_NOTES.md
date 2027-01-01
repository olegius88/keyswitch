# KeySwitch 0.102.0

## Русский

Короткое русское слово перед английским больше не возвращается в латинские буквы: `по go` остаётся `по go`.

### Файлы выпуска

- `KeySwitch-Setup-0.102.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.102.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.102.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.102.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.102.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.102.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.102.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.102.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.102.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Короткое русское слово, набранное в английской раскладке и уже исправленное, остаётся русским, если следующим идёт английское. Раньше `go`, `ok` или `web` возвращали его назад: `по go` и `за go` в начале сообщения выходили как `gj go` и `pf go`. Из 342 таких пар портились 102, теперь 15.
- Почти всё, что осталось, — сочетания букв, которые пишут и нарочно: `ye`, `dj`, `vs`. О них решает модель.
- Английские фразы сохраняют свои слова, как раньше: `open yt and`, `CJ went home`.

### Если нужно вернуться на 0.101.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.101.0-<архитектура>.exe` со [страницы выпуска 0.101.0](https://github.com/olegius88/keyswitch/releases/tag/v0.101.0). Переносимую копию замените архивом 0.101.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.101.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.101.0.

### Модель

- Модели те же, что в 0.101.0: `context-v3-2f3a4411a062`, `prefix-v6-f4b3707a914a` и `intent-v1-8bccdf50b028`. С новой программой они прошли свой закрытый тест.
- Закрытый тест: верно набранных строк внутри текста 743, не испорчена ни одна. Верных первых слов 739, не испорчено ни одно. Первых слов, набранных в чужой раскладке, 739, исправлено 739.

## English

A short Russian word before an English one no longer goes back to Latin letters: `по go` stays `по go`.

### Release files

- `KeySwitch-Setup-0.102.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.102.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.102.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.102.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.102.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.102.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.102.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.102.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.102.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- A short Russian word typed with the English layout on and already put right stays Russian when an English word comes next. `go`, `ok` or `web` used to take it back: `по go` and `за go` at the beginning of a message came out as `gj go` and `pf go`. Of 342 such pairs 102 were spoiled and 15 are now.
- Nearly all that is left are letters people write on purpose as well: `ye`, `dj`, `vs`. The model answers for those.
- English phrases keep their words as before: `open yt and`, `CJ went home`.

### Going back to 0.101.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.101.0-<architecture>.exe` from the [0.101.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.101.0) over it. Replace a portable copy with the 0.101.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.101.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.101.0 archive.

### Model

- The models are those of 0.101.0: `context-v3-2f3a4411a062`, `prefix-v6-f4b3707a914a` and `intent-v1-8bccdf50b028`. With the new program they passed a closed test of their own.
- The closed test: of 743 rows typed right inside a text none was spoiled. Of 739 first words typed right none was. Of 739 first words typed in the wrong layout 739 were put right.
