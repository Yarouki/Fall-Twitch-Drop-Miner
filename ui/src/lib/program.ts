// What a browser does with the mouse and a program does not. The keys and the
// right-click menu are turned off in Rust, for the whole window.

const MIDDLE = 1;
const BACK = 3;
const FORWARD = 4;

/** Stops the round scroll mark of the middle button, and the side buttons that
 *  turn pages. */
export function behaveLikeAProgram(target: Pick<Window, 'addEventListener'> = window): void {
    const refuse = (buttons: number[]) => (event: Event) => {
        if (event instanceof MouseEvent && buttons.includes(event.button)) {
            event.preventDefault();
        }
    };

    target.addEventListener('mousedown', refuse([MIDDLE]));
    target.addEventListener('mouseup', refuse([BACK, FORWARD]));
}
