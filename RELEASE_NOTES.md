# KeySwitch 0.101.0

## Русский

`chatgpt` и другие длинные названия, которых программа не знает, больше не превращаются обратно в русские буквы. В Linux при быстрой печати буква больше не обгоняет пробел.

### Файлы выпуска

- `KeySwitch-Setup-0.101.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.101.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.101.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.101.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.101.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.101.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.101.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.101.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.101.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Длинное название, которого нет в списках программы, остаётся переведённым. `chatgpt`, набранный в русской раскладке после русского слова, на третьей букве становился латиницей, а на пробеле возвращался: «спроси у срфепзе». Теперь слово длиннее четырёх букв возвращается, только если модель всерьёз сомневается. Русские сокращения, например `цфу`, остаются русскими, как раньше.
- Слово, переведённое по первым буквам, проверяется целиком и тогда, когда вы уже начали следующее. Раньше при быстрой печати в поле, которое программа читает, такая проверка могла пропасть, и ошибочный перевод оставался: `кще раз` выходило как `rot раз`.
- Linux (X11) с методом ввода IBus: буква больше не встаёт перед пробелом, знаком или стиранием. В окнах GTK 3 на загруженном компьютере исправление могло дать `docker,н а` вместо `docker, на`.
- В конце описания выпуска теперь есть ссылки на отчёты VirusTotal по каждому файлу. Они появляются сами через несколько минут после публикации.

### Спасибо

- Frumkin13 — предложил проверять каждый выпуск через VirusTotal ([#102](https://github.com/olegius88/keyswitch/issues/102)).

### Если нужно вернуться на 0.100.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.100.0-<архитектура>.exe` со [страницы выпуска 0.100.0](https://github.com/olegius88/keyswitch/releases/tag/v0.100.0). Переносимую копию замените архивом 0.100.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.100.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.100.0.

### Модель

- Модели те же, что в 0.100.0: `context-v3-2f3a4411a062`, `prefix-v6-f4b3707a914a` и `intent-v1-8bccdf50b028`. С новой программой они прошли свой закрытый тест.
- Закрытый тест: верно набранных строк внутри текста 714, не испорчена ни одна. Верных первых слов 709, не испорчено ни одно. Первых слов, набранных в чужой раскладке, 709, исправлено 707.

## English

`chatgpt` and other long names the program does not know no longer go back to Russian letters. On Linux a letter no longer comes before the space in fast typing.

### Release files

- `KeySwitch-Setup-0.101.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.101.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.101.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.101.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.101.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.101.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.101.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.101.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.101.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- A long name none of the program's lists holds stays as it was put right. `chatgpt` typed in the Russian layout after a Russian word was turned into Latin letters at its third letter and went back at the space: «спроси у срфепзе». A word longer than four letters goes back now only when the model is in real doubt. Russian abbreviations such as `цфу` stay Russian as before.
- A word switched by its first letters is checked as a whole when you have already begun the next one, too. In fast typing into a field the program reads that check could be lost, and a wrong switch stayed: `кще раз` came out as `rot раз`.
- Linux (X11) with the IBus input method: a letter no longer lands before the space, the sign or the Backspace ahead of it. In GTK 3 windows on a busy computer a correction could give `docker,н а` for `docker, на`.
- The notes of a release now end with links to the VirusTotal report on every file. They appear by themselves a few minutes after the release.

### Thanks

- Frumkin13, who proposed to check every release with VirusTotal ([#102](https://github.com/olegius88/keyswitch/issues/102)).

### Going back to 0.100.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.100.0-<architecture>.exe` from the [0.100.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.100.0) over it. Replace a portable copy with the 0.100.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.100.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.100.0 archive.

### Model

- The models are those of 0.100.0: `context-v3-2f3a4411a062`, `prefix-v6-f4b3707a914a` and `intent-v1-8bccdf50b028`. With the new program they passed a closed test of their own.
- The closed test: of 714 rows typed right inside a text none was spoiled. Of 709 first words typed right none was. Of 709 first words typed in the wrong layout 707 were put right.
