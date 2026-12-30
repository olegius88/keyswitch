// Run once inside Cinnamon (`org.Cinnamon.Eval`) by a KeySwitch started in its Wayland session. Exports on Cinnamon's own
// connection what the extension of KeySwitch exports in GNOME Shell, with the same state, at the `path` of the KeySwitch
// that asked for it, and takes itself away when that one (`owner`, its name on the bus) leaves the bus: a second one
// (`keyswitch --diagnose`) has its own. Gives back 'watching', or 'old' in a Cinnamon before 6.8.
(function (owner, path) {
    const Main = imports.ui.main;
    // Cinnamon has a lock screen in a Wayland session, and tells it, from 6.8 on. Asked before anything an older one lacks.
    if (!Main.screensaverController)
        return 'old';

    const {Cinnamon, Clutter, Gio, GLib, GObject} = imports.gi;
    const {getInputSourceManager} = imports.ui.keyboardManager;

    // While Cinnamon has the keyboard itself (a password prompt, the menu, Alt+F2, the lock screen), the window in front
    // stays the focused one for Muffin and gets no key: Cinnamon is reported as a window of its own instead.
    const SHELL_WINDOW_ID = 0x7fffffff;
    // The window of a one-time hint: it must never keep the keyboard a new window is given (HINT_WINDOW_TITLE of the program).
    const HINT_WINDOW_TITLE = 'Подсказка KeySwitch';
    // MAX_LAYOUTS_PER_GROUP of keyboardManager.js without the place it keeps for the layout of the interface's language.
    const LAYOUTS_PER_KEYMAP = 3;
    const IFACE_XML = `
<node>
  <interface name="io.github.olegius88.KeySwitch.Cinnamon">
    <method name="GetState">
      <arg type="s" direction="out" name="state"/>
    </method>
    <method name="ActivateLayout">
      <arg type="u" direction="in" name="index"/>
      <arg type="b" direction="out" name="ok"/>
    </method>
    <method name="MoveWindow">
      <arg type="u" direction="in" name="pid"/>
      <arg type="s" direction="in" name="title"/>
      <arg type="i" direction="in" name="x"/>
      <arg type="i" direction="in" name="y"/>
      <arg type="b" direction="out" name="ok"/>
    </method>
    <method name="ActivateWindow">
      <arg type="u" direction="in" name="id"/>
      <arg type="b" direction="out" name="ok"/>
    </method>
    <signal name="StateChanged">
      <arg type="s" name="state"/>
    </signal>
  </interface>
</node>`;

    class Watcher {
        constructor() {
            this._sources = getInputSourceManager();
            this._inputSettings = new Gio.Settings({schema_id: 'org.cinnamon.desktop.input-sources'});
            this._shellPid = new Gio.Credentials().get_unix_pid();
            this._lastFocused = global.display.focus_window;
            this._passwordWindow = 0;
            this._dbus = Gio.DBusExportedObject.wrapJSObject(IFACE_XML, this);
            this._dbus.export(Gio.DBus.session, path);
            this._connections = [];
            const tell = () => this._emitState();
            this._listen(this._sources, 'current-source-changed', tell);
            this._listen(this._sources, 'sources-changed', tell);
            this._listen(global.display, 'notify::focus-window', () => {
                this._keepKeyboardFromHint();
                this._emitState();
            });
            this._listen(global.stage, 'notify::key-focus', tell);
            this._listen(global.display, 'grab-op-begin', tell);
            this._listen(global.display, 'grab-op-end', tell);
            this._listen(Main.screensaverController, 'locked-changed', tell);
            // What the focused program tells the input method of its field: a password field says so here at once, where an
            // AT-SPI read may come too late.
            if (Main.inputMethod) {
                this._listen(Main.inputMethod, 'notify::content-purpose', tell);
                this._listen(Main.inputMethod, 'notify::content-hints', tell);
            }
            this._ownerWatch = Gio.bus_watch_name(Gio.BusType.SESSION, owner, Gio.BusNameWatcherFlags.NONE, null,
                () => this.stop());
        }

        stop() {
            this._connections.forEach(([source, id]) => source.disconnect(id));
            this._connections = [];
            if (this._ownerWatch)
                Gio.bus_unwatch_name(this._ownerWatch);
            this._ownerWatch = 0;
            if (this._dbus)
                this._dbus.unexport();
            this._dbus = null;
            this._lastFocused = null;
        }

        _listen(source, signal, handler) {
            this._connections.push([source, source.connect(signal, handler)]);
        }

        _emitState() {
            if (this._dbus)
                this._dbus.emit_signal('StateChanged', new GLib.Variant('(s)', [this.GetState()]));
        }

        // The layouts of the keymap in its order: a source of an IBus engine takes no group of it. More of them than one
        // keymap holds are split between keymaps, and a place in the list names no group: none is told then.
        _layouts() {
            const sources = this._sources.inputSources;
            const layouts = Object.keys(sources).map(Number).sort((a, b) => a - b).map(index => sources[index])
                .filter(source => source.type === 'xkb');
            return layouts.length <= LAYOUTS_PER_KEYMAP ? layouts : [];
        }

        _windows() {
            return global.get_window_actors().map(actor => actor.get_meta_window()).filter(Boolean);
        }

        // A hint that was given the keyboard gives it back within the same turn of the main loop, before any key can reach it.
        _keepKeyboardFromHint() {
            const focused = global.display.focus_window;
            if (!focused || focused.get_title() !== HINT_WINDOW_TITLE) {
                this._lastFocused = focused;
                return;
            }
            const previous = this._lastFocused;
            if (previous && previous !== focused && previous.get_compositor_private())
                previous.activate(global.get_current_time());
        }

        // Muffin gives the keys to the stage while an actor of it has the key focus, with a modal grab and without one (the
        // dialogs of Cinnamon 6.8 take none).
        _shellFocus() {
            const focus = global.stage.get_key_focus();
            return focus === global.stage ? null : focus;
        }

        _hidesText(text) {
            // The button that shows a password takes the password character away; what the field is for stays.
            if (text.get_input_purpose() === Clutter.InputContentPurpose.PASSWORD)
                return true;
            // A gunichar comes to JavaScript as a string: no password character is "" or "\0".
            const hiddenWith = text.get_password_char();
            return Boolean(hiddenWith) && hiddenWith !== '\0';
        }

        _shellWindow(focus) {
            const text = focus instanceof Clutter.Text ? focus : (focus && focus.clutter_text) || null;
            return {
                id: SHELL_WINDOW_ID,
                wm_class: 'cinnamon',
                wm_class_instance: 'cinnamon',
                app_id: 'org.Cinnamon',
                pid: this._shellPid,
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                password: text !== null && this._hidesText(text),
            };
        }

        // Whether the field of the window hides its text. A prompt of Cinnamon takes the input method from the field and gives
        // it back to none, while the window never hears that the keyboard was away and says nothing anew: what the field said
        // last holds until a field of a window speaks again.
        _clientPasswordFocus(id) {
            const im = Main.inputMethod;
            const field = im ? im.get_focus() : null;
            if (field && GObject.type_name_from_instance(field) === 'MetaWaylandTextInputFocus') {
                const hidden = Clutter.InputContentHintFlags.SENSITIVE_DATA | Clutter.InputContentHintFlags.HIDDEN_TEXT;
                const hides = im.content_purpose === Clutter.InputContentPurpose.PASSWORD || (im.content_hints & hidden) !== 0;
                this._passwordWindow = hides ? id : 0;
            }
            return this._passwordWindow === id;
        }

        _clientWindow(window) {
            const app = Cinnamon.WindowTracker.get_default().get_window_app(window);
            // What an application counts its positions from (the caret over AT-SPI): the window as it is seen, or its inside where
            // Muffin draws the frame. With a frame of the window's own, Muffin's client area is wider by the shadow.
            const frame = window.get_frame_rect();
            const rect = window.is_client_decorated() ? frame : window.frame_rect_to_client_rect(frame);
            return {
                id: window.get_stable_sequence(),
                wm_class: window.get_wm_class() || '',
                wm_class_instance: window.get_wm_class_instance() || '',
                app_id: (app ? app.get_id() : '') || window.get_gtk_application_id() || '',
                pid: window.get_pid(),
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
                password: this._clientPasswordFocus(window.get_stable_sequence()),
            };
        }

        GetState() {
            const layouts = this._layouts();
            const focus = this._shellFocus();
            const front = global.display.focus_window;
            let window = null;
            if (focus || Main.modalCount > 0)
                window = this._shellWindow(focus);
            else if (front)
                window = this._clientWindow(front);
            const [x, y] = global.get_pointer();
            return JSON.stringify({
                layouts: layouts.map(source => source.id),
                current_layout: layouts.indexOf(this._sources.currentSource),
                window,
                pointer: {x, y},
                locked: Main.screensaverController.locked,
                per_window_layout: this._inputSettings.get_boolean('per-window'),
            });
        }

        ActivateLayout(index) {
            const source = this._layouts()[index];
            if (!source)
                return false;
            this._sources.activateInputSource(source);
            return true;
        }

        MoveWindow(pid, title, x, y) {
            const window = this._windows().find(each => each.get_pid() === pid && each.get_title() === title);
            if (!window)
                return false;
            window.move_frame(true, x, y);
            // The card stays over the field it is about when the keyboard goes back to the field's window.
            window.make_above();
            return true;
        }

        ActivateWindow(id) {
            const window = this._windows().find(each => each.get_stable_sequence() === id);
            if (!window)
                return false;
            Main.activateWindow(window);
            return true;
        }
    }

    new Watcher();
    return 'watching';
})
