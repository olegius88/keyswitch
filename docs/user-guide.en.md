# KeySwitch user guide

[Русский](user-guide.md) · [**English**](user-guide.en.md)

This guide describes in detail what KeySwitch does, how to set it up and where it keeps its data. Installation and a
short overview are in the [README](../README.en.md).

## Features

- global input observation through `WH_KEYBOARD_LL` on Windows, XRecord in
  regular Linux X11 applications, and a kernel-level keyboard grab in a Wayland
  session (see [Wayland](#wayland));
- automatic English and Russian word detection after a typing pause (0.7
  seconds by default, configurable), as well as after Space or
  unambiguous punctuation; idle correction can be disabled independently in
  settings. Keys that can be letters in the other layout remain buffered until
  continuation, Space or idle. A separate learned boundary model distinguishes
  word endings from literal punctuation and abstains when uncertain.
  [Boundary model evidence](../model/boundary_v2/README.md);
- early layout switching before the end of a word (`ghbd` → `прив`): a separate
  model of how words begin decides in `assist`. At the second letter it switches
  where words do not begin so (`щк` is `or`, `gj` is `по`), and at the third and the
  fourth alike (`агт` is `fun`, `rfr` is `как`), in words in capitals (`ЗРЗ` is `PHP`)
  and in names led by a sign (`юпш` is `.gi`). From the third to the twelfth letter it
  reads the text around too; when uncertain it waits. Minimum
  length is configurable (2 by default); early switching is on by default and can
  be turned off in the settings. `off`,
  `shadow`, or disabling context uses the legacy lexical prefix algorithm.
  [Training evidence and limitations](../model/prefix_v1/README.md);
- words joined by a hyphen are put right part by part while you type them: in `йк-реализации` the first part
  becomes `qr` before the space, and `реализации` is typed in Russian from its first letter. The first part tells
  the layout after the hyphen: Russian after `php-` or `callback-` (`php-код`, `callback-ов`), English after `wi-`
  or `justify-` (`Wi-Fi`, `justify-content`). It works along with the early switch; exclusions and "do not
  convert" rules hold for a part too;
- precision-first hybrid detection using hard guards, frequency lexicons,
  Hunspell morphology, character n-grams, recent context and a lightweight
  first-party linear model;
- conservative guards for URLs, paths, code, abbreviations, ambiguous words
  and common technical terms;
- switching rules: a double press of `Pause/Break` offers a rule for the last
  word, `Enter` opens the rule window already filled in from the situation (the
  word matches the letters, starts with them or contains them; case-sensitive or
  not; convert or keep), and the rule exists only once OK is pressed. A word the
  program converted by itself, erased and typed again as it was, becomes a "keep
  the word" rule by itself, with a notice at the caret and its undo button. The
  rules are listed on the Maintenance page;
- system layout switching and correction of the already typed word through
  Win32 `SendInput` or XTEST;
- respect for manual layout selection: the first completed word after the user
  switches languages is left unchanged; this behavior can be disabled;
- an English word in a Russian phrase: the program turns the English layout on for `docker` in
  `поставь docker на сервер` and gives the Russian one back at the space, so `на` is typed in Russian from its
  first letter. The English layout stays after words that another English one often follows (`Visual Studio`,
  `Google Chrome`), at the start of a line, and where you picked it yourself. The setting «Возвращать русскую
  раскладку после английского слова» turns this off;
- signs after an English word whose layout the program turned on, not you: you go on
  pressing the keys of the Russian signs, and `купил iPhone? а` becomes
  `купил iPhone, а`, `Google Maps^` `Google Maps:`, `Node 26/1` `Node 26.1`. The comma is
  corrected with the word after it, the other signs at the space. Paths and
  addresses (`src/main/`, `https://`) stay as typed, and nothing changes where you
  picked the English layout yourself;
- arrows, brackets and other signs of code typed in the Russian layout: `-Ю` becomes `->`,
  `=Ю` `=>`, `ХЪ` `{}`, `хсщвуъ` `[code]` and `;1` `$1`;
- short words that both languages write: `МЫ Code` becomes `VS Code`, `на мгу` `на vue`, while
  `мы пришли` and `МГУ` stay: the program looks at the word itself and at the words around it;
- fast typing: when you type on before the keys are up, the correction waits for a
  gap between the keys and takes what you typed along;
- case preservation: `Ghbdtn` becomes `Привет`;
- Shift held one letter too long is fixed: `ПРивет` becomes `Привет`, `ТАк!`
  becomes `Так!`, `КТо-то` becomes `Кто-то`, and a word typed in the other
  layout is converted with its case fixed (`VFibyf` becomes `Машина`). The
  lexicon of the layout decides: a word of three letters is fixed only when it
  is one of the commonest of its language, and abbreviations, units and names
  (`PCs`, `МВт`, `VMware`) stay as typed. The undo hotkey takes the fix back;
  the setting «Исправлять ДВе заглавные» turns it off;
- manual conversion with `Pause` of the unfinished word, of symbols typed
  after a word boundary (for example `"` meant as `@`), or of the last word;
  once anything else was typed after it, `Pause` only switches the layout, or
  converts the text you selected (see below). When
  KeySwitch itself converted the word at a pause in typing less than 1.5 seconds
  before the press and nothing was typed since, the first `Pause` changes
  nothing: it asked for that very conversion. A second press converts the word
  back. Where the last thing KeySwitch changed was a sign alone, with the word
  before it as typed, `Pause` gives the sign back; where it was the word before
  the last one, that word goes back and the last one stays. A sign you erased
  after its correction and typed again is left alone. A Mac keyboard has no `Pause`, so on macOS the manual conversion and the
  double press that offers a rule default to `Control+Option+K`. The command
  that retypes the selection in the other layout (`Shift+Pause`) may be given
  the same combination (for example `Pause` for both): it then converts the last
  word, and with no word to convert, the selected text, as a double tap of
  `Shift` does; with nothing selected, or a selection that cannot be read, it
  switches the layout, as `Pause` with no word does. No other two commands may
  share a combination: the settings window refuses it and names the command
  that has it. `Pause` with no word (`Control+Option+K` on macOS) converts the
  selected text too, as `Shift+Pause` does, when you have just selected it with
  the mouse or the keys (`Shift` with the arrows, `Home`, `End`, `Ctrl+A`, `Cmd+A` on macOS) and
  the program itself reports the selection: through UI Automation on Windows
  or, in the Scintilla editor (Notepad++), by its own messages,
  the accessibility interface on macOS and AT-SPI on Linux. Nothing is copied
  for it, so `Pause` with nothing selected switches the layout as quickly as
  before. Where the program does not report its selection (Chrome, Firefox and
  Electron programs on macOS, some Windows programs), in terminals and in text
  that cannot be edited, `Pause` only switches the layout, and `Shift+Pause`
  converts the selection there. Text a field selected by itself when it was
  clicked once (as a browser's address bar does) is not converted: a double
  click or `Ctrl+A` selects it on purpose. The key of the setting
  «Преобразовать последнее слово одной клавишей» does the same;
- layout switching with a lone tap of a modifier, as in Punto Switcher and
  Caramba: either `Shift`, the left or right `Shift` or `Ctrl`, pressed and
  released with no other key, switches the layout, a double tap of that key
  converts the last word or the selected text, and both `Shift` keys together
  turn automatic switching off and on. A new installation works both `Shift`
  keys this way; an update leaves the settings as they were (see
  [Which keys switch the layout](#which-keys-switch-the-layout));
- manual conversion with a lone tap of a modifier: another of these keys can do
  what `Pause` does (see the same section);
- undo of the last correction for 10 seconds with `Ctrl+Alt+Z`, also once the
  next words are typed after it: the text after the corrected word stays;
- abbreviations (a text expander): a short word such as `;sig`, followed by a
  space, a sign, `Enter` or `Tab`, is replaced with its text, which may have
  several lines. The list is in the settings, section «Сокращения (расширитель
  текста)» on the «Обслуживание» page on Windows and macOS and on
  «Автокоррекция» on Linux. To change an abbreviation, open it: on Linux by a
  click on its row, on Windows by a double click, on macOS by writing it in the
  field and pressing «Изменить»; above the fields the window says which one is
  being changed, and «Новое» starts another. A new abbreviation under a name the
  list already has is not saved. An abbreviation is found as written, capitals
  included. One that starts with a sign is also found typed in the other layout
  (`;sig` as `жышп`). One that starts with a letter or a digit is found only as
  it stands on screen (in the other layout the same keys type a word of that
  language: `yt` is «не»), and only where a word begins: after a space, at the
  start of a line or after an opening bracket or quote, never after a letter, a
  digit or another sign (`addr` is not found in `paddr`, `ip_addr` or
  `my-addr`, and is found in `(addr`). The text may hold `{date}` (today as
  DD.MM.YYYY), `{date:YYYY-MM-DD}` (a date of one's own form from `YYYY`, `YY`,
  `MM`, `DD`, `HH`, `mm`, `ss`), `{time}`, `{datetime}` and `{clipboard}` (the text on the
  clipboard), also under the Russian names `{дата}`, `{время}`, `{датавремя}`,
  `{буфер}`; `{{` and `}}` are the braces themselves. A line the keyboard types
  is typed; a text of several lines, one with the clipboard's text and one with
  signs no key types is pasted, and the clipboard then gets back what it held,
  unless something was copied meanwhile. On macOS a single line is pasted too,
  so there an abbreviation is not put in while the clipboard holds more than
  64 MiB. In a password field, an excluded
  program and KeySwitch's own window (its test field excepted) an abbreviation
  stays as typed. A terminal gets no text of several lines, which would run as
  commands: there, and where the clipboard cannot be read, the abbreviation
  stays as typed too, and the status line says «Сокращение не раскрыто» and
  why. The undo hotkey (`Ctrl+Alt+Z`) leaves an expansion alone. On X11 `Tab`
  reaches the window before KeySwitch sees it, so an abbreviation there is
  replaced at a space, a sign or `Enter` only; in a Wayland session the
  clipboard is out of KeySwitch's reach, and texts that have to be pasted are
  not put in;
- global pause with `Ctrl+Alt+P`;
- application exclusions selected from the active window, the installed
  application catalog, a Windows `.exe` picker or entered manually, plus word
  exclusions;
- local history containing only completed corrections;
- the mouse pointer does not cover the text being typed: when the text comes to
  the pointer, KeySwitch moves it up just far enough for the line to be seen,
  or under the line at the top edge of the screen. The pointer stays where it is
  while you move the mouse (and for half a second after) or hold its button,
  while it is hidden or a program keeps it to itself (a game), in password fields
  and in excluded programs. Where a field does not say where on the screen its
  text caret is, the pointer is not moved either: on Linux this is how Chrome, VS
  Code and other programs built on Chromium behave until they are started with
  `--force-renderer-accessibility`. Many programs hide the pointer themselves
  while you type, and KeySwitch leaves it alone then. It works on Windows, macOS and
  Linux in an X11 session, where the pointer never leaves the window; a Wayland
  session has no such feature, as it does not tell programs where the pointer and
  the text are on the screen. It is on from the start; the switch is «Убирать
  указатель мыши со строки набора» on the page «Внешний вид и система» («Внешний
  вид» on macOS);
- notifications, sound, light/dark themes and startup after OS login;
- a live `EN/RU` or country-flag layout indicator; either a left or right click
  opens a menu that selects the language opposite to the current one, alongside
  settings, pause, sound, notifications, history, exclusions, about and quit;
- a native full settings window with overview, test field, automatic
  correction, hotkeys, exclusions, history and backend diagnostics;
- scrollable settings pages; Windows marks changed settings with a color and
  offers individual reset buttons. Both platforms offer a full settings reset
  that preserves correction history and switching rules;
- single-instance protection: launching KeySwitch again activates the existing
  application window;
- automatic stable GitHub Release checks after startup and every six hours;
  Windows downloads the verified Setup EXE, installs it silently and restarts
  KeySwitch, while Ubuntu reports the release and opens its page for manual
  DEB installation.

KeySwitch does not record the complete keystroke stream. The current word and
up to 512 recent context characters are held in RAM. When history is enabled,
it stores correction pairs such as `ghbdtn → привет` with their timestamp,
application and score. Linear inference is fully local and model weights are
not updated from ordinary typing.

Technical logging also writes evaluated words and decision reasons, including
unchanged words. It may contain private text; enable it temporarily for diagnosis.

## Contextual assistant

The contextual assistant is a separate local four-action classifier, not an
LLM: keep, convert, wait or suggest. It uses recent text and application
identity; for example, it can wait for the next word in `e 'njuj` → `у этого`.
`assist` is enabled by default; `shadow` leaves automatic decisions to the
baseline detector. Reading of existing field text through OS
accessibility is on by default and can be turned off. Quality is not established for real chats.
The expanded [context-v2 corpus](../model/context_v2/README.md) exposed limitations
of both its baseline and candidate; the candidate failed its quality conditions
and **is not deployed**. Since 0.37.0 the application ships a
[context-v3](../model/context_v3/README.md) pair: a model for finished words and a prefix model;
the [release receipt](../model/context_v3/release-receipt.json) records the pair installed now.
See [settings, training, privacy and limits](context-assistant.md).

## Enter and Tab

On Windows, Enter/Tab is intercepted before delivery: the word is corrected
first, then the action is sent exactly once. For example, `ghbdtn` + Enter
submits `привет` when settings and safety guards permit correction.
They are intercepted only when a key was pressed since the last Enter/Tab: an
Enter after an Enter and a Tab after a Tab reach the application at once and
repeat while held. In an excluded program Enter/Tab are not intercepted.
While a rule offer is shown, Enter only opens the rule window and does not reach
the application.
Enter with Ctrl or Shift (and with Cmd on macOS) is intercepted the same way:
the word is corrected first, then the application gets the same chord, such as
the Ctrl+Enter that sends a message in many programs. Alt+Enter (Option+Enter
on macOS), Enter with the Windows or Super key, Tab with modifiers and other
shortcuts are not intercepted. If the word cannot be corrected and
the text is untouched (the field gave no answer or did not show the word), the
key goes on with the text as it stands. A correction failure or a focus
change cancels submission and is reported in diagnostics. A Wayland session
works the same way. On X11 these actions have already reached the application,
so use Space, idle correction or Pause before submitting or changing fields.
See the [EN/RU input maturity matrix](input-maturity.md) for regression
scenarios and platform limitations.

## Which keys switch the layout

The system switches the layout with its own shortcut: on Windows `Win+Space` and
`Ctrl+Shift` (or `Alt+Shift` where that is chosen in the input language
settings), on Linux the desktop's shortcut (`Super+Space` in GNOME; in XFCE and
KDE whatever the keyboard layout settings say), on macOS `Control+Space` or the
`Fn`/🌐 key. KeySwitch adds three ways to them:

- `Pause` with nothing to convert and nothing selected switches the layout (`Control+Option+K` on
  macOS), and so does the key of the setting «Преобразовать последнее слово
  одной клавишей» (below);
- the «Переключить на …» (switch to …) item of the tray menu;
- the setting «Переключать раскладку одной клавишей» (switch the layout with a
  single key) on the «Горячие клавиши» (hotkeys) page: either `Shift`, the left
  or right `Shift` or `Ctrl`, pressed and released with no other key, switches
  the layout EN ⇄ RU. A new installation has «Любой Shift» (either Shift); an
  installation updated from an earlier version keeps what it had (off by
  default). `Shift` with a letter, a click or a turn of the
  wheel with the key held, `Ctrl+C` and a hold longer than half a second switch
  nothing, and the key itself reaches the program as usual. The first word after
  such a switch stays as typed, as after any manual switch, unless it is a
  frequent Russian word typed in the English layout (`gjxtve`). Leave it off where
  the system already switches the layout on this key. It does not work together
  with Sticky Keys. With «Ввод от других программ» (input from other programs)
  on, a tap that comes from a remote computer switches the layout too. On
  Wayland KeySwitch notices a touchpad scroll by the touch: a scroll whose
  fingers were down before the key does not end the tap.

On Windows `Caps Lock` can switch the layout too: it is in the same list. It
switches as soon as it is pressed, turns no capitals on and leaves its light
off. `Shift+Caps Lock` turns capitals on and off, also where they were on
already when you chose the key. Chords with `Ctrl`, `Alt` and `Win` are left to
the system. A double press converts the word where the setting below is on, and
the word after a press stays as typed. Where a third layout is on, neither
English nor Russian, a press changes nothing. While automatic switching is
paused, `Caps Lock` works as usual; so it does in the windows of programs run as
administrator, which KeySwitch does not see, and in the rule window.

On Linux and macOS the list does not have the key, for the system itself has
such a setting. KeySwitch takes a switch made by it for your own choice, as any
manual switch:

- on Linux it is the XKB option `grp:caps_toggle`: "Caps Lock" under "Switching
  to another layout" in the additional options of the keyboard layout. In GNOME
  this command turns it on:
  `gsettings set org.gnome.desktop.input-sources xkb-options "['grp:caps_toggle']"`
  (it replaces the options set before). `Shift+Caps Lock` turns capitals on and
  off;
- on macOS, System Settings → Keyboard → Text Input → Edit → "Use the Caps Lock
  key to switch to and from …". A long press turns capitals on.

The setting «Двойное нажатие переводит слово» (a double tap converts the word)
below it: two quick taps of that key (the second at most half a second after the
first) do what `Pause` does (`Control+Option+K` on macOS): they convert the last
word, or give back a word KeySwitch has just corrected itself. The first tap has
switched the layout already; the second takes it back and converts, so the
layout ends as after `Pause`. With nothing to convert and text selected, a double
tap does what `Shift+Pause` does (`Control+Option+L` on macOS): it retypes the
selection in the other layout; with nothing selected, or a selection that cannot
be read, it switches the layout, as `Pause` with no word does. A double tap
offers no switching rule: the double press of `Pause` still does.

The setting «Оба Shift выключают автопереключение» (both Shifts turn automatic
switching off): the left and the right `Shift` pressed together and released with
no other key turn automatic switching off or on, as the «Автопереключение» item
of the tray menu and `Ctrl+Alt+P` do. A notice at the caret says «Автопереключение
выключено» or «Автопереключение включено» for two seconds (its «Больше не
показывать» button turns it off), and the tray icon shows the pause as usual.
Where both `Shift` keys together already do something in the system, KeySwitch
leaves that chord alone: on Linux it reads the XKB options from the X server,
GNOME's settings and KDE's `kxkbrc`, and with `grp:shifts_toggle` (both Shifts
switch the layout), `shift:both_capslock`, `shift:both_capslock_cancel` or
`shift:both_shiftlock` the settings window says why the setting is unavailable;
and where the system switched the layout while both keys were down, automatic
switching stays as it was too.

Both settings are on in a new installation and off in one updated from an
earlier version: an update changes no setting. KeySwitch tells a new
installation at its first start by its empty settings and data folders: any
file there (settings, rules, history, hints, the log) means it is not a new
installation. The first hint of a new installation names these keys and the
page where they are changed.

The setting «Преобразовать последнее слово одной клавишей» (convert the last
word with a single key) on the same page offers the same keys but «Любой Shift»,
and a tap counts
there as it does here, but such a tap does what `Pause` does (`Control+Option+K`
on macOS): it converts the last word, or with no word the text you selected, or
switches the layout when there is neither, and a second tap right after the first offers a switching
rule for the word. It works while autocorrection is paused and in excluded
applications, as `Pause` does. It is off by default. One key cannot both switch
the layout and convert: the settings window does not let one setting take a key
the other one has (with «Любой Shift» both `Shift` keys are taken), and where a
settings file edited by hand names one key in both, the key only switches the
layout.

The settings «Включать английскую раскладку одной клавишей» and «Включать
русскую раскладку одной клавишей» (turn the English or the Russian layout on
with a single key) on the same page give each layout a key of its own, for
example the left `Ctrl` for English and the right `Ctrl` for Russian. They offer
the keys of the conversion key, and a tap counts there as it does here. Such a
tap turns its layout on, or leaves it on if it already is; the word typed after
it stays as typed, as after a layout picked by hand. Both are off by default. A
key may be chosen in one single-key setting at most: the settings window names
the setting that has it.

## Switching rules

To tell KeySwitch what to do with a particular word, press `Pause/Break` twice
right after it. The word becomes the opposite of what the program did: a wrong
correction is undone, a missed one is made. A prompt above the input position
asks "Добавить правило переключения?" (add a switching rule?). `Enter` opens the
rule window filled in from the situation: "keep the word" for an undone
correction, "convert the word" for a missed one. The letters, the condition (the
word contains them, starts with them or matches them), case sensitivity and the
action can be changed there. The rule exists only after OK or `Enter` in that
window; `Esc`, Cancel, typing on or letting the prompt time out store nothing. A
single `Pause` and an undo with `Ctrl+Alt+Z` only fix the text and teach
nothing. A rule is also made by itself when a word KeySwitch converted is erased
with Backspace and typed again at the same place as it was typed, in the same
layout (`тыгыдык` became `nsuslsr`, was erased and typed as `тыгыдык` in the Russian
layout): the word is remembered as a "keep the word" rule, and a notice at the
caret says so, "Слово «тыгыдык» запомнено: больше не переводится." (the word is
remembered and no longer converted), with "Отменить" (undo), which removes the
rule. Nothing is remembered when the converted form is typed again, when a click,
a caret move, another window or Enter comes between the erasing and the typing,
or when the erasing began sooner than the word can be read (within 0.6 seconds of
the conversion). The setting "Запоминать слово, набранное заново после
исправления" (remember a word typed again after a correction), beside the rules,
turns this off. Rules outrank the model's decision; they are listed, added,
edited and removed on the Maintenance page and switched off by the "Правила
переключения" setting.

## Windows: why words are not corrected

When KeySwitch is on and cannot correct, it says so: in the tooltip of its icon, on the first line of the
icon's menu ("Не исправляет: …", not correcting) and in full on the Обзор (overview) page. The reasons:

- **Windows has no English or no Russian layout.** Add it in Windows settings, Time & language;
  KeySwitch starts working by itself, with no restart. The US or the Russian keyboard added to another
  language will do;
- **the layout of the window is neither EN nor RU**, Ukrainian or German for example;
- **the keys come from another program**, see [input from other programs](#input-from-other-programs);
- **the window belongs to a program run as administrator**: Windows does not show KeySwitch the keys
  pressed in it.

The report on the О программе (about) page has the same line (`not_correcting`), and its `layouts` lists
every layout Windows has.

## Input from other programs

Keys other programs send on Windows - remote control (TeamViewer, AnyDesk),
macros, on-screen keyboards - are not treated as typing by default: KeySwitch
neither corrects words made of them, nor answers their `Pause`, nor holds their
Enter back. When the controlling computer runs KeySwitch too, that copy corrects
the words. The "Ввод от других программ" (input from other programs) setting
restores the previous behaviour.

## Windows: tray icon and updates

After launch, KeySwitch appears in the notification area. Left- or right-click
the `EN/RU` or flag icon to open its menu. Its Switch to action always offers
the language opposite to the current one. Startup, start without a window, indicator,
sound and notifications can be changed on the Appearance and System page. The start
without a window is that with Windows: a click on `KeySwitch.exe` always opens the
window.

Windows 11 hides the icons of new programs behind the Show hidden icons arrow;
only the user can bring `EN/RU` onto the taskbar: Settings → Personalization →
Taskbar → Other system tray icons, the KeySwitch switch. If the laptop keyboard
has no `Pause` key, assign the manual conversion to another key or chord (for
example `Ctrl+Alt+K`) on the «Горячие клавиши» (hotkeys) page, item «Преобразовать
последнее слово» (convert the last word).

A chord is typed into its field or pressed: the «Задать» (set) button beside the field
waits for the keys and stores them at once. While it waits KeySwitch answers no keys,
and `Esc` gives up. Letters, digits, arrows and editing keys need `Ctrl`, `Alt` or
`Win`; `F1`–`F24`, `Pause`, `Insert` and `Scroll Lock` can stand alone.

If KeySwitch does not start with Windows although «Запускать вместе с Windows» (start
with Windows) is on, the reason stands under the setting itself and on the Overview page.
There are four: KeySwitch is turned off in Task Manager → Startup apps; the folder of the program
was moved; `KeySwitch.exe` is marked «Run this program as an administrator» (Windows
passes such programs over at the logon: clear the mark in the properties of the file, on
the Compatibility tab); the group policy «Do not process the legacy run list» keeps
Windows from starting programs from the registry. In the last case turn the setting off
and put a shortcut with the parameter `--hidden` into the Startup folder (`Win+R`,
`shell:startup`).

Automatic checks and installation are enabled by default on the Updates page.
Thirty seconds after startup and every six hours thereafter, KeySwitch reads
the latest stable release from
[`olegius88/keyswitch`](https://github.com/olegius88/keyswitch/releases), then
validates the exact Setup EXE name, URL, size and GitHub API SHA-256 digest. If
a newer version exists, KeySwitch first unpacks it beside itself, into the folder
`KeySwitch-update`, and starts it for a trial while it goes on working. If the trial
went well, the per-user installer runs silently, KeySwitch exits, and the new version
starts minimized. Automatic checking and installation can be disabled independently.

An update may fail: an antivirus sometimes removes the new `KeySwitch.exe` by mistake,
for the file carries no publisher certificate. KeySwitch does not disappear then:

- if the new version did not pass its trial, the old one does not close at all. The notice
  «KeySwitch не обновился» (KeySwitch was not updated) opens the Updates page, which says
  what happened;
- if the new version disappeared or did not start working after it had taken the place of the
  old one, the installer brings the old one back, starts it and shows a window with the reason
  and a button that opens the release page.

KeySwitch does not install that version by itself again and tries the next one as usual. To
install this one, allow KeySwitch in your antivirus (in Windows: Windows Security →
Protection history, Allow on device) and press «Установить сейчас» (install now), or
download the installer from the release page.

A copy that runs from another folder than the installer put KeySwitch in (built from the
sources, copied elsewhere) does not update itself: it shows the new version and opens its page.

## macOS: permission and updates

On its first start KeySwitch asks for the Accessibility permission: without it the
program cannot see the keyboard. It shows the system prompt itself, opens the
settings pane where the switch lives and carries on without a restart once the
permission is given. KeySwitch appears in the menu bar; the settings window is the
same as on Windows. The manual conversion of a word and the double press that
offers a rule are on `Control+Option+K`: a Mac has no `Pause` key. A setting that
still holds `Pause` takes this shortcut once; another key you chose stays.

KeySwitch updates itself on a Mac as on Windows: the Updates page has the automatic
check and the automatic install, both on by default. 30 seconds after the start and
then every six hours the program reads the latest stable release, downloads the
archive for its processor and checks its size and SHA-256 against the GitHub API.
The new version is unpacked beside the application and installed only if it is
signed by the same developer as the installed one, names the expected version and
starts. It then takes the place of the old one, the Accessibility permission stays,
and KeySwitch starts again minimized (with the settings window, if it was open). If
the new version does not start, the old one comes back, and the program does not
install that version by itself again; the Install now («Установить сейчас») button
installs it again.

If you cannot write to the folder of the application (another user installed
KeySwitch, or the account has no administrator rights), macOS asks for an
administrator's password. An automatic check then only tells of the new version,
and the install starts with the Install now button. An application macOS runs from
a temporary copy (as it does when it is opened right where the archive was unpacked,
or from a disk image) does not update itself and does not start at login: move it
to Applications.

## First run on Linux

The application window includes a test field. Select EN, type `test `, then
`ghbdtn` and stop: the default idle check runs after about 0.7 seconds to
convert it to `привет` and select RU. Space requests an immediate check.
The initial `test ` completes the default one-word protection after a manual
language choice; that protection is intentional, not a lost event.
For the reverse direction, select RU, type `тест `, then `руддщ` (the physical
keys for `hello`). `Pause` requests manual conversion of the current word;
technical logging explains why automatic correction was skipped.

Probe the system backend without opening the application window (`keyswitch --diagnose` for the installed package):

```bash
./run.sh --diagnose
```

## Updates through APT

Along with the application, the package installs the APT source
`/etc/apt/sources.list.d/keyswitch.sources` and the public key
`/etc/apt/keyrings/keyswitch-archive-keyring.asc` that signs the repository
at <https://olegius88.github.io/keyswitch/>. From then on KeySwitch is updated
with the rest of the system: Software Updater and `sudo apt upgrade` offer a
new version like any other package. APT refreshes its package lists on the
`apt-daily.timer` schedule; run `sudo apt update` to see a new version at once.

The key is trusted for this repository alone: the source names it in
`Signed-By`, and it never joins the set of keys APT trusts everywhere. To stop
taking updates from here, add `Enabled: no` to the source file or delete it —
dpkg keeps that decision through later package upgrades and removes the file on
`sudo apt purge keyswitch`.

The commands that install KeySwitch straight from the repository, without downloading a `.deb`, are in the
[README](../README.en.md#updates-through-apt).

Release checking inside the application stays a notification: KeySwitch shows
the version it found and an Open release button, and APT performs the
installation — the application never installs the system package in the
background.

## Wayland

In a Wayland session no program sees the keys of other windows, so KeySwitch
takes the keyboard at the kernel level. A separate process (`keyswitch
--wayland-input-helper`) grabs the keyboards (`EVIOCGRAB`) and passes every key
on through its own virtual keyboard on `/dev/uinput`, which also types the
corrections. The desktop reports the layout and the active window:

- **GNOME Shell 45–51** (verified on GNOME 50): the `keyswitch@io.github.olegius88.KeySwitch`
  extension from the package. KeySwitch enables it; GNOME discovers a new
  extension only at login, so log out and back in once after the first
  installation. The extension also reports a password field, in an
  application window and in the Shell's own dialogs (password prompts), so
  that KeySwitch leaves it alone;
- **KDE Plasma 6**: the `org.kde.keyboard` layout service and a KWin script;
- **Cinnamon 6.8 or newer** (verified on Linux Mint 27, Cinnamon 6.8.7): a small script KeySwitch hands to
  Cinnamon when it starts (`org.Cinnamon.Eval`). There is nothing to install or enable, and the script takes
  itself away once KeySwitch is closed. It also reports a password field in an application window, the
  password prompts of Cinnamon itself and the lock screen, so that KeySwitch leaves them alone. There may be
  three layouts at most. In Cinnamon 6.6 and older the Wayland session is experimental and has no lock screen,
  and KeySwitch does not start in it; in an X11 session it works with them too;
- **sway**: its IPC (`SWAYSOCK`).

Other compositors (Hyprland, labwc, Wayfire and others) give a program no way
to switch the layout, and KeySwitch does not start there; the diagnostics say so.

KeySwitch does not take access to the keyboards itself, and the package does
not grant it: an administrator enables it once.

```bash
sudo keyswitch --enable-wayland-input
```

The command installs the udev rule `/etc/udev/rules.d/60-keyswitch.rules` and
applies it at once: the user of the active session gets read and write access
to `/dev/uinput`, keyboards, mice and touchpads (the `uaccess` tag), with no
`input` group and no root service. Mice are there so that a click resets the
word being typed. **This means any program of that user can read every key,
passwords included, and type keys of its own** — as any program can on X11 and
Windows. To take it back: `sudo keyswitch --disable-wayland-input` removes the
rule and the access to the devices at once. Removing the package
(`sudo apt remove keyswitch`) does the same. When KeySwitch runs from source
(`./run.sh`), the command is the same with the path of the built program:
`sudo target/release/keyswitch --enable-wayland-input`. KeySwitch lets the
keyboards go on the lock screen and when another session takes the seat
(`LockedHint` and `Active` of systemd-logind). sway does not announce its lock
screen, so there KeySwitch does not look at the keys while no window has the focus:
on the lock screen (swaylock and others) and in a menu of programs.

If the main KeySwitch process hangs, the input process waits at most 0.25
seconds for its answer, then lets keys through on its own and reports them so
that none is lost; an input process that crashes is started again, and the
kernel releases its grab.

## System dependencies

The Debian package installs them itself. A run from source (`./run.sh`) needs
the same components; a standard current Ubuntu installation may already have
them:

```bash
sudo apt install at-spi2-core curl libgtk-4-1 libadwaita-1-0 libxkbcommon0 \
  libhunspell-1.7-0 hunspell-en-us hunspell-ru
```

Check the active XKB layout pair with:

```bash
setxkbmap -query
```

This release uses the first two XKB groups. Default settings require
`layout: us,ru`: `detection.language_models` maps `["en_US", "ru_RU"]` by group
index. Reversing the layouts is not equivalent without matching language-model
configuration; the standard setup is `us,ru`.

## Settings and data

On Windows:

- settings: `%APPDATA%\KeySwitch\config.json`;
- history, switching rules, custom dictionaries and log:
  `%LOCALAPPDATA%\KeySwitch`;
- autostart: the per-user
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` registry key.

The program from a portable archive (`KeySwitch-<version>-windows-<architecture>.zip`) keeps its settings in the `config`
folder and the history, rules, dictionaries and log in the `data` folder next to `KeySwitch.exe`. The `portable.txt` file
of the archive turns this on: without it the copy keeps everything in the profile, as the installed one does. The first
start of a portable copy copies the settings and data of the profile to it, except downloaded updates; the profile stays
as it was. If the program's folder cannot be written (unpacked into `Program Files`, for example), the settings and data
stay in the profile, and the log says why. A portable copy updates itself as an installed one does, right in its folder:
`config` and `data` are kept, and nothing appears outside the folder. A copy in a folder it cannot write is updated by hand:
the archive is unpacked over the program's folder with KeySwitch closed. The autostart entry
in the registry is one for all copies: a portable copy takes it from another copy that is still there only when its own
start with Windows setting is switched.

The windows of KeySwitch follow the Windows scale (Settings → System → Display → Scale) on each monitor and the text size
(Settings → Accessibility → Text size). The settings window takes a new text size the next time it opens.
When only the windows of KeySwitch look small, the setting «Размер окон» (size of the windows) on the «Внешний вид и
система» (appearance and system) page makes them larger: 100 to 200 % on top of the scale and the text size of Windows.
It applies to the settings window, the rule window and the hint cards; the open settings window takes it at once. The
windows grow no larger than the screen has room for.

The colour of the open page, the check boxes and the changed settings is «Цвет акцента» (accent colour) on the same page:
the blue of KeySwitch, the colour chosen in Windows (Settings → Personalization → Colors), or any other, picked with the
button «Выбрать свой цвет…» (pick a colour of your own).

On Linux:

- settings: `~/.config/keyswitch/config.json`;
- correction history: `~/.local/share/keyswitch/history.jsonl`;
- switching rules: `~/.local/share/keyswitch/learning.json`;
- optional per-user Hunspell dictionaries:
  `~/.local/share/keyswitch/dictionaries/<locale>.aff/.dic`;
- startup and optional technical-diagnostics log:
  `~/.local/share/keyswitch/keyswitch.log`;
- autostart entry: `~/.config/autostart/io.github.olegius88.KeySwitch.desktop`.

These are default paths. Linux honors `XDG_CONFIG_HOME`/`XDG_DATA_HOME`;
`KEYSWITCH_CONFIG_DIR` and `KEYSWITCH_DATA_DIR` override settings and data
directories on both platforms, for example for isolated testing.

`KeePassXC`, `1Password` and `Bitwarden` are excluded by default. A global
observer alone does not know field semantics. Optional accessibility reading
excludes recognized protected fields but is not a universal password detector.
Other
sensitive applications should be added by `.exe` name on Windows or by
`WM_CLASS` on Linux using the Exclusions settings page. On Linux KeySwitch also
knows a password typed in a terminal: while `sudo`, `su`, `ssh` or `passwd` waits
for one, nothing typed in that window is changed. It does not know a prompt on
another computer (`sudo` inside `ssh`) or one inside `tmux`. A password prompt
the GNOME 45–51 or Cinnamon desktop draws itself, such as the one for an
administrator's password, is known too, on X11 and on Wayland, and nothing typed
there is changed. In GNOME the KeySwitch extension tells of it, so log out and
back in once after the first installation.

Detailed technical logging can be enabled on the Maintenance page on Windows
or the About page on Linux. It records the decision reason, scores for both
interpretations, the skip reason (`skipped_reason`) and the detector's shadow
verdict for protected or disabled cases, context, the source and age of a
manual layout change, whether a layout change was made by the engine itself
or by the user, deferred pause corrections with their cause, early-switch
events, the rule offer lifecycle, added rules and the values of changed settings.
Because it may
contain typed words and application names, technical mode is disabled by
default. Engine diagnostic events replace excluded-application text with
`<redacted>`; this is not a general personal-data scrubber for all error messages.
Words that look like a password go into the technical log as stars: the word
typed right after «пароль», «пароля», «паролю», «паролем», «пароле», «password»,
«passwd» or «passphrase» (typed in either layout), the word typed where the field
asks for a password (the line before it has one of these words in it and ends with
a colon, as `[sudo] password for user:` in a terminal) and every token of eight
characters or more with both letters and digits in it, in the word itself, its
readings and replacements and the words around it; a word typed after such a marker
stays masked in later records that name it again. The digits of numbers are logged
as zeros: the log does not hold the number of a card, a telephone or a code, only
how long it is; in a word with letters three digits or more become zeros (`rx580`
is `rx000`), and `s23` stays as it is. A password shorter than eight characters, or
of letters alone, typed where nothing before it asks for a password or where the
field cannot be read, is logged as typed.
The ordinary log uses 1 MiB per file and two backups; technical mode uses
5 MiB and five backups (`keyswitch.log.1` … `.5`), up to six files in total.
Enabling technical mode rotates a nonempty current file. Disabling it does
not immediately erase existing records or old backups. After reproducing the
issue, disable the mode, review files for private data and save the current log
and backups covering the incident. `context_decision` does not include the
surrounding phrase; `correction_applied` confirms event submission, not the
final text. See [troubleshooting](troubleshooting.md).

The Base word model (KSLM) switch on the automatic-correction page disables only
the baseline KSLM classifier; dictionaries, hard guards and the user's switching
rules continue to work. The contextual assistant has a separate setting and
is not disabled by this switch. Diagnostics show the bundled KSLM version and abbreviated
SHA-256, or the reason for a safe fallback to the deterministic ensemble.
Neither words nor model features are sent over the network.

Confidence threshold and aggressive recognition configure the baseline
detector's fallback heuristics, not the trained models' fixed thresholds.
They can indirectly change the baseline decision seen by the assistant.
Minimum length is not a universal ban on short words: explicit rules,
reviewed short-word exceptions and contextual decisions can still apply.
