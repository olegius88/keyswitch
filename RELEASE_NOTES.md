# KeySwitch 0.95.0

## Русский

После английского слова в русской фразе раскладка сама возвращается на русскую.

### Файлы выпуска

- `KeySwitch-Setup-0.95.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.95.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.95.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.95.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.95.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.95.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.95.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.95.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.95.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Английская раскладка включается только для самого английского слова. Раньше после `docker` в `поставь docker на сервер` она так и оставалась, слово `на` начиналось как `yf` и исправлялось на ходу. Теперь после пробела снова русская, и `на` печатается верно с первой буквы.
- Английская остаётся там, где она нужнее: после слов, за которыми часто идёт ещё одно английское (`Visual Studio`, `Google Chrome`), в начале строки, в английском предложении и везде, где вы выбрали раскладку сами.
- Если за английским словом идёт второе, не из таких пар, оно чаще, чем раньше, начнётся русскими буквами и исправится во время набора.
- Возврат можно отключить: «Возвращать русскую раскладку после английского слова» в настройках автокоррекции.
- Отмена исправления возвращает слово вместе с его запятой: `в docker, ` становится `в вщслук, `. Раньше вместо запятой появлялся вопросительный знак.
- Русские слова и цены после английского слова в русской фразе больше не портятся: `docker НОВЫХ` выходило `docker YJDS{`, а `docker 500,00 руб` — `docker 500?00 he,`.
- Имена и другие слова, которых нет в словаре, переводятся вместе со следующим словом: `Дашу видел` в английской раскладке выходило `Lfie видел`. Заметнее всего это было на Windows и macOS.
- Редкие слова больше не остаются английскими буквами из-за последней: `аукштайтских` выходило `ferinfqncrb[`, а `движ` — `ldb;`.
- Linux, GNOME и Cinnamon в сеансе X11: буква, набранная во время смены раскладки, больше не повторяется. Раньше `server` мог выйти как `seeerver`.

### Если нужно вернуться на 0.94.1

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.94.1-<архитектура>.exe` со [страницы выпуска 0.94.1](https://github.com/olegius88/keyswitch/releases/tag/v0.94.1). Переносимую копию замените архивом 0.94.1, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.94.1`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.94.1.

### Модель

- Модели прежние: `context-v3-c019a1e1fcb5`, `prefix-v6-29042135167d` и `intent-v1-8bccdf50b028`. Изменилась сама программа, поэтому закрытый тест прочитан заново, на новых текстах. Первый вариант программы испортил на таком тесте одну верную строку из 849 и не вышел; этот проверен на другом.
- Закрытый тест: строк — 1651, из них верно набранных — 827. Ни одна из них не испорчена, ни внутри текста, ни в первом слове; все 824 первых слова, набранных в чужой раскладке, исправлены.
- Открытая проверка: 3600 сообщений разработчиков набраны без единого переключения раскладки. Верно вышли 3326, в 0.94.1 — 3322. Клавиш, нажатых при неверных буквах на экране, стало на 17 % меньше: 14 686 вместо 17 602.

## English

After an English word in a Russian phrase the Russian layout comes back by itself.

### Release files

- `KeySwitch-Setup-0.95.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.95.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.95.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.95.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.95.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.95.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.95.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.95.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.95.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- The English layout is on for the English word alone. It used to stay on after `docker` in `поставь docker на сервер`, so `на` began as `yf` and was put right a moment later. Now the Russian layout is back at the space, and `на` is right from its first letter.
- The English layout stays where it is wanted more: after words that another English one often follows (`Visual Studio`, `Google Chrome`), at the start of a line, in an English sentence, and wherever you picked the layout yourself.
- A second English word after one that is not of such a pair begins in Russian letters more often than before, and is put right while you type it.
- It can be turned off: «Возвращать русскую раскладку после английского слова» among the autocorrection settings.
- Undo gives a word back with its comma: `в docker, ` becomes `в вщслук, `. A question mark used to appear in place of the comma.
- Russian words and prices after an English word in a Russian phrase are no longer spoiled: `docker НОВЫХ` came out as `docker YJDS{`, and `docker 500,00 руб` as `docker 500?00 he,`.
- Names and other words no dictionary holds go into the right layout with the word after them: `Дашу видел` typed in the English layout came out as `Lfie видел`. Windows and macOS felt it most.
- Rare words no longer stay in English letters because of their last one: `аукштайтских` came out as `ferinfqncrb[`, and `движ` as `ldb;`.
- Linux, GNOME and Cinnamon in an X11 session: a letter typed while the layout changes no longer repeats. `server` could come out as `seeerver` before.

### Going back to 0.94.1

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.94.1-<architecture>.exe` from the [0.94.1 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.94.1) over it. Replace a portable copy with the 0.94.1 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.94.1`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.94.1 archive.

### Model

- The models are the same: `context-v3-c019a1e1fcb5`, `prefix-v6-29042135167d` and `intent-v1-8bccdf50b028`. The program itself has changed, so the closed test was read again, on new texts. The first version of the program spoiled one right row of 849 on such a test and was not released; this one was read on another.
- The closed test: 1651 rows, 827 of them typed right. None was spoiled, neither inside a text nor in its first word; all 824 first words typed in the wrong layout were put right.
- The open check: 3,600 messages of developers typed without a single change of layout. 3,326 came out right, 3,322 in 0.94.1. Keys pressed while wrong letters stood on the screen are 17 % fewer: 14,686 instead of 17,602.
