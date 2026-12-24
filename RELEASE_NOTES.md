# KeySwitch 0.88.0

## Русский

Русские слова перед запятой, точкой и вопросом исправляются чаще, а исправленное слово реже возвращается обратно.

### Файлы выпуска

- `KeySwitch-Setup-0.88.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.88.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.88.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.88.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.88.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.88.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.88.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.88.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.88.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Русское слово, набранное в английской раскладке, исправляется вместе со знаком сразу после него, если раньше этот знак мешал. В начале поля `etlen? а потом вернутся` становится `уедут, а потом вернутся`, `DDG? говорят, вырос` — `ВВП, говорят, вырос`, `ccele? говорят, одобрили` — `ссуду, говорят, одобрили`.
- Русское слово между двумя английскими остаётся исправленным: `перенёс backup gj ssh` снова становится `перенёс backup по ssh`. В 0.86.0–0.87.0 такое слово иногда возвращалось к набранным буквам.
- Короткое английское название, набранное в русской раскладке, остаётся исправленным и перед русским словом: `проверь ьк и ветку` становится `проверь mr и ветку`, `это уже м4 или нет` — `это уже v4 или нет`.
- Если передвинуть курсор стрелками там, где программа не видит текст поля (например, в окне удалённого рабочего стола), слово от шести букв исправляется сразу. Раньше `gfhfkktkmyj` ждало следующего слова. Слова короче по-прежнему ждут: чаще всего это конец слова, начатого раньше.
- Там же короткое слово, уже исправленное на пробеле, больше не стирается и не набирается второй раз через секунду.
- Linux: слово, набранное сразу после добавления правила через подсказку программы, теперь исправляется. Раньше оно могло остаться как набрано.

### Если нужно вернуться на 0.87.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.87.0-<архитектура>.exe` со [страницы выпуска 0.87.0](https://github.com/olegius88/keyswitch/releases/tag/v0.87.0). Переносимую копию замените архивом 0.87.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.87.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.87.0.

### Модель

- Новая модель выбора раскладки: `context-v3-debe2a593049` вместо `context-v3-7da2fbfacec5`. Модели раннего переключения и намерений прежние: `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.
- На закрытом тесте из 1 876 строк, которых модель раньше не видела, она не испортила ни одной из 940 верно набранных. С выключенным ранним переключением она исправила 932 слова из 936, набранных в чужой раскладке. Из 935 верно набранных первых слов в пустом поле не испорчено ни одного.

## English

Russian words before a comma, a full stop and a question mark are corrected more often, and a corrected word goes back less often.

### Release files

- `KeySwitch-Setup-0.88.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.88.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.88.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.88.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.88.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.88.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.88.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.88.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.88.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- A Russian word typed in the English layout is corrected together with the sign right after it where that sign used to stand in the way. At the start of a field `etlen? а потом вернутся` becomes `уедут, а потом вернутся`, `DDG? говорят, вырос` becomes `ВВП, говорят, вырос`, and `ccele? говорят, одобрили` becomes `ссуду, говорят, одобрили`.
- A Russian word between two English ones stays corrected: `перенёс backup gj ssh` becomes `перенёс backup по ssh` again. In 0.86.0 to 0.87.0 such a word sometimes went back to the letters typed.
- A short English name typed in the Russian layout stays corrected before a Russian word too: `проверь ьк и ветку` becomes `проверь mr и ветку`, and `это уже м4 или нет` becomes `это уже v4 или нет`.
- When the caret is moved with the arrow keys where the program cannot see the text of the field (a remote desktop window, for example), a word of six letters or more is corrected at once. `gfhfkktkmyj` used to wait for the next word. Shorter words still wait: most often they are the end of a word begun before.
- In the same fields a short word already corrected at its space is no longer erased and typed again a second later.
- Linux: a word typed right after adding a rule through the offer of the program is now corrected. It could stay as typed before.

### Going back to 0.87.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.87.0-<architecture>.exe` from the [0.87.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.87.0) over it. Replace a portable copy with the 0.87.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.87.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.87.0 archive.

### Model

- A new model of the layout choice: `context-v3-debe2a593049` instead of `context-v3-7da2fbfacec5`. The models of the early switch and of intent are the same: `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
- On a sealed test of 1 876 rows the model had not seen it spoiled none of the 940 typed right. With the early switch off it corrected 932 of the 936 words typed in the other layout. Of the 935 first words typed right in an empty field it spoiled none.
