# KeySwitch 0.81.0

## Русский

В этом выпуске новые модели: раскладка чаще меняется посреди слова, а редкие русские сокращения реже превращаются в латиницу. Кроме того, `vs code, потом` больше не портится в `мы code, потом`, английские буквы после ранней смены не остаются на экране, а ошибочная ранняя смена посреди слова возвращается.

### Файлы выпуска

- `KeySwitch-Setup-0.81.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.81.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.81.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.81.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.81.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.81.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.81.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.81.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.81.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Слово, начатое не в той раскладке, чаще переводится ещё посреди набора: новая модель префиксов меняет раскладку раньше конца слова для 603 тестовых слов из тех, на которых прежняя меняла её для 459, и ни разу не меняет её зря. Новая контекстная модель реже превращает в латиницу короткое русское сокращение, которое в русском тексте встречается, а в английском нет: `купили новую ффд, она работает` больше не становится `купили новую aal? она работает`, а `поставили впс. Потом` — `поставили dgc/ Потом`.
- `vs code, потом`, набранное правильно (`vs` в английской раскладке, а для `потом` раскладка переключена вручную), больше не превращается в `мы code, потом`: короткое слово, переведённое на своём пробеле, возвращается вместе со следующим словом, если то оказалось английским, в том числе когда после него стояла запятая или точка. То же для `vs code. Открой` и `vs studio, потом`.
- Буквы, набранные в старой раскладке сразу после ранней смены, пока окно ещё не переключилось (`ghbd` сменилось на `прив`, а `t` и `n` легли английскими), переводятся вместе со словом на пробеле, Enter, Backspace или паузе, а не остаются на экране как `привtn`.
- Ошибочная ранняя смена возвращается посреди слова: когда ни одно слово новой раскладки не начинается с набранных букв, а модель префиксов уверена в первой раскладке так же, как для смены, слово возвращается в неё (`англ` сменилось на `fyuk`, затем `и` возвращает `англи`) и до конца больше не меняется. Клавиша, нажатая до того, как окно приняло возврат, переводится вместе со словом (`англиqская` больше не получается).
- Пауза посреди слова сразу после клавиши, которая в другой раскладке буква, больше не оставляет её знаком (`gtht[` — это `перех`, а не `пере[`), а настоящий знак после законченного слова по-прежнему отделяется на паузе (`ghbdtn,` — это `привет,`). Ложная ранняя смена перед `-` или `!` в конце слова возвращается на пробеле или паузе, и знак остаётся.
- Латинский термин, набранный в русской раскладке посреди русского текста и переведённый в латиницу (`кгыеоы` в `rustjs`), остаётся латиницей, когда следующее слово снова русское.
- Короткое русское сокращение, последняя клавиша которого в английской раскладке — знак, решается целиком: `вшэ` после `поступил в` остаётся `вшэ`, а не `di'`.
- Слово, целиком набранное в английской раскладке перед словом, для которого раскладку переключили вручную, например версия (`gcc-13.2-1 Не поддерживает…`) или хеш перед `Есть`, остаётся латиницей.
- В настройках описание поля «Символов до ранней смены» называет диапазон, который поле принимает: от 2 до 8 (было от 2 до 12).

### Если нужно вернуться на 0.80.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.80.0-<архитектура>.exe` со [страницы выпуска 0.80.0](https://github.com/olegius88/keyswitch/releases/tag/v0.80.0).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.80.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.80.0.

### Модель

- Новые модели: контекстная `context-v3-c16dd6e10152` вместо `context-v3-a87b3715a517` и префиксов `prefix-v5-daeb02b15087` вместо `prefix-v2-bf3dc28f8567`. Модель намерений та же: `intent-v1-8bccdf50b028`.

## English

This release brings new models: the layout switches in the middle of a word more often, and rare Russian abbreviations turn into Latin letters less often. It also stops `vs code, потом` from coming out as `мы code, потом`, no longer leaves English letters behind after an early switch, and takes back a wrong early switch in the middle of a word.

### Release files

- `KeySwitch-Setup-0.81.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.81.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.81.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.81.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.81.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.81.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.81.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.81.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.81.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- A word started in the wrong layout is converted more often while it is still being typed: the new prefix model switches the layout before the end of the word for 603 test words where the old one did for 459, and never switches it in vain. The new context model turns a short Russian abbreviation that Russian text uses and English text does not into Latin letters less often: `купили новую ффд, она работает` no longer becomes `купили новую aal? она работает`, nor `поставили впс. Потом` `поставили dgc/ Потом`.
- `vs code, потом` typed right (`vs` in the English layout, the layout switched by hand for `потом`) no longer comes out as `мы code, потом`: a short word converted at its space goes back with the next word when that word turns out to be English, also when a comma or a period after it was split off. The same holds for `vs code. Открой` and `vs studio, потом`.
- Letters typed in the old layout right after an early switch, before the window took it (`ghbd` switched to `прив`, then `t` and `n` still landing as English letters), are converted together with the word at its space, Enter, Backspace or a pause instead of being left on screen as `привtn`.
- A wrong early switch goes back in the middle of the word: once no word of the new layout starts with the letters typed and the prefix model takes the first layout for the right one with the confidence it needs for a switch, the word returns to it (`англ` switched to `fyuk`, then `и` brings back `англи`) and is not switched again before its end. A key pressed before the window took the return is converted with the word (`англиqская` no longer happens).
- A pause in the middle of a word right after a key that is a letter in the other layout no longer leaves that key behind as a sign (`gtht[` is `перех`, not `пере[`), while a real sign after a finished word is still split off at a pause (`ghbdtn,` is `привет,`). A false early switch before a trailing `-` or `!` settles back at the space or the pause and keeps the sign.
- A Latin term typed in the Russian layout in the middle of Russian text and turned into Latin (`кгыеоы` into `rustjs`) stays Latin when the next word goes back to Russian.
- A short Russian abbreviation whose last key is a sign in the English layout is decided whole: `вшэ` after `поступил в` stays `вшэ`, not `di'`.
- A token typed in full in the English layout right before a word whose layout was switched by hand, such as a version (`gcc-13.2-1 Не поддерживает…`) or a hash before `Есть`, stays Latin.
- Settings: the description of «Символов до ранней смены» (characters before an early switch) says the range the field takes, 2 to 8 (it said 2 to 12).

### Going back to 0.80.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings and install `KeySwitch-Setup-0.80.0-<architecture>.exe` from the [0.80.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.80.0).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.80.0`, then `sudo apt-mark hold keyswitch` so that the system does not update it again.
- Mac: replace the program with the 0.80.0 archive.

### Model

- New models: the context model `context-v3-c16dd6e10152` replaces `context-v3-a87b3715a517`, and the prefix model `prefix-v5-daeb02b15087` replaces `prefix-v2-bf3dc28f8567`. The layout-intent model stays `intent-v1-8bccdf50b028`.
