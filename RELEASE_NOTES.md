# KeySwitch 0.98.0

## Русский

Слова, набранные очень быстро, исправляются до Enter. Одиночные `ну` и `ОК` больше не уходят в чужой раскладке, а пропущенная буква возвращается почти втрое чаще.

### Файлы выпуска

- `KeySwitch-Setup-0.98.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.98.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.98.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.98.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.98.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.98.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.98.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.98.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.98.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Windows: слова, набранные внахлёст, когда следующую клавишу нажимают раньше, чем отпустят прежнюю, исправляются сразу. Раньше исправление ждало, пока отпущены все клавиши, а при быстрой печати такого момента до Enter нет: `ну да ладно` уходило как `ye lf ладно`. Из 640 быстро набранных сообщений в текстовом поле Windows, в Edge и в программе на Qt с ошибкой уходило 306, теперь ни одного.
- Сообщение из одного короткого слова исправляется на Enter и на знаке в конце: `ну`, `мы`, `ой`, `эй` больше не уходят как `ye`, `vs`, `jq`, `"q`, а `OK`, `Hey`, `Bye` — как `ЩЛ`, `Рун`, `Ину`. Раньше программа ждала следующего слова, а после Enter его не бывает. Из русских реплик в одно слово, набранных в английской раскладке, неверными остаются 0,21 %, в 0.97.0 было 2,86 %. Из английских в русской — 1,40 %, было 12,24 %.
- Пропущенная буква в русском слове возвращается почти втрое чаще: `дйствительно` становится `действительно`, `сегдня` — `сегодня`, `програму` — `программу`. Из 2046 настоящих описок с пропущенной буквой программа исправляет 896, раньше 332.
- Редкие слова, имена и новые слова, набранные верно, реже принимаются за описку: `кабмина` больше не становится `кабина`, а `Росатом` — `Ростом`. На 1,16 млн слов новостей, страниц и Википедии теперь 38 ложных исправлений, было 174. Слово с ошибкой на слух программа не трогает: `пробавали` больше не превращается в `продавали`.
- Английское имя или редкое слово в начале строки реже остаётся русскими буквами: `Ibn Khaldun` выходило как `Шит Khaldun`, а `Ehhh, I hope` — как `Урррб I hope`. Теперь первое слово возвращается, когда следующее покажет язык, в том числе после паузы и с запятой после слова.
- Редкие русские слова и двойные имена реже превращаются в латиницу: `дудук` больше не становится `leler`, а `Пьер-Этьен` — `Gmth-"nmty`.
- Windows: `Pause` переводит выделенный текст в Notepad++ и других программах с редактором Scintilla. Раньше там только переключалась раскладка.
- Windows: слова снова исправляются в конце длинного текста. Если перед курсором стояло больше 512 знаков с переносами строк или эмодзи, программа теряла последние буквы и оставляла всё как набрано: в обычном Блокноте примерно с девяностой строки.
- Короткое слово и сразу Enter исправляются и там, где программа показывает текст с задержкой: в длинном чате в браузере или на медленном компьютере. Enter ждёт, пока поле покажет слово, но не дольше, чем задано в настройке «Ждать отстающее поле».
- Linux и macOS: Enter сразу после быстро набранных слов ждёт исправления первого из них. Раньше исправлялось только последнее.
- Telegram: кавычка перед словом из двух частей остаётся кавычкой и при быстрой печати: `"Когда-addr` больше не уходит как `"Когда@addr`.

### Спасибо

- Ptrkam с форума NNM-Club — рассказал, что при быстрой печати слова уходят непереведёнными, что пропущенная буква исправляется редко и что в Notepad++ не работает `Pause`.

### Если нужно вернуться на 0.97.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.97.0-<архитектура>.exe` со [страницы выпуска 0.97.0](https://github.com/olegius88/keyswitch/releases/tag/v0.97.0). Переносимую копию замените архивом 0.97.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.97.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.97.0.

### Модель

- Новая модель слов `context-v3-cf32c9325d1f`; `prefix-v6-f4b3707a914a` и `intent-v1-8bccdf50b028` остались прежними.
- Закрытый тест: внутри текста не испорчена ни одна из 786 верно набранных строк. Из 784 верных первых слов не испорчено ни одно. Из 784 первых слов, набранных в чужой раскладке, исправлены 781.
- Открытая проверка: из 3600 сообщений разработчиков, набранных без единого переключения раскладки, верно вышли 3326: столько же, сколько в 0.97.0.
- Новая часть модели отвечает за сообщения из одного слова. Она знает, какие слова говорят отдельной репликой: счёт взят по субтитрам OpenSubtitles 2018 (OPUS, http://www.opensubtitles.org/). Верно набранные реплики она почти не портит: 0,03 % русских и 0,08 % английских.
- Список русских слов очищен от 46 354 описок и дополнен формами словаря OpenCorpora (CC BY-SA 3.0) и словами со страниц FineWeb2 (ODC-By 1.0).

## English

Words typed very quickly are put right before Enter. A lone `ну` or `OK` no longer goes out in the wrong layout, and a letter left out is put back almost three times as often.

### Release files

- `KeySwitch-Setup-0.98.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.98.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.98.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.98.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.98.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.98.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.98.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.98.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.98.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Windows: words typed with the keys overlapping, each pressed before the one before it came up, are corrected at once. A correction used to wait until every key was up, and in quick typing no such moment comes before Enter: `ну да ладно` went out as `ye lf ладно`. Of 640 messages typed so into a text field of Windows, into Edge and into a Qt program 306 went out wrong, and none does now.
- A message of one short word is corrected at Enter and at the sign that ends it: `ну`, `мы`, `ой`, `эй` no longer go out as `ye`, `vs`, `jq`, `"q`, nor `OK`, `Hey`, `Bye` as `ЩЛ`, `Рун`, `Ину`. The program used to wait for the next word, and after Enter there is none. Of the one-word lines of Russian typed in the English layout 0.21 % stay wrong, 2.86 % in 0.97.0; of the English ones typed in the Russian layout 1.40 %, 12.24 % before.
- A letter left out of a Russian word is put back almost three times as often: `дйствительно` becomes `действительно`, `сегдня` `сегодня`, `програму` `программу`. Of 2,046 real slips with a letter left out 896 are corrected, 332 before.
- Rare words, names and new words typed right are taken for a slip less often: `кабмина` no longer becomes `кабина`, nor `Росатом` `Ростом`. In 1.16 million words of news, web pages and Wikipedia 38 are changed wrongly, 174 before. A word misspelt by ear is left alone: `пробавали` no longer becomes `продавали`.
- An English name or a rare word that opens a line stays in Russian letters less often: `Ibn Khaldun` came out as `Шит Khaldun`, and `Ehhh, I hope` as `Урррб I hope`. The first word goes back now when the next one shows the language, after a rest in typing and with a comma after the word too.
- Rare Russian words and double names turn into Latin letters less often: `дудук` no longer becomes `leler`, nor `Пьер-Этьен` `Gmth-"nmty`.
- Windows: `Pause` converts selected text in Notepad++ and other programs with the Scintilla editor. It only switched the layout there.
- Windows: words are corrected at the end of a long text again. With more than 512 characters with line breaks or emoji before the caret the program lost the last letters and left everything as typed: in the classic Notepad from about the ninetieth line on.
- A short word with Enter right behind it is corrected in a program that shows its text late too: a long chat in a browser, a slow computer. The Enter waits for the field to show the word, and no longer than the setting «Ждать отстающее поле» (wait for a late field) says.
- Linux and macOS: an Enter right behind words typed quickly waits for the correction of the first of them. Only the last one used to be corrected.
- Telegram: a quote before a word of two parts stays a quote in quick typing: `"Когда-addr` no longer goes out as `"Когда@addr`.

### Thanks

- Ptrkam of the NNM-Club forum, who told that words typed quickly go out unconverted, that a letter left out is seldom put back, and that `Pause` does nothing in Notepad++.

### Going back to 0.97.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.97.0-<architecture>.exe` from the [0.97.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.97.0) over it. Replace a portable copy with the 0.97.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.97.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.97.0 archive.

### Model

- A new model of words, `context-v3-cf32c9325d1f`; `prefix-v6-f4b3707a914a` and `intent-v1-8bccdf50b028` are the same as before.
- The closed test: of the 786 rows typed right inside a text none was spoiled. Of the 784 first words typed right none was spoiled. Of the 784 first words typed in the wrong layout 781 were put right.
- The open check: of 3,600 messages of developers typed without a single change of layout 3,326 came out right, as many as in 0.97.0.
- A new part of the model answers for messages of one word. It knows which words people say as a line of their own: they were counted in the subtitles of OpenSubtitles 2018 (OPUS, http://www.opensubtitles.org/). It hardly spoils lines typed right: 0.03 % of the Russian ones and 0.08 % of the English.
- The list of Russian words is freed of 46,354 slips and holds the forms of the OpenCorpora dictionary (CC BY-SA 3.0) and words of the pages of FineWeb2 (ODC-By 1.0).
