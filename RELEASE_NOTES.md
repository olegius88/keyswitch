# KeySwitch 0.83.0

## Русский

Pause переводит выделенный текст, обе команды можно повесить на одну клавишу, сокращения раскрываются без пробела и подсказываются у курсора, а слово перед Ctrl+Enter переводится, как перед Enter.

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

- Pause (на Mac — Control+Option+K) без слова для перевода переводит выделенный текст, если вы только что выделили его мышью или клавишами (Shift со стрелкой, Home, End, Ctrl+A, на Mac Cmd+A) и программа сообщает, что выделено. Ничего не копируется, поэтому Pause без выделения переключает раскладку сразу, как раньше. Там, где программа выделение не сообщает (Chrome, Firefox и программы на Electron на Mac, часть программ Windows), в терминале и в тексте, который нельзя править, Pause переключает раскладку, как раньше, а выделение переводит Shift+Pause. То же делает клавиша «Преобразовать последнее слово одной клавишей».
- «Преобразовать последнее слово» и «Сменить раскладку выделенного текста» можно повесить на одно сочетание, например Pause: нажатие переводит последнее слово, а если слова нет — выделенный текст. Раньше при одном сочетании выделение не менялось никогда. Другие две команды одно сочетание делить не могут: окно настроек откажет и назовёт команду, у которой оно уже есть.
- Двойной Shift без слова над текстом, который нельзя править (страница, вывод терминала), переключает раскладку, как без выделения, а не сообщает об ошибке.
- Сокращения без пробела: с включённым «Раскрывать без пробела» сокращение заменяется сразу после последней буквы. Если дальше может получиться другое сокращение или слово словаря, оно ждёт пробела. По умолчанию выключено.
- Текст сокращения у курсора: с включённым «Показывать текст сокращения у курсора» после двух набранных букв начала сокращения над курсором появляется его текст, и Tab вставляет его. Пока подсказки нет, Tab уходит программе как всегда. В сеансе Wayland подсказка не показывается. По умолчанию выключено.
- Выделенный текст становится сокращением по горячей клавише «Добавить выделенный текст в сокращения» (по умолчанию не назначена). Имя — первые две–пять букв, самое короткое свободное; подсказка у курсора предлагает другие имена и отмену.
- Слово перед Enter, нажатым с Ctrl или Shift (на Mac и с Cmd), переводится, как перед обычным Enter: `jr` с Ctrl+Enter уходит как `ок`. Программа получает то же сочетание. На Windows, Mac и в Wayland; в X11 Enter уходит, как раньше. Alt+Enter и Tab с клавишами-модификаторами идут программе сразу.
- Linux: горячая клавиша «Включить или приостановить» называется так же, как на Windows и Mac.
- В настройках под названием каждой строки — первая фраза её описания, целиком описание видно при наведении.

### Спасибо

- @qacizar — предложил одно сочетание для перевода слова и выделенного текста (#79).
- @VVSh-st — предложил добавлять сокращения горячей клавишей и подсказку текста сокращения у курсора (#87).
- Ptrkam на NNM-Club — предложил, чтобы Pause переводил выделенный текст.

### Если нужно вернуться на 0.82.3

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.82.3-<архитектура>.exe` со [страницы выпуска 0.82.3](https://github.com/olegius88/keyswitch/releases/tag/v0.82.3).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.82.3`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.82.3.

### Модель

- Модели те же, что в 0.82.3: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.

## English

Pause converts the selected text, both commands can share one key, abbreviations expand without a space and show at the caret, and the word before Ctrl+Enter is converted as before Enter.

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

- Pause (Control+Option+K on a Mac) with no word to convert converts the selected text when you have just selected it with the mouse or the keys (Shift with an arrow, Home, End, Ctrl+A, Cmd+A on a Mac) and the program reports its selection. Nothing is copied, so Pause with nothing selected switches the layout at once, as before. Where the program does not report its selection (Chrome, Firefox and Electron programs on a Mac, some Windows programs), in a terminal and in text that cannot be edited, Pause switches the layout as before, and Shift+Pause converts the selection. The key of «Преобразовать последнее слово одной клавишей» (convert the last word with one key) does the same.
- «Преобразовать последнее слово» (convert the last word) and «Сменить раскладку выделенного текста» (change the layout of the selected text) may share one combination, such as Pause: a press converts the last word, and with no word, the selected text. With one combination the selection was never changed before. Any other two commands may not share one: the settings window refuses it and names the command that has it.
- A double Shift with no word, over text that cannot be edited (a page, the output of a terminal), switches the layout as with nothing selected instead of reporting an error.
- Abbreviations without a space: with «Раскрывать без пробела» (expand without a space) on, an abbreviation is replaced right after its last letter. Where more letters may make another abbreviation or a word of the dictionary, it waits for the space. Off by default.
- The text of an abbreviation at the caret: with «Показывать текст сокращения у курсора» (show the abbreviation's text at the caret) on, two letters that start an abbreviation show its text above the caret, and Tab puts it in. While nothing is shown, Tab goes to the program as always. Not shown in a Wayland session. Off by default.
- A selected text becomes an abbreviation by the hotkey «Добавить выделенный текст в сокращения» (add the selected text to the abbreviations), unset by default. Its name is its first two to five letters, the shortest one free; the card at the caret offers the other names and an undo.
- The word before an Enter pressed with Ctrl or Shift (or Cmd on a Mac) is converted as before a plain Enter: `jr` sent with Ctrl+Enter goes as `ок`. The program gets the same chord. On Windows, macOS and Wayland; on X11 the Enter goes on as before. Alt+Enter and Tab with a modifier go to the program at once.
- Linux: the hotkey «Включить или приостановить» (turn on or pause) is named as on Windows and macOS.
- Settings: each row shows the first sentence of its description under its title; the whole description shows when the pointer rests on the row.

### Thanks

- @qacizar suggested one combination for converting the word and the selection (#79).
- @VVSh-st suggested adding abbreviations by a hotkey and showing an abbreviation's text at the caret (#87).
- Ptrkam on NNM-Club suggested that Pause convert the selected text.

### Going back to 0.82.3

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings and install `KeySwitch-Setup-0.82.3-<architecture>.exe` from [the page of release 0.82.3](https://github.com/olegius88/keyswitch/releases/tag/v0.82.3) over it.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.82.3`, then `sudo apt-mark hold keyswitch` so that the system does not update it again.
- Mac: replace the program with the archive of 0.82.3.

### Model

- The models are those of 0.82.3: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
