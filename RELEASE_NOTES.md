# KeySwitch 0.89.0

## Русский

Раскладка переключается уже на второй букве, а короткие английские слова вроде `gcc` и `vm` тоже исправляются. В настройках можно включить букву «ё», а окна KeySwitch в Windows сделать крупнее.

### Файлы выпуска

- `KeySwitch-Setup-0.89.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.89.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.89.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.89.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.89.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.89.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.89.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.89.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.89.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Раскладка меняется на второй букве слова, если слова так не начинаются: `щк` сразу становится `or`, `пщ` — `go`, `gj` — `по`. Раньше программа ждала третьей буквы. Когда слово закончено, его проверяет вся модель, поэтому русские сокращения вроде `цфо` остаются как набраны.
- Короткие английские слова из двух и трёх букв исправляются чаще: `собери это через псс и запусти` становится `собери это через gcc и запусти`, `запусти мь на сервере` — `запусти vm на сервере`.
- Русское слово с опечаткой сразу после английского больше не остаётся латинскими буквами: `поставил python ctxqfc проверю` становится `поставил python сейчас проверю`.
- Английское название, набранное с забытым переключением, исправляется чаще, особенно со знаками внутри или сразу после него: `раньше писал на С№ и на Java` становится `раньше писал на C# и на Java`, `сайт на тучеюоыб а` — `сайт на next.js, а`, `возьми фкпмх0ъ и` — `возьми argv[0] и`, `собери через мсзлп а` — `собери через vcpkg а`.
- Новая настройка «Расставлять ё» рядом с исправлением опечаток, по умолчанию выключена. Слово, которое пишется только с «ё», получает её после пробела или знака: `еще` становится `ещё`, `самолет` — `самолёт`. Слова с двумя написаниями, например `все` и `всё`, не меняются. Отменяется такая замена так же, как исправление опечатки.
- Windows: новая настройка «Размер окон» на странице «Внешний вид и система». Она увеличивает окно настроек, окно правила и подсказки до 200 % сверх масштаба экрана и размера текста Windows.
- Windows: страница настроек прокручивается вслед за клавиатурой. Раньше Tab и стрелки уводили на настройку ниже края окна, и её не было видно.
- Windows: пояснение, которое появляется под указателем на настройке, теперь такого же размера, как остальной текст окна.
- Mac: у KeySwitch свой значок в Finder и в системных настройках. Раньше там был пустой значок, общий для программ без своего.

### Спасибо

- @nartim88 — сообщил, что на Mac у программы нет значка, и нашёл причину (#95).
- @exviper86 — показал, что окна KeySwitch мелкие рядом с окнами Windows 11, и предложил выбирать их размер (#90).

### Если нужно вернуться на 0.88.2

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.88.2-<архитектура>.exe` со [страницы выпуска 0.88.2](https://github.com/olegius88/keyswitch/releases/tag/v0.88.2). Переносимую копию замените архивом 0.88.2, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.88.2`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.88.2.

### Модель

- Новая модель выбора раскладки: `context-v3-e606900141be` вместо `context-v3-debe2a593049`. Новая модель раннего переключения: `prefix-v6-304155168d4c` вместо `prefix-v5-daeb02b15087`; с третьей буквы она та же. Модель намерений прежняя: `intent-v1-8bccdf50b028`.
- Закрытый тест: 1 809 строк, 906 из них набраны верно. Внутри текста не испорчено ни одной, в первом слове испорчена одна из 901, та же, что у прежней модели; исправлено 899 из 901 первых слов, набранных в чужой раскладке. В сообщениях разработчиков с забытым переключением верными стали 798 из 845 вместо 783.

## English

The layout is switched at the second letter already, and short English words such as `gcc` and `vm` are corrected too. The letter ё can be turned on in the settings, and the windows of KeySwitch on Windows can be made larger.

### Release files

- `KeySwitch-Setup-0.89.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.89.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.89.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.89.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.89.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.89.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.89.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.89.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.89.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- The layout changes at the second letter of a word where words do not begin so: `щк` becomes `or` at once, `пщ` becomes `go`, and `gj` becomes `по`. It used to wait for the third letter. When the word is finished the whole model checks it, so Russian abbreviations such as `цфо` stay as typed.
- Short English words of two and three letters are corrected more often: `собери это через псс и запусти` becomes `собери это через gcc и запусти`, and `запусти мь на сервере` becomes `запусти vm на сервере`.
- A Russian word with a typo right after an English one no longer stays in Latin letters: `поставил python ctxqfc проверю` becomes `поставил python сейчас проверю`.
- An English name typed with the switch forgotten is corrected more often, above all with signs in it or right after it: `раньше писал на С№ и на Java` becomes `раньше писал на C# и на Java`, `сайт на тучеюоыб а` becomes `сайт на next.js, а`, `возьми фкпмх0ъ и` becomes `возьми argv[0] и`, and `собери через мсзлп а` becomes `собери через vcpkg а`.
- A new setting «Расставлять ё» (put the letter ё in) beside the correction of typos, off by default. A Russian word that is written with ё alone gets it after a space or a sign: `еще` becomes `ещё`, and `самолет` becomes `самолёт`. Words with two spellings, such as `все` and `всё`, stay. It is undone the way a corrected typo is.
- Windows: a new setting «Размер окон» (size of the windows) on the page «Внешний вид и система» (appearance and system). It makes the settings window, the rule window and the hints larger, up to 200 % on top of the scale of the screen and the text size of Windows.
- Windows: a page of the settings scrolls after the keyboard. Tab and the arrow keys used to lead to a setting below the edge of the window, out of sight.
- Windows: the explanation shown under the pointer on a setting has the size of the rest of the text of the window.
- Mac: KeySwitch has its own icon in Finder and in the system settings. It used to be the blank one of programs without an icon.

### Thanks

- @nartim88 told that the program had no icon on a Mac and found the reason (#95).
- @exviper86 showed that the windows of KeySwitch are small beside those of Windows 11 and proposed to choose their size (#90).

### Going back to 0.88.2

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.88.2-<architecture>.exe` from the [0.88.2 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.88.2) over it. Replace a portable copy with the 0.88.2 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.88.2`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.88.2 archive.

### Model

- A new model of the layout choice: `context-v3-e606900141be` instead of `context-v3-debe2a593049`. A new model of the early switch: `prefix-v6-304155168d4c` instead of `prefix-v5-daeb02b15087`; from the third letter on it is the same. The model of intent is the same: `intent-v1-8bccdf50b028`.
- The sealed test: 1 809 rows, 906 of them typed right. None was spoiled inside a text, and one of 901 first words was, the same one as with the previous model; 899 of 901 first words typed in the wrong layout were corrected. Of the messages of developers with a forgotten switch 798 of 845 come out as meant, where 783 did.
