import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Wayland

ShellRoot {
    id: deck
    property var snapshot: null
    property string rail: ""
    property string message: ""
    property string armed: ""
    property int serial: 0

    function send(cmd, fields = {}) {
        if (!ipc.connected) return
        ipc.write(JSON.stringify(Object.assign({}, fields, {id: ++serial, cmd: cmd, instance_id: rail})) + "\n")
        ipc.flush()
    }

    function trigger(item) {
        if (item.safe_lock && armed !== item.id) {
            armed = item.id
            message = "Press again to confirm " + item.label
            notice.restart()
            return
        }
        send("trigger_button", {button_id: item.id, confirmed: armed === item.id})
        armed = message = ""
    }

    Timer {
        id: notice
        interval: deck.armed ? 600 : 4000
        onTriggered: deck.armed = deck.message = ""
    }
    Timer {
        interval: 1000
        repeat: true
        running: !ipc.connected
        onTriggered: ipc.connected = true
    }
    Socket {
        id: ipc
        path: Quickshell.env("XDG_RUNTIME_DIR") + "/macro-deck.sock"
        connected: true
        onConnectionStateChanged: {
            deck.snapshot = null
            deck.armed = ""
            if (connected) deck.send("status")
        }
        parser: SplitParser {
            onRead: data => {
                const msg = JSON.parse(data)
                if (msg.error) {
                    deck.message = msg.error.message
                    notice.restart()
                } else if (msg.result?.primary) {
                    deck.rail = msg.result.primary
                    deck.send("subscribe")
                } else if (msg.event === "state_update") {
                    deck.snapshot = msg
                }
            }
        }
    }

    PanelWindow {
        id: panel
        readonly property var snap: deck.snapshot
        readonly property var placement: snap?.placement ?? {}
        readonly property string edge: placement.edge ?? "right"
        readonly property bool flat: edge === "top" || edge === "bottom"
        readonly property var output: snap?.output_policy
        visible: !!snap
        screen: Quickshell.screens.find(s => s.name === (output?.mode === "pinned_output"
            ? output.match : output?.mode === "active_output" ? snap?.active_window?.output : "")) ?? Quickshell.screens[0]
        anchors {
            top: edge !== "bottom"
            bottom: edge !== "top"
            left: edge !== "right"
            right: edge !== "left"
        }
        implicitWidth: placement.width_px ?? 220
        implicitHeight: placement.height_px ?? 260
        exclusiveZone: snap?.mode === "docked" ? (flat ? implicitHeight : implicitWidth) : 0
        WlrLayershell.namespace: "macro-deck"
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
        color: "#171b24"

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 10
            spacing: 6
            RowLayout {
                Layout.fillWidth: true
                Button {
                    text: "Home"
                    onClicked: deck.send("stack_op", {op:"home"})
                }
                Button {
                    text: "Back"
                    enabled: (panel.snap?.stack.length ?? 0) > 1
                    onClicked: deck.send("stack_op", {op:"pop"})
                }
                Button {
                    text: "Edit"
                    onClicked: Quickshell.execDetached(["/usr/bin/python3", "-B", Quickshell.env("MACRO_DECK_EDITOR")])
                }
            }
            ComboBox {
                Layout.fillWidth: true
                model: [{id:"@auto",title:"Automatic"}].concat((panel.snap?.profiles ?? []).filter(p => p.id !== "default_root"))
                textRole: "title"
                displayText: (panel.snap?.pinned ? "Locked · " : "") + (panel.snap?.breadcrumbs.join(" › ") ?? "")
                onActivated: index => deck.send("select_profile", {profile:model[index].id})
            }
            Label {
                visible: deck.message !== ""
                text: deck.message
                color: "#ffce88"
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
            }
            ListView {
                id: actions
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 5
                ScrollBar.vertical: ScrollBar {}
                model: panel.snap ? panel.snap.toolbar.concat(panel.snap.pin_strip?.enabled === false ? [] : panel.snap.pinned_items,
                    panel.snap.panel.buttons).filter(b => b.action.type !== "wm_command" ||
                        ["switch_apps","fullscreen","focus_workspace","toggle_floating"].includes(b.action.cmd)) : []
                delegate: Button {
                    required property var modelData
                    width: actions.width
                    implicitHeight: 46
                    text: modelData.label
                    icon.name: modelData.icon ?? ""
                    highlighted: deck.armed === modelData.id
                    onClicked: deck.trigger(modelData)
                }
            }
        }
    }
}
