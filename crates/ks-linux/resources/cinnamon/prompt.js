// Run inside Cinnamon (`org.Cinnamon.Eval`) for a KeySwitch started in its X11 session. Tells whether the keyboard is in a
// field of Cinnamon's own that hides its text (a password prompt): the X server names the window behind it, or none. At the
// `path` of the KeySwitch that asked for it, until that one (`owner`, its name on the bus) leaves. Uses nothing that Cinnamon
// 6.2 lacks.
(function (owner, path) {
    const {Clutter, Gio, GLib, St} = imports.gi;
    const Main = imports.ui.main;
    const IFACE_XML = `
<node>
  <interface name="io.github.olegius88.KeySwitch.CinnamonPrompt">
    <method name="IsHidden">
      <arg type="b" direction="out" name="hidden"/>
    </method>
    <signal name="HiddenChanged">
      <arg type="b" name="hidden"/>
    </signal>
  </interface>
</node>`;

    class Prompt {
        constructor() {
            this._hidden = this.IsHidden();
            this._dbus = Gio.DBusExportedObject.wrapJSObject(IFACE_XML, this);
            this._dbus.export(Gio.DBus.session, path);
            this._focusSig = global.stage.connect('notify::key-focus', () => this._tell());
            this._windowSig = global.display.connect('notify::focus-window', () => this._tell());
            this._ownerWatch = Gio.bus_watch_name(Gio.BusType.SESSION, owner, Gio.BusNameWatcherFlags.NONE, null,
                () => this._stop());
        }

        _stop() {
            global.stage.disconnect(this._focusSig);
            global.display.disconnect(this._windowSig);
            Gio.bus_unwatch_name(this._ownerWatch);
            this._dbus.unexport();
        }

        _tell() {
            const hidden = this.IsHidden();
            if (hidden === this._hidden)
                return;
            this._hidden = hidden;
            this._dbus.emit_signal('HiddenChanged', new GLib.Variant('(b)', [hidden]));
        }

        IsHidden() {
            // A prompt of 6.8 grabs nothing: the user may have gone to a window meanwhile, and the entry that takes the focus
            // of the stage again gets no keys. Nor does one of a prompt that could not open.
            if (Main.modalCount === 0 && global.display.focus_window)
                return false;
            const focus = global.stage.get_key_focus();
            const text = focus instanceof Clutter.Text ? focus : (focus && focus.clutter_text) || null;
            if (!text)
                return false;
            // The button that shows a password takes the password character away; the entry it is in stays what it is.
            for (let actor = text; St.PasswordEntry && actor; actor = actor.get_parent()) {
                if (actor instanceof St.PasswordEntry)
                    return true;
            }
            // A gunichar comes to JavaScript as a string: no password character is "" or "\0".
            const hiddenWith = text.get_password_char();
            return Boolean(hiddenWith) && hiddenWith !== '\0';
        }
    }

    new Prompt();
    return 'watching';
})
