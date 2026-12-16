import QtQuick
import QtQuick.Controls

ApplicationWindow {
    width: 420
    height: 320
    visible: true
    title: "Vortex Qt6 Kontrol Merkezi"

    Label {
        id: vortex_title
        x: 24
        y: 24
        text: "Vortex Qt6 Quick Panel"
        color: "#ECEFF4"
    }

    Button {
        id: vortex_sync_btn
        x: 24
        y: 80
        width: 170
        height: 38
        text: "Servisi Senkronize Et"
    }
}
