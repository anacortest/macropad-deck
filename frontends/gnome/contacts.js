// Device-independent recognizer. Never treat a lifted second finger as a new tap.
export class Contacts {
    points = new Map();

    constructor(holdMs = 550) {
        this.holdMs = holdMs;
    }

    hold() {
        if (this.points.size !== 1 || this.peak !== 1 || this.mode)
            return null;
        this.mode = 'done';
        return {kind: 'hold'};
    }

    geometry() {
        const points = [...this.points.values()];
        const n = points.length;
        const x = points.reduce((v, p) => v + p.x, 0) / n;
        const y = points.reduce((v, p) => v + p.y, 0) / n;
        return {x, y, span: Math.hypot(points[0].x - x, points[0].y - y) * 2};
    }

    update(phase, id, x, y, ms) {
        const points = this.points;
        if (phase === 'cancel') {
            points.clear();
            return null;
        }
        if (phase === 'begin') {
            if (!points.size) {
                this.start = ms;
                this.peak = 0;
            }
            points.set(id, {x, y});
            if (points.size > this.peak) {
                this.peak = points.size;
                this.origin = this.last = this.geometry();
                this.mode = '';
            }
            return null;
        }
        if (!points.has(id))
            return null;
        if (phase === 'end') {
            points.delete(id);
            // TOUCH_END may not carry a position. Movement was checked on every update.
            if (this.peak === 1 && !this.mode)
                return {kind: ((ms - this.start) >>> 0) >= this.holdMs ? 'hold' : 'tap'};
            return null;
        }
        points.set(id, {x, y});
        if (points.size < this.peak || this.mode === 'done')
            return null;
        const g = this.geometry();
        const dx = g.x - this.last.x;
        const dy = g.y - this.last.y;
        const span = g.span - this.last.span;
        const distance = Math.hypot(dx, dy);
        let result;
        if (this.peak === 1) {
            if (!this.mode && distance < 12)
                return null;
            this.mode = 'pointer';
            result = {kind: 'move', dx, dy};
        } else if (this.peak === 2) {
            if (!this.mode) {
                if (Math.max(distance, Math.abs(span)) < 14)
                    return null;
                this.mode = Math.abs(span) > 1.4 * distance ? 'pinch' : 'scroll';
            }
            if (this.mode === 'pinch') {
                if (Math.abs(span) < 14)
                    return null;
                result = {kind: 'zoom', delta: Math.sign(span)};
            } else {
                if (distance < 14)
                    return null;
                result = Math.abs(dx) > Math.abs(dy)
                    ? {kind: 'horizontal', delta: Math.sign(dx)}
                    : {kind: 'scroll', delta: -Math.sign(dy)};
            }
        } else {
            if (distance < 42)
                return null;
            this.mode = 'done';
            result = {kind: 'swipe', direction: Math.abs(dx) > Math.abs(dy)
                ? (dx < 0 ? 'left' : 'right') : (dy < 0 ? 'up' : 'down')};
        }
        this.last = g;
        return result;
    }
}

// Accelerate fast strokes while retaining precise movement at low speeds.
export function pointerGain(options, dx, dy, elapsed) {
    const speed = Math.hypot(dx, dy) / Math.max(8, elapsed);
    const ramp = Math.max(0, Math.min(1, (speed - 0.15) / 1.15));
    return (options.sensitivity ?? 2.2) * (1 + (options.acceleration ?? 1.2) * ramp);
}

// schedule returns a cancellation function. No gesture may outlive its pad.
export class Gestures {
    constructor(options, schedule, emit) {
        this.options = options;
        this.schedule = schedule;
        this.emit = emit;
        this.contacts = new Contacts(options.hold_ms);
    }

    cancel() {
        this.stopHold?.();
        this.pending?.cancel();
        this.pending = this.stopHold = null;
        this.contacts.points.clear();
    }

    update(phase, id, x, y, ms) {
        const c = this.contacts;
        if (phase === 'cancel')
            return this.cancel();
        const action = c.update(phase, id, x, y, ms);
        if (phase === 'begin' && c.points.size === 1) {
            this.lastMotion = ms;
            if (this.pending && Math.hypot(x - this.pending.x, y - this.pending.y) > 40)
                this.finishTap();
            if (this.pending)
                this.pending.cancel();
            this.stopHold = this.schedule(c.holdMs, () => {
                if (c.hold())
                    this.fireHold();
            });
            return;
        }
        if (c.peak > 1 || c.mode || phase === 'end') {
            this.stopHold?.();
            this.stopHold = null;
        }
        if (c.peak > 1 || action?.kind === 'move')
            this.finishTap();
        if (!action)
            return;
        if (action.kind === 'hold')
            return this.fireHold();
        if (action.kind === 'tap') {
            const single = this.options.tap ?? 'left_click';
            const double = this.options.double_tap ?? 'none';
            if (double === 'none')
                return this.emit({kind: single});
            if (this.pending) {
                this.pending = null;
                if (double !== single)
                    this.emit({kind: double});
                return;
            }
            // Equal actions need no latency. Suppress the second tap in the pair.
            if (double === single)
                this.emit({kind: single});
            this.pending = {x: c.origin.x, y: c.origin.y, single: double === single ? null : single,
                cancel: this.schedule(this.options.double_tap_ms ?? 280, () => this.finishTap())};
            return;
        }
        if (action.kind === 'move') {
            const gain = pointerGain(this.options, action.dx, action.dy, (ms - this.lastMotion) >>> 0);
            this.lastMotion = ms;
            action.dx *= gain;
            action.dy *= gain;
        }
        this.emit(action);
    }

    finishTap() {
        if (!this.pending)
            return;
        const {single, cancel} = this.pending;
        this.pending = null;
        cancel();
        if (single)
            this.emit({kind: single});
    }

    fireHold() {
        this.pending = null;
        this.emit({kind: this.options.hold ?? 'none'});
    }
}
