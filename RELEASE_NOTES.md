# KeySwitch 0.99.0

## Русский

Описки в русских словах исправляются почти вдвое чаще: теперь и чужая буква вместо нужной, и две ошибки в длинном слове. Верно набранные слова портятся не чаще, чем раньше.

### Файлы выпуска

- `KeySwitch-Setup-0.99.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.99.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.99.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.99.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.99.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.99.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.99.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.99.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.99.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Исправляется любая буква, набранная вместо нужной, а не только соседняя клавиша: `компьюцер` становится `компьютер`, `телевигор` — `телевизор`.
- Исправляются ошибки на слух: `пробавали` становится `пробовали`, `ненавидить` — `ненавидеть`.
- В слове от шести букв исправляются и две описки сразу: `програмиорвание` становится `программирование`.
- Слова из трёх и четырёх букв исправляются с любой опиской, если имелось в виду очень частое слово: `чтр` становится `что`.
- Из 7399 настоящих описок и ошибок, собранных в открытых наборах, программа исправляет 3034, в 0.98.0 было 1653. Не в то слово превращаются 3,1 % исправленных, было 4,4 %.
- Верно набранных слов портится не больше: на 3,8 млн слов новостей, страниц, форума и комментариев 135 ложных исправлений, было 147.
- Пробел, нажатый на букву раньше или позже, чаще встаёт на место: из 1500 таких предложений верно выходят 506, было 470.
- Форма, которую пишут во многих текстах, и форма, одинаково близкая к двум словам, теперь остаются как набраны. Поэтому 129 из прежних 1653 исправлений программа больше не делает.
- Ненужное исправление по-прежнему отменяет `Pause` сразу после слова: оно вернётся как набрано, и больше программа его не тронет.
- Windows и Linux (Wayland): если перехват клавиатуры не запустился с первого раза и сразу запущен снова, программа больше не принимает его за остановленный.

### Если нужно вернуться на 0.98.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.98.0-<архитектура>.exe` со [страницы выпуска 0.98.0](https://github.com/olegius88/keyswitch/releases/tag/v0.98.0). Переносимую копию замените архивом 0.98.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.98.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.98.0.

### Модель

- Модели те же, что в 0.98.0: `context-v3-cf32c9325d1f`, `prefix-v6-f4b3707a914a` и `intent-v1-8bccdf50b028`. Раскладка исправляется так же.
- Закрытый тест пройден заново на программе 0.99.0: внутри текста не испорчена ни одна из 775 верно набранных строк. Из 773 верных первых слов не испорчено ни одно. Из 773 первых слов, набранных в чужой раскладке, исправлены 768.
- Список русских слов собран заново. Слова в нём взвешены по страницам FineWeb2 (ODC-By 1.0), субтитрам OpenSubtitles 2018 (OPUS, http://www.opensubtitles.org/) и сообщениям ru.stackoverflow.com (CC BY-SA 4.0).

## English

Slips in Russian words are put right almost twice as often: a wrong letter in place of the right one now, and two slips in a long word. Words typed right are spoiled no more often than before.

### Release files

- `KeySwitch-Setup-0.99.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.99.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.99.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.99.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.99.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.99.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.99.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.99.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.99.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Any letter typed for the one meant is put right, not only the key beside it: `компьюцер` becomes `компьютер`, `телевигор` `телевизор`.
- Misspellings by ear are put right: `пробавали` becomes `пробовали`, `ненавидить` `ненавидеть`.
- In a word of six letters or more two slips are put right at once: `програмиорвание` becomes `программирование`.
- Words of three and four letters are put right with any slip where a very common word was meant: `чтр` becomes `что`.
- Of 7,399 real slips and misspellings in open collections 3,034 are put right, 1,653 in 0.98.0. 3.1 % of the words put right become a word not meant, 4.4 % before.
- No more words typed right are spoiled: in 3.8 million words of news, web pages, a forum and comments 135 are changed wrongly, 147 before.
- A space typed a letter too soon or too late is put back in its place more often: of 1,500 such sentences 506 come out right, 470 before.
- A form that many texts write, and one that lies as near to two words, are left as typed now. So 129 of the 1,653 corrections of before are no longer made.
- `Pause` right after the word still takes back a correction you did not want: the word returns as typed, and the program leaves it alone from then on.
- Windows and Linux (Wayland): when the keyboard hook did not start at first and is started again at once, the program no longer takes it for stopped.

### Going back to 0.98.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.98.0-<architecture>.exe` from the [0.98.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.98.0) over it. Replace a portable copy with the 0.98.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.98.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.98.0 archive.

### Model

- The same models as in 0.98.0: `context-v3-cf32c9325d1f`, `prefix-v6-f4b3707a914a` and `intent-v1-8bccdf50b028`. The layout is corrected the same way.
- The closed test, passed again by the program of 0.99.0: none of the 775 rows typed right inside a text was spoiled. Of the 773 first words typed right none was. Of the 773 first words typed in the wrong layout 768 were put right.
- The list of Russian words is made anew. Its words are weighed by the pages of FineWeb2 (ODC-By 1.0), the subtitles of OpenSubtitles 2018 (OPUS, http://www.opensubtitles.org/) and the posts of ru.stackoverflow.com (CC BY-SA 4.0).
