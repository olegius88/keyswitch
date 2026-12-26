# KeySwitch 0.93.0

## Русский

Слова через дефис исправляются прямо во время набора, короткие английские слова возвращаются чаще, а указатель мыши больше не закрывает строку, в которой вы печатаете.

### Файлы выпуска

- `KeySwitch-Setup-0.93.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.93.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.93.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.93.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.93.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.93.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.93.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.93.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.93.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Слово через дефис исправляется сразу, а не после пробела. Раньше `qr-реализации`, набранное в русской раскладке, стояло на экране как `йк-реализации`, пока вы не допечатаете его до конца. Теперь часть до дефиса исправляется на самом дефисе, а раскладка дальше выбирается по тому, что обычно идёт за такой частью: русская после `php` и `callback` (`php-код`, `callback-ов`), английская после `wi` и `justify` (`Wi-Fi`, `justify-content`). Русские слова с дефисом (`что-то`, `по-русски`) остаются как были.
- Короткие английские слова, которые в русской раскладке складываются в русские, возвращаются чаще: `открой папку в МЫ Code` становится `открой папку в VS Code`, `рядом с учу лежит файл` — `рядом с exe лежит файл`, `компонент на мгу` — `компонент на vue`. Русские слова остаются: `вчера мы пришли`, `учу английский`, `МГУ`.
- Указатель мыши больше не закрывает набираемый текст. Когда текст доходит до указателя, программа отодвигает его чуть выше строки, а у верхнего края экрана — под неё. Пока вы двигаете мышь или держите её кнопку, указатель не трогается. Работает в Windows, macOS и Linux X11, в Wayland — нет. В Linux указатель остаётся на месте и в Chrome, VS Code и других программах на Chromium: они не сообщают, где стоит курсор. Выключается в настройках: «Убирать указатель мыши со строки набора».
- Telegram: кавычки у цитаты остаются кавычками. `скажи "docker" тут` выходило `скажи @docker@ тут`, а `"qr-код"` — `@qr-код"`. Упоминания `@john` работают как раньше.
- Английские имена из буквы и цифр исправляются чаще: `таблица е1` становится `таблица t1`, `нажать А5` — `нажать F5`. Русские остаются: `витамин В12`, `в 2020г.`.
- Слова в скобках и знаки кода выходят правильно: `хсщвуъ` становится `[code]`, `;1` — `$1`, а `docker LNK2019^` — `docker LNK2019:`.
- После английского слова `ещё` больше не портится: `docker ещё раз` выходило `` docker to` hfp ``.
- Верно набранное слово не меняется из-за буквы перед ним: `IoC в WPF` выходило `IoC в ЦЗА`.
- Windows: окно настроек растягивается без мигания, а описание настройки не заходит под поле рядом с ней.

### Если нужно вернуться на 0.92.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.92.0-<архитектура>.exe` со [страницы выпуска 0.92.0](https://github.com/olegius88/keyswitch/releases/tag/v0.92.0). Переносимую копию замените архивом 0.92.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.92.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.92.0.

### Модель

- Новая контекстная модель: `context-v3-c019a1e1fcb5`. Остальные прежние: `prefix-v6-304155168d4c` и `intent-v1-8bccdf50b028`.
- Закрытый тест: 1677 строк, 841 из них набраны верно. Ни одна из них не испорчена, ни внутри текста, ни в первом слове; исправлено 835 из 836 первых слов, набранных в чужой раскладке. В сообщениях разработчиков с забытым переключением верно вышли 1446 из 1512, у прежней модели — 1443.
- Открытая проверка: 2400 сообщений разработчиков набраны без единого переключения раскладки. На Windows при медленном наборе верно вышли 2123, при быстром — 2119; в 0.92.0 — 2085 и 2082. В Linux (X11), где программа не исправляет слово прямо перед Enter, — 1576 и 1561; в 0.92.0 — 1546 и 1530.
- Слова через дефис в других сообщениях разработчиков: из 1161 сообщения верно вышли 967, раньше 543. Короткие английские слова: из 4294 вернулись 2511, раньше 1719.

## English

Words joined by a hyphen are corrected while you type them, short English words come back more often, and the mouse pointer no longer covers the line you are typing in.

### Release files

- `KeySwitch-Setup-0.93.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.93.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.93.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.93.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.93.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.93.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.93.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.93.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.93.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- A word joined by a hyphen is corrected at once, not after the space. `qr-реализации` typed in the Russian layout used to stand on the screen as `йк-реализации` until you typed it to the end. The part before the hyphen is now corrected at the hyphen itself, and the layout after it is picked by what usually follows such a part: Russian after `php` and `callback` (`php-код`, `callback-ов`), English after `wi` and `justify` (`Wi-Fi`, `justify-content`). Russian words with a hyphen (`что-то`, `по-русски`) stay as they were.
- Short English words whose keys spell a Russian word come back more often: `открой папку в МЫ Code` becomes `открой папку в VS Code`, `рядом с учу лежит файл` becomes `рядом с exe лежит файл`, and `компонент на мгу` becomes `компонент на vue`. The Russian words stay: `вчера мы пришли`, `учу английский`, `МГУ`.
- The mouse pointer no longer covers the text you type. When the text reaches the pointer, the program moves it just above the line, or under the line at the top edge of the screen. The pointer is left alone while you move the mouse or hold its button. It works on Windows, macOS and Linux X11, not on Wayland. On Linux the pointer also stays put in Chrome, VS Code and other programs built on Chromium: they do not tell where the caret is. The setting «Убирать указатель мыши со строки набора» (move the mouse pointer off the line being typed) turns it off.
- Telegram: the quotes of a quotation stay quotes. `скажи "docker" тут` came out as `скажи @docker@ тут`, and `"qr-код"` as `@qr-код"`. Mentions such as `@john` work as before.
- English names made of a letter and digits are corrected more often: `таблица е1` becomes `таблица t1`, and `нажать А5` becomes `нажать F5`. The Russian ones stay: `витамин В12`, `в 2020г.`.
- Words in brackets and the signs of code come out right: `хсщвуъ` becomes `[code]`, `;1` becomes `$1`, and `docker LNK2019^` becomes `docker LNK2019:`.
- After an English word `ещё` is no longer spoiled: `docker ещё раз` came out as `` docker to` hfp ``.
- A word typed right does not change because of the letter before it: `IoC в WPF` came out as `IoC в ЦЗА`.
- Windows: the settings window is stretched without flicker, and the description of a setting no longer runs under the field beside it.

### Going back to 0.92.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.92.0-<architecture>.exe` from the [0.92.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.92.0) over it. Replace a portable copy with the 0.92.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.92.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.92.0 archive.

### Model

- A new context model: `context-v3-c019a1e1fcb5`. The others are as before: `prefix-v6-304155168d4c` and `intent-v1-8bccdf50b028`.
- The sealed test: 1677 rows, 841 of them typed right. None was spoiled, neither inside a text nor in its first word; 835 of 836 first words typed in the other layout came back. Of the messages of developers with a forgotten switch 1446 of 1512 came out right, 1443 with the previous model.
- An open check: 2400 messages of developers were typed without a single change of layout. On Windows 2123 came out right typed slowly and 2119 typed fast, 2085 and 2082 with 0.92.0. On Linux (X11), where the program does not correct a word right before Enter, 1576 and 1561 did, 1546 and 1530 with 0.92.0.
- Words joined by a hyphen in other messages of developers: 967 of 1161 messages came out right, 543 before. Short English words: 2511 of 4294 came back, 1719 before.
