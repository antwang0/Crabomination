// A phone's or a tablet's part of the page: its keyboard, and the whole screen.
//
// The game draws its own text fields, and a page can only bring the keyboard up for a
// field of its own, while it hears of the finger itself. So the game says where its fields
// are (`fields`, [left, top, right, bottom, text, is written in] each) and when one is
// written in (`typing`), and this one, `#keys`, is written in for it. What changes in it
// goes to the game as the keys that would have done the same
// (`crabomination_client/src/systems/touch.rs`).
"use strict";
(() => {
    // Read by the game when it starts.
    globalThis.fingers = matchMedia("(pointer: coarse)").matches;

    const keys = document.getElementById("keys");
    const canvas = () => document.querySelector("canvas");
    // What the game's field has by now.
    let had = "";

    const press = (key) => {
        const on = canvas();
        for (const type of ["keydown", "keyup"]) {
            on?.dispatchEvent(new KeyboardEvent(type, { key, code: key.length > 1 ? key : "", bubbles: true, cancelable: true }));
        }
    };

    const open = (text) => {
        had = keys.value = text;
        keys.hidden = false;
        keys.focus({ preventScroll: true });
        keys.setSelectionRange(text.length, text.length);
    };

    const close = () => {
        if (keys.hidden) return;
        keys.hidden = true;
        keys.blur();
        canvas()?.focus({ preventScroll: true });
    };

    // From the game. Bringing the keyboard up here works on Android, not on an iPhone,
    // where the finger's own event has to (below).
    globalThis.typing = (on, text) => (on ? open(text) : close());

    keys.addEventListener("input", () => {
        const now = keys.value;
        let same = 0;
        while (same < had.length && same < now.length && had[same] === now[same]) same++;
        for (let i = had.length; i > same; i--) press("Backspace");
        for (const letter of now.slice(same)) press(letter);
        had = now;
    });
    keys.addEventListener("keydown", (event) => {
        if (event.key === "Enter" || event.key === "Escape") {
            event.preventDefault();
            press(event.key);
            close();
        }
        // The rest is known by what it changes. None of it is a shortcut.
        event.stopPropagation();
    });
    // The keyboard was put away.
    keys.addEventListener("blur", () => {
        if (!keys.hidden) {
            keys.hidden = true;
            press("Escape");
        }
    });

    let began = null;
    addEventListener("touchstart", (event) => {
        const [touch] = event.changedTouches;
        began = event.touches.length === 1 ? { x: touch.clientX, y: touch.clientY } : null;
    }, { capture: true, passive: true });
    addEventListener("touchend", (event) => {
        if (event.target !== canvas()) return;
        // Or the browser makes a mouse's click of it, which would take the keyboard away.
        event.preventDefault();
        const [touch] = event.changedTouches;
        if (!began || Math.hypot(touch.clientX - began.x, touch.clientY - began.y) > 12) return;
        const { x, y } = began;
        const inside = ([left, top, right, bottom]) => x >= left && x <= right && y >= top && y <= bottom;
        const field = JSON.parse(globalThis.fields || "[]").find(inside);
        if (field) open(field[4]);
        else if (!keys.hidden) close();
        wide();
    }, { capture: true, passive: false });

    // A phone has no room for the browser around the game. Once: whoever leaves the full
    // screen wants to. An iPhone has it from the Home Screen only.
    let asked = false;
    function wide() {
        const phone = fingers && Math.min(screen.width, screen.height) < 600;
        if (asked || !phone || document.fullscreenElement) return;
        asked = true;
        document.documentElement
            .requestFullscreen?.({ navigationUI: "hide" })
            .then(() => screen.orientation?.lock?.("landscape"))
            .catch(() => {});
    }
    // Held, a finger would bring up the browser's own menu.
    addEventListener("contextmenu", (event) => event.preventDefault());
})();
