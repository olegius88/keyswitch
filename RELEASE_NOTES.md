# KeySwitch 0.86.0

## Русский

Новая модель реже портит верно набранное: слова с цифрами, сокращения, единицы, короткие слова. Чаще исправляются латинские названия с цифрами, набранные в русской раскладке.

### Файлы выпуска

- `KeySwitch-Setup-0.86.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.86.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.86.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.86.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.86.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.86.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.86.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.86.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.86.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Русские слова с цифрами чаще остаются как набраны: `рост 172см вес 70кг` больше не превращается в `рост 172cv dtc 70ru`, `автомат ак47` — в `автомат fr47`, `на ЧМ2026` — в `на XV2026`.
- Русские сокращения заглавными тоже: `самолёты ВКС вылетели` больше не становится `самолёты DRC вылетели`, `ФК проиграл` — `AR проиграл`, `игра ЧГК` — `игра XUR`.
- То же с короткими словами и единицами: `купил 5 шт, хватит` больше не становится `купил 5 in? хватит`, `живу в пгт под Тверью` — `живу в gun под Тверью`, `храм свт. Николая` — `храм cdn/ Николая`, `50 км/ч.` — `50 rv|x/`, `2-й платформе` — `2-q платформе`.
- То же с названиями заглавными и числом: `Тепловоз ТЭ2` больше не становится `Тепловоз N"2`, `Электричка ЭР2` — `Электричка "H2`.
- Латинские названия с цифрами, набранные в русской раскладке, исправляются чаще: `rj45`, `gpt4`, `ps5`.
- Знак после английского слова внутри русского предложения остаётся знаком русской раскладки: `запись в ьз4? проверь` становится `запись в mp4? проверь`, а не `mp4&`.
- Буквы в перечислениях остаются как набраны: `координаты x, y, z точки`, `диски C, D и E`. Заглавная латинская буква перед русским словом тоже: `Combo B имел`.
- Теги кода после русского текста остаются как набраны: `Москва, <b>` больше не становится `Москва, Би>`.
- В английском тексте `us vs. them` больше не становится `us мы. them`, а `plan R, all of them` — `plan Кб all of them`.
- Русское слово из одной буквы в начале сообщения остаётся исправленным перед английским: `d claude` становится `в claude`, `b github` — `и github`.
- Длинное слово сразу после однобуквенного снова переключается, пока его набирают: `d ghjtrnbhjdfybt` раньше ждало пробела.
- Программа отменяет переключение посреди слова, если к его концу сомневается, а набранное читается лучше: `Ифкуиль` больше не остаётся `Barebkm`.
- Слова на `х` и `ю`, набранные в английской раскладке, не теряют последнюю букву, когда раннее переключение выключено: `cthdbcf[` становится `сервисах`.
- Программа знает короткие русские слова, которых не было в словаре: `её`, `ем`, `ел`, `ой`, `ох`, `ух`, `ус`, `щи` и другие.
- Слово, набранное, пока программа отдавала KeySwitch чужой текст вместо текста поля (например, переписку над строкой ввода), исправляется, как только поле станет видно. Раньше оно так и оставалось.
- Запись технического журнала больше не задерживает набор на медленном диске.
- В настройках сочетаний клавиш можно писать `Option`, `Opt`, `Command`, `Cmd` и `Win`.

### Если нужно вернуться на 0.85.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.85.0-<архитектура>.exe` со [страницы выпуска 0.85.0](https://github.com/olegius88/keyswitch/releases/tag/v0.85.0). Переносимую копию замените архивом 0.85.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.85.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.85.0.

### Модель

- Новая модель выбора раскладки: `context-v3-7da2fbfacec5` вместо `context-v3-06ca5ad8ca8f`. Модели раннего переключения и намерений прежние: `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.
- На закрытом тесте из 1 928 строк, которых модель раньше не видела, она не испортила ни одной из 969 верно набранных. С выключенным ранним переключением она исправила 957 слов из 959, набранных в чужой раскладке. Из слов, набранных первыми в пустом поле, испорчено одно из 959.

## English

The new model spoils less of what was typed right: words with digits, abbreviations, units, short words. Latin names with digits typed in the Russian layout are corrected more often.

### Release files

- `KeySwitch-Setup-0.86.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.86.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.86.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.86.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.86.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.86.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.86.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.86.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.86.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Russian words with digits stay as typed more often: `рост 172см вес 70кг` no longer becomes `рост 172cv dtc 70ru`, nor `автомат ак47` `автомат fr47`, nor `на ЧМ2026` `на XV2026`.
- So do Russian abbreviations in capitals: `самолёты ВКС вылетели` no longer becomes `самолёты DRC вылетели`, nor `ФК проиграл` `AR проиграл`, nor `игра ЧГК` `игра XUR`.
- So do short words and units: `купил 5 шт, хватит` no longer becomes `купил 5 in? хватит`, nor `живу в пгт под Тверью` `живу в gun под Тверью`, nor `храм свт. Николая` `храм cdn/ Николая`, nor `50 км/ч.` `50 rv|x/`, nor `2-й платформе` `2-q платформе`.
- So do names in capitals with a number: `Тепловоз ТЭ2` no longer becomes `Тепловоз N"2`, nor `Электричка ЭР2` `Электричка "H2`.
- Latin names with digits typed in the Russian layout are corrected more often: `rj45`, `gpt4`, `ps5`.
- A sign after an English word inside a Russian sentence stays the sign of the Russian layout: `запись в ьз4? проверь` becomes `запись в mp4? проверь`, not `mp4&`.
- Letters of a list stay as typed: `координаты x, y, z точки`, `диски C, D и E`. So does a Latin capital letter before a Russian word: `Combo B имел`.
- Tags of code after Russian text stay as typed: `Москва, <b>` no longer becomes `Москва, Би>`.
- In an English text `us vs. them` no longer becomes `us мы. them`, nor `plan R, all of them` `plan Кб all of them`.
- A one-letter Russian word that opens a message stays corrected before an English one: `d claude` becomes `в claude`, `b github` `и github`.
- A long word right after a one-letter word switches again while it is typed: `d ghjtrnbhjdfybt` used to wait for the space.
- A switch made in the middle of a word is taken back when the program doubts at its end and the letters typed read better: `Ифкуиль` no longer stays `Barebkm`.
- Words that end in `х` and `ю`, typed in the English layout, keep their last letter with the early switch off: `cthdbcf[` becomes `сервисах`.
- The program knows short Russian words its dictionary lacked: `её`, `ем`, `ел`, `ой`, `ох`, `ух`, `ус`, `щи` and others.
- A word typed while a program gave KeySwitch another text in place of the field's (the conversation above the input line, for example) is corrected as soon as the field can be seen. It used to stay as it was.
- Writing the technical log no longer holds typing back on a slow disk.
- The hotkeys in the settings may be written with `Option`, `Opt`, `Command`, `Cmd` and `Win`.

### Going back to 0.85.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.85.0-<architecture>.exe` from the [0.85.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.85.0) over it. Replace a portable copy with the 0.85.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.85.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.85.0 archive.

### Model

- A new model of the layout choice: `context-v3-7da2fbfacec5` instead of `context-v3-06ca5ad8ca8f`. The models of the early switch and of intent are the same: `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
- On a sealed test of 1 928 rows the model had not seen it spoiled none of the 969 typed right. With the early switch off it corrected 957 of the 959 words typed in the other layout. Of the words typed first in an empty field it spoiled one of 959.
