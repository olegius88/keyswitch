# KeySwitch 0.91.0

## Русский

Если раскладку вы не переключаете, а оставляете программе, запятые, точки и двоеточия после английских слов теперь выходят правильно. Названия с цифрами вроде `F5` и `h1` тоже исправляются чаще.

### Файлы выпуска

- `KeySwitch-Setup-0.91.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.91.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.91.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.91.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.91.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.91.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.91.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.91.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.91.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Знаки после английского слова выходят такими, какими вы их набрали. Программа включала для слова английскую раскладку, и следующая запятая печаталась вопросительным знаком: `купил iPhone? а зарядки нет`. Теперь будет `купил iPhone, а зарядки нет`, `открой Google Maps: там видно`, `есть в Google Chrome?`. Запятая исправляется вместе со следующим словом, остальные знаки — после пробела.
- Если вы сами переключились на английский, знаки не меняются. Пути и адреса вроде `src/main/` и `https://` тоже остаются как набраны.
- Английские названия из букв и цифр исправляются чаще: `нажми А5 и обнови страницу` становится `нажми F5 и обнови страницу`, `размер заголовка р1 на странице` — `размер заголовка h1 на странице`. Русские остаются: `трасса А5 закрыта`, `квартира 40 м2 в центре`.
- Номер версии после английского слова сохраняет точку: `работает на Node 26.1 и новее`, а не `26/1`.
- Знак перед английским названием меняется вместе с ним: `данные в $config и дальше`, а не `;config`.
- Mac: всё это работает и в раскладке «Русская», где запятая и точка стоят на других клавишах, чем в «Русской – ПК».
- Отмена исправления срабатывает и после английского слова с точкой. Раньше она в этом месте ничего не делала.
- Windows: переносимая копия теперь обновляется сама, прямо в своей папке. Настройки и данные сохраняются, а снаружи не появляется ни ярлыков, ни записи в списке программ. С 0.90.0 и более ранних версий её нужно один раз обновить вручную: закройте KeySwitch и распакуйте новый архив поверх папки.
- Windows: горячую клавишу можно нажать, а не вписывать. Рядом с каждым полем на странице «Горячие клавиши» появилась кнопка «Задать»: нажмите её, потом само сочетание, и оно сохранится.
- Windows: если KeySwitch не запускается вместе с системой, причина написана под настройкой и на странице «Обзор». Раньше такое предупреждение исчезало через секунду.
- Описания настроек больше не обрываются на середине фразы.
- Настройка «Запускать свёрнутым в трей» теперь называется «Не открывать окно при запуске с Windows»: только на такой запуск она и действовала.

### Спасибо

- jamshikarno на NNM-Club — подробно описал, чего не хватает переносимой версии и окну настроек.

### Если нужно вернуться на 0.90.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.90.0-<архитектура>.exe` со [страницы выпуска 0.90.0](https://github.com/olegius88/keyswitch/releases/tag/v0.90.0). Переносимую копию замените архивом 0.90.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.90.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.90.0.

### Модель

- Новая контекстная модель: `context-v3-e5ca3d6f8d12`. Остальные прежние: `prefix-v6-304155168d4c` и `intent-v1-8bccdf50b028`.
- Закрытый тест: 1794 строки, 899 из них набраны верно. Внутри текста не испорчено ни одной, в первом слове испорчена одна из 895, та же, что у прежней модели; исправлено 893 из 895 первых слов, набранных в чужой раскладке. В сообщениях разработчиков с забытым переключением верно вышли 792 из 842.
- Открытая проверка знаков: 2400 сообщений разработчиков набраны без единого переключения раскладки. Верно вышли 2041, в 0.89.0 — 1627.

## English

If you leave the layout to the program and do not switch it, the commas, full stops and colons after English words come out right now. Names with digits such as `F5` and `h1` are corrected more often too.

### Release files

- `KeySwitch-Setup-0.91.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.91.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.91.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.91.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.91.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.91.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.91.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.91.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.91.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- The signs after an English word come out as you typed them. The program turned the English layout on for the word, and the comma after it was typed as a question mark: `купил iPhone? а зарядки нет`. It is `купил iPhone, а зарядки нет` now, and so with `открой Google Maps: там видно` and `есть в Google Chrome?`. The comma is corrected with the word after it, the other signs after the space.
- Where you switched to English yourself, the signs do not change. Paths and addresses such as `src/main/` and `https://` stay as typed too.
- English names of letters and digits are corrected more often: `нажми А5 и обнови страницу` becomes `нажми F5 и обнови страницу`, and `размер заголовка р1 на странице` becomes `размер заголовка h1 на странице`. Russian ones stay: `трасса А5 закрыта`, `квартира 40 м2 в центре`.
- The number of a version after an English word keeps its full stop: `работает на Node 26.1 и новее`, not `26/1`.
- A sign before an English name changes with it: `данные в $config и дальше`, not `;config`.
- Mac: all of this works in the layout «Русская» (Russian) too, where the comma and the full stop are on other keys than in «Русская – ПК» (Russian – PC).
- Undoing a correction works after an English word with a full stop as well. It did nothing there before.
- Windows: a portable copy updates itself now, right in its folder. The settings and data are kept, and nothing appears outside: no shortcut and no entry in the list of programs. From 0.90.0 and older it has to be updated by hand once: close KeySwitch and unpack the new archive over the folder.
- Windows: a hotkey can be pressed instead of written. Beside each field of the page «Горячие клавиши» (hotkeys) there is a button «Задать» (set): press it, then the keys, and they are stored.
- Windows: if KeySwitch does not start with the system, the reason stands under the setting and on the page «Обзор» (overview). Such a warning used to vanish after a second.
- The descriptions of settings are no longer cut in the middle of a sentence.
- The setting «Запускать свёрнутым в трей» (start minimized to the tray) is called «Не открывать окно при запуске с Windows» (do not open the window when starting with Windows) now: that start is the only one it ever applied to.

### Thanks

- jamshikarno on NNM-Club told in detail what the portable version and the settings window lacked.

### Going back to 0.90.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.90.0-<architecture>.exe` from the [0.90.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.90.0) over it. Replace a portable copy with the 0.90.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.90.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.90.0 archive.

### Model

- A new context model: `context-v3-e5ca3d6f8d12`. The others are as before: `prefix-v6-304155168d4c` and `intent-v1-8bccdf50b028`.
- The sealed test: 1794 rows, 899 of them typed right. None was spoiled inside a text, and one of 895 first words was, the same one as with the previous model; 893 of 895 first words typed in the other layout came back. Of the messages of developers with a forgotten switch 792 of 842 came out right.
- An open check of the signs: 2400 messages of developers were typed without a single change of layout. 2041 came out right, 1627 with 0.89.0.
