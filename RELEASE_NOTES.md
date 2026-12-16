# KeySwitch 0.82.3

## Русский

Слова рядом с аббревиатурами латиницей больше не откатываются, журнал стал подробнее.

### Файлы выпуска

- `KeySwitch-Setup-0.82.3-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.82.3-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.82.3-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.82.3-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.82.3-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.82.3-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.82.3_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.82.3-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.82.3-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Слово, переведённое на русский, остаётся русским перед аббревиатурой латиницей. `не`, набранное в английской раскладке, и следом `API` или `PR` в русской раскладке, на которую программа переключила, превращались в `yt API`: программа заново спрашивала модель о `не`, та сомневалась, и оба слова возвращались в английскую раскладку.
- Аббревиатура, набранная в русской раскладке и переведённая в латиницу посреди фразы, больше не откатывается, когда следующее слово переводится обратно, если модель по-прежнему считает латинское прочтение более вероятным: `не HK а` больше не становится `не РЛ а`.
- Журнал: когда в поле не то, что программа ожидала, запись `field_contradiction` показывает слово и текст вокруг курсора. Так можно разобрать случаи, когда в русском слове после переключения остаются латинские буквы.

### Если нужно вернуться на 0.82.2

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.82.2-<архитектура>.exe` со [страницы выпуска 0.82.2](https://github.com/olegius88/keyswitch/releases/tag/v0.82.2).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.82.2`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.82.2.

### Модель

- Модели те же, что в 0.82.2: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.

## English

Words next to abbreviations in Latin capitals no longer go back, and the log tells more.

### Release files

- `KeySwitch-Setup-0.82.3-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.82.3-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.82.3-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.82.3-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.82.3-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.82.3-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.82.3_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.82.3-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.82.3-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- A word converted into Russian stays before an abbreviation in Latin capitals. `не` typed in the English layout and then `API` or `PR` in the Russian layout the program switched to became `yt API`: the program asked the model about `не` again, the model doubted, and both words went back to the English layout.
- An abbreviation typed in the Russian layout and converted into Latin capitals inside a phrase no longer goes back when the next word is converted the other way, as long as the model still finds the Latin reading the likelier one: `не HK а` no longer becomes `не РЛ а`.
- The log: when the field holds other text than the program expected, the `field_contradiction` record shows the word and the text around the caret. This lets cases be sorted out where a Russian word keeps Latin letters after the layout was switched.

### Going back to 0.82.2

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings and install `KeySwitch-Setup-0.82.2-<architecture>.exe` from [the page of release 0.82.2](https://github.com/olegius88/keyswitch/releases/tag/v0.82.2) over it.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.82.2`, then `sudo apt-mark hold keyswitch` so that the system does not update it again.
- Mac: replace the program with the archive of 0.82.2.

### Model

- The models are those of 0.82.2: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
