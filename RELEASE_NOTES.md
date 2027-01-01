# KeySwitch 0.100.0

## Русский

Короткое русское слово с опиской вдвое реже становится набором латинских букв. В Linux исправлена запятая после английского слова при быстрой печати.

### Файлы выпуска

- `KeySwitch-Setup-0.100.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.100.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.100.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.100.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.100.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.100.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.100.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.100.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.100.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Короткое слово с опиской программа принимала за английское, набранное не в той раскладке: `кще раз` становилось `rot раз`, `мне кажется этп` — `мне кажется 'ng`. Теперь такое слово обычно остаётся русским, а описку, которую программа умеет исправлять, она исправит: `мне кажется ысё` становится `мне кажется всё`.
- На 18 966 открытых сообщений с настоящими описками авторов так портились 116 слов, теперь 52.
- Английские слова, набранные в русской раскладке, исправляются как раньше: в 3600 сообщениях разработчиков неверны 274 слова, столько же, сколько в 0.99.0.
- Linux: при быстрой печати после английского слова иногда оставался `?` вместо запятой: `docker? на сервер`. Программа читала поле в тот миг, когда нажималась следующая клавиша, и отказывалась от исправления. Теперь она читает поле ещё раз.

### Если нужно вернуться на 0.99.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.99.0-<архитектура>.exe` со [страницы выпуска 0.99.0](https://github.com/olegius88/keyswitch/releases/tag/v0.99.0). Переносимую копию замените архивом 0.99.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.99.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.99.0.

### Модель

- Новая модель раскладки: `context-v3-2f3a4411a062`. Все веса модели 0.99.0 остались прежними, к ним добавлена маленькая часть, которая узнаёт русское слово с опиской. Она может только оставить слово как набрано.
- Закрытый тест: внутри текста не испорчена ни одна из 777 верно набранных строк. Из 771 верного первого слова не испорчено ни одно. Из 771 первого слова, набранного в чужой раскладке, исправлены 769.
- `prefix-v6-f4b3707a914a` и `intent-v1-8bccdf50b028` те же, что в 0.99.0.

## English

A short Russian word with a slip comes out in Latin letters half as often. On Linux the comma after an English word is right in fast typing.

### Release files

- `KeySwitch-Setup-0.100.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.100.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.100.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.100.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.100.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.100.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.100.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.100.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.100.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- The program took a short word with a slip for an English one typed in the wrong layout: `кще раз` became `rot раз`, `мне кажется этп` `мне кажется 'ng`. Such a word usually stays Russian now, and a slip the program can put right is put right: `мне кажется ысё` becomes `мне кажется всё`.
- In 18,966 open messages with the slips their authors really made 116 words were spoiled so, and 52 are now.
- English words typed in the Russian layout are put right as before: in 3,600 messages of developers 274 words are wrong, as many as in 0.99.0.
- Linux: in fast typing a `?` sometimes stayed for the comma after an English word: `docker? на сервер`. The program read the field at the moment the next key was pressed and gave the correction up. It reads the field once more now.

### Going back to 0.99.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.99.0-<architecture>.exe` from the [0.99.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.99.0) over it. Replace a portable copy with the 0.99.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.99.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.99.0 archive.

### Model

- A new layout model: `context-v3-2f3a4411a062`. Every weight of the model of 0.99.0 stays as it was; a small part is added that tells a Russian word with a slip. It can only leave a word as typed.
- The closed test: of 777 rows typed right inside a text none was spoiled. Of 771 first words typed right none was. Of 771 first words typed in the wrong layout 769 were put right.
- `prefix-v6-f4b3707a914a` and `intent-v1-8bccdf50b028` are the same as in 0.99.0.
