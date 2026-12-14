# KeySwitch 0.83.0

## Русский

В этом выпуске новая модель, которая гораздо реже портит правильно набранные русские сокращения, единицы и короткие слова. `самолёты ВКС`, `С-300`, `50 км/ч`, `5 шт` и `пгт` остаются как набраны (раньше бывало `DRC`, `C-300/`, `rv|x/`, `in` и `gun`), рост и вес с цифрами, модели самолётов и другие такие слова вдвое реже превращаются в латиницу (`рост 172см вес 70кг` становился `рост 172cv dtc 70ru`), отдельные буквы в перечислениях вроде `x, y, z` больше не становятся русскими словами, а знак после английского слова в русской фразе остаётся таким, каким набран.

### Файлы выпуска

- `KeySwitch-Setup-0.83.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.83.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.83.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.83.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.83.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.83.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.83.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.83.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.83.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Русское слово с цифрами, набранное правильно, чаще остаётся как набрано: `рост 172см вес 70кг` больше не становится `рост 172cv dtc 70ru`, `груз 450кг на прицепе` — `груз 450ru на прицепе`, `через 1ч30м буду дома` — `через 1x30v буду дома`, `рейс су100 задержали` — `рейс ce100 задержали`, `автомат ак47 и всё` — `автомат fr47 и всё`, `на ЧМ2026 поедем` — `на XV2026 поедем`. На 911 проверочных фразах с такими словами, которых не было при обучении, 0.82.0 портила 53, новая версия — 26.
- Латинское название с цифрами, набранное в русской раскладке, чаще переводится: `обжал кабель rj45 криво` (раньше оставалось `ко45`), `модель gpt4 врёт` (`пзе4`), `приставка ps5? дорого` (`зы5?`), `видеокарта rx580 старая` (`кч580`, в Telegram).
- Знак сразу после английского слова, набранного в русской раскладке, остаётся таким, каким набран: `запись в ьз4? проверь` становится `запись в mp4? проверь` (раньше `mp4&`), `выложил на пшерги.` — `выложил на github.` (`github/`), `ставь вщслук: он проще` — `ставь docker: он проще` (`docker^`), `нужен вщслук; потом база` — `нужен docker; потом база` (`docker$`). Косая черта, за которой путь продолжается, остаётся косой чертой: `ыкс.ьфшт` — это `src/main`.
- Русское слово на «х» или «ю», набранное в английской раскладке, не теряет последнюю букву, когда раннее переключение выключено: `cthdbcf[` становится `сервисах` (раньше `сервиса[`), `utythfwb.` — `генерацию` (раньше `генераци.`).
- Буквы в перечислении остаются как набраны: `координаты x, y, z точки` больше не становится `координаты x, y, я точки`, `пишет f(a, b, c) в коде` — `пишет f(a, и, с) в коде`, `нужны диски C, D и E` — `нужны диски C, В и E`. На 993 проверочных фразах с такими буквами 0.82.1 портила 354, новая версия — 65.
- Русское сокращение заглавными, набранное правильно, чаще остаётся как набрано: `самолёты ВКС вылетели утром` больше не становится `самолёты DRC вылетели утром`, `ФК проиграл в гостях` — `AR проиграл в гостях`, `АЧХ усилителя ровная` — `FX{ усилителя ровная`. На 6000 проверочных предложений с такими словами 0.82.1 портила 117, новая версия — 48.
- Названия и порядковые номера с числом через дефис и единицы через косую черту — тоже: `подойдут даже С-300.` больше не становится `подойдут даже C-300/`, `стоит на 2-й платформе` — `стоит на 2-q платформе`, `едет 50 км/ч.` — `едет 50 rv|x/`. Из 6000 таких предложений 0.82.1 портила 206, новая версия — 14.
- Короткие слова, единицы и названия из двух-трёх букв — тоже: `купил 5 шт, хватит` больше не становится `купил 5 in? хватит`, `живу в пгт под Тверью` — `живу в gun под Тверью`, `план утв. директором` — `план end/ директором`, `храм свт. Николая` — `храм cdn/ Николая`. Из 7500 таких предложений 0.82.1 портила 256, новая версия — 103.
- Заглавная буква со знаком в английском тексте тоже остаётся: `plan R, all of them` больше не становится `plan Кб all of them`, `with a J, or` — `with a Об or`.
- Программа знает короткие слова «её», «ем», «ел», «ой», «ох», «ух», «эх», «хм», «аж», «ус», «щи», «ёж»: `Я сейчас ем в кафе` больше не становится `Я сейчас tv d кафе`, а `ещё её нет`, `ух ты` и `а я ем`, набранные в английской раскладке, переводятся (раньше оставались латиницей).
- Запись журнала больше не задерживает набор: раньше медленный диск мог придержать клавишу на время записи строки.
- Горячую клавишу в настройках можно записать с именами `Option`, `Opt`, `Command`, `Cmd` и `Win`. Раньше программа принимала такое имя за вторую клавишу и отказывала, хотя в описании для Mac стоит `Control+Option+L`.

### Если нужно вернуться на 0.82.1

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.82.1-<архитектура>.exe` со [страницы выпуска 0.82.1](https://github.com/olegius88/keyswitch/releases/tag/v0.82.1).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.82.1`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.82.1.

### Модель

- Новая контекстная модель `context-v3-ea05d110f014` вместо `context-v3-06ca5ad8ca8f`. Модели префиксов и намерений те же: `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.

## English

This release brings a new model that spoils Russian abbreviations, units and short words typed right far less often. `самолёты ВКС`, `С-300`, `50 км/ч`, `5 шт` and `пгт` stay as typed (they could become `DRC`, `C-300/`, `rv|x/`, `in` and `gun`), heights and weights, aircraft and other words with digits turn into Latin letters half as often (`рост 172см вес 70кг` became `рост 172cv dtc 70ru`), letters one after another, such as `x, y, z`, no longer turn into Russian words, and a sign after an English word of a Russian sentence stays the sign that was typed.

### Release files

- `KeySwitch-Setup-0.83.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.83.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.83.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.83.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.83.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.83.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.83.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.83.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.83.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- A Russian word with digits typed right stays as typed more often: `рост 172см вес 70кг` no longer becomes `рост 172cv dtc 70ru`, `груз 450кг на прицепе` `груз 450ru на прицепе`, `через 1ч30м буду дома` `через 1x30v буду дома`, `рейс су100 задержали` `рейс ce100 задержали`, `автомат ак47 и всё` `автомат fr47 и всё`, nor `на ЧМ2026 поедем` `на XV2026 поедем`. Of 911 check phrases with such words, kept out of the training, 0.82.0 spoiled 53 and the new version spoils 26.
- A Latin name with digits typed in the Russian layout is converted more often: `обжал кабель rj45 криво` (it stayed `ко45`), `модель gpt4 врёт` (`пзе4`), `приставка ps5? дорого` (`зы5?`), `видеокарта rx580 старая` (`кч580`, in Telegram).
- A sign right after an English word typed in the Russian layout stays the sign that was typed: `запись в ьз4? проверь` is `запись в mp4? проверь` (it became `mp4&`), `выложил на пшерги.` is `выложил на github.` (`github/`), `ставь вщслук: он проще` is `ставь docker: он проще` (`docker^`), `нужен вщслук; потом база` is `нужен docker; потом база` (`docker$`). A slash that goes on into a path stays a slash: `ыкс.ьфшт` is `src/main`.
- A Russian word that ends in `х` or `ю`, typed in the English layout, keeps its last letter when the early switch is off: `cthdbcf[` is `сервисах` (it became `сервиса[`), `utythfwb.` is `генерацию` (`генераци.`).
- Letters one after another stay as typed: `координаты x, y, z точки` no longer becomes `координаты x, y, я точки`, `пишет f(a, b, c) в коде` `пишет f(a, и, с) в коде`, nor `нужны диски C, D и E` `нужны диски C, В и E`. Of 993 check phrases with such letters 0.82.1 spoiled 354 and the new version spoils 65.
- A Russian abbreviation in capitals typed right stays as typed more often: `самолёты ВКС вылетели утром` no longer becomes `самолёты DRC вылетели утром`, `ФК проиграл в гостях` `AR проиграл в гостях`, nor `АЧХ усилителя ровная` `FX{ усилителя ровная`. Of 6000 check sentences with such words 0.82.1 spoiled 117 and the new version spoils 48.
- So do names and ordinals joined to a number by a hyphen and units with a slash: `подойдут даже С-300.` no longer becomes `подойдут даже C-300/`, `стоит на 2-й платформе` `стоит на 2-q платформе`, nor `едет 50 км/ч.` `едет 50 rv|x/`. Of 6000 such sentences 0.82.1 spoiled 206 and the new version spoils 14.
- So do short words, units and names of two or three letters: `купил 5 шт, хватит` no longer becomes `купил 5 in? хватит`, `живу в пгт под Тверью` `живу в gun под Тверью`, `план утв. директором` `план end/ директором`, nor `храм свт. Николая` `храм cdn/ Николая`. Of 7500 such sentences 0.82.1 spoiled 256 and the new version spoils 103.
- A capital letter and a sign in an English text stay too: `plan R, all of them` no longer becomes `plan Кб all of them`, nor `with a J, or` `with a Об or`.
- The short Russian words `её`, `ем`, `ел`, `ой`, `ох`, `ух`, `эх`, `хм`, `аж`, `ус`, `щи` and `ёж` are known now: `Я сейчас ем в кафе` no longer becomes `Я сейчас tv d кафе`, and `ещё её нет`, `ух ты` and `а я ем` typed in the English layout are converted (they stayed Latin).
- Writing the log no longer holds the typing back: a slow disk could hold a key for as long as it wrote a line.
- A hotkey in the settings may be written with the names `Option`, `Opt`, `Command`, `Cmd` and `Win`. The program took such a name for a second key and refused it, while the README names the hotkeys of a Mac `Control+Option+L`.

### Going back to 0.82.1

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings and install `KeySwitch-Setup-0.82.1-<architecture>.exe` from the [0.82.1 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.82.1).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.82.1`, then `sudo apt-mark hold keyswitch` so that the system does not update it again.
- Mac: replace the program with the 0.82.1 archive.

### Model

- A new context model, `context-v3-ea05d110f014`, in place of `context-v3-06ca5ad8ca8f`. The prefix and layout-intent models are the same: `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
