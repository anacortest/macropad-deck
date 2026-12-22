"""Macro Deck settings. The Shell process only launches this separate editor."""
import copy
import hashlib
import json
from pathlib import Path
import subprocess
import uuid
import gi
gi.require_version("Adw","1")
gi.require_version("Gtk","4.0")
from gi.repository import Adw, Gdk, Gio, Gtk, GLib
import profiles as api

MODES = ["grid", "compact", "detailed", "text"]
TYPES = ["shortcut", "select_profile", "launch_app", "exec", "stack_op", "wm_command", "modifier_toggle", "gesture", "sequence"]


def monitor_choices():
    """Active Mutter outputs, including every connector in a mirror group."""
    interface="org.gnome.Mutter.DisplayConfig"
    bus=Gio.bus_get_sync(Gio.BusType.SESSION,None)
    _,physical,logical,_=bus.call_sync(interface,"/org/gnome/Mutter/DisplayConfig",interface,
        "GetCurrentState",None,None,Gio.DBusCallFlags.NONE,1200,None).unpack()
    primary={spec[0]:is_primary for _,_,_,_,is_primary,specs,_ in logical for spec in specs}
    choices={}
    for (connector,vendor,model,serial),modes,props in physical:
        if connector not in primary:
            continue
        name=props.get("display-name") or model
        resolution=next((f"{m[1]}×{m[2]}" for m in modes if m[-1].get("is-current")),"")
        label=" · ".join(filter(None,[name,connector,resolution,"Primary" if primary[connector] else ""]))
        policy=dict(mode="pinned_output",match=connector,fallback=["primary","any"])
        if serial and serial.lower() not in ("unknown","0","0x00000000"):
            identity="\n".join((vendor,model,serial))
            policy["fingerprint"]=hashlib.sha256(identity.encode()).hexdigest()
        choices[label]=policy
    return choices


def monitor_selection(choices,policy):
    if policy.get("mode")=="active_output":
        return "Follow focused window"
    if policy.get("mode")=="primary" or not policy.get("match"):
        return "Primary monitor"
    matches=[name for name,output in choices.items()
             if policy.get("fingerprint") and output.get("fingerprint")==policy["fingerprint"]]
    if len(matches)==1:
        return matches[0]
    for name,output in choices.items():
        if output.get("match")==policy["match"]:
            return name
    return None


def uid():
    return "md_" + uuid.uuid4().hex[:12]


def box(horizontal=False):
    return Gtk.Box(spacing=8, orientation=Gtk.Orientation.HORIZONTAL if horizontal else Gtk.Orientation.VERTICAL)


def margin(widget, n=16):
    for edge in ("top","bottom","start","end"):
        getattr(widget,"set_margin_"+edge)(n)
    return widget


def button(text, fn):
    obj = Gtk.Button(label=text)
    obj.connect("clicked",lambda *_:fn())
    return obj


def row(parent,*items):
    group = box(True)
    for item in items:
        group.append(Gtk.Label(label=item,xalign=0) if isinstance(item,str) else item)
    parent.append(group)
    return group


def entry(text, change, hint=""):
    obj=Gtk.Entry(text=str(text),placeholder_text=hint,hexpand=True)
    obj.connect("changed",lambda w:change(w.get_text()))
    return obj


def select(values, current, change):
    obj=Gtk.DropDown.new_from_strings(values)
    obj.set_selected(values.index(current) if current in values else 0)
    obj.connect("notify::selected",lambda w,_:change(values[w.get_selected()]))
    return obj


def switch(current, change):
    obj=Gtk.Switch(active=current,valign=Gtk.Align.CENTER)
    obj.connect("notify::active",lambda w,_:change(w.get_active()))
    return obj


def spin(current, low, high, change):
    obj=Gtk.SpinButton.new_with_range(low,high,1)
    obj.set_value(current)
    obj.connect("value-changed",lambda w:change(w.get_value_as_int()))
    return obj


def clear(parent):
    while parent.get_first_child():
        parent.remove(parent.get_first_child())


def scroll(child):
    obj=Gtk.ScrolledWindow(vexpand=True,hexpand=True)
    obj.set_child(child)
    return obj


def icon_widget(item,size):
    name=item.get("icon","")
    if name.startswith("emoji:") or (not name.isascii() and "/" not in name):
        return Gtk.Label(label=name.removeprefix("emoji:"))
    if name.startswith('/'):
        image=Gtk.Image.new_from_file(name)
    elif name.startswith("desktop:") or (not name and item["action"].get("desktop_id")):
        try:
            app=Gio.DesktopAppInfo.new(name[8:] or item["action"]["desktop_id"])
        except TypeError:
            app=None
        image=Gtk.Image.new_from_gicon(app.get_icon()) if app and app.get_icon() else Gtk.Image.new_from_icon_name("image-missing")
    else:
        image=Gtk.Image.new_from_icon_name(name or "system-run-symbolic")
    image.set_pixel_size(size)
    return image


class Editor:
    def __init__(self,app):
        self.window=Adw.ApplicationWindow(application=app,title="Macro Deck",default_width=1040,default_height=760)
        self.toast=Adw.ToastOverlay()
        self.window.set_content(self.toast)
        outer=box()
        self.toast.set_child(outer)
        header=Adw.HeaderBar()
        outer.append(header)
        header.pack_start(button("Reload",self.reload))
        save=button("Save changes",self.save)
        save.add_css_class("suggested-action")
        header.pack_end(save)
        self.stack=Adw.ViewStack()
        header.set_title_widget(Adw.ViewSwitcher(stack=self.stack,policy=Adw.ViewSwitcherPolicy.WIDE))
        outer.append(self.stack)
        self.pages={}
        for title,icon in [("Appearance","preferences-desktop-theme"),("Global","view-app-grid"),("Profiles","view-grid"),
                           ("Exchange","folder-download"),("Diagnostics","utilities-system-monitor")]:
            page=margin(box())
            self.pages[title]=page
            self.stack.add_titled_with_icon(scroll(page), title,title,icon+"-symbolic")
        self.window.present()
        self.reload()

    def notify(self,message):
        self.toast.add_toast(Adw.Toast(title=str(message)[:240]))

    def run(self,fn):
        try:
            return fn()
        except Exception as error:
            self.notify(error)

    def reload(self):
        def load():
            self.defaults=api.rpc("defaults")
            self.base=api.rpc("get_config")
            self.cfg=copy.deepcopy(self.base)
            self.desktop=api.rpc("status").get("desktop")
            self.root=self.panel="hyprland_root" if self.desktop=="hyprland" else "default_root"
            self.appearance()
            self.global_controls()
            self.profiles()
            self.exchange()
            self.diagnostics()
        self.run(load)

    def save(self):
        def commit():
            api.rpc("save_config",base=self.base,config=self.cfg)
            self.base=copy.deepcopy(self.cfg)
            self.notify("Saved and applied")
        self.run(commit)

    def tile_options(self,page,global_section=False):
        glob=self.cfg["globals"]
        prefix="global_" if global_section else ""
        mode=prefix+"view_mode"
        size=prefix+"button_size_px"
        default=44 if global_section else 0
        current=glob.get(size,default)
        def resize(value):
            glob[size]=value
            self.preview()
        pixels=spin(current or 64,36,128,resize)
        def auto(value):
            resize(0 if value else pixels.get_value_as_int())
            pixels.set_sensitive(not value)
        automatic=switch(not current,auto)
        pixels.set_sensitive(bool(current))
        def style(value):
            glob[mode]=value
            controls.set_sensitive(value in ("grid","compact"))
            self.preview()
        controls=box(True)
        row(controls,"Auto size",automatic,"Tile size (px)",pixels)
        controls.set_sensitive(glob.get(mode,"grid") in ("grid","compact"))
        row(page,"Button style",select(MODES,glob.get(mode,"grid"),style),controls)

    def global_controls(self):
        page=self.pages["Global"]
        clear(page)
        page.append(Gtk.Label(label="Global shortcuts",css_classes=["title-2"],xalign=0))
        page.append(Gtk.Label(label="Shared by every profile with top pins. Set the size for Grid or Compact.",xalign=0))
        self.tile_options(page,True)
        self.toolbar(page,self.cfg,"Actions")
        pins=self.cfg.get("pinned_items",[])
        if pins:
            page.append(Gtk.Label(label="Configuration pins",css_classes=["heading"],xalign=0))
            for pin in pins:
                scope={"global_pinned":"All docks","instance_pinned":pin.get("instance_id"),
                       "app_pinned":pin.get("app_id")}.get(pin.get("scope"))
                row(page,icon_widget(pin,20),Gtk.Label(label=pin["label"],xalign=0,hexpand=True),
                    scope or "Pin",button("Remove",lambda item=pin:(pins.remove(item),self.global_controls())))
        self.global_sample=box()
        page.append(self.global_sample)
        self.preview()

    def monitor_picker(self,group,inst):
        clear(group)
        choices={"Primary monitor":{"mode":"primary"},"Follow focused window":{"mode":"active_output"}}
        try:
            choices.update(monitor_choices())
            note="If the selected display disconnects, the dock uses the primary monitor until it returns."
        except GLib.Error:
            note="GNOME display list unavailable. The saved monitor selection is preserved."
        policy=inst.get("output_policy",{})
        current=monitor_selection(choices,policy)
        if current is None:
            current=policy["match"]+" · Disconnected"
            choices[current]=policy
        picker=select(list(choices),current,lambda label:inst.update(output_policy=choices[label]))
        picker.set_hexpand(True)
        row(group,"Monitor",picker,button("Refresh displays",lambda:self.monitor_picker(group,inst)))
        group.append(Gtk.Label(label=note,xalign=0,wrap=True,css_classes=["dim-label"]))

    def appearance(self):
        page=self.pages["Appearance"]
        clear(page)
        glob=self.cfg.setdefault("globals",{})
        inst=self.cfg["instances"][0]
        place=inst.setdefault("placement",{})
        def setter(obj,key):
            def update(value):
                obj[key]=value
                self.preview()
            return update
        def section(title):
            if page.get_first_child():
                page.append(Gtk.Separator(orientation=Gtk.Orientation.HORIZONTAL,margin_top=10,margin_bottom=6))
            page.append(Gtk.Label(label=title,css_classes=["title-2"],xalign=0))

        section("Display and dock")
        displays=box()
        page.append(displays)
        self.monitor_picker(displays,inst)
        row(page,"Edge",select(["left","right","top","bottom"],place.get("edge","right"),setter(place,"edge")),
            "Side width (px)",spin(place.get("width_px",220),180,800,setter(place,"width_px")),
            "Top or bottom height (px)",spin(place.get("height_px",260),190,800,setter(place,"height_px")))
        row(page,"Fullscreen on secondary monitor",switch(place.get("fullscreen",False),setter(place,"fullscreen")),
            "Restores the dock on the primary display")

        section("Profile buttons and navigation")
        self.tile_options(page)
        row(page,"Columns",spin(place.get("columns",2),1,8,setter(place,"columns")),
            "Show profile icons",switch(glob.get("show_icons",True),setter(glob,"show_icons")),
            "Open submenus",select(["page","inline"],glob.get("submenu_mode","page"),setter(glob,"submenu_mode")))
        page.append(Gtk.Label(label="Profile shortcuts follow the grid size. Auto size fits the configured columns on side docks.",
                              xalign=0,wrap=True,css_classes=["dim-label"]))
        row(page,"Follow focus",switch(inst.get("auto_follow",True),setter(inst,"auto_follow")),
            "Show pins",switch(inst.setdefault("pin_strip",{}).get("enabled",True),setter(inst["pin_strip"],"enabled")))

        section("Trackpad")
        pad=inst.setdefault("trackpad",{})
        row(page,"Enable trackpad",switch(pad.get("enabled",False),setter(pad,"enabled")),
            "Size (px)",spin(pad.get("size_px",140),64,600,setter(pad,"size_px")),
            "Show trail",switch(pad.get("trail",False),setter(pad,"trail")))
        row(page,"Position on side docks",select(["left","right","top","bottom"],pad.get("position","bottom"),setter(pad,"position")),
            "On horizontal docks",select(["right","left"],pad.get("horizontal_position","right"),setter(pad,"horizontal_position")))
        page.append(Gtk.Label(label="Pointer movement",css_classes=["heading"],xalign=0,margin_top=6))
        row(page,"Stabilize cursor",switch(pad.get("stable_cursor",True),setter(pad,"stable_cursor")),
            "Reduce blinking when touch and mouse input alternate")
        def pointer_value(key,default,low,high):
            field=Gtk.SpinButton.new_with_range(low,high,0.1)
            field.set_value(pad.get(key,default))
            field.connect("value-changed",lambda w:pad.update({key:round(w.get_value(),1)}))
            return field
        row(page,"Pointer speed",pointer_value("sensitivity",2.2,0.1,10),
            "Acceleration",pointer_value("acceleration",1.2,0,4),"Set to 0 for constant speed")
        page.append(Gtk.Label(label="One-finger gestures",css_classes=["heading"],xalign=0,margin_top=6))
        actions={"none":"Disabled","left_click":"Left click","right_click":"Right click",
                 "middle_click":"Middle click","double_click":"Double click","copy":"Copy",
                 "paste":"Paste","cut":"Cut","select_all":"Select all","undo":"Undo"}
        def gesture(key,default):
            return select(list(actions.values()),actions[pad.get(key,default)],
                          lambda value:pad.update({key:list(actions)[list(actions.values()).index(value)]}))
        row(page,"Tap",gesture("tap","left_click"),"Double-tap",gesture("double_tap","none"),
            "One-finger hold",gesture("hold","none"))
        row(page,"Double-tap window (ms)",spin(pad.get("double_tap_ms",280),150,600,setter(pad,"double_tap_ms")),
            "Hold time (ms)",spin(pad.get("hold_ms",550),300,2000,setter(pad,"hold_ms")))
        section("Draft preview")
        page.append(Gtk.Label(label="Select a panel in Profiles to preview its buttons.",xalign=0,css_classes=["dim-label"]))
        self.sample=box()
        page.append(self.sample)

    def preview(self):
        inst=self.cfg["instances"][0]
        if hasattr(self,"global_sample"):
            items=list(self.cfg.get("toolbar",[]))
            strip=inst.get("pin_strip",{})
            if strip.get("enabled",True) and strip.get("position","top")=="top":
                items.extend(b for b in self.cfg.get("pinned_items",[]) if b["scope"]=="global_pinned" or
                    (b["scope"]=="instance_pinned" and b.get("instance_id")==inst["id"]))
            self.preview_items(self.global_sample,items,True)
        self.preview_items(self.sample,self.cfg["panels"][self.panel]["buttons"],False)

    def preview_items(self,sample,items,shared):
        clear(sample)
        g=self.cfg["globals"]
        mode=g.get("global_view_mode" if shared else "view_mode","grid")
        if not shared and not g.get("show_icons",True):
            mode="text"
        layout=self.cfg["instances"][0]["placement"]
        flat=layout.get("edge") in ("top","bottom")
        width=(300 if shared else 760) if flat else layout.get("width_px",220)
        width-=32
        size=g.get("global_button_size_px",44) if shared else g.get("button_size_px",0)
        if mode in ("detailed","text"):
            n=max(1,(width+6)//(276 if mode=="detailed" else 146))
            size=0
        elif size:
            size=min(width,size)
            n=max(1,(width+6)//(size+6))
        elif shared or flat:
            n=max(1,(width+6)//(50 if shared else 74))
        else:
            n=max(1,min((width+6)//48,layout.get("columns",2)))
        size=size or (width+6)//n-6
        for i,b in enumerate(items):
            if i%n==0:
                line=row(sample)
            face=box(mode=="detailed")
            if mode!="text":
                face.append(icon_widget(b,min(32,size//2)))
            if mode!="grid":
                text=b["label"] + (" "+b.get("description","") if mode=="detailed" else "")
                face.append(Gtk.Label(label=text,wrap=True,max_width_chars=max(4,size//10)))
            tile=Gtk.Button(child=face,tooltip_text=b["label"])
            tile.set_size_request(size,size if mode in ("compact","grid") else 48)
            line.append(tile)

    def choose_root(self,name):
        self.root=self.panel=name
        self.profiles()

    def restore(self,root):
        def stage():
            restored=api.restore_profiles(self.cfg,self.defaults,root)
            for key in ("panels","profiles","window_rules"):
                self.cfg[key]=restored[key]
            self.choose_root(root if root!="@all" else self.root)
            self.preview()
            self.notify("Defaults loaded into draft. Save changes to apply or Reload to discard.")
        dialog=Adw.AlertDialog(heading="Restore built-in profiles?",
            body="Replace the selected built-in buttons, submenus and matching rules in this draft. Custom profiles and dock settings are preserved.")
        dialog.add_response("cancel","Cancel")
        dialog.add_response("restore","Restore to draft")
        dialog.set_response_appearance("restore",Adw.ResponseAppearance.DESTRUCTIVE)
        dialog.set_close_response("cancel")
        dialog.connect("response",lambda _,response:self.run(stage) if response=="restore" else None)
        dialog.present(self.window)

    def profiles(self):
        page=self.pages["Profiles"]
        clear(page)
        panels=self.cfg["panels"]
        roots=api.roots(self.cfg)
        def select_live(name):
            self.run(lambda:api.rpc("select_profile",instance_id=self.cfg["instances"][0]["id"],profile=name))
        names=[panels[k]["title"]+" · "+k for k in roots]
        row(page,"Profile",select(names,names[roots.index(self.root)],lambda n:self.choose_root(roots[names.index(n)])),
            button("New",self.new_profile),button("Duplicate",self.duplicate),
            button("Delete",self.delete),button("Lock profile",lambda:select_live(self.root)),
            button("Automatic",lambda:select_live("@auto")))
        choices={self.defaults["panels"][k]["title"]:k for k in api.roots(self.defaults)}
        choices["All built-in profiles"]="@all"
        picker=select(list(choices),next((n for n,k in choices.items() if k==self.root),next(iter(choices))),lambda _:None)
        row(page,"Restore defaults",picker,button("Restore…",lambda:self.restore(list(choices.values())[picker.get_selected()])))
        meta=self.cfg.setdefault("profiles",{}).setdefault(self.root,{})
        profile_icon=entry(meta.get("icon",""),lambda x:meta.update(icon=x),"Theme name, desktop:ID, emoji:★ or file")
        row(page,"Profile icon",profile_icon,button("File",lambda:self.file(False,profile_icon.set_text)))
        self.toolbar(page,meta,"Profile toolbar")
        row(page,"Author",entry(meta.get("author",""),lambda x:meta.update(author=x)),
            "Version",entry(meta.get("version","1.0"),lambda x:meta.update(version=x)))
        row(page,"Description",entry(meta.get("description",""),lambda x:meta.update(description=x)))
        row(page,"Dependencies",entry(", ".join(meta.get("dependencies",[])),lambda x:meta.update(
            dependencies=[v.strip() for v in x.split(",") if v.strip()]),"Comma separated"),
            "License",entry(meta.get("license",""),lambda x:meta.update(license=x)))
        rules=self.cfg.setdefault("window_rules",[])
        def add_rule():
            rules.append(dict(root_panel=self.root,match_app="^example$"))
            self.profiles()
        row(page,"Window rules · all fields in one row must match",button("Add rule",add_rule))
        for rule in rules:
            if rule["root_panel"]!=self.root:
                continue
            def change(key,value,r=rule):
                if value:
                    r[key]=value
                else:
                    r.pop(key,None)
            fields=[entry(rule.get(k,""),lambda x,k=k,fn=change:fn(k,x),k[6:]) for k in api.MATCHES]
            row(page,*fields,button("Remove",lambda r=rule:(rules.remove(r),self.profiles())))
        def choose(p):
            self.panel=p
            self.profiles()
        choices=list(api.reachable(panels,self.root,self.cfg["profiles"][self.root]))
        if self.panel not in choices:
            self.panel=self.root
        current=panels[self.panel]
        row(page,"Panel",select(choices,self.panel,choose),
            entry(current["title"],lambda x:current.update(title=x)),
            button("New submenu",self.submenu),button("Add button",lambda:self.edit_button(None)))
        def submenu_mode(value):
            if value=="inherit":
                current.pop("submenu_mode",None)
            else:
                current["submenu_mode"]=value
        row(page,"When opened as submenu",select(["inherit","page","inline"],current.get("submenu_mode","inherit"),submenu_mode),
            "Return home after an action",switch(current.get("return_to_root",False),
            lambda v:current.update(return_to_root=v)))
        page.append(Gtk.Label(label="Drag a row onto another to reorder. Changes take effect after Save.",xalign=0))
        items=current["buttons"]
        for index,b in enumerate(items):
            line=row(page,"⠿",icon_widget(b,22),Gtk.Label(label=b["label"],hexpand=True,xalign=0),
                     b["action"]["type"],button("Edit",lambda b=b:self.edit_button(b)),
                     button("Remove",lambda i=index:(items.pop(i),self.profiles())))
            drag=Gtk.DragSource(actions=Gdk.DragAction.MOVE)
            drag.connect("prepare",lambda *_,i=index:Gdk.ContentProvider.new_for_value("button:"+str(i)))
            line.add_controller(drag)
            drop=Gtk.DropTarget.new(str,Gdk.DragAction.MOVE)
            def move(_,value,x,y,dst=index):
                if not value.startswith("button:") or not value[7:].isdigit():
                    return False
                src=int(value[7:])
                if src>=len(items):
                    return False
                items.insert(dst,items.pop(src))
                self.profiles()
                return True
            drop.connect("drop",move)
            line.add_controller(drop)
        self.preview()

    def toolbar(self,page,owner,label):
        refresh=self.global_controls if owner is self.cfg else self.profiles
        items=owner.get("toolbar",[])
        def add():
            self.edit_button(None,owner)
        def move(i,d):
            items.insert(max(0,i+d),items.pop(i))
            refresh()
        row(page,label,button("Add action",add))
        for i,item in enumerate(items):
            row(page,icon_widget(item,20),Gtk.Label(label=item["label"],xalign=0,hexpand=True),
                item["action"]["type"],button("↑",lambda i=i:move(i,-1)),button("↓",lambda i=i:move(i,1)),
                button("Edit",lambda b=item:self.edit_button(b,owner)),
                button("Remove",lambda i=i:(items.pop(i),refresh())))

    def new_profile(self):
        name=uid()
        self.cfg["panels"][name]=dict(title="New profile",buttons=[])
        self.cfg["profiles"][name]={}
        self.choose_root(name)

    def duplicate(self):
        panels=self.cfg["panels"]
        source=api.reachable(panels,self.root,self.cfg["profiles"][self.root])
        ids={k:uid() for k in source}
        for key,panel in source.items():
            clone=copy.deepcopy(panel)
            for b in clone["buttons"]:
                b["id"]=uid()
                for a in api.actions(b["action"]):
                    if a.get("panel") in ids:
                        a["panel"]=ids[a["panel"]]
                    if a.get("profile")==self.root:
                        a["profile"]=ids[self.root]
            panels[ids[key]]=clone
        name=ids[self.root]
        panels[name]["title"]+=" copy"
        self.cfg["profiles"][name]=copy.deepcopy(self.cfg["profiles"][self.root])
        for item in self.cfg["profiles"][name].get("toolbar",[]):
            item["id"]=uid()
            for a in api.actions(item["action"]):
                if a.get("panel") in ids:
                    a["panel"]=ids[a["panel"]]
                if a.get("profile")==self.root:
                    a["profile"]=name
        self.choose_root(name)

    def delete(self):
        if self.root=="default_root" or (self.desktop=="hyprland" and self.root=="hyprland_root"):
            return self.notify("The default profile is required")
        panels=self.cfg["panels"]
        removed=set(api.reachable(panels,self.root,self.cfg["profiles"][self.root]))
        for other in api.roots(self.cfg):
            if other!=self.root:
                removed.difference_update(api.reachable(panels,other,self.cfg["profiles"].get(other)))
        self.cfg["profiles"].pop(self.root,None)
        self.cfg["window_rules"]=[r for r in self.cfg["window_rules"] if r["root_panel"]!=self.root]
        for name in removed:
            del panels[name]
        self.choose_root("default_root")

    def submenu(self):
        name=uid()
        panels=self.cfg["panels"]
        panels[name]=dict(title="New submenu",buttons=[])
        panels[self.panel]["buttons"].append(dict(id=uid(),label="Submenu",action=dict(type="stack_op",op="push",panel=name)))
        self.panel=name
        self.profiles()

    def dialog(self,title,parent=None):
        win=Adw.Window(title=title,transient_for=parent or self.window,modal=True,default_width=640,default_height=560)
        content=box()
        win.set_content(content)
        content.append(Adw.HeaderBar())
        area=margin(box())
        content.append(scroll(area))
        win.present()
        return win,area

    def file(self,save,fn,parent=None):
        chooser=Gtk.FileDialog(title="Choose file")
        def done(obj,result):
            try:
                path=(obj.save_finish(result) if save else obj.open_finish(result)).get_path()
            except GLib.Error:
                return
            self.run(lambda:fn(path))
        (chooser.save if save else chooser.open)(parent or self.window,None,done)

    def edit_button(self,original,toolbar=None):
        win,area=self.dialog("Edit button")
        b=copy.deepcopy(original or dict(id=uid(),label="New button",action=dict(type="shortcut",combo="Ctrl+C")))
        label_entry=entry(b["label"],lambda x:b.update(label=x))
        row(area,"Label",label_entry,
            "Key hint",entry(b.get("key_hint",""),lambda x:b.update(key_hint=x) if x else b.pop("key_hint",None)))
        row(area,"Description",entry(b.get("description",""),lambda x:b.update(description=x)))
        icon=entry(b.get("icon",""),lambda x:b.update(icon=x),"Theme name, desktop:ID or emoji:★")
        live=box(True)
        def preview(*_):
            clear(live)
            live.append(icon_widget(b,32))
            live.append(Gtk.Label(label=b["label"],wrap=True))
        icon.connect("changed",preview)
        label_entry.connect("changed",preview)
        area.append(live)
        preview()
        def picker():
            popup,body=self.dialog("Choose an icon",win)
            icons=Gtk.IconTheme.get_for_display(Gdk.Display.get_default()).get_icon_names()
            grid=Gtk.FlowBox(selection_mode=Gtk.SelectionMode.NONE)
            def show(q):
                grid.remove_all()
                for name in sorted(n for n in icons if q.lower() in n.lower())[:100]:
                    item=Gtk.Button(icon_name=name,tooltip_text=name)
                    item.connect("clicked",lambda _,n=name:(icon.set_text(n),popup.close()))
                    grid.append(item)
            body.append(entry("",show,"Search icons"))
            body.append(grid)
            show("")
        row(area,"Icon",icon,button("Theme",picker),button("File",lambda:self.file(False,icon.set_text,win)))
        row(area,"Require confirmation",switch(b.get("safe_lock",False),lambda v:b.update(safe_lock=v)))
        if toolbar is None:
            current={True:"Home",False:"Stay"}.get(b.get("return_to_root"),"Inherit")
            def policy(choice):
                if choice=="Inherit":
                    b.pop("return_to_root",None)
                else:
                    b["return_to_root"]=choice=="Home"
            row(area,"After action",select(["Inherit","Home","Stay"],current,policy))
        self.action_editor(area,b["action"],win)
        def apply():
            items=self.cfg["panels"][self.panel]["buttons"] if toolbar is None else toolbar.setdefault("toolbar",[])
            if original is None:
                items.append(b)
            else:
                items[items.index(original)]=b
            win.close()
            if toolbar is self.cfg:
                self.global_controls()
            else:
                self.profiles()
        area.append(button("Apply to draft",apply))

    def action_editor(self,area,a,win):
        form=box()
        def change(kind):
            a.clear()
            a.update(type=kind)
            build()
        row(area,"Action",select(TYPES,a["type"],change))
        area.append(form)
        def build():
            clear(form)
            kind=a["type"]
            def text(key,hint=""):
                obj=entry(a.get(key,""),lambda x:a.update({key:x}),hint)
                row(form,key,obj)
                return obj
            def number(k,default,low=0,high=60000):
                row(form,k,spin(a.setdefault(k,default),low,high,lambda v:a.update({k:v})))
            def options(key,values):
                row(form,key,select(values,a.setdefault(key,values[0]),lambda v:a.update({key:v})))
            if kind=="shortcut":
                combo=text("combo")
                record=Gtk.Button(label="Record shortcut")
                controller=Gtk.EventControllerKey()
                def capture(_,key,code,state):
                    if record.get_label()!="Press keys…":
                        return False
                    name=Gdk.keyval_name(key) or ""
                    if name.startswith(("Shift_","Control_","Alt_","Super_")):
                        return True
                    mods=[label for bit,label in [(Gdk.ModifierType.CONTROL_MASK,"Ctrl"),(Gdk.ModifierType.ALT_MASK,"Alt"),
                        (Gdk.ModifierType.SHIFT_MASK,"Shift"),(Gdk.ModifierType.SUPER_MASK,"Super")] if state&bit]
                    combo.set_text("+".join(mods+[name.replace("BackSpace","Backspace").replace("Return","Enter")]))
                    record.set_label("Record shortcut")
                    return True
                controller.connect("key-pressed",capture)
                record.add_controller(controller)
                record.connect("clicked",lambda w:(w.grab_focus(),w.set_label("Press keys…")))
                form.append(record)
            elif kind=="sequence":
                number("delay_ms",100)
                steps=a.setdefault("actions",[])
                def move(i,d):
                    steps.insert(max(0,i+d),steps.pop(i))
                    build()
                for i,step in enumerate(steps):
                    row(form,"Step "+str(i+1),button("↑",lambda i=i:move(i,-1)),button("↓",lambda i=i:move(i,1)),
                        button("Remove",lambda i=i:(steps.pop(i),build())))
                    self.action_editor(form,step,win)
                form.append(button("Add step",lambda:(steps.append(dict(type="shortcut",combo="Ctrl+C")),build())))
            elif kind=="select_profile":
                roots=api.roots(self.cfg)
                keys=["@auto"]+roots
                labels=["Automatic"]+[self.cfg["panels"][k]["title"]+" · "+k for k in roots]
                key=a.setdefault("profile","@auto")
                row(form,"Profile",select(labels,labels[keys.index(key)] if key in keys else labels[0],
                    lambda title:a.update(profile=keys[labels.index(title)])))
            elif kind=="stack_op":
                options("op",["push","pop","home","replace_root"])
                options("panel",list(self.cfg["panels"]))
            elif kind=="modifier_toggle":
                options("modifier",["Ctrl","Alt","Shift","Super"])
                row(form,"Locked",switch(a.get("locked",False),lambda v:a.update(locked=v)))
            elif kind=="gesture":
                options("kind",["scroll","hscroll","zoom","swipe_left","swipe_right"])
                number("delta",1,-120,120)
                number("steps",1,1,256)
                number("interval_ms",15)
            elif kind=="wm_command":
                text("cmd","e.g. workspace_rel")
                number("value",1,-100,100)
            elif kind=="launch_app":
                def method(key):
                    a.pop("desktop_id",None)
                    a.pop("path",None)
                    a[key]=""
                    build()
                row(form,"Launch using",select(["desktop_id","path"],"path" if "path" in a else "desktop_id",method))
                if "path" in a:
                    text("path","Absolute executable path")
                else:
                    text("desktop_id","org.gnome.Settings.desktop")
            elif kind=="exec":
                import shlex
                def command(s):
                    try:
                        a["argv"]=shlex.split(s)
                    except ValueError:
                        a["argv"]=[]
                row(form,"Command",entry(shlex.join(a.get("argv",[])),command,"Executable and arguments"))
                row(form,"Detach",switch(a.get("detach",False),lambda v:a.update(detach=v)))
        build()

    def exchange(self):
        page=self.pages["Exchange"]
        clear(page)
        page.append(Gtk.Label(label="Save your draft before importing. Review every action and trust the source before installation.",wrap=True))
        def export(path):
            api.export_profile(self.cfg,self.root,path if path.endswith(".macrodeck") else path+".macrodeck")
            self.notify("Profile exported")
        def review(path):
            if self.base!=self.cfg:
                raise ValueError("Save your changes first")
            bundle=api.read_bundle(path)
            win,area=self.dialog("Review this profile before installing")
            area.append(Gtk.Label(label=api.review(bundle),selectable=True,wrap=True,xalign=0))
            def approve():
                api.import_approved(self.base,bundle)
                win.close()
                self.reload()
                self.choose_root(bundle[0]["root"])
                self.notify("Installed")
            row(area,button("Cancel",win.close),button("Trust and install",lambda:self.run(approve)))
        row(page,button("Import profile…",lambda:self.file(False,review)),
            button("Export selected profile…",lambda:self.file(True,export)))

    def diagnostics(self):
        page=self.pages["Diagnostics"]
        clear(page)
        glob=self.cfg["globals"]
        row(page,"Logging level",select(["off","error","warn","info","debug"],glob.get("log_level","info"),
                                        lambda value:glob.update(log_level=value)))
        page.append(Gtk.Separator(orientation=Gtk.Orientation.HORIZONTAL,margin_top=8,margin_bottom=8))
        output=Gtk.Label(selectable=True,wrap=True,xalign=0)
        def display(cmd):
            if cmd=="inspect-window":
                output.set_text("Focus the target application within three seconds.")
                def inspect():
                    self.run(lambda:output.set_text(json.dumps(api.rpc("inspect_window"),indent=2)))
                    return GLib.SOURCE_REMOVE
                GLib.timeout_add(3000,inspect)
                return
            else:
                result=subprocess.check_output([api.rpc("control_path"),cmd],text=True,timeout=8)
            output.set_text(result)
        row(page,*[button(name,lambda c=cmd:self.run(lambda:display(c))) for name,cmd in
            [("Check health","doctor"),("Inspect window","inspect-window"),("Create local report","report-bug")]])
        page.append(output)


if __name__=="__main__":
    app=Adw.Application(application_id="org.local.MacroDeck.Settings")
    def activate(application):
        if application.get_active_window():
            application.get_active_window().present()
        else:
            application.editor=Editor(application)
    app.connect("activate",activate)
    app.run(None)
