# KeySwitch 0.84.0

## Русский

Shift+Enter больше не задерживает клавиатуру, пока зажат Shift. Ещё появились отдельные клавиши для английской и русской раскладки.

### Файлы выпуска

- `KeySwitch-Setup-0.84.0-x64.exe` — установщик для Windows 10/11 x64. Он не подписан сертификатом издателя: SmartScreen покажет предупреждение.
- `KeySwitch-0.84.0-windows-x64.zip` — переносимый архив для Windows x64.
- `KeySwitch-Setup-0.84.0-arm64.exe` — установщик для Windows 11 на ARM. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.84.0-windows-arm64.zip` — переносимый архив для Windows на ARM.
- `KeySwitch-Setup-0.84.0-x86.exe` — установщик для 32-битной Windows 10. Тоже не подписан сертификатом издателя.
- `KeySwitch-0.84.0-windows-x86.zip` — переносимый архив для 32-битной Windows.
- `keyswitch_0.84.0_amd64.deb` — Ubuntu/Xubuntu и Linux Mint 22 (Cinnamon), сеанс X11 или Wayland (GNOME, KDE Plasma 6, sway). Если стоит 0.28.0 или новее, эта версия придёт через обычное обновление системы.
- `KeySwitch-0.84.0-macos-arm64.zip` — Mac на Apple Silicon (M1 и новее), macOS 13 и новее.
- `KeySwitch-0.84.0-macos-x86_64.zip` — Mac на процессоре Intel, macOS 13 и новее.
- `SHA256SUMS` — контрольные суммы всех файлов; сверьте их перед установкой.

Архив для Mac нужен ровно один: сборка для Apple Silicon не запускается на Intel и наоборот.

### Что изменилось

- Shift+Enter, Ctrl+Enter и Cmd+Enter больше не задерживают клавиатуру, пока Shift, Ctrl или Cmd ещё зажат. Раньше, если перед Enter нечего было исправлять, перевод строки всё равно ждал, пока отпустят все модификаторы. Пока Shift держали после Shift+Enter, строка появлялась только при его отпускании, иногда почти через секунду, а набранное за это время шло следом. Теперь Enter уходит, как только отпущена сама клавиша Enter. Если слово перед ней нужно исправить, Enter, как и раньше, ждёт отпускания модификаторов, чтобы исправление не набралось под ними. Это касается Windows, macOS и Wayland.
- Заглавная буква, набранная сразу после Shift+Enter тем же зажатым Shift, остаётся заглавной. Раньше `Shift+Enter`, а за ним `G` тем же Shift давали перевод строки и `g`.
- Отдельные клавиши для раскладок. На странице горячих клавиш появились две настройки: «Включать английскую раскладку одной клавишей» и «Включать русскую раскладку одной клавишей». Нажатие выбранной клавиши без других клавиш включает её раскладку, а если раскладка уже включена, оставляет её. Например, левый Ctrl — английская, правый Ctrl — русская.
  - Можно выбрать левый или правый Shift или Ctrl.
  - Сочетания с этой клавишей работают как прежде: Shift с буквой, Ctrl+C и другие.
  - Слово, набранное после нажатия, остаётся как набрано.
  - Одну клавишу можно выбрать только в одной из настроек «одной клавишей». Окно настроек скажет, где она уже выбрана.
  - По умолчанию обе настройки выключены. Есть на Windows, macOS и Linux.

### Если нужно вернуться на 0.83.2

- Windows: выключите в настройках «Автоматически устанавливать обновления» и поставьте поверх `KeySwitch-Setup-0.83.2-<архитектура>.exe` со [страницы выпуска 0.83.2](https://github.com/olegius88/keyswitch/releases/tag/v0.83.2).
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.83.2`, затем `sudo apt-mark hold keyswitch`, чтобы система не обновила его снова.
- Mac: замените программу архивом 0.83.2.

### Модель

- Модели те же, что в 0.83.2: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` и `intent-v1-8bccdf50b028`.

## English

Shift+Enter no longer holds the keyboard while Shift is down, and each layout can now have a key of its own.

### Release files

- `KeySwitch-Setup-0.84.0-x64.exe` — the installer for Windows 10/11 x64. It carries no publisher certificate: SmartScreen will warn about it.
- `KeySwitch-0.84.0-windows-x64.zip` — the portable archive for Windows x64.
- `KeySwitch-Setup-0.84.0-arm64.exe` — the installer for Windows 11 on ARM. It carries no publisher certificate either.
- `KeySwitch-0.84.0-windows-arm64.zip` — the portable archive for Windows on ARM.
- `KeySwitch-Setup-0.84.0-x86.exe` — the installer for 32-bit Windows 10. It carries no publisher certificate either.
- `KeySwitch-0.84.0-windows-x86.zip` — the portable archive for 32-bit Windows.
- `keyswitch_0.84.0_amd64.deb` — Ubuntu/Xubuntu and Linux Mint 22 (Cinnamon), an X11 or Wayland session (GNOME, KDE Plasma 6, sway). With 0.28.0 or newer installed, this version arrives through the usual system update.
- `KeySwitch-0.84.0-macos-arm64.zip` — a Mac on Apple Silicon (M1 and newer), macOS 13 and newer.
- `KeySwitch-0.84.0-macos-x86_64.zip` — a Mac on an Intel processor, macOS 13 and newer.
- `SHA256SUMS` — the checksums of every file; check them before installing.

Exactly one Mac archive is the right one: the Apple Silicon build does not run on Intel and the other way round.

### Changed

- Shift+Enter, Ctrl+Enter and Cmd+Enter no longer hold the keyboard while Shift, Ctrl or Cmd is still down. Before, when there was no word to convert, the new line still waited until every modifier was up. With Shift held after Shift+Enter, the line came only when Shift was let go, sometimes almost a second later, and the keys typed meanwhile came after it. The Enter now goes as soon as its own key is up. With a word to convert it still waits for the modifiers, so that the correction is not typed under them. This applies on Windows, macOS and Wayland.
- A capital letter typed right after Shift+Enter, with the same Shift still down, stays a capital. Before, `Shift+Enter` and then `G` with the same Shift gave a new line and `g`.
- A key for each layout. The hotkeys page has two new settings: «Включать английскую раскладку одной клавишей» and «Включать русскую раскладку одной клавишей» (turn the English or the Russian layout on with a single key). A tap of the chosen key alone turns its layout on, and leaves it on if it already is. For example, the left Ctrl can be English and the right Ctrl Russian.
  - The left or right Shift or Ctrl can be chosen.
  - Combinations with that key work as before: Shift with a letter, Ctrl+C and the others.
  - The word typed after the tap stays as typed.
  - A key can be chosen in only one of the single-key settings. The settings window says which one already has it.
  - Both settings are off by default. They are on Windows, macOS and Linux.

### Going back to 0.83.2

- Windows: turn off «Автоматически устанавливать обновления» (install updates automatically) in the settings, then install `KeySwitch-Setup-0.83.2-<architecture>.exe` from the [0.83.2 release page](https://github.com/olegius88/keyswitch/releases/tag/v0.83.2) over it.
- Ubuntu: `sudo apt install --allow-downgrades keyswitch=0.83.2`, then `sudo apt-mark hold keyswitch`, so the system does not update it again.
- Mac: replace the program with the 0.83.2 archive.

### Model

- The models are the same as in 0.83.2: `context-v3-06ca5ad8ca8f`, `prefix-v5-daeb02b15087` and `intent-v1-8bccdf50b028`.
