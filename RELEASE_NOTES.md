# KeySwitch 0.96.0

## Русский

Английские цитаты в Telegram сохраняют кавычки, а слова заглавными исправляются раньше.

### Файлы выпуска

- `KeySwitch-Setup-0.96.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.96.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.96.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.96.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.96.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.96.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.96.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.96.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.96.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Telegram: английская цитата, набранная в русской раскладке, сохраняет кавычки. Раньше `"Power Style".` выходило как `@Power Style@.`, а `"docker".` — как `@docker@.`: первую кавычку программа принимала за начало упоминания. Теперь после пробела на место возвращаются обе. Упоминания вроде `@john` работают как раньше.
- Слова заглавными (`SELECT`, `CPU`, `CSS`) намного чаще исправляются уже на третьей или четвёртой букве, а не после пробела.
- Имена с двумя заглавными в начале, такие как `QString` и `QWidget`, программа тоже узнаёт по первым буквам.
- Двоеточие и точка с запятой после английского слова верны сразу. Раньше `docker:` до следующего пробела стояло как `docker^`.

### Если нужно вернуться на 0.95.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.95.0-<архитектура>.exe` со [страницы выпуска 0.95.0](https://github.com/olegius88/keyswitch/releases/tag/v0.95.0). Переносимую копию замените архивом 0.95.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.95.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.95.0.

### Модель

- Новая модель начала слова `prefix-v6-f4b3707a914a`; `context-v3-c019a1e1fcb5` и `intent-v1-8bccdf50b028` прежние.
- Закрытый тест: внутри текста не испорчена ни одна из 864 верно набранных строк. Из 858 верных первых слов испорчено одно, столько же и с моделями 0.95.0. Из 858 первых слов, набранных в чужой раскладке, исправлены 854.
- Открытая проверка: 3600 сообщений разработчиков набраны без единого переключения раскладки. Верно вышли 3314, в 0.95.0 — 3306. Клавиш, нажатых при неверных буквах на экране, стало на 3 % меньше: 14 325 вместо 14 779. Числа 0.95.0 отличаются от прежних заметок: кавычка перед английским словом теперь набирается в проверке так, как её набирают люди.

## English

English quotations in Telegram keep their quotes, and words in capitals are put right earlier.

### Release files

- `KeySwitch-Setup-0.96.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.96.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.96.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.96.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.96.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.96.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.96.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.96.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.96.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Telegram: an English quotation typed in the Russian layout keeps its quotes. `"Power Style".` used to come out as `@Power Style@.` and `"docker".` as `@docker@.`: the program took the first quote for the start of a mention. Now both come back after the space. Mentions such as `@john` work as before.
- Words in capitals (`SELECT`, `CPU`, `CSS`) are put right at their third or fourth letter far more often, not after the space.
- Names with two capitals at their start, such as `QString` and `QWidget`, are known by their first letters too.
- A colon and a semicolon after an English word are right at once. `docker:` used to stand as `docker^` until the next space.

### Going back to 0.95.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.95.0-<architecture>.exe` from the [0.95.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.95.0) over it. Replace a portable copy with the 0.95.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.95.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.95.0 archive.

### Model

- A new model of the beginnings of words, `prefix-v6-f4b3707a914a`; `context-v3-c019a1e1fcb5` and `intent-v1-8bccdf50b028` are the same.
- The closed test: none of the 864 rows typed right inside a text was spoiled. Of the 858 first words typed right one was, as with the models of 0.95.0. Of the 858 first words typed in the wrong layout 854 were put right.
- The open check: 3,600 messages of developers typed without a single change of layout. 3,314 came out right, 3,306 in 0.95.0. Keys pressed while wrong letters stood on the screen are 3 % fewer: 14,325 instead of 14,779. The numbers of 0.95.0 differ from its own notes: the check now types the quote before an English word as people do.
