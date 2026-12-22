import {Contacts, Gestures, pointerGain} from '../frontends/gnome/contacts.js';

const pad = new Contacts();
function send(phase, id, x, y, expected = null) {
    const actual = pad.update(phase, id, x, y, 100);
    if (JSON.stringify(actual) !== JSON.stringify(expected))
        throw new Error(JSON.stringify({actual, expected}));
}
send('begin', 0, 0, 0);
send('end', 0, 2, 1, {kind: 'tap'});
send('begin', 0, 0, 0);
send('move', 0, 12, 4, {kind: 'move', dx: 12, dy: 4});
send('end', 0, 12, 4);
send('begin', 0, 0, 0);
send('begin', 1, 50, 0);
send('move', 0, 0, 16);
send('move', 1, 50, 16, {kind: 'scroll', delta: -1});
send('end', 0, 0, 16);
send('move', 1, 90, 15);
send('end', 1, 90, 15);
send('begin', 0, 0, 0);
send('begin', 1, 20, 0);
send('move', 1, 40, 0, {kind: 'zoom', delta: 1});
send('cancel', 1, 40, 0);
for (let i = 0; i < 3; i++)
    send('begin', i, 0, 10 * i);
send('move', 0, 54, 0);
send('move', 1, 54, 10);
send('move', 2, 54, 20, {kind: 'swipe', direction: 'right'});
send('move', 2, 110, 20);
send('cancel', 2, 110, 20);
print('Gesture recognition passed');

let time = 0;
const timers = new Map();
const events = [];
function schedule(delay, fn) {
    timers.set(fn, time + delay);
    return () => timers.delete(fn);
}
function tick(delay) {
    time += delay;
    for (const [fn, deadline] of timers) {
        if (deadline <= time) {
            timers.delete(fn);
            fn();
        }
    }
}
const options = {tap: 'left_click', double_tap: 'left_click', hold: 'copy', hold_ms: 500, double_tap_ms: 250};
const gestures = new Gestures(options, schedule, action => events.push(action.kind));
function input(phase, id = 0, x = 20) {
    gestures.update(phase, id, x, 20, time);
}
function check(...expected) {
    if (JSON.stringify(events) !== JSON.stringify(expected))
        throw new Error(JSON.stringify({expected, events}));
    events.length = 0;
}
function tap() {
    input('begin');
    tick(50);
    input('move', 0, 29);
    input('end', 0, 0);
}
tap();
check('left_click');
tick(100);
tap();
tick(600);
check();
input('begin');
tick(500);
check('copy');
input('end');
tick(1000);
check();
options.double_tap = 'right_click';
tap();
check();
tick(100);
tap();
tick(500);
check('right_click');
tap();
tick(260);
check('left_click');
input('begin');
input('begin', 1);
tick(600);
input('end', 1);
input('end');
check();
input('begin');
input('move', 0, 55);
tick(600);
input('end');
check('move');
tap();
gestures.cancel();
tick(800);
check();
if (timers.size || pointerGain({sensitivity: 2, acceleration: 0}, 90, 0, 10) !== 2 ||
    pointerGain({}, 20, 0, 10) <= pointerGain({}, 20, 0, 200))
    throw new Error('Pending timer or unexpected pointer acceleration');
print('Trackpad tap, double-tap, hold, cancellation and acceleration passed');
