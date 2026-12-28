# KeySwitch 0.96.4

## Русский

Знак `?` после английского слова больше не превращается в запятую, а `Pause` возвращает именно последнее исправление.

### Файлы выпуска

- `KeySwitch-Setup-0.96.4-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.96.4-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.96.4-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.96.4-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.96.4-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.96.4-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.96.4_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.96.4-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.96.4-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Вопросительный знак после английского слова остаётся: `поставить docker? ` больше не превращается в `поставить docker, ` на пробеле. Запятой знак становится, только когда следующее слово продолжает фразу: `docker, но`.
- `Pause` и отмена возвращают то, что программа изменила последним. Раньше, если она исправила один знак или слово перед последним, `Pause` переводила соседнее слово или только меняла раскладку. Знак, который вы стёрли и набрали снова, программа больше не трогает.
- `$` сразу после скобки остаётся знаком переменной: `count($total)`.
- Telegram: короткое английское слово в кавычках, например `"php"`, сохраняет кавычки и тогда, когда после него идёт русский текст.

### Если нужно вернуться на 0.96.3

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.96.3-<архитектура>.exe` со [страницы выпуска 0.96.3](https://github.com/olegius88/keyswitch/releases/tag/v0.96.3). Переносимую копию замените архивом 0.96.3, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.96.3`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.96.3.

### Модель

- Модели те же, что в 0.96.3: `context-v3-c019a1e1fcb5`, `prefix-v6-f4b3707a914a` и `intent-v1-8bccdf50b028`.
- Закрытый тест: внутри текста не испорчена ни одна из 811 верно набранных строк. Из 805 верных первых слов не испорчено ни одно. Из 805 первых слов, набранных в чужой раскладке, исправлены 802.
- Открытая проверка: из 3600 сообщений разработчиков, набранных без единого переключения раскладки, верно вышли 3315, в 0.96.3 — 3314.

## English

A `?` after an English word no longer turns into a comma, and `Pause` takes back exactly the last correction.

### Release files

- `KeySwitch-Setup-0.96.4-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.96.4-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.96.4-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.96.4-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.96.4-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.96.4-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.96.4_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.96.4-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.96.4-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- The question mark after an English word stays: `поставить docker? ` no longer becomes `поставить docker, ` at the space. It becomes a comma only when the next word goes on with the sentence: `docker, но`.
- `Pause` and undo take back what the program changed last. Where that was a sign alone, or the word before the last one, `Pause` used to convert the word beside it or only switch the layout. A sign you erased and typed again is left alone.
- `$` right after a bracket stays the sign of a variable: `count($total)`.
- Telegram: a short English word in quotes, such as `"php"`, keeps them when Russian text follows it.

### Going back to 0.96.3

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.96.3-<architecture>.exe` from the [0.96.3 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.96.3) over it. Replace a portable copy with the 0.96.3 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.96.3`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.96.3 archive.

### Model

- The models are those of 0.96.3: `context-v3-c019a1e1fcb5`, `prefix-v6-f4b3707a914a` and `intent-v1-8bccdf50b028`.
- The closed test: none of the 811 rows typed right inside a text was spoiled. Of the 805 first words typed right none was. Of the 805 first words typed in the wrong layout 802 were put right.
- The open check: of 3,600 messages of developers typed without a single change of layout 3,315 came out right, 3,314 in 0.96.3.
