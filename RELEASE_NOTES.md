# KeySwitch 0.85.0

## Русский

Переносимая версия для Windows хранит настройки рядом с собой, окна KeySwitch растут вместе с размером текста Windows, и исправлены ошибки набора, журнала, версий для Mac и Linux.

### Файлы выпуска

- `KeySwitch-Setup-0.85.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.85.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.85.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.85.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.85.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.85.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.85.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.85.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.85.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Windows: программа из переносимого архива хранит настройки и данные рядом с собой, в папках `config` и `data` возле `KeySwitch.exe`, а не в `%APPDATA%\KeySwitch` и `%LOCALAPPDATA%\KeySwitch`. Это включает файл `portable.txt` из архива; установленная программа хранит всё там же, где раньше. При первом запуске переносимая копия копирует к себе настройки и данные из профиля, поэтому настройки прежней переносимой версии не теряются; профиль остаётся как был. Если в папку программы нельзя записывать (например, её распаковали в Program Files), настройки и данные остаются в профиле, а журнал говорит почему.
- Windows: переносимая копия больше не обновляется установщиком: он ставил программу в профиль, и переносимая папка оставалась в стороне. Теперь страница «Обновления» сообщает о новой версии и открывает её выпуск, а архив новой версии распаковывают поверх папки программы, закрыв KeySwitch. Папки `config` и `data` при этом сохраняются.
- Windows: окна KeySwitch растут вместе с размером текста Windows (Параметры → Специальные возможности → Размер текста), а не только с масштабом: окно настроек, редактор правил переключения, подсказки и карточка обучения. Раньше их текст оставался мелким, когда текст Windows становился крупнее. Новый размер текста окно настроек берёт при следующем открытии.
- Windows: окно настроек при крупном масштабе или размере текста помещается на экран. Раньше при масштабе 150 % на экране высотой 1080 точек его низ уходил под панель задач. Теперь окно занимает не больше рабочей области экрана, а страницы прокручиваются.

- Быстрый набор: знак, нажатый сразу после пробела, больше не пропадает. Раньше `ghbdtn` и `/`, набранные без паузы, давали `gпривет ` без знака, либо слово не исправлялось. Верно считаются и знаки перед словом, которое исправляется на паузе.
- Telegram: кавычка, пробел и следующий знак, набранные подряд, остаются на месте. Раньше из `" "` получалось `@""`.
- Сокращения: `Pause` и отмена сразу после сокращения считают его клавиши верно (раньше `btw` и `Pause` давали `btиец `), а клавиша другой программы сокращение прерывает.
- Исправление опечаток: имя в середине предложения остаётся как набрано и после щелчка мышью или паузы.
- Enter, нажатый за мгновение до вопроса о новом правиле, больше не считается ответом на него.
- Поле пароля распознаётся и при выключенном автоматическом переключении: раньше `Pause` в нём переводила пароль.
- Технический журнал (по умолчанию выключен) не хранит набранное в исключённой программе или в поле пароля, если посреди слова сменилось окно. Слово после «пароль» закрыто звёздочками во всех записях, в том числе после тире.
- Файл настроек, правил, сокращений или своих слов, который есть, но не читается (например, его держит другая программа), больше не перезаписывается значениями по умолчанию. Одна повреждённая строка истории не прячет остальные.
- Windows: если Caps Lock переключили там, где KeySwitch этого не видит (экран блокировки, программа от имени администратора), регистр букв больше не остаётся перевёрнутым до перезапуска.
- Windows: значение, вписанное перед самым закрытием окна настроек, сохраняется. Обновление, пришедшее при открытом меню значка, больше не завершается сбоем.
- Mac: буквы, набранные во время исправления слова, сохраняют Shift и Cmd; Cmd, отпущенный в поле пароля, не считается нажатым; Enter не теряется. Если macOS на мгновение отключила перехват клавиш, слово остаётся как набрано: раньше стирались не те буквы.
- Mac: слова в третьей раскладке (украинской, немецкой и других) остаются как набраны.
- Mac: обновление скачивается и на медленной линии; исключение, выбранное из списка, действует, даже если macOS называет программу на другом языке; «Сбросить настройки» сначала спрашивает; исправленные слова не попадают в обычный журнал.
- Linux: удаление пакета отзывает доступ к клавиатурам, выданный командой `sudo keyswitch --enable-wayland-input`. Раньше он оставался открытым всем программам.
- Linux, sway: пароль, набранный на экране блокировки, больше не попадает в KeySwitch. sway не сообщает программам о блокировке, и набранное считалось текстом прежнего окна. Теперь KeySwitch не смотрит на клавиши, пока ни одно окно не в фокусе, поэтому и в меню запуска программ sway он ничего не исправляет.
- Linux, Wayland: длинное сокращение не обрывается; клавиша не залипает; перехват возвращается после разблокировки, обновления пакета и переподключения клавиатуры; работают клавиши эмодзи, диктовки и смены раскладки.
- Linux, X11: буквы, набранные сразу после сокращения, больше не встают перед его текстом.
- Linux: выделенный текст не пропадает в программах, которые долго отвечают; автозапуск, выключенный в настройках рабочего стола, больше не включается сам; слова, вписанные перед закрытием окна настроек, сохраняются.
- Windows: установщик больше не удаляет ваши `*.zip`, `*.md` и `*.dll`, если KeySwitch поставлен в папку с другими файлами.

### Спасибо

- @exviper86 — попросил, чтобы переносимая версия хранила настройки рядом с собой, и масштаб окна для больших мониторов (#90).

### Если нужно вернуться на 0.84.1

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.84.1-<архитектура>.exe` со [страницы выпуска 0.84.1](https://github.com/olegius88/keyswitch/releases/tag/v0.84.1). Переносимую копию замените архивом 0.84.1; она снова будет хранить настройки в профиле.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.84.1`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.84.1.

### Модель

- Модели те же, что в 0.84.1: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.

## English

The portable version for Windows keeps its settings next to itself, the windows of KeySwitch grow with the text size of Windows, and faults of typing, the log and the versions for the Mac and Linux are fixed.

### Release files

- `KeySwitch-Setup-0.85.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.85.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.85.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.85.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.85.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.85.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.85.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.85.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.85.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Windows: the program from a portable archive keeps its settings and data next to itself, in the `config` and `data` folders beside `KeySwitch.exe`, instead of `%APPDATA%\KeySwitch` and `%LOCALAPPDATA%\KeySwitch`. The `portable.txt` file of the archive turns this on; an installed program keeps everything where it was. On its first start a portable copy copies the settings and data of the profile to itself, so the settings of an earlier portable version are not lost; the profile stays as it was. If the program's folder cannot be written (unpacked into Program Files, for example), the settings and data stay in the profile, and the log says why.
- Windows: a portable copy is no longer updated by the installer, which put the program into the profile and left the portable folder aside. The Updates page now tells of the new version and opens its release, and the archive of the new version is unpacked over the program's folder with KeySwitch closed. The `config` and `data` folders are kept.
- Windows: the windows of KeySwitch grow with the text size of Windows (Settings → Accessibility → Text size), not only with its scale: the settings window, the switching rule editor, the hints and the learning card. Before, their text stayed small when the text of Windows grew. The settings window takes a new text size the next time it opens.
- Windows: the settings window fits the screen at a large scale or text size. Before, at 150 % on a screen 1080 pixels high its bottom went under the taskbar. The window now takes no more than the screen's work area, and the pages scroll.

- Fast typing: a sign pressed right after a space no longer disappears. Before, `ghbdtn` and `/` typed without a pause gave `gпривет ` with the sign gone, or the word stayed uncorrected. Signs in front of a word corrected at a pause are counted right as well.
- Telegram: a quote, a space and the next sign typed in a row stay in place. Before, `" "` came out as `@""`.
- Abbreviations: `Pause` and undo right after an abbreviation count its keys right (`btw` and `Pause` gave `btиец `), and a key of another program ends an abbreviation.
- The correction of typos leaves a name in the middle of a sentence as typed after a click or a pause as well.
- An Enter pressed a moment before the question about a new rule is no longer taken for its answer.
- A password field is recognised with the automatic switching off as well: `Pause` converted the password in one.
- The technical log (off by default) does not hold what was typed in an excluded program or a password field when the window changes in the middle of a word. The word after «пароль» (password) is hidden behind asterisks in every line, after a dash too.
- A file of settings, rules, abbreviations or own words that is there and cannot be read (another program holds it, for example) is no longer written over with the defaults. One damaged line of the history does not hide the others.
- Windows: Caps Lock switched where KeySwitch does not see it (the lock screen, a program run as administrator) no longer leaves the case of the letters turned over until a restart.
- Windows: a value typed just before the settings window is closed is saved. An update that arrives while the menu of the tray icon is open no longer ends in a fault.
- Mac: letters typed while a word is being corrected keep their Shift and Cmd; a Cmd let go of in a password field is not taken for one still held; an Enter is not lost. If macOS switched the keyboard tap off for a moment, the word stays as typed: the wrong letters were erased before.
- Mac: words in a third layout (Ukrainian, German and others) stay as typed.
- Mac: an update downloads on a slow line; an exclusion picked from the list works where macOS names the program in another language; «Сбросить настройки» (reset the settings) asks first; corrected words do not go into the ordinary log.
- Linux: removing the package takes back the access to the keyboards given by `sudo keyswitch --enable-wayland-input`. It stayed open to every program before.
- Linux, sway: a password typed in the lock screen no longer reaches KeySwitch. sway does not tell programs that it is locked, and what was typed there counted as text of the window before it. KeySwitch now does not look at the keys while no window has the focus, so it corrects nothing in sway's menu of programs either.
- Linux, Wayland: a long abbreviation is not cut off; keys do not stay down; the keys are taken again after an unlock, an update of the package and a keyboard plugged in anew; the emoji, dictation and layout keys work.
- Linux, X11: letters typed right after an abbreviation no longer come before its text.
- Linux: selected text is not lost in programs that are slow to answer; a start with the system switched off in the desktop's settings no longer comes back by itself; words typed just before the settings window closes are saved.
- Windows: the installer no longer deletes your `*.zip`, `*.md` and `*.dll` when KeySwitch is installed into a folder with other files.

### Thanks

- @exviper86 asked for the portable version to keep its settings next to itself, and for a window scale on large monitors (#90).

### Going back to 0.84.1

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.84.1-<architecture>.exe` from the [0.84.1 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.84.1) over it. Replace a portable copy with the 0.84.1 archive; it keeps its settings in the profile again.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.84.1`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.84.1 archive.

### Model

- The models are the same as in 0.84.1: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
