# KeySwitch 0.92.0

## Русский

Если печатать быстро, слова в чужой раскладке теперь исправляются так же хорошо, как при медленном наборе. Одиночные английские буквы, пути и стрелки тоже выходят правильно чаще.

### Файлы выпуска

- `KeySwitch-Setup-0.92.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.92.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.92.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.92.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.92.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.92.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.92.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.92.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.92.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Быстрый набор больше не мешает исправлению. Программа ждёт, пока вы отпустите клавиши, и раньше следующий знак или слово отменяли исправление: `map()` со скобками под одним Shift оставалось `ьфз()`. Теперь набранное за это время исправляется вместе со словом: `метод map() и вот`, `метод console.log(), и вот`.
- Одиночная английская буква, набранная в русской раскладке, исправляется чаще: `для массива из т элементов` становится `для массива из n элементов`, `строка кончается на \т` — `строка кончается на \n`. Русские сокращения остаются: `и т. д.`, `г. Москва`, `5 м`, а после английского слова `ставим docker, т. к. он проще` больше не превращается в `n. r.`.
- Путь от корня сохраняет первую черту, какими бы ни были папки: `лежит в /etc/hosts`, а не `.etc/hosts`.
- Стрелки, сравнения и скобки, набранные в русской раскладке, исправляются, а раскладка остаётся русской: `Настройки -Ю Вид` становится `Настройки -> Вид`, `ключ =Ю значение` — `ключ => значение`, `пустой ХЪ` — `пустой {}`.
- После английского слова правильно выходят смайлик, запятая перед числом и запятая перед одной русской буквой: `вышло в Telegram :) смотри`, `порты docker 80, 443`, `поставь docker, и nginx`. Точка с запятой после скобки тоже: `JSON.parse();`.
- Закрывающая кавычка у цитаты из нескольких слов остаётся кавычкой: `"работа с CSS".` больше не кончается на `@.`.
- Русское слово в начале сообщения не меняется вместе с английским после него: `чем SSH лучше` раньше выходило `xtv SSH лучше`.
- Mac: исправление, в котором есть и английские, и русские буквы, выходит целиком. Раньше программа меняла раскладку быстрее, чем это замечало поле ввода, и английская буква перед русским словом оставалась русской.

### Если нужно вернуться на 0.91.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.91.0-<архитектура>.exe` со [страницы выпуска 0.91.0](https://github.com/olegius88/keyswitch/releases/tag/v0.91.0). Переносимую копию замените архивом 0.91.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.91.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.91.0.

### Модель

- Новая контекстная модель: `context-v3-d4f6bd55f352`. Остальные прежние: `prefix-v6-304155168d4c` и `intent-v1-8bccdf50b028`.
- Закрытый тест: 1690 строк, 848 из них набраны верно. Ни одна из них не испорчена, ни внутри текста, ни в первом слове; исправлено 839 из 842 первых слов, набранных в чужой раскладке. В сообщениях разработчиков с забытым переключением верно вышли 1444 из 1526, у прежней модели — 1437.
- Открытая проверка: 2400 сообщений разработчиков набраны без единого переключения раскладки. При медленном наборе на Windows верно вышли 2085, в 0.91.0 — 2000. При быстром, когда три клавиши из пяти нажаты раньше, чем отпущена предыдущая, — 2082, в 0.91.0 — 1857. Проверка строже прошлой: Shift теперь держится, как рукой, поэтому число для 0.91.0 меньше, чем в её заметках. В Linux (X11) слово прямо перед Enter программа не исправляет, а сообщения кончались им: верно вышли 1546 при медленном наборе и 1530 при быстром, в 0.91.0 — 1495 и 1365.
- Одиночные английские буквы в других сообщениях разработчиков: из 4082 вернулись 1759, в 0.91.0 — 1331.

## English

Typed fast, words of the wrong layout are corrected as well as typed slowly now. Single English letters, paths and arrows come out right more often too.

### Release files

- `KeySwitch-Setup-0.92.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.92.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.92.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.92.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.92.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.92.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.92.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.92.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.92.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Fast typing no longer gets in the way of a correction. The program waits until the keys are up, and the next sign or word used to drop the correction: `map()`, both brackets under one Shift, stayed `ьфз()`. What is typed meanwhile is corrected with the word now: `метод map() и вот`, `метод console.log(), и вот`.
- A single English letter typed in the Russian layout is corrected more often: `для массива из т элементов` becomes `для массива из n элементов`, and `строка кончается на \т` becomes `строка кончается на \n`. Russian abbreviations stay: `и т. д.`, `г. Москва`, `5 м`, and after an English word `ставим docker, т. к. он проще` no longer turns into `n. r.`.
- A path from the root keeps its first slash whatever its folders: `лежит в /etc/hosts`, not `.etc/hosts`.
- Arrows, comparisons and brackets typed in the Russian layout are corrected, and the layout stays Russian: `Настройки -Ю Вид` becomes `Настройки -> Вид`, `ключ =Ю значение` becomes `ключ => значение`, and `пустой ХЪ` becomes `пустой {}`.
- After an English word a smile, a comma before a number and a comma before a single Russian letter come out right: `вышло в Telegram :) смотри`, `порты docker 80, 443`, `поставь docker, и nginx`. So does a semicolon after a bracket: `JSON.parse();`.
- The quote that closes a quotation of several words stays a quote: `"работа с CSS".` no longer ends in `@.`.
- A Russian word at the start of a message does not change with the English one after it: `чем SSH лучше` used to come out as `xtv SSH лучше`.
- Mac: a correction that has both English and Russian letters comes out whole. The program used to change the layout faster than the text field noticed, and an English letter before a Russian word stayed Russian.

### Going back to 0.91.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.91.0-<architecture>.exe` from the [0.91.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.91.0) over it. Replace a portable copy with the 0.91.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.91.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.91.0 archive.

### Model

- A new context model: `context-v3-d4f6bd55f352`. The others are as before: `prefix-v6-304155168d4c` and `intent-v1-8bccdf50b028`.
- The sealed test: 1690 rows, 848 of them typed right. None was spoiled, neither inside a text nor in its first word; 839 of 842 first words typed in the other layout came back. Of the messages of developers with a forgotten switch 1444 of 1526 came out right, 1437 with the previous model.
- An open check: 2400 messages of developers were typed without a single change of layout. Typed slowly on Windows, 2085 came out right, 2000 with 0.91.0. Typed fast, with three keys in five pressed before the one before is up, 2082 did, 1857 with 0.91.0. The check is stricter than the last one: Shift is held as by a hand now, so the figure for 0.91.0 is lower than in its notes. On Linux (X11) the program does not correct a word right before Enter, and the messages ended in it: 1546 came out right typed slowly and 1530 typed fast, 1495 and 1365 with 0.91.0.
- Single English letters in other messages of developers: 1759 of 4082 came back, 1331 with 0.91.0.
