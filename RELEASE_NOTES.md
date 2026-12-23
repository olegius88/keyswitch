# KeySwitch 0.86.2

## Русский

Исправления надёжнее при быстром наборе, а настройки переживают отключение питания.

### Файлы выпуска

- `KeySwitch-Setup-0.86.2-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.86.2-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.86.2-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.86.2-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.86.2-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.86.2-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.86.2_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.86.2-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.86.2-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Настройки, правила, сокращения, свои слова и подсказки не пропадают, если питание отключилось сразу после сохранения. Раньше новый файл вставал на место старого до того, как его содержимое оказывалось на диске: при проверке на Windows 11 со сбросом машины 12 файлов из 222 вернулись заполненными нулями.
- Два слова, набранные без отпускания клавиш, исправляются оба: `GHBDTN VBH ` с зажатым `Shift` становится `ПРИВЕТ МИР `. Раньше первое слово оставалось как набрано.
- Слово больше не портится, если после него стоит второй пробел. В полях, текст которых программа не может прочитать, `ghbdtn`, два пробела и Enter могли дать `gпривет `.
- Firefox: слова исправляются по пробелу в чатах, почте и других полях с оформлением. Раньше `tcnm ` там могло остаться как набрано.
- Технический журнал, который по умолчанию выключен, больше не хранит цифры чисел и пароль, набранный по запросу программы в терминале: вместо них нули и звёздочки. Если этот журнал у вас был включён, прежние файлы `keyswitch.log` можно удалить.
- Windows: второй быстрый Enter больше не теряется, когда первый ждал исправления слова.
- Windows: установленная программа больше не берёт настройки переносимой копии, если установщик запустили из браузера, который открыла эта копия.
- Windows: если автоматическому обновлению мешает файл, занятый другой программой (антивирусом, резервным копированием), KeySwitch больше не остаётся закрытым. Прежняя версия запускается снова, а обновление повторится через день или сразу по кнопке «Установить сейчас».
- Windows: удаление установленной программы больше не отключает автозапуск переносимой копии.
- Mac: если заменить русскую или английскую раскладку в системных настройках, KeySwitch находит новую сразу, без перезапуска.
- Mac: KeySwitch работает и тогда, когда открыто одно из его окон с вопросом или ошибкой. Раньше исправления и меню останавливались, пока окно не закрывали.
- Mac: если открыть KeySwitch прямо из «Загрузок», программа попросит перенести её в «Программы». Раньше она записывала в автозапуск временный путь и после перезагрузки сама не запускалась.
- Mac: в строке меню можно показывать флаги вместо букв, как и обещает настройка.
- Mac: обновление скачивается и у тех, кто изменил настройки `curl`.
- Linux, сеанс X11: пароль, набранный на экране блокировки, больше не читается. Раньше программа могла принять его за слово, исправить и записать в историю исправлений. Если вы блокируете экран в Xfce, MATE, Cinnamon, KDE или GNOME, очистите историю в настройках программы. Экраны блокировки i3lock и slock программа пока не узнаёт.
- Linux, сеанс X11: при быстром наборе буквы не теряются и слова не портятся, если следующее слово начато, пока исправляется предыдущее. Раньше вместо `привет` могло выйти `приет`, а вместо `hello слово` — `hellсловов`. То же при наборе через удалённое управление (TeamViewer) и экранную клавиатуру.
- Linux, сеанс X11: слово в кавычках-ёлочках, набранных с правым Alt, при ручном переводе не портится.
- Linux: в сеансе Wayland окно настроек показывает, что исправление по Enter и Tab работает. Раньше переключатели были серыми, хотя исправление действовало.

### Если нужно вернуться на 0.86.1

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.86.1-<архитектура>.exe` со [страницы выпуска 0.86.1](https://github.com/olegius88/keyswitch/releases/tag/v0.86.1). Переносимую копию замените архивом 0.86.1, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.86.1`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.86.1.

### Модель

- Модели те же, что в 0.86.1: `context-v3-7da2fbfacec5`, `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.

## English

Corrections are safer in fast typing, and the settings survive a power cut.

### Release files

- `KeySwitch-Setup-0.86.2-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.86.2-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.86.2-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.86.2-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.86.2-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.86.2-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.86.2_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.86.2-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.86.2-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- The settings, rules, abbreviations, own words and hints are not lost when the power goes right after they are saved. The new file used to take the place of the old one before its contents were on the disk: on a Windows 11 machine reset during saves 12 files of 222 came back full of zeros.
- Two words typed without letting the keys go are both corrected: `GHBDTN VBH ` with `Shift` held becomes `ПРИВЕТ МИР `. The first word used to stay as typed.
- A word is no longer spoilt when a second space stands after it. In fields whose text the program cannot read, `ghbdtn`, two spaces and Enter could give `gпривет `.
- Firefox: words are corrected at the space in chats, mail and other fields with formatting. `tcnm ` could stay there as typed.
- The technical log, which is off by default, no longer holds the digits of numbers or a password typed where a program asks for it in a terminal: zeros and stars stand in their place. If you had this log on, its earlier `keyswitch.log` files can be deleted.
- Windows: a quick second Enter is no longer lost while the first one waits for a word to be corrected.
- Windows: an installed program no longer takes the settings of a portable copy when its installer was started from a browser that copy had opened.
- Windows: when an automatic update is stopped by a file another program holds (an antivirus, a backup), KeySwitch is no longer left closed. The old version starts again, and the update is tried again a day later, or at once with the «Установить сейчас» (install now) button.
- Windows: removing the installed program no longer switches off the start with Windows of a portable copy.
- Mac: when the Russian or the English layout is replaced in the system settings, KeySwitch finds the new one at once, without a restart.
- Mac: KeySwitch works while one of its windows with a question or an error is open. Corrections and the menu used to stop until the window was closed.
- Mac: KeySwitch opened right from Downloads asks to be moved to Applications. It used to write a temporary path as its start at login and did not start by itself after a restart.
- Mac: the menu bar can show flags instead of letters, as the setting says.
- Mac: an update is downloaded for those who changed the settings of `curl` too.
- Linux, an X11 session: a password typed into the lock screen is no longer read. The program could take it for a word, correct it and keep it in the history of corrections. If you lock the screen in Xfce, MATE, Cinnamon, KDE or GNOME, clear the history in the settings. The lock screens i3lock and slock are still not known to the program.
- Linux, an X11 session: no letters are lost and no words spoilt in fast typing when the next word is begun while the one before it is being corrected. `привет` could come out as `приет`, and `hello слово` as `hellсловов`. The same goes for typing through a remote control (TeamViewer) or an on-screen keyboard.
- Linux, an X11 session: a word in «» signs typed with the right Alt is no longer spoiled when it is converted by hand.
- Linux: in a Wayland session the settings window shows that the correction at Enter and Tab works. The switches used to be grey although it did.

### Going back to 0.86.1

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.86.1-<architecture>.exe` from the [0.86.1 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.86.1) over it. Replace a portable copy with the 0.86.1 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.86.1`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.86.1 archive.

### Model

- The models are the same as in 0.86.1: `context-v3-7da2fbfacec5`, `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
