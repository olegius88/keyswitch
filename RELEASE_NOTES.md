# KeySwitch 0.104.0

## Русский

Программа чаще исправляет известные ей названия, а слова «и» и «в» и запятая между названиями больше не становятся английскими.

### Файлы выпуска

- `KeySwitch-Setup-0.104.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.104.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.104.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.104.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.104.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.104.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.104.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.104.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.104.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Известное программе название от четырёх букв исправляется и там, где программа раньше сомневалась: `обнови pnpm` и `нужен trpc`, набранные в русской раскладке, оставались как `обнови зтзь` и `нужен екзс`. Из 558 проверочных фраз с новыми названиями неверно выходят 6, раньше было 12. Все шесть с `fzf`: его программа пока не знает.
- Русские «и» и «в» между двумя названиями в начале сообщения остаются русскими: `docker и run` и `Redis в docker`, набранные без переключения раскладки, раньше выходили как `docker b run` и `Redis d docker`. Из 193 настоящих строк такого вида неверно выходят 51, раньше было 91.
- Запятая между названиями в начале сообщения остаётся запятой: `docker, nginx и redis`, набранное без переключения раскладки, раньше выходило как `docker? nginx и redis`. В английской фразе, набранной в английской раскладке, вопросительный знак остаётся: `how are you? i am fine`.
- Слово сразу после ручной смены раскладки исправляется, если это частое русское слово от четырёх букв, набранное в английской раскладке: `gjxtve` станет `почему`. Раньше первое слово после ручной смены программа не трогала никогда. Остальные слова остаются как набраны, и слово, которое вы сами перевели клавишей `Pause` или вернули отменой, тоже.
- Верно набранное слово `еще` больше не портится перед названием: `еще web сервер` раньше выходило как `tot web сервер`.
- Если стереть пробел после исправленного слова и поставить его снова, слово остаётся исправленным. Раньше `docker т.п.` становилось `docker n/g/`.

### Если нужно вернуться на 0.103.0

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.103.0-<архитектура>.exe` со [страницы выпуска 0.103.0](https://github.com/olegius88/keyswitch/releases/tag/v0.103.0). Переносимую копию замените архивом 0.103.0, оставив папки `config` и `data`.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.103.0`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.103.0.

### Модель

- Модели те же, что в 0.103.0: `context-v3-2f3a4411a062`, `prefix-v6-f4b3707a914a` и `intent-v1-8bccdf50b028`. С новой программой они прошли свой закрытый тест.
- Закрытый тест: верно набранных строк внутри текста 694, не испорчена ни одна. Верных первых слов 692, не испорчено ни одно. Первых слов, набранных в чужой раскладке, 692, исправлено 689.

## English

The program puts right the names it knows more often, and the Russian words «и» and «в» and a comma between names no longer come out in English.

### Release files

- `KeySwitch-Setup-0.104.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.104.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.104.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.104.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.104.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.104.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.104.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, Cinnamon 6.8, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.104.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.104.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- A name of four letters or more that the program knows is put right where the program used to be in doubt too: `обнови pnpm` and `нужен trpc` typed in the Russian layout stayed `обнови зтзь` and `нужен екзс`. Of 558 test phrases with new names 6 come out wrong; it was 12. All six have `fzf`, which the program does not know yet.
- The Russian words «и» and «в» between two names at the beginning of a message stay Russian: `docker и run` and `Redis в docker`, typed without switching the layout, used to come out as `docker b run` and `Redis d docker`. Of 193 real lines of this kind 51 come out wrong; it was 91.
- A comma between names that open a message stays a comma: `docker, nginx и redis`, typed without switching the layout, used to come out as `docker? nginx и redis`. In an English phrase typed in the English layout the question mark stays: `how are you? i am fine`.
- A word typed right after you switched the layout by hand is put right when it is a frequent Russian word of four letters or more typed in the English layout: `gjxtve` becomes `почему`. The first word after such a switch was never touched before. Other words stay as typed, and so does a word you converted with `Pause` or brought back with undo.
- `еще`, typed right, is no longer spoiled before a name: `еще web сервер` used to come out as `tot web сервер`.
- When the space after a word put right is erased and typed again, the word stays right. `docker т.п.` used to become `docker n/g/`.

### Going back to 0.103.0

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.103.0-<architecture>.exe` from the [0.103.0 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.103.0) over it. Replace a portable copy with the 0.103.0 archive and keep its `config` and `data` folders.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.103.0`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.103.0 archive.

### Model

- The models are those of 0.103.0: `context-v3-2f3a4411a062`, `prefix-v6-f4b3707a914a` and `intent-v1-8bccdf50b028`. With the new program they passed a closed test of their own.
- The closed test: of 694 rows typed right inside a text none was spoiled. Of 692 first words typed right none was. Of 692 first words typed in the wrong layout 689 were put right.
