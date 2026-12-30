# KeySwitch 0.97.0

## Русский

Верно набранное русское слово вдвое реже превращается в латиницу, даже если в нём описка. Названия из буквы и числа вроде `A54` и `v2` исправляются чаще.

### Файлы выпуска

- `KeySwitch-Setup-0.97.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.97.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.97.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.97.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.97.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.97.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.97.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.97.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.97.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Русское слово с опиской, начало слова и редкое сокращение остаются как набраны: `чеез` больше не становится `xttp`, `ГТД-1250` — `UNL-1250`, а `УКСС` — `ERCC`. Раньше такое слово превращалось в латиницу, раскладка уходила в английскую, и слово приходилось набирать заново. В 19 759 русских сообщений с описками, набранных в верной раскладке, испорченных слов стало 135, а в 0.96.5 их было 268.
- Латинское обозначение с числом в начале русской фразы остаётся латинским: `F-19` больше не становится `А-19`.
- Телефоны, машины, версии и другие названия с числом, набранные в русской раскладке, исправляются чаще: `телефон A54` вместо `телефон Ф54`, `версия v2` вместо `версия м2`. В новостях 2023 года, на которых модель не училась, верно выходят 1486 таких названий из 1728, в 0.96.5 — 1358. В живых комментариях — 2593 из 3213, было 2503.
- Русские обозначения реже портятся: `м3` после числа больше не становится `v3`, а трасса `А12` — `F12`. Остаются русскими и названия, которые пишут русскими буквами: `лекция в А12`, `ауди а6`.
- Windows: слова, набранные на клавиатуре «США», которую добавили к русскому или другому языку, теперь исправляются. Раньше программа судила о раскладке по языку, к которому та добавлена, и без английского языка в системе не начинала работать вовсе.
- Windows: если KeySwitch включён, но исправлять не может, он говорит почему: в подсказке значка, в первой строке его меню, на странице «Обзор» и в журнале. Например, в системе нет английской раскладки или окно принадлежит программе, запущенной от имени администратора.
- Первое слово в новом окне исправляется, даже если в прежнем только что нажали стрелку или Escape. Раньше короткое слово в поле, которое программа не читает (например, в поиске Windows), оставалось как набрано.
- Linux, GNOME 45–51 и Cinnamon: пароль, набранный в запросе самого рабочего стола (например, пароль администратора), программа больше не трогает. Раньше набранное там в чужой раскладке могло исправиться и попасть в историю замен. В GNOME после обновления нужно один раз выйти из учётной записи и войти снова.
- Linux: KeySwitch работает в сеансе Cinnamon на Wayland (Cinnamon 6.8 и новее, Linux Mint 27).

### Спасибо

- @VDanchAI — сообщил в #100, что слова не исправляются, хотя значок в трее есть.
- Yuri Rodionov (@RUV64) — поддержка Cinnamon на Wayland началась с его правки.

### Если нужно вернуться на 0.96.5

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.96.5-<архитектура>.exe` со [страницы выпуска 0.96.5](https://github.com/olegius88/keyswitch/releases/tag/v0.96.5). Переносимую копию замените архивом 0.96.5, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.96.5`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.96.5.

### Модель

- Новая модель слов `context-v3-b9bf6a426b90`; `prefix-v6-f4b3707a914a` и `intent-v1-8bccdf50b028` прежние.
- Закрытый тест: внутри текста не испорчена ни одна из 750 верно набранных строк. Из 746 верных первых слов не испорчено ни одно. Из 746 первых слов, набранных в чужой раскладке, исправлены 744.
- Открытая проверка: из 3600 сообщений разработчиков, набранных без единого переключения раскладки, верно вышли 3326: столько же, сколько в 0.96.5.
- Модель теперь знает, на скольких страницах встречается каждое сокращение: счёт взят по 5,39 млн русских страниц открытого собрания FineWeb2 (ODC-By 1.0).

## English

A Russian word typed right turns into Latin letters half as often, even with a slip in it. Names of a letter and a number such as `A54` and `v2` are put right more often.

### Release files

- `KeySwitch-Setup-0.97.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.97.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.97.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.97.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.97.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.97.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.97.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.97.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.97.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- A Russian word with a slip, the beginning of a word and a rare abbreviation stay as typed: `чеез` (for `через`) no longer becomes `xttp`, nor `ГТД-1250` `UNL-1250`, nor `УКСС` `ERCC`. Such a word used to turn into Latin letters and the layout went to English, so it had to be typed again. In 19,759 Russian messages with slips, typed in the right layout, 135 words are spoiled now and 268 were in 0.96.5.
- A Latin name with a number that opens a Russian phrase stays Latin: `F-19` no longer becomes `А-19`.
- Phones, cars, versions and other names with a number typed in the Russian layout are put right more often: `телефон A54`, not `телефон Ф54`, and `версия v2`, not `версия м2`. In news of 2023, which the model did not learn from, 1,486 such names of 1,728 come out right, 1,358 in 0.96.5. In everyday comments 2,593 of 3,213 do, 2,503 before.
- Russian names are spoiled less: `м3` after a number no longer becomes `v3`, nor the road `А12` the key `F12`. So are names people write in Russian letters: `лекция в А12`, `ауди а6`.
- Windows: words typed on the US keyboard added to Russian or to another language are corrected now. The program went by the language a layout is added to, and with no English language in the system it did not start to work at all.
- Windows: when KeySwitch is on and cannot correct, it says why: in the tooltip of the icon, on the first line of its menu, on the page «Обзор» (Overview) and in the log. The system has no English layout, for example, or the window belongs to a program run as administrator.
- The first word in a new window is corrected even if an arrow or Escape was pressed in the one before. A short word in a field the program cannot read, such as the search of Windows, used to stay as typed.
- Linux, GNOME 45–51 and Cinnamon: a password typed into a prompt of the desktop itself, such as the one for an administrator's password, is left alone. Typed in the other layout, it could be corrected there and kept in the history of corrections. In GNOME log out and back in once after the update.
- Linux: KeySwitch works in a Cinnamon session on Wayland (Cinnamon 6.8 and later, Linux Mint 27).

### Thanks

- @VDanchAI, who told in #100 that words were not corrected though the icon was there.
- Yuri Rodionov (@RUV64), with whose change the support of Cinnamon on Wayland began.

### Going back to 0.96.5

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.96.5-<architecture>.exe` from the [0.96.5 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.96.5) over it. Replace a portable copy with the 0.96.5 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.96.5`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.96.5 archive.

### Model

- A new model of words, `context-v3-b9bf6a426b90`; `prefix-v6-f4b3707a914a` and `intent-v1-8bccdf50b028` are the same.
- The closed test: of the 750 rows typed right inside a text none was spoiled. Of the 746 first words typed right none was spoiled. Of the 746 first words typed in the wrong layout 744 were put right.
- The open check: of 3,600 messages of developers typed without a single change of layout 3,326 came out right, as many as in 0.96.5.
- The model now knows how many pages hold an abbreviation: they were counted in 5.39 million Russian pages of the open collection FineWeb2 (ODC-By 1.0).
