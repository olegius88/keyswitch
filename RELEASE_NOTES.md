# KeySwitch 0.93.1

## Русский

Настройки, правила и буфер обмена больше не теряются, когда файл или буфер на миг занят другой программой. Выпуск только с исправлениями: слова исправляются так же, как в 0.93.0.

### Файлы выпуска

- `KeySwitch-Setup-0.93.1-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.93.1-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.93.1-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.93.1-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.93.1-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.93.1-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.93.1_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.93.1-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.93.1-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Настройки не сбрасываются, если при запуске KeySwitch их файл занят другой программой: антивирусом, резервным копированием, облачной папкой. Раньше первое же изменение настройки записывало вместо файла настройки по умолчанию: пропадали исключения и клавиши, а выключенная программа снова включалась. Теперь файл читается, как только освободится, обычно за четверть секунды. До этого автоматическое переключение выключено. С правилами, личными словами и сокращениями так же.
- Настройка или правило, которые не удалось записать в файл, записываются позже сами. Раньше удалённое в такой момент правило возвращалось после перезапуска, а настройка — к прежнему значению.
- Windows: команда для выделенного текста берёт только то, что скопировало окно, в котором вы работаете. Если другая программа в тот же миг клала в буфер обмена свой текст, он попадал на место выделенного и пропадал из буфера.
- Windows: скопированное, пока KeySwitch возвращает буфер обмена после вставки сокращения, остаётся в буфере. Раньше его могло заменить прежнее содержимое.
- Windows: если буфер обмена не принял текст сокращения, сокращение остаётся в поле, а в буфер возвращается прежнее. Раньше сокращение стиралось, а вместо него ничего не вставлялось.
- Windows: в TeamViewer и других окнах удалённого управления Shift не остаётся нажатым, если щёлкнуть мышью, пока программа снова выделяет переведённый текст.
- Mac: если обновление не удалось установить, KeySwitch продолжает работать. Раньше он мог показывать, что включён, и ничего не исправлять до перезапуска.
- Linux: `keyswitch --headless` сообщает, что не смог прочитать модели, а не зависает.

### Если нужно вернуться на 0.93.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.93.0-<архитектура>.exe` со [страницы выпуска 0.93.0](https://github.com/olegius88/keyswitch/releases/tag/v0.93.0). Переносимую копию замените архивом 0.93.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.93.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.93.0.

### Модель

- Модели те же, что в 0.93.0: `context-v3-c019a1e1fcb5`, `prefix-v6-304155168d4c` и `intent-v1-8bccdf50b028`. Слова исправляются так же.

## English

Settings, rules and the clipboard are no longer lost when another program holds the file or the clipboard for a moment. This release only fixes: words are corrected as in 0.93.0.

### Release files

- `KeySwitch-Setup-0.93.1-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.93.1-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.93.1-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.93.1-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.93.1-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.93.1-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.93.1_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.93.1-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.93.1-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Settings are not reset when another program holds their file as KeySwitch starts: an antivirus, a backup, a cloud folder. The first change of a setting used to write the defaults in place of the file: exclusions and keys were gone, and a program turned off was on again. The file is now read as soon as it is free, within a quarter of a second as a rule, and the automatic switching stays off until then. The same goes for rules, personal words and abbreviations.
- A setting or a rule that could not be written to its file is written later by itself. A rule removed at such a moment used to come back after a restart, and a setting went back to its old value.
- Windows: a command for the selected text takes only what the window you work in has copied. When another program put a text of its own on the clipboard at that very moment, it took the place of the selection and was gone from the clipboard.
- Windows: what is copied while KeySwitch gives the clipboard back after an abbreviation stays there. The earlier content could take its place.
- Windows: when the clipboard does not take the text of an abbreviation, the abbreviation stays in the field and what was on the clipboard goes back. The abbreviation used to be erased with nothing in its place.
- Windows: in TeamViewer and other windows that show another computer, Shift does not stay down after a click while the program selects the converted text again.
- Mac: KeySwitch goes on working when an update could not be installed. It could say that it was on and correct nothing until it was restarted.
- Linux: `keyswitch --headless` says that it could not read its models instead of waiting for ever.

### Going back to 0.93.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.93.0-<architecture>.exe` from the [0.93.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.93.0) over it. Replace a portable copy with the 0.93.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.93.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.93.0 archive.

### Model

- The models are the same as in 0.93.0: `context-v3-c019a1e1fcb5`, `prefix-v6-304155168d4c` and `intent-v1-8bccdf50b028`. Words are corrected the same way.
