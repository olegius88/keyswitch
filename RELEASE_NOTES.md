# KeySwitch 0.103.0

## Русский

Программа узнаёт больше новых названий, например `vllm`, `jadx` и `esim`, и исправляет короткое русское слово сразу после очистки поля.

### Файлы выпуска

- `KeySwitch-Setup-0.103.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.103.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.103.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.103.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.103.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.103.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.103.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.103.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.103.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Добавлено 18 413 слов с технических страниц, среди них новые названия программ и сервисов. Раньше `поставь vllm` и `купи esim`, набранные в русской раскладке, оставались как `поставь мддь` и `купи уышь`. Из 1548 проверочных фраз с названиями неверно выходят 180, раньше было 202.
- Часть редких названий, например `fzf`, программа ещё не знает.
- Короткое русское слово, набранное в английской раскладке сразу после очистки поля или перестановки курсора, исправляется и перед английским: `по go` и `как go` больше не остаются `gj go` и `rfr go`. Слова `pf` и `yt` в этом месте остаются как набраны: такие буквы пишут и нарочно.

### Если нужно вернуться на 0.102.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.102.0-<архитектура>.exe` со [страницы выпуска 0.102.0](https://github.com/olegius88/keyswitch/releases/tag/v0.102.0). Переносимую копию замените архивом 0.102.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.102.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.102.0.

### Модель

- Модели те же, что в 0.102.0: `context-v3-2f3a4411a062`, `prefix-v6-f4b3707a914a` и `intent-v1-8bccdf50b028`. С новой программой они прошли свой закрытый тест.
- Закрытый тест: верно набранных строк внутри текста 735, не испорчена ни одна. Верных первых слов 732, не испорчено ни одно. Первых слов, набранных в чужой раскладке, 732, исправлено 729.

## English

The program knows more new names, such as `vllm`, `jadx` and `esim`, and puts a short Russian word right just after the field was emptied.

### Release files

- `KeySwitch-Setup-0.103.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.103.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.103.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.103.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.103.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.103.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.103.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.103.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.103.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- 18,413 words of technical pages were added, new names of programs and services among them. `поставь vllm` and `купи esim` typed in the Russian layout used to stay `поставь мддь` and `купи уышь`. Of 1,548 test phrases with names 180 come out wrong; it was 202.
- Some rare names, `fzf` for one, are still unknown to the program.
- A short Russian word typed with the English layout on right after the field was emptied or the caret was moved is put right before an English word too: `по go` and `как go` no longer stay `gj go` and `rfr go`. `pf` and `yt` stay as typed there, for people write these letters on purpose as well.

### Going back to 0.102.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.102.0-<architecture>.exe` from the [0.102.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.102.0) over it. Replace a portable copy with the 0.102.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.102.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.102.0 archive.

### Model

- The models are those of 0.102.0: `context-v3-2f3a4411a062`, `prefix-v6-f4b3707a914a` and `intent-v1-8bccdf50b028`. With the new program they passed a closed test of their own.
- The closed test: of 735 rows typed right inside a text none was spoiled. Of 732 first words typed right none was. Of 732 first words typed in the wrong layout 729 were put right.
