import QtQuick

// Icônes de trait sur grille de 24 unités. Les disques et les vumètres
// n'utilisent pas ces tracés pour produire un niveau ou une position.
Canvas {
    id: icon
    property string name: ""
    property color ink: palette.text
    implicitWidth: 18
    implicitHeight: 18
    visible: name !== ""
    onNameChanged: requestPaint()
    onInkChanged: requestPaint()
    onVisibleChanged: if (visible) requestPaint()
    onPaint: {
        const c = getContext("2d")
        c.reset()
        c.scale(width / 24, height / 24)
        c.strokeStyle = ink
        c.fillStyle = ink
        c.lineWidth = 1.8
        c.lineJoin = "round"
        c.lineCap = "round"
        function path(p, filled = false) {
            c.beginPath()
            c.moveTo(p[0], p[1])
            for (let j = 2; j < p.length; j += 2) c.lineTo(p[j], p[j + 1])
            if (filled) c.fill()
            else c.stroke()
        }
        function circle(x, y, radius, solid = false) {
            c.beginPath()
            c.arc(x, y, radius, 0, 2 * Math.PI)
            if (solid) c.fill()
            else c.stroke()
        }
        switch (name) {
        case "play": path([6,3,21,12,6,21], true); break
        case "pause": c.fillRect(5,4,5,16); c.fillRect(14,4,5,16); break
        case "stop": c.fillRect(4,4,16,16); break
        case "rec": circle(12,12,7,true); break
        case "headphones":
            c.beginPath(); c.arc(12,12,9,Math.PI,2*Math.PI); c.stroke()
            path([3,12,7,12,7,20,5,20,3,18,3,12])
            path([21,12,17,12,17,20,19,20,21,18,21,12])
            break
        case "search": circle(10,10,6.8); path([15,15,21,21]); break
        case "folder": path([3,20,3,5,10,5,13,8,21,8,21,20,3,20]); path([3,11,21,11]); break
        case "undo": path([8,5,3,10,8,15]); path([3,10,14,10,18,11,20,14,20,19]); break
        case "redo": path([16,5,21,10,16,15]); path([21,10,10,10,6,11,4,14,4,19]); break
        case "save": path([4,3,16,3,21,8,21,21,4,21,4,3]); path([8,3,8,9,15,9,15,3]); path([8,20,8,14,17,14,17,20]); break
        case "history": path([2,5,2,10,7,10]); c.beginPath(); c.arc(12,12,9,3.55,9.0); c.stroke(); path([12,7,12,12,16,15]); break
        case "next": path([9,5,16,12,9,19]); break
        case "prev": path([15,5,8,12,15,19]); break
        case "down": path([5,9,12,16,19,9]); break
        case "minimize": path([5,17,19,17]); break
        case "maximize": c.strokeRect(5,5,14,14); break
        case "restore":
            c.strokeRect(4,8,12,12)
            path([8,8,8,4,20,4,20,16,16,16])
            break
        case "shrink":
            path([3,9,9,9,9,3]); path([15,3,15,9,21,9])
            path([3,15,9,15,9,21]); path([15,21,15,15,21,15])
            break
        case "speaker":
            path([3,9,7,9,12,5,12,19,7,15,3,15,3,9])
            c.beginPath(); c.arc(12,12,5,-0.75,0.75); c.stroke()
            c.beginPath(); c.arc(12,12,9,-0.75,0.75); c.stroke()
            break
        case "mute":
            path([3,9,7,9,12,5,12,19,7,15,3,15,3,9])
            path([16,9,22,15]); path([22,9,16,15]); break
        case "warning":
            path([12,3,22,20,2,20,12,3]); path([12,9,12,13]); circle(12,16.5,1,true)
            break
        case "close": path([5,5,19,19]); path([5,19,19,5]); break
        case "plus": path([4,12,20,12]); path([12,4,12,20]); break
        case "minus": path([4,12,20,12]); break
        case "check": path([4,12,10,18,21,6]); break
        case "star":
        case "favorite":
            path([12,2,15,8.5,22,9.5,17,14.5,18,21,12,18,6,21,7,14.5,2,9.5,9,8.5,12,2], name === "favorite")
            break
        case "deck":
            circle(12,12,9); circle(12,12,3); path([12,3,12,6]); break
        case "mix":
            path([5,3,5,21]); path([12,3,12,21]); path([19,3,19,21])
            c.fillRect(2,6,6,4); c.fillRect(9,14,6,4); c.fillRect(16,9,6,4); break
        case "grid":
            path([4,4,4,20]); path([10,4,10,20]); path([16,4,16,20]); path([22,4,22,20]); path([2,12,22,12]); break
        case "stage":
            path([3,9,3,4,9,4]); path([15,4,21,4,21,9]); path([3,15,3,20,9,20]); path([15,20,21,20,21,15]); break
        case "shield":
            path([12,2,20,5,20,12,18,17,12,22,6,17,4,12,4,5,12,2]); path([8,11,11,14,16,9]); break
        case "audio": path([2,12,5,12,8,4,12,20,16,8,19,12,22,12]); break
        case "loop": path([3,12,3,9,5,7,20,7,16,3]); path([21,12,21,15,19,17,4,17,8,21]); break
        case "list": for (let y = 6; y < 21; y += 6) { path([4,y,5,y]); path([9,y,20,y]) }; break
        case "queue": path([3,5,17,5]); path([3,11,13,11]); path([3,17,9,17]); path([14,17,22,17]); path([18,13,18,21]); break
        case "help": circle(12,12,9); path([9,9,10,7,14,7,15,10,12,12,12,13]); circle(12,17,1,true); break
        case "lock": c.strokeRect(5,10,14,11); c.beginPath(); c.arc(12,8,4,Math.PI,2*Math.PI); c.stroke(); path([12,14,12,17]); break
        case "flag": path([5,21,5,3,12,3,14,5,21,5,21,14,14,14,12,12,5,12]); break
        case "menu": circle(5,12,1.8,true); circle(12,12,1.8,true); circle(19,12,1.8,true); break
        }
    }
}
