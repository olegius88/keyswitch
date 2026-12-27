# KeySwitch 0.94.0

## Русский

Слово в чужой раскладке исправляется раньше, уже с третьей буквы, а в Linux X11 последнее слово сообщения исправляется до Enter.

### Файлы выпуска

- `KeySwitch-Setup-0.94.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.94.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.94.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.94.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.94.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.94.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.94.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.94.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.94.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Слово, набранное не в той раскладке, исправляется с третьей буквы. Раньше программа почти всегда ждала четвёртую, а слово из трёх букв стояло неверным до пробела: `агт` вместо `fun`, `фзш` вместо `api`, `rfr` вместо `как`. Теперь она смотрит, с каких трёх и четырёх букв начинаются слова в обоих языках. Верно набранные русские слова это не трогает.
- Слова заглавными тоже исправляются прямо во время набора: `ЗРЗ` становится `PHP`, а `ФЗШ` — `API` на третьей букве, а не после пробела. Так же с именами, где заглавная внутри (`jQuery`, `iOS`), и со словами, перед которыми стоит знак (`.net`, `[code]`).
- Linux, X11: последнее слово сообщения и знак после него исправляются до того, как Enter отправит сообщение. Раньше `jr` и Enter отправляли `jr` вместо `ок`. Enter можно выключить в настройках, а сокращение теперь раскрывается и по нему. Если перед Enter исправлять нечего, он идёт в окно сразу, как и прежде.
- Linux: пароль в терминале остаётся таким, каким вы его набрали. Раньше `gfhjkm` в ответ на запрос `sudo` или `su` превращалось в `пароль`, а на экране этого не видно, потому что терминал пароль не показывает. Приглашение на другом компьютере (`sudo` внутри `ssh`) и внутри `tmux` программа не видит.
- Shift, нажатый для следующей заглавной буквы, больше не отменяет исправление слова перед ней: при быстром наборе `VS Code` оставалось `МЫ Code`.
- Знаки после исправленного слова выходят верно: `"работа Docker".` заканчивалось как `Docker@.`, запятая после `char[]` становилась вопросительным знаком, `async/await.` в конце сообщения выходило `async/await/`.
- Слово, исправленное с опозданием, на паузе или по Enter, попадает в историю и в счётчик, как любое другое исправление.

### Если нужно вернуться на 0.93.1

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.93.1-<архитектура>.exe` со [страницы выпуска 0.93.1](https://github.com/olegius88/keyswitch/releases/tag/v0.93.1). Переносимую копию замените архивом 0.93.1, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.93.1`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.93.1.

### Модель

- Новая модель начала слова: `prefix-v6-29042135167d`. Контекстная модель прежняя: `context-v3-c019a1e1fcb5`, модель намерений тоже: `intent-v1-8bccdf50b028`.
- Закрытый тест: 1743 строки, 874 из них набраны верно. Ни одна из них не испорчена, ни внутри текста, ни в первом слове; исправлено 867 из 868 первых слов, набранных в чужой раскладке.
- Открытая проверка: 3600 сообщений разработчиков набраны без единого переключения раскладки. На Windows верно вышли 3320, в 0.93.1 — 3312; в Linux (X11) — 3320, в 0.93.1 — 2765. Пока набираются английские слова, неверные буквы на экране видны на 35 % клавиш, раньше — на 42 %.

## English

A word in the wrong layout is corrected sooner, from its third letter, and on Linux X11 the last word of a message is corrected before Enter.

### Release files

- `KeySwitch-Setup-0.94.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.94.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.94.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.94.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.94.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.94.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.94.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.94.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.94.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- A word typed in the wrong layout is corrected from its third letter. The program used to wait for a fourth one nearly always, and a word of three letters stood wrong until the space: `агт` for `fun`, `фзш` for `api`, `rfr` for `как`. Now it looks at which three and four letters words of either language begin with. Russian words typed right are left alone.
- Words in capitals are corrected while you type them too: `ЗРЗ` becomes `PHP` and `ФЗШ` becomes `API` at the third letter, not after the space. So do names with a capital inside (`jQuery`, `iOS`) and words with a sign before them (`.net`, `[code]`).
- Linux, X11: the last word of a message and the sign after it are corrected before Enter sends the message. `jr` and Enter used to send `jr` where `ок` was meant. Enter can be switched off in the settings, and an abbreviation is now replaced at it too. With nothing to correct before it, Enter goes to the window at once, as before.
- Linux: a password typed in a terminal stays as you typed it. `gfhjkm` at the prompt of `sudo` or `su` used to become `пароль`, and nothing on the screen showed it, for a terminal does not show a password. A prompt on another computer (`sudo` inside `ssh`) or inside `tmux` is not known to the program.
- Shift pressed for the next capital letter no longer cancels the correction of the word before it: `VS Code` typed fast stayed `МЫ Code`.
- The signs after a corrected word come out right: `"работа Docker".` ended as `Docker@.`, the comma after `char[]` became a question mark, and `async/await.` at the end of a message came out as `async/await/`.
- A word corrected late, at a pause or at Enter, is in the history and counted, as any other correction.

### Going back to 0.93.1

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.93.1-<architecture>.exe` from the [0.93.1 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.93.1) over it. Replace a portable copy with the 0.93.1 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.93.1`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.93.1 archive.

### Model

- A new model of the start of a word: `prefix-v6-29042135167d`. The context model is as before: `context-v3-c019a1e1fcb5`, and so is the model of intent: `intent-v1-8bccdf50b028`.
- The sealed test: 1743 rows, 874 of them typed right. None was spoiled, neither inside a text nor in its first word; 867 of 868 first words typed in the other layout came back.
- An open check: 3600 messages of developers were typed without a single change of layout. On Windows 3320 came out right, 3312 with 0.93.1; on Linux (X11) 3320, 2765 with 0.93.1. While English words are typed, wrong letters are on the screen for 35 % of the keys, 42 % before.
